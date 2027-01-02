// Game history: every game session logged minute by minute, one file per
// game in %APPDATA%\FrameLens FPS\history. Files are only ever added to, so a
// game played today and again in two weeks carries on in the same record.
//
// Each line is one record, fields split by '|':
//   S|start|title|exe|gpu|cpu|ram GB|driver|resolution|fg|game version|
//     steam build|launcher|exe version|windows build|steam app  a session starts
//   M|time|seconds|shown fps|real fps|1% low|0.1% low|real ms|
//     shown ms|stutters|latency|gpu temp max|gpu power|cpu temp max|vram GB|
//     gpu bound %|fg|(1.39: loading hitches, counted in too)    one minute
//     (stutters: every hitch the live stutter detector saw, from 1.39.
//      Older lines counted every slow frame, so their stutters read as unknown.)
//   P|start|preset                                              your preset
//   L|start|source                                              where latency came from (2.57):
//                                                               Reflex, XeLL or PresentMon (estimated);
//                                                               noted again when it changes (then mixed)
//   U|start|quality                                             from the game's settings file ("Epic"; older versions also noted the upscaler)
//   N|time|patch 1/0|title|link                                 Steam news
//   Z|time ms|frame ms|cause|what FrameLens saw                 one stutter
//   Q|start|1% low|0.1% low                                     the session's own lows (1.0.3),
//                                                               over every frame on screen; written
//                                                               again each minute, the last one counts.
//                                                               From 1.0.3 the M lows are of frames on
//                                                               screen too (before: the game's own
//                                                               frames only, lower with frame generation).
//                                                               A session with a Q line is counted the
//                                                               1.0.3 way: lows are the average of the
//                                                               slowest 1% / 0.1% of frames (before: the
//                                                               percentile, a little higher).
//   A session older than the minute-detail setting keeps one M line for the
//   whole session (seconds over 60), with four maxima after the loading field:
//   latency, gpu temp, gpu power, cpu temp. Older FrameLens reads it as one
//   long minute.
// Times are Unix seconds. This is the same record the community feature will
// share later (only if sharing is turned on).
//
// Nothing here touches the game: frames come from PresentMon, the window size
// from the game's window, everything else from the app's own sensors.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const PRESETS: [&str; 9] = ["", "ULTRA", "HIGH", "MEDIUM", "LOW", "CUSTOM", "MIXED", "VERY HIGH", "VERY LOW"];

#[derive(Clone, Default)]
pub struct Minute {
    pub t: i64,
    pub secs: f32,
    pub shown: f32,
    pub real: f32,
    pub low1: f32,
    pub low01: f32,
    pub real_ms: f32,
    pub shown_ms: f32,
    pub stut: f32,
    pub lat: f32,
    pub gpu_t: f32,
    pub gpu_w: f32,
    pub cpu_t: f32,
    pub vram: f32,
    pub gpu_bound: f32,
    pub fg: String,
    /// A whole session in one line (older than the minute-detail setting):
    /// its maxima for latency, GPU temp, GPU power and CPU temp.
    pub mx: Option<[f32; 4]>,
    /// The lows as the percentile (1.0.5 on; low1 and low01 are the average
    /// of the slowest).
    pub p1: f32,
    pub p01: f32,
}

impl Minute {
    /// The 1% low by the method picked on the LOWS box, else the one it has.
    pub fn lo1(&self) -> f32 {
        crate::bench::pick_low(self.low1, self.p1)
    }
}

impl Minute {
    /// One line standing for a whole session (minute detail removed).
    pub fn whole(&self) -> bool {
        self.mx.is_some() || self.secs > 61.0
    }
}

#[derive(Clone, Default)]
pub struct Sess {
    pub start: i64,
    pub title: String,
    pub exe: String,
    pub gpu: String,
    pub cpu: String,
    pub ram: String,
    pub driver: String,
    pub res: String,
    pub fg: String,
    pub preset: String,
    /// The upscaler and mode the game's settings file said ("DLSS Quality").
    pub up: String,
    pub game_ver: String,
    pub build: String,
    pub launcher: String,
    pub exe_ver: String,
    pub os: String,
    pub appid: String,
    /// Where its latency came from: "Reflex", "XeLL", "PresentMon" (2.57).
    pub lat_src: String,
    /// Low latency settings: the game's ("Anti-Lag 2", "Reflex On") and the
    /// AMD driver's Anti-Lag (1.0.1).
    pub lowlat: String,
    pub mins: Vec<Minute>,
    pub stutters: Vec<StutterRec>,
    /// The session's own 1% and 0.1% lows (1.0.3 on). None: an older
    /// session, whose lows are the average of its minutes'.
    pub lows: Option<(f32, f32)>,
    /// The same as the percentile (1.0.5 on).
    pub plows: Option<(f32, f32)>,
}

/// One stutter in a session, with its likely cause.
#[derive(Clone, Default)]
pub struct StutterRec {
    pub t_ms: i64,
    pub ms: f32,
    pub cause: u8,
    pub evidence: String,
}

impl Sess {
    /// The game's version as one line: "Steam build 16201475 (exe 1.2.0.4)".
    pub fn version_text(&self) -> String {
        let mut t = String::new();
        if !self.launcher.is_empty() {
            t += &self.launcher;
        }
        if !self.game_ver.is_empty() {
            t += &format!(" {}", self.game_ver);
        }
        if !self.exe_ver.is_empty() && self.exe_ver != "0.0.0.0" {
            t += &if t.is_empty() { format!("exe {}", self.exe_ver) } else { format!(" (exe {})", self.exe_ver) };
        }
        t.trim().to_string()
    }
    /// What identifies this version, for spotting a change ("" when unknown).
    pub fn version_key(&self) -> String {
        if !self.build.is_empty() { self.build.clone() } else if !self.game_ver.is_empty() { self.game_ver.clone() } else { self.exe_ver.clone() }
    }
}

/// Averages weighted by the seconds in each minute; NaN when there's nothing.
fn wavg(ms: &[Minute], f: impl Fn(&Minute) -> f32) -> f32 {
    let (mut s, mut n) = (0.0f64, 0.0f64);
    for m in ms {
        let v = f(m);
        if v.is_finite() && m.secs > 0.0 {
            s += (v * m.secs) as f64;
            n += m.secs as f64;
        }
    }
    if n > 0.0 { (s / n) as f32 } else { f32::NAN }
}
fn fmax(ms: &[Minute], f: impl Fn(&Minute) -> f32) -> f32 {
    ms.iter().map(&f).filter(|v| v.is_finite()).fold(f32::NAN, |a, b| if a.is_nan() || b > a { b } else { a })
}

/// What a set of minutes adds up to.
#[derive(Clone, Copy, Default)]
pub struct Sum {
    pub secs: f32,
    pub shown: f32,
    pub real: f32,
    pub low1: f32,
    pub low01: f32,
    /// the lows as the percentile (low1 and low01: the average of the slowest)
    pub p1: f32,
    pub p01: f32,
    pub real_ms: f32,
    pub shown_ms: f32,
    pub stut: f32, // count in play (NaN when no minute has it)
    pub stut_h: f32,
    pub lat: f32,
    pub lat_max: f32,
    pub gpu_t: f32,
    pub gpu_t_max: f32,
    pub gpu_w: f32,
    pub gpu_w_max: f32,
    pub cpu_t: f32,
    pub cpu_t_max: f32,
    pub vram: f32,
    pub gpu_bound: f32,
}

pub fn sum(ms: &[Minute]) -> Sum {
    let secs: f32 = ms.iter().map(|m| m.secs).sum();
    // stutters only from minutes that recorded them the 1.39 way
    let known: Vec<&Minute> = ms.iter().filter(|m| m.stut.is_finite()).collect();
    let ksecs: f32 = known.iter().map(|m| m.secs).sum();
    let stut: f32 = if known.is_empty() { f32::NAN } else { known.iter().map(|m| m.stut).sum() };
    Sum {
        secs,
        shown: wavg(ms, |m| m.shown),
        real: wavg(ms, |m| m.real),
        low1: wavg(ms, |m| m.low1),
        low01: wavg(ms, |m| m.low01),
        p1: wavg(ms, |m| m.p1),
        p01: wavg(ms, |m| m.p01),
        real_ms: wavg(ms, |m| m.real_ms),
        shown_ms: wavg(ms, |m| m.shown_ms),
        stut,
        stut_h: if ksecs > 0.0 { stut / ksecs * 3600.0 } else { f32::NAN },
        lat: wavg(ms, |m| m.lat),
        lat_max: fmax(ms, |m| m.mx.map_or(m.lat, |x| x[0])),
        gpu_t: wavg(ms, |m| m.gpu_t),
        gpu_t_max: fmax(ms, |m| m.mx.map_or(m.gpu_t, |x| x[1])),
        gpu_w: wavg(ms, |m| m.gpu_w),
        gpu_w_max: fmax(ms, |m| m.mx.map_or(m.gpu_w, |x| x[2])),
        cpu_t: wavg(ms, |m| m.cpu_t),
        cpu_t_max: fmax(ms, |m| m.mx.map_or(m.cpu_t, |x| x[3])),
        vram: fmax(ms, |m| m.vram),
        gpu_bound: wavg(ms, |m| m.gpu_bound),
    }
}

impl Sum {
    /// The lows by the method picked on the LOWS box, else the ones it has.
    pub fn lo1(&self) -> f32 {
        crate::bench::pick_low(self.low1, self.p1)
    }
    pub fn lo01(&self) -> f32 {
        crate::bench::pick_low(self.low01, self.p01)
    }
    /// "AVG" or "PCTL" when the figure shown isn't the method picked.
    pub fn low_other(&self) -> Option<&'static str> {
        crate::bench::other_low(self.low1, self.p1)
    }
}

impl Sess {
    pub fn sum(&self) -> Sum {
        let mut s = sum(&self.mins);
        if let Some((a, b)) = self.lows {
            s.low1 = a;
            s.low01 = b;
        }
        if let Some((a, b)) = self.plows {
            s.p1 = a;
            s.p01 = b;
        }
        s
    }
    /// Counted before 1.0.3: its lows were the percentile (and, with frame
    /// generation on, of the game's own frames only), so they don't line up
    /// with newer sessions'.
    pub fn older_count(&self) -> bool {
        self.lows.is_none() && self.mins.iter().any(|m| m.low1.is_finite())
    }
    pub fn end(&self) -> i64 {
        self.mins.last().map_or(self.start, |m| m.t)
    }
    /// Its minute detail was removed (older than the minute-detail setting).
    pub fn whole(&self) -> bool {
        self.mins.len() == 1 && self.mins[0].whole()
    }
}

// ---- where the files live ---------------------------------------------------------

pub fn dir() -> Option<PathBuf> {
    let a = std::env::var("APPDATA").ok()?;
    Some(PathBuf::from(a).join("FrameLens FPS").join("history"))
}

/// The file key for a game: its exe name, lower case, safe for a file name.
pub fn key_of(exe: &str) -> String {
    let stem = exe.trim_end_matches(".exe").trim_end_matches(".EXE").to_lowercase();
    stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { ' ' }).collect::<String>()
        .trim().to_string()
}

/// The minute-detail setting changed: trim again soon.
pub static TRIM_NOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn file_of(key: &str) -> Option<PathBuf> {
    Some(dir()?.join(format!("{key}.txt")))
}

fn clean(s: &str) -> String {
    s.replace(['|', '\n', '\r'], " ").trim().to_string()
}

fn append(key: &str, line: &str) {
    let Some(d) = dir() else { return };
    let _ = fs::create_dir_all(&d);
    let Some(p) = file_of(key) else { return };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{line}");
    }
    forget_cache();
}

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

// ---- the logger ---------------------------------------------------------------------

#[derive(Default)]
struct Acc {
    t0: i64,
    secs: f32,
    shown: Vec<f32>,
    real: Vec<f32>,
    lat: Vec<f32>,
    gpu_t: f32,
    gpu_w: (f32, f32),
    cpu_t: f32,
    vram: f32,
    bound: (f32, f32),
    fg: String,
    src: [u32; 4], // seconds with latency from: none, Reflex, PresentMon, XeLL
}

struct Live {
    pid: u32,
    key: String,
    exe: String,
    title: String,
    start: i64,
    header: bool,
    last_end: f64,
    seen: Instant,
    acc: Acc,
    stutters: Vec<String>, // Z lines waiting for the session's first line
    stut_n: usize,         // stutters this minute
    hist: crate::frames::Hist, // every frame on screen this session, for its lows
    gen: u32,                  // RESET NUMBERS count it started under
    before: Option<crate::frames::Hist>, // its frames from before a reset, for UNDO
    lat_src: u8,           // latency source last written (L line)
}

/// A latency source as History stores it.
pub fn src_name(s: u8) -> &'static str {
    match s { 1 => "Reflex", 3 => "XeLL", 2 => "PresentMon", _ => "" }
}

fn fmt(v: f32, d: usize) -> String {
    if v.is_finite() { format!("{v:.d$}") } else { String::new() }
}

/// The session's own lows so far (a Q line), once its first line is written.
fn write_lows(l: &Live) {
    if !l.header {
        return;
    }
    if let Some(a) = l.hist.low_mean(1.0, 100) {
        let b = l.hist.low_mean(0.1, 1000).map_or(f32::NAN, |v| v as f32);
        let pa = l.hist.low_pctl(1.0, 100).map_or(f32::NAN, |v| v as f32);
        let pb = l.hist.low_pctl(0.1, 1000).map_or(f32::NAN, |v| v as f32);
        append(&l.key, &format!("Q|{}|{}|{}|{}|{}", l.start, fmt(a as f32, 1), fmt(b, 1), fmt(pa, 1), fmt(pb, 1)));
    }
}

fn flush(l: &mut Live) {
    let a = std::mem::take(&mut l.acc);
    if a.secs < 20.0 || a.real.is_empty() || a.shown.is_empty() {
        write_lows(l);
        return;
    }
    if !l.header {
        let hw = crate::sensors::hardware().lock().unwrap().clone();
        let ram = hw.ram_gb.map(|g| format!("{g:.0}")).unwrap_or_default();
        let res = crate::game_window_size(l.pid).map(|(w, h)| format!("{w}x{h}")).unwrap_or_default();
        let gv = crate::patches::find(&l.exe);
        crate::tech::note_exe(&l.exe);
        let os = crate::patches::os_build();
        append(&l.key, &format!("S|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}", l.start, clean(&l.title), clean(&l.exe), clean(&hw.gpu_full),
                                clean(&hw.cpu_full), ram, clean(&hw.driver), res, clean(&a.fg), clean(&gv.version), clean(&gv.build),
                                clean(&gv.launcher), clean(&gv.exe_ver), clean(&os), clean(&gv.appid)));
        l.header = true;
        // the upscaler mode the game's settings file says, noted with it
        if let Some(t) = crate::upmode::of(&l.exe, None, true).and_then(|u| u.session_text()) {
            append(&l.key, &format!("U|{}|{}", l.start, clean(&t)));
        }
        // low latency: the game's setting and the AMD driver's Anti-Lag
        let mut ll: Vec<String> = Vec::new();
        if let Some(t) = crate::upmode::of(&l.exe, None, true).and_then(|u| u.latency()) {
            ll.push(t);
        }
        if let Some(d) = crate::amd::driver_antilag() {
            ll.push(format!("driver {}", d.text()));
        }
        if !ll.is_empty() {
            append(&l.key, &format!("A|{}|{}", l.start, clean(&ll.join(" \u{b7} "))));
        }
        // the preset picked on the Game settings card tags the session (else
        // the game profile's default preset)
        let pr = crate::gamesettings::history_preset(&l.key)
            .or_else(|| crate::settings::profile_of(&l.exe).map(|p| p.preset).filter(|p| !p.is_empty()));
        if let Some(pr) = pr {
            append(&l.key, &format!("P|{}|{}", l.start, pr));
        }
        fetch_notes(&l.key, &gv.appid);
    }
    let sum_s: f32 = a.shown.iter().sum();
    let sum_r: f32 = a.real.iter().sum();
    let shown_ms = sum_s / a.shown.len() as f32;
    let real_ms = sum_r / a.real.len() as f32;
    // the lows: every frame on screen, as the live figures count them
    let mut ss = a.shown.clone();
    ss.sort_by(|x, y| x.total_cmp(y));
    let stut = std::mem::take(&mut l.stut_n);
    let low1 = crate::frames::low_sorted_avg(&ss, 1.0);
    let low01 = crate::frames::low_sorted_avg(&ss, 0.1);
    let (p1, p01) = (crate::frames::low_sorted_pctl(&ss, 1.0), crate::frames::low_sorted_pctl(&ss, 0.1));
    let lat = if a.lat.is_empty() { f32::NAN } else { a.lat.iter().sum::<f32>() / a.lat.len() as f32 };
    let gpu_w = if a.gpu_w.1 > 0.0 { a.gpu_w.0 / a.gpu_w.1 } else { f32::NAN };
    let bound = if a.bound.1 > 0.0 { a.bound.0 / a.bound.1 * 100.0 } else { f32::NAN };
    // (fields 18 and 19: the percentile lows, 1.0.5 on)
    let line = format!("M|{}|{:.0}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                       a.t0 + 60, a.secs, fmt(1000.0 / shown_ms, 1), fmt(1000.0 / real_ms, 1), fmt(low1, 1), fmt(low01, 1),
                       fmt(real_ms, 2), fmt(shown_ms, 2), stut, fmt(lat, 1), fmt(a.gpu_t, 0), fmt(gpu_w, 0), fmt(a.cpu_t, 0),
                       fmt(a.vram, 1), fmt(bound, 0), clean(&a.fg), "", fmt(p1, 1), fmt(p01, 1));
    append(&l.key, &line);
    // where this minute's latency came from, noted when it changes
    let src = (1..4).max_by_key(|&i| a.src[i]).filter(|&i| a.src[i] > 0).unwrap_or(0) as u8;
    if src != 0 && src != l.lat_src {
        append(&l.key, &format!("L|{}|{}", l.start, src_name(src)));
        l.lat_src = src;
    }
    for z in std::mem::take(&mut l.stutters) {
        append(&l.key, &z);
    }
    write_lows(l);
}

/// Fetch the game's Steam news (at most every 6 hours a game) and keep any
/// new items in its file, away from the logger's own clock.
fn fetch_notes(key: &str, appid: &str) {
    if appid.is_empty() || !crate::settings::get().patch_notes {
        return;
    }
    static LAST: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    let last = LAST.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let mut g = last.lock().unwrap();
        if g.get(appid).map_or(false, |t| t.elapsed() < Duration::from_secs(6 * 3600)) {
            return;
        }
        g.insert(appid.to_string(), Instant::now());
    }
    let (key, appid) = (key.to_string(), appid.to_string());
    std::thread::spawn(move || {
        let notes = crate::patches::steam_notes(&appid);
        if notes.is_empty() {
            return;
        }
        let have = file_of(&key).and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
        let mut add: Vec<_> = notes.into_iter().filter(|n| !have.contains(&format!("|{}\n", clean(&n.url)))).collect();
        add.sort_by_key(|n| n.t);
        for n in add {
            append(&key, &format!("N|{}|{}|{}|{}", n.t, if n.patch { 1 } else { 0 }, clean(&n.title), clean(&n.url)));
        }
    });
}

/// Fetch the news now for a game (the History tab asks when it's opened).
pub fn refresh_notes(key: &str) {
    if let Some(s) = load(key).last() {
        fetch_notes(key, &s.appid);
    }
}

fn nan_max(a: f32, b: Option<f64>) -> f32 {
    match b {
        Some(v) if v.is_finite() => if a.is_finite() { a.max(v as f32) } else { v as f32 },
        _ => a,
    }
}

/// Runs for the life of the app, once a second.
pub fn run() {
    let mut live: HashMap<String, Live> = HashMap::new();
    let mut trimmed: Option<Instant> = None;
    let started = Instant::now();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        // older sessions down to one line each: a minute after starting, then
        // every 6 hours, or soon after the setting changes
        let due = trimmed.map_or(true, |t| t.elapsed() > Duration::from_secs(6 * 3600)) || TRIM_NOW.load(std::sync::atomic::Ordering::Relaxed);
        if due && started.elapsed() > Duration::from_secs(60) {
            TRIM_NOW.store(false, std::sync::atomic::Ordering::Relaxed);
            trimmed = Some(Instant::now());
            trim_old();
        }
        // every app drawing frames joins the Sources tab's list
        crate::apps::note(&crate::frames::active_apps());
        let (fs, _, _) = crate::frames::current(0.0);
        // the game in front switches its profile on
        crate::settings::set_game(fs.as_ref().map(|f| f.exe.as_str()));
        let now = unix_now();
        // stutters with their likely cause join the game's record
        for c in crate::clues::take() {
            if let Some(l) = live.values_mut().find(|l| l.pid == c.pid) {
                l.stut_n += 1;
                if l.stutters.len() < 2000 {
                    l.stutters.push(format!("Z|{}|{:.1}|{}|{}", c.unix_ms, c.ms, c.cause, clean(&c.evidence)));
                }
            }
        }
        if let Some(f) = fs {
            let key = key_of(&f.exe);
            if key.is_empty() {
                continue;
            }
            let l = live.entry(key.clone()).or_insert_with(|| Live {
                pid: f.pid,
                key: key.clone(),
                exe: f.exe.clone(),
                title: crate::game_title(f.pid, &f.exe),
                start: now,
                header: false,
                last_end: crate::frames::now() - 1.0,
                seen: Instant::now(),
                acc: Acc { t0: now, ..Default::default() },
                stutters: Vec::new(),
                stut_n: 0,
                lat_src: 0,
                hist: crate::frames::Hist::new(),
                gen: crate::numbers::GEN.load(std::sync::atomic::Ordering::Relaxed),
                before: None,
            });
            l.seen = Instant::now();
            l.pid = f.pid;
            // the name is saved with the session's first figures: until then
            // keep it fresh, as a loading game often has no window title yet
            if !l.header {
                l.title = crate::game_title(f.pid, &f.exe);
            }
            let (sh, re, last) = crate::frames::log_frames(f.pid, l.last_end);
            l.last_end = last;
            if !sh.is_empty() {
                let r = crate::readings().lock().unwrap().clone();
                let a = &mut l.acc;
                a.secs += 1.0;
                // this game's numbers reset: its session's lows start again (the
                // frames so far kept aside); put back: those frames rejoin
                let g = crate::numbers::GEN.load(std::sync::atomic::Ordering::Relaxed);
                if g != l.gen {
                    l.gen = g;
                    match crate::numbers::change_for(&l.key) {
                        Some(false) => l.before = Some(std::mem::replace(&mut l.hist, crate::frames::Hist::new())),
                        Some(true) => {
                            if let Some(b) = l.before.take() {
                                l.hist.merge(&b);
                            }
                        }
                        None => {}
                    }
                }
                for v in &sh {
                    l.hist.add(*v);
                }
                let a = &mut l.acc;
                a.shown.extend(sh);
                a.real.extend(re);
                if let Some(v) = f.lat {
                    a.lat.push(v as f32);
                    a.src[(f.lat_src as usize).min(3)] += 1;
                }
                a.gpu_t = nan_max(if a.gpu_t == 0.0 { f32::NAN } else { a.gpu_t }, r.gpu_temp);
                if let Some(w) = r.gpu_power {
                    a.gpu_w.0 += w as f32;
                    a.gpu_w.1 += 1.0;
                }
                a.cpu_t = nan_max(if a.cpu_t == 0.0 { f32::NAN } else { a.cpu_t }, r.cpu_temp);
                a.vram = nan_max(if a.vram == 0.0 { f32::NAN } else { a.vram }, r.vram_used);
                if let Some(b) = &f.bottleneck {
                    a.bound.1 += 1.0;
                    if b == "GPU BOUND" {
                        a.bound.0 += 1.0;
                    }
                }
                a.fg = f.fg.clone().map(|m| format!("{m} {}", f.fg_name.clone().unwrap_or_default()).trim().to_string())
                    .unwrap_or_default();
            }
            if now - l.acc.t0 >= 60 {
                let t0 = now;
                flush(l);
                l.acc.t0 = t0;
            }
        }
        // a game not seen for five minutes: its session is over
        let gone: Vec<String> = live.iter().filter(|(_, l)| l.seen.elapsed() > Duration::from_secs(300))
            .map(|(k, _)| k.clone()).collect();
        for k in gone {
            if let Some(mut l) = live.remove(&k) {
                flush(&mut l);
            }
        }
        // an idle game's part minute gets written once it stops for a minute
        for l in live.values_mut() {
            if l.seen.elapsed() > Duration::from_secs(60) && l.acc.secs > 0.0 {
                let t0 = l.acc.t0;
                flush(l);
                l.acc.t0 = t0;
            }
        }
    }
}

// ---- reading the files ---------------------------------------------------------------

fn num(s: Option<&str>) -> f32 {
    s.and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(f32::NAN)
}

pub fn parse(text: &str) -> (Vec<Sess>, Vec<crate::patches::Note>) {
    let mut out: Vec<Sess> = Vec::new();
    let mut notes: Vec<crate::patches::Note> = Vec::new();
    let mut presets: HashMap<i64, String> = HashMap::new();
    parse_into(text, &mut out, &mut notes, &mut presets);
    finish(&mut out, &mut notes, &presets);
    (out, notes)
}

fn finish(out: &mut Vec<Sess>, notes: &mut Vec<crate::patches::Note>, presets: &HashMap<i64, String>) {
    out.retain(|s| !s.mins.is_empty());
    for s in out.iter_mut() {
        if let Some(pr) = presets.get(&s.start) {
            s.preset = pr.clone();
        }
        // the upscaler lines are kept under the start turned negative
        if let Some(u) = presets.get(&-s.start) {
            // only the overall quality: the upscaler and its mode ("DLSS
            // Quality"), noted by older versions, aren't shown any more
            s.up = u.split(" \u{b7} ").filter(|part| {
                let l = part.to_lowercase();
                !(l.contains("dlss") || l.contains("fsr") || l.contains("xess") || l.contains("tsr") || l.contains("native") || l.contains('%'))
            }).collect::<Vec<_>>().join(" \u{b7} ");
        }
    }
    notes.sort_by_key(|n| n.t);
    notes.dedup_by(|a, b| a.url == b.url && a.t == b.t);
}

/// Read lines onto what's already there (the file's new part carries on its
/// last session).
fn parse_into(text: &str, out: &mut Vec<Sess>, notes: &mut Vec<crate::patches::Note>, presets: &mut HashMap<i64, String>) {
    for line in text.lines() {
        let p: Vec<&str> = line.split('|').collect();
        match p.first().copied() {
            Some("S") if p.len() >= 9 => out.push(Sess {
                start: p[1].parse().unwrap_or(0),
                title: p[2].into(),
                exe: p[3].into(),
                gpu: p[4].into(),
                cpu: p[5].into(),
                ram: p[6].into(),
                driver: p[7].into(),
                res: p[8].into(),
                fg: p.get(9).copied().unwrap_or("").into(),
                game_ver: p.get(10).copied().unwrap_or("").into(),
                build: p.get(11).copied().unwrap_or("").into(),
                launcher: p.get(12).copied().unwrap_or("").into(),
                exe_ver: p.get(13).copied().unwrap_or("").into(),
                os: p.get(14).copied().unwrap_or("").into(),
                appid: p.get(15).copied().unwrap_or("").into(),
                ..Default::default()
            }),
            Some("N") if p.len() >= 5 => notes.push(crate::patches::Note {
                t: p[1].parse().unwrap_or(0),
                patch: p[2] == "1",
                title: p[3].into(),
                url: p[4].into(),
            }),
            Some("Z") if p.len() >= 5 => {
                if let Some(s) = out.last_mut() {
                    s.stutters.push(StutterRec {
                        t_ms: p[1].parse().unwrap_or(0),
                        ms: num(Some(p[2])),
                        cause: crate::clues::cause_ix(p[3].parse().unwrap_or(5)) as u8,
                        evidence: p[4].into(),
                    });
                }
            }
            Some("M") if p.len() >= 16 => {
                if let Some(s) = out.last_mut() {
                    s.mins.push(Minute {
                        t: p[1].parse().unwrap_or(0),
                        secs: num(p.get(2).copied()),
                        shown: num(p.get(3).copied()),
                        real: num(p.get(4).copied()),
                        low1: num(p.get(5).copied()),
                        low01: num(p.get(6).copied()),
                        real_ms: num(p.get(7).copied()),
                        shown_ms: num(p.get(8).copied()),
                        // before 1.39 every slow frame was counted: unknown.
                        // 1.39 kept loading hitches apart (field 17): they count too
                        stut: if p.len() >= 18 {
                            let l = num(p.get(17).copied());
                            num(p.get(9).copied()) + if l.is_finite() { l } else { 0.0 }
                        } else { f32::NAN },
                        lat: num(p.get(10).copied()),
                        gpu_t: num(p.get(11).copied()),
                        gpu_w: num(p.get(12).copied()),
                        cpu_t: num(p.get(13).copied()),
                        vram: num(p.get(14).copied()),
                        gpu_bound: num(p.get(15).copied()),
                        fg: p.get(16).copied().unwrap_or("").into(),
                        mx: (p.len() >= 22).then(|| [num(p.get(18).copied()), num(p.get(19).copied()),
                                                     num(p.get(20).copied()), num(p.get(21).copied())]),
                        p1: if p.len() == 20 { num(p.get(18).copied()) } else { f32::NAN },
                        p01: if p.len() == 20 { num(p.get(19).copied()) } else { f32::NAN },
                    });
                }
            }
            Some("P") if p.len() >= 3 => {
                presets.insert(p[1].parse().unwrap_or(0), p[2].trim().to_string());
            }
            Some("L") if p.len() >= 3 => {
                let st: i64 = p[1].parse().unwrap_or(0);
                if let Some(s) = out.iter_mut().rev().find(|s| s.start == st) {
                    // a second source in the same session: mixed
                    let v = p[2].trim();
                    s.lat_src = if s.lat_src.is_empty() || s.lat_src == v { v.to_string() } else { "mixed".into() };
                }
            }
            Some("A") if p.len() >= 3 => {
                let st: i64 = p[1].parse().unwrap_or(0);
                if let Some(s) = out.iter_mut().rev().find(|s| s.start == st) {
                    s.lowlat = p[2].trim().to_string();
                }
            }
            Some("Q") if p.len() >= 4 => {
                let st: i64 = p[1].parse().unwrap_or(0);
                if let Some(s) = out.iter_mut().rev().find(|s| s.start == st) {
                    let a = num(Some(p[2]));
                    if a.is_finite() {
                        s.lows = Some((a, num(Some(p[3]))));
                    }
                    let pa = num(p.get(4).copied());
                    if pa.is_finite() {
                        s.plows = Some((pa, num(p.get(5).copied())));
                    }
                }
            }
            Some("U") if p.len() >= 3 => {
                presets.insert(-p[1].parse::<i64>().unwrap_or(0), p[2].trim().to_string());
            }
            _ => {}
        }
    }
}

/// A game in the list.
#[derive(Clone)]
pub struct Game {
    pub key: String,
    pub title: String,
    pub secs: f32,
    pub sessions: usize,
    pub last: i64,
    pub trend: Vec<f32>, // real FPS per session
}

struct Cache {
    games: Option<(Instant, Arc<Vec<Game>>)>,
    // each file as last read, with its size and time on disk then
    files: HashMap<String, ((u64, std::time::SystemTime), Arc<Vec<Sess>>, Arc<Vec<crate::patches::Note>>)>,
    days: HashMap<String, (usize, Arc<Days>)>,
    // everything read from each file so far (unfinished), how many bytes, and
    // the last bytes read: a file that has only grown is read from there on
    raw: HashMap<String, Raw>,
    // a game's line in the list, by its file's size and time
    rows: HashMap<String, ((u64, std::time::SystemTime), Game)>,
}

struct Raw {
    len: u64,
    tail: Vec<u8>,
    out: Vec<Sess>,
    notes: Vec<crate::patches::Note>,
    presets: HashMap<i64, String>,
}

fn cache() -> &'static Mutex<Cache> {
    static C: OnceLock<Mutex<Cache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Cache { games: None, files: HashMap::new(), days: HashMap::new(), raw: HashMap::new(), rows: HashMap::new() }))
}

/// Something was added to a file: the list is worked out again (each file's
/// own cache notices the change by its size and time).
fn forget_cache() {
    cache().lock().unwrap().games = None;
}

/// The sessions of one game, oldest first (read again only when the file changes).
pub fn load(key: &str) -> Arc<Vec<Sess>> {
    load_all(key).0
}

/// A game's Steam news, oldest first.
pub fn notes(key: &str) -> Arc<Vec<crate::patches::Note>> {
    load_all(key).1
}

fn load_all(key: &str) -> (Arc<Vec<Sess>>, Arc<Vec<crate::patches::Note>>) {
    // years of play make big files: read one again only when it has changed
    let stamp = file_of(key).and_then(|p| fs::metadata(p).ok())
        .map(|m| (m.len(), m.modified().unwrap_or(std::time::UNIX_EPOCH)))
        .unwrap_or((0, std::time::UNIX_EPOCH));
    if let Some((was, v, n)) = cache().lock().unwrap().files.get(key) {
        if *was == stamp {
            return (v.clone(), n.clone());
        }
    }
    // lines are only added during play: a file that has grown is read from
    // where it left off (checked by the bytes just before), else from the start
    let prev = cache().lock().unwrap().raw.remove(key);
    let data = file_of(key).and_then(|p| {
        use std::io::{Read, Seek, SeekFrom};
        let mut f = fs::File::open(p).ok()?;
        if let Some(r) = &prev {
            if r.len > 0 && r.len <= stamp.0 {
                let back = r.tail.len() as u64;
                f.seek(SeekFrom::Start(r.len - back)).ok()?;
                let mut b = Vec::new();
                f.read_to_end(&mut b).ok()?;
                if b.len() >= r.tail.len() && b[..r.tail.len()] == r.tail[..] {
                    return Some((true, b.split_off(r.tail.len())));
                }
                f.seek(SeekFrom::Start(0)).ok()?;
            }
        }
        let mut b = Vec::new();
        f.read_to_end(&mut b).ok()?;
        Some((false, b))
    });
    let (more, added) = data.unwrap_or((false, Vec::new()));
    let mut raw = match prev {
        Some(r) if more => r,
        _ => Raw { len: 0, tail: Vec::new(), out: Vec::new(), notes: Vec::new(), presets: HashMap::new() },
    };
    // whole lines only: one still being written is read next time
    let upto = added.iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
    parse_into(&String::from_utf8_lossy(&added[..upto]), &mut raw.out, &mut raw.notes, &mut raw.presets);
    if upto > 0 {
        raw.len += upto as u64;
        raw.tail = added[upto.saturating_sub(64)..upto].to_vec();
    }
    let (mut v, mut n) = (raw.out.clone(), raw.notes.clone());
    finish(&mut v, &mut n, &raw.presets);
    v.sort_by_key(|s| s.start);
    cache().lock().unwrap().raw.insert(key.to_string(), raw);
    let (v, n) = (Arc::new(v), Arc::new(n));
    cache().lock().unwrap().files.insert(key.to_string(), (stamp, v.clone(), n.clone()));
    (v, n)
}

/// Every game with a history, last played first.
pub fn games() -> Arc<Vec<Game>> {
    if let Some((at, v)) = &cache().lock().unwrap().games {
        if at.elapsed() < Duration::from_secs(5) {
            return v.clone();
        }
    }
    let mut out = Vec::new();
    if let Some(d) = dir() {
        if let Ok(rd) = fs::read_dir(d) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let Some(key) = name.strip_suffix(".txt") else { continue };
                let stamp = e.metadata().ok().map(|m| (m.len(), m.modified().unwrap_or(UNIX_EPOCH))).unwrap_or((0, UNIX_EPOCH));
                if let Some((was, g)) = cache().lock().unwrap().rows.get(key) {
                    if *was == stamp {
                        out.push(g.clone());
                        continue;
                    }
                }
                let ss = load(key);
                if ss.is_empty() {
                    continue;
                }
                let last_title = ss.last().map(|s| s.title.clone()).unwrap_or_default();
                let sums: Vec<Sum> = ss.iter().map(|s| s.sum()).collect();
                let g = Game {
                    key: key.to_string(),
                    title: last_title,
                    secs: sums.iter().map(|s| s.secs).sum(),
                    sessions: ss.len(),
                    last: ss.last().map_or(0, |s| s.end()),
                    trend: sums.iter().map(|s| s.real).filter(|v| v.is_finite()).collect(),
                };
                cache().lock().unwrap().rows.insert(key.to_string(), (stamp, g.clone()));
                out.push(g);
            }
        }
    }
    out.sort_by(|a, b| b.last.cmp(&a.last));
    let v = Arc::new(out);
    cache().lock().unwrap().games = Some((Instant::now(), v.clone()));
    v
}

pub fn set_preset(key: &str, start: i64, preset: &str) {
    append(key, &format!("P|{start}|{preset}"));
}

/// Read a game's file afresh next time (it was rewritten).
pub fn forget(key: &str) {
    let mut c = cache().lock().unwrap();
    c.games = None;
    c.raw.remove(key);
    c.files.remove(key);
    c.rows.remove(key);
    c.days.remove(key);
}

pub fn delete(key: &str) {
    if let Some(p) = file_of(key) {
        let _ = fs::remove_file(p);
    }
    let mut c = cache().lock().unwrap();
    c.games = None;
    c.raw.remove(key);
    c.files.remove(key);
    c.rows.remove(key);
}

// ---- minute detail: kept for as long as chosen -------------------------------------------

/// How long minute-by-minute detail is kept (App settings): days, or None for always.
fn keep_days() -> Option<i64> {
    match crate::settings::get_normal().hist_keep {
        1 => Some(730),
        2 => Some(365),
        3 => Some(182),
        _ => None,
    }
}

/// One line for a whole session: its totals and averages, and its maxima.
fn whole_line(s: &Sess) -> String {
    let m = s.sum();
    let fg = s.mins.last().map(|m| m.fg.clone()).unwrap_or_default();
    let stut = if m.stut.is_finite() { format!("{:.0}", m.stut) } else { String::new() };
    format!("M|{}|{:.0}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|0|{}|{}|{}|{}",
            s.end(), m.secs, fmt(m.shown, 1), fmt(m.real, 1), fmt(m.low1, 1), fmt(m.low01, 1), fmt(m.real_ms, 2), fmt(m.shown_ms, 2),
            stut, fmt(m.lat, 1), fmt(m.gpu_t, 0), fmt(m.gpu_w, 0), fmt(m.cpu_t, 0), fmt(m.vram, 1), fmt(m.gpu_bound, 0), clean(&fg),
            fmt(m.lat_max, 1), fmt(m.gpu_t_max, 0), fmt(m.gpu_w_max, 0), fmt(m.cpu_t_max, 0))
}

/// Sessions older than the minute-detail setting become one line each: the
/// days, months, years and heatmap keep their figures, the files stay small.
/// Runs on the logger's own thread, so nothing is being added meanwhile.
fn trim_old() {
    let Some(days) = keep_days() else { return };
    let cut = unix_now() - days * 86400;
    let Some(d) = dir() else { return };
    let Ok(rd) = fs::read_dir(&d) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(key) = name.strip_suffix(".txt") else { continue };
        let Ok(text) = fs::read_to_string(e.path()) else { continue };
        let (ss, _) = parse(&text);
        let old: HashMap<i64, String> = ss.iter().filter(|s| s.end() < cut && s.mins.len() > 1)
            .map(|s| (s.start, whole_line(s))).collect();
        // a session's lows are written each minute: only the last one counts
        let mut last_q: HashMap<&str, usize> = HashMap::new();
        let mut qs = 0usize;
        for (i, line) in text.lines().enumerate() {
            if line.starts_with("Q|") {
                last_q.insert(line.split('|').nth(1).unwrap_or(""), i);
                qs += 1;
            }
        }
        if old.is_empty() && qs <= last_q.len() {
            continue;
        }
        // the same file, the old sessions' minute lines swapped for one line each
        let mut out = String::with_capacity(text.len() / 2);
        let mut cur: Option<i64> = None;
        let mut done = false;
        for (i, line) in text.lines().enumerate() {
            let first = line.split('|').next().unwrap_or("");
            if first == "Q" && last_q.get(line.split('|').nth(1).unwrap_or("")) != Some(&i) {
                continue;
            }
            if first == "S" {
                cur = line.split('|').nth(1).and_then(|v| v.parse().ok());
                done = false;
            } else if first == "M" {
                if let Some(w) = cur.and_then(|c| old.get(&c)) {
                    if !done {
                        out.push_str(w);
                        out.push('\n');
                        done = true;
                    }
                    continue;
                }
            }
            out.push_str(line);
            out.push('\n');
        }
        if crate::write_safe(&e.path(), out).is_ok() {
            if !old.is_empty() {
                crate::log(&format!("history: {} old session{} of {key} kept as one line each", old.len(), if old.len() == 1 { "" } else { "s" }));
            }
            let mut c = cache().lock().unwrap();
            c.raw.remove(key);
            c.games = None;
        }
    }
}

/// Every minute of a game as a spreadsheet file, next to the history.
/// Returns the file written.
pub fn export(key: &str) -> Option<PathBuf> {
    let ss = load(key);
    let title = ss.last().map(|s| s.title.clone()).unwrap_or_else(|| key.to_string());
    let safe: String = title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).collect();
    let p = dir()?.join(format!("{} history.csv", safe.split_whitespace().collect::<Vec<_>>().join(" ")));
    let mut out = String::from("session start,minute end,seconds,shown fps,real fps,1% low,0.1% low,real ms,shown ms,stutters,latency ms,gpu temp max,gpu power w,cpu temp max,vram gb,gpu bound %,frame generation,gpu,cpu,ram gb,driver,resolution,preset,game version,windows build\n");
    // a quote inside a quoted field is written twice, as spreadsheets expect
    let cell = |t: &str| t.replace('"', "\"\"");
    for s in ss.iter() {
        for m in &s.mins {
            let q = |v: f32| fmt(v, 1);
            out += &format!("{},{},{:.0},{},{},{},{},{},{},{},{},{},{},{},{},{},\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\"\n",
                            stamp(s.start), stamp(m.t), m.secs, q(m.shown), q(m.real), q(m.low1), q(m.low01), fmt(m.real_ms, 2),
                            fmt(m.shown_ms, 2), q(m.stut), q(m.lat), q(m.gpu_t), q(m.gpu_w), q(m.cpu_t), q(m.vram), q(m.gpu_bound),
                            cell(&m.fg), cell(&s.gpu), cell(&s.cpu), cell(&s.ram), cell(&s.driver), cell(&s.res), cell(if s.preset.is_empty() { &s.up } else { &s.preset }), cell(&s.version_text()), cell(&s.os));
        }
    }
    fs::write(&p, out).ok()?;
    Some(p)
}

// ---- days, months and years: what the History tab's strip, heatmap and graphs use ----

/// One day of play: its sessions and what they add up to.
#[derive(Clone)]
pub struct Day {
    pub y: i32,
    pub m: u32, // 1..=12
    pub d: u32,
    pub wd: u32, // 0 = Sunday
    pub sess: Vec<usize>, // into the sessions, oldest first
    pub sum: Sum,
    pub era: usize,
}

/// A stretch of play on one graphics card.
#[derive(Clone)]
pub struct Era {
    pub gpu: String,
    pub real: f32, // its average real FPS
}

pub struct Days {
    pub days: Vec<Day>,
    pub eras: Vec<Era>,
}

/// Several summaries as one: averages weighted by play time.
pub fn merge<'a>(it: impl Iterator<Item = &'a Sum>) -> Sum {
    let v: Vec<&Sum> = it.filter(|s| s.secs > 0.0).collect();
    let secs: f32 = v.iter().map(|s| s.secs).sum();
    let avg = |f: fn(&Sum) -> f32| -> f32 {
        let (mut a, mut n) = (0.0f64, 0.0f64);
        for s in &v {
            let x = f(s);
            if x.is_finite() {
                a += (x * s.secs) as f64;
                n += s.secs as f64;
            }
        }
        if n > 0.0 { (a / n) as f32 } else { f32::NAN }
    };
    let max = |f: fn(&Sum) -> f32| -> f32 { v.iter().map(|s| f(s)).filter(|x| x.is_finite()).fold(f32::NAN, |a, b| if a.is_nan() || b > a { b } else { a }) };
    let known: Vec<&&Sum> = v.iter().filter(|s| s.stut.is_finite()).collect();
    let ksecs: f32 = known.iter().map(|s| s.secs).sum();
    let stut = if known.is_empty() { f32::NAN } else { known.iter().map(|s| s.stut).sum() };
    Sum {
        secs,
        shown: avg(|s| s.shown),
        real: avg(|s| s.real),
        low1: avg(|s| s.low1),
        low01: avg(|s| s.low01),
        p1: avg(|s| s.p1),
        p01: avg(|s| s.p01),
        real_ms: avg(|s| s.real_ms),
        shown_ms: avg(|s| s.shown_ms),
        stut,
        stut_h: if ksecs > 0.0 { stut / ksecs * 3600.0 } else { f32::NAN },
        lat: avg(|s| s.lat),
        lat_max: max(|s| s.lat_max),
        gpu_t: avg(|s| s.gpu_t),
        gpu_t_max: max(|s| s.gpu_t_max),
        gpu_w: avg(|s| s.gpu_w),
        gpu_w_max: max(|s| s.gpu_w_max),
        cpu_t: avg(|s| s.cpu_t),
        cpu_t_max: max(|s| s.cpu_t_max),
        vram: max(|s| s.vram),
        gpu_bound: avg(|s| s.gpu_bound),
    }
}

/// "NVIDIA GeForce RTX 5080" -> "RTX 5080"
pub fn gpu_short(g: &str) -> String {
    let t = g.replace("NVIDIA ", "").replace("GeForce ", "").replace("AMD ", "").replace("Radeon ", "Radeon ").replace("Intel(R) ", "").replace("Intel ", "");
    let t = t.trim();
    if t.is_empty() { "GPU".into() } else { t.to_string() }
}

/// A game's days of play, with its graphics-card eras (worked out again only
/// when its file changes).
pub fn days(key: &str) -> Arc<Days> {
    let ss = load(key);
    let id = Arc::as_ptr(&ss) as usize;
    if let Some((was, d)) = cache().lock().unwrap().days.get(key) {
        if *was == id {
            return d.clone();
        }
    }
    // eras: a new one each time the graphics card changes
    let mut eras: Vec<Era> = Vec::new();
    let mut sess_era = Vec::with_capacity(ss.len());
    for s in ss.iter() {
        let g = gpu_short(&s.gpu);
        match eras.last() {
            Some(e) if e.gpu == g || s.gpu.is_empty() => {}
            _ => eras.push(Era { gpu: g, real: f32::NAN }),
        }
        sess_era.push(eras.len().saturating_sub(1));
    }
    let mut days: Vec<Day> = Vec::new();
    for (i, s) in ss.iter().enumerate() {
        if s.mins.is_empty() {
            continue;
        }
        let (y, m, d, wd, _, _) = local(s.start);
        let sum = s.sum();
        match days.last_mut() {
            Some(l) if (l.y, l.m, l.d) == (y, m, d) => {
                l.sess.push(i);
                l.sum = merge([l.sum, sum].iter());
                l.era = sess_era[i];
            }
            _ => days.push(Day { y, m, d, wd, sess: vec![i], sum, era: sess_era[i] }),
        }
    }
    for (k, e) in eras.iter_mut().enumerate() {
        e.real = merge(days.iter().filter(|d| d.era == k).map(|d| &d.sum)).real;
    }
    let out = Arc::new(Days { days, eras });
    cache().lock().unwrap().days.insert(key.to_string(), (id, out.clone()));
    out
}

/// Weekday of a date, 0 = Sunday.
pub fn weekday(y: i32, m: u32, d: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    ((y + y / 4 - y / 100 + y / 400 + T[(m as usize + 11) % 12] + d as i32).rem_euclid(7)) as u32
}
/// Days since 1 January 1970 for a date (any date, leap years counted).
pub fn day_num(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y as i64 - 1 } else { y as i64 };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12; // March = 0
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
/// The date of a day number (see day_num).
pub fn date_of(n: i64) -> (i32, u32, u32) {
    let z = n + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = (yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as i32;
    (y, m, d)
}
/// The Monday on or before a date.
pub fn monday_of(y: i32, m: u32, d: u32) -> (i32, u32, u32) {
    let n = day_num(y, m, d);
    date_of(n - ((weekday(y, m, d) + 6) % 7) as i64)
}

// ---- dates ------------------------------------------------------------------------------

/// Local time: (year, month, day, weekday 0 = Sunday, hour, minute).
pub fn local(t: i64) -> (i32, u32, u32, u32, u32, u32) {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    let v = ((t + 11_644_473_600) as u64) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 };
    // the clock change in force on that date (summer or winter time), not today's
    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe {
        windows_sys::Win32::System::Time::FileTimeToSystemTime(&ft, &mut utc);
        if windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut st) == 0 {
            st = utc;
        }
    }
    (st.wYear as i32, st.wMonth as u32, st.wDay as u32, st.wDayOfWeek as u32, st.wHour as u32, st.wMinute as u32)
}

pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
pub const MONTH_NAMES: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
                                     "November", "December"];
pub const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// "Sat 10 Jan"
pub fn day_text(t: i64) -> String {
    let (_, m, d, wd, _, _) = local(t);
    format!("{} {} {}", DAYS[wd as usize % 7], d, MONTHS[(m as usize + 11) % 12])
}
/// "10 Jan"
pub fn short_day(t: i64) -> String {
    let (_, m, d, _, _, _) = local(t);
    format!("{} {}", d, MONTHS[(m as usize + 11) % 12])
}
/// "13:40"
pub fn clock(t: i64) -> String {
    let (_, _, _, _, h, mi) = local(t);
    format!("{h:02}:{mi:02}")
}
fn stamp(t: i64) -> String {
    let (y, m, d, _, h, mi) = local(t);
    format!("{y}-{m:02}-{d:02} {h:02}:{mi:02}")
}
/// "Today", "Yesterday", "3 days ago", "2 weeks ago", "Oct"
pub fn ago(t: i64) -> String {
    let days = (local_day(unix_now()) - local_day(t)).max(0);
    match days {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=13 => format!("{days} days ago"),
        14..=55 => format!("{} weeks ago", days / 7),
        _ => {
            // the month, with its year when that isn't this year ("Dec 2025")
            let (y, m, _, _, _, _) = local(t);
            let (ny, _, _, _, _, _) = local(unix_now());
            let mon = MONTHS[(m as usize + 11) % 12];
            if y == ny { mon.into() } else { format!("{mon} {y}") }
        }
    }
}
fn local_day(t: i64) -> i64 {
    let (y, m, d, _, _, _) = local(t);
    // days from a fixed point, enough for differences
    let (y, m) = if m <= 2 { (y - 1, m + 12) } else { (y, m) };
    365 * y as i64 + (y / 4 - y / 100 + y / 400) as i64 + (153 * (m as i64 - 3) + 2) / 5 + d as i64
}
/// "14 h 44 m", "38 m"
/// How long the stutters were counted for: the whole time, less any stretch
/// from before they were counted (1.39), worked back from the rate.
pub fn stut_secs(stut: f32, stut_h: f32, secs: f32) -> f32 {
    if stut.is_finite() && stut_h.is_finite() && stut_h > 0.0 { (stut * 3600.0 / stut_h).min(secs.max(1.0)) } else { secs }
}

/// Stutters as counted for the time they were counted in: "5 in 20 m".
pub fn stut_text(stut: f32, stut_h: f32, secs: f32) -> String {
    if !stut.is_finite() {
        return "\u{2013}".into();
    }
    let n = stut.round() as i64;
    let t = played(stut_secs(stut, stut_h, secs));
    if n == 0 { format!("none in {t}") } else { format!("{n} in {t}") }
}

pub fn played(secs: f32) -> String {
    let m = (secs / 60.0).round() as i64;
    if m >= 60 { format!("{} h {:02} m", m / 60, m % 60) } else { format!("{m} m") }
}

// ---- the tab's own state ---------------------------------------------------------------

#[derive(Clone, Default)]
pub struct View {
    pub game: Option<String>,
    pub sess: Option<i64>,    // a session opened (its start)
    pub page: usize,          // the day card's page of sessions, newest first
    pub list: usize,          // first game shown in the list
    pub del: bool,            // delete asked once: click again to confirm
    pub note: String,         // a line to show, such as where an export went
    // the chart's span: 0 all time, 1 a year, 2 a week, 3 a month
    pub level: u8,
    pub year: i32,
    pub month: u32,
    pub wk: (i32, u32, u32),      // the Monday of the week shown
    pub sel: Option<usize>,       // the day whose card is open (into days())
    pub fitted: String,           // the game the view was last fitted to
}

pub fn view() -> &'static Mutex<View> {
    static V: OnceLock<Mutex<View>> = OnceLock::new();
    V.get_or_init(|| Mutex::new(View::default()))
}

#[cfg(test)]
mod date_tests {
    use super::*;

    #[test]
    fn day_numbers() {
        assert_eq!(day_num(1970, 1, 1), 0);
        assert_eq!(day_num(2000, 3, 1), 11_017);
        assert_eq!(date_of(day_num(2024, 2, 29)), (2024, 2, 29));
        // every day for 60 years round trips, and steps by one
        let mut prev = day_num(1999, 12, 31);
        for n in day_num(2000, 1, 1)..day_num(2060, 1, 1) {
            let (y, m, d) = date_of(n);
            assert_eq!(day_num(y, m, d), n);
            assert_eq!(n - prev, 1);
            prev = n;
            // the Monday on or before: a Monday, at most six days back
            let (my, mm, md) = monday_of(y, m, d);
            assert_eq!(weekday(my, mm, md), 1);
            let back = n - day_num(my, mm, md);
            assert!((0..7).contains(&back));
        }
        // 31 Dec 2026 is a Thursday; its week starts Monday 28 Dec
        assert_eq!(weekday(2026, 12, 31), 4);
        assert_eq!(monday_of(2026, 12, 31), (2026, 12, 28));
        assert_eq!(monday_of(2027, 1, 3), (2026, 12, 28));
    }
}
