// Game history: every game session logged minute by minute, one file per
// game in %APPDATA%\FrameLens FPS\history. Files are only ever added to, so a
// game played today and again in two weeks carries on in the same record.
//
// Each line is one record, fields split by '|':
//   S|start|title|exe|gpu|cpu|ram GB|driver|resolution|fg|game version|
//     steam build|launcher|exe version|windows build|steam app  a session starts
//   M|time|seconds|shown fps|real fps|real 1% low|real 0.1% low|real ms|
//     shown ms|stutters|latency|gpu temp max|gpu power|cpu temp max|vram GB|
//     gpu bound %|fg|(1.39: loading hitches, counted in too)    one minute
//     (stutters: every hitch the live stutter detector saw, from 1.39.
//      Older lines counted every slow frame, so their stutters read as unknown.)
//   P|start|preset                                              your preset
//   N|time|patch 1/0|title|link                                 Steam news
//   Z|time ms|frame ms|cause|what FrameLens saw                 one stutter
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

pub const PRESETS: [&str; 7] = ["", "ULTRA", "HIGH", "MEDIUM", "LOW", "CUSTOM", "MIXED"];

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
    pub game_ver: String,
    pub build: String,
    pub launcher: String,
    pub exe_ver: String,
    pub os: String,
    pub appid: String,
    pub mins: Vec<Minute>,
    pub stutters: Vec<StutterRec>,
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
        real_ms: wavg(ms, |m| m.real_ms),
        shown_ms: wavg(ms, |m| m.shown_ms),
        stut,
        stut_h: if ksecs > 0.0 { stut / ksecs * 3600.0 } else { f32::NAN },
        lat: wavg(ms, |m| m.lat),
        lat_max: fmax(ms, |m| m.lat),
        gpu_t: wavg(ms, |m| m.gpu_t),
        gpu_t_max: fmax(ms, |m| m.gpu_t),
        gpu_w: wavg(ms, |m| m.gpu_w),
        gpu_w_max: fmax(ms, |m| m.gpu_w),
        cpu_t: wavg(ms, |m| m.cpu_t),
        cpu_t_max: fmax(ms, |m| m.cpu_t),
        vram: fmax(ms, |m| m.vram),
        gpu_bound: wavg(ms, |m| m.gpu_bound),
    }
}

impl Sess {
    pub fn sum(&self) -> Sum {
        sum(&self.mins)
    }
    pub fn end(&self) -> i64 {
        self.mins.last().map_or(self.start, |m| m.t)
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
}

fn fmt(v: f32, d: usize) -> String {
    if v.is_finite() { format!("{v:.d$}") } else { String::new() }
}

/// The frame time at a fraction of the way up the sorted list (slow end).
fn pct_ms(sorted: &[f32], q: f64) -> f32 {
    if sorted.is_empty() {
        return f32::NAN;
    }
    let i = ((sorted.len() as f64 - 1.0) * q).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

fn flush(l: &mut Live) {
    let a = std::mem::take(&mut l.acc);
    if a.secs < 20.0 || a.real.is_empty() || a.shown.is_empty() {
        return;
    }
    if !l.header {
        let hw = crate::sensors::hardware().lock().unwrap().clone();
        let ram = hw.ram_gb.map(|g| format!("{g:.0}")).unwrap_or_default();
        let res = crate::game_window_size(l.pid).map(|(w, h)| format!("{w}x{h}")).unwrap_or_default();
        let gv = crate::patches::find(&l.exe);
        let os = crate::patches::os_build();
        append(&l.key, &format!("S|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}", l.start, clean(&l.title), clean(&l.exe), clean(&hw.gpu_full),
                                clean(&hw.cpu_full), ram, clean(&hw.driver), res, clean(&a.fg), clean(&gv.version), clean(&gv.build),
                                clean(&gv.launcher), clean(&gv.exe_ver), clean(&os), clean(&gv.appid)));
        l.header = true;
        // the game profile's default preset tags the session
        if let Some(p) = crate::settings::profile_of(&l.exe) {
            if !p.preset.is_empty() {
                append(&l.key, &format!("P|{}|{}", l.start, p.preset));
            }
        }
        fetch_notes(&l.key, &gv.appid);
    }
    let sum_s: f32 = a.shown.iter().sum();
    let sum_r: f32 = a.real.iter().sum();
    let shown_ms = sum_s / a.shown.len() as f32;
    let real_ms = sum_r / a.real.len() as f32;
    let mut sr = a.real.clone();
    sr.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let stut = std::mem::take(&mut l.stut_n);
    let low1 = 1000.0 / pct_ms(&sr, 0.99);
    let low01 = 1000.0 / pct_ms(&sr, 0.999);
    let lat = if a.lat.is_empty() { f32::NAN } else { a.lat.iter().sum::<f32>() / a.lat.len() as f32 };
    let gpu_w = if a.gpu_w.1 > 0.0 { a.gpu_w.0 / a.gpu_w.1 } else { f32::NAN };
    let bound = if a.bound.1 > 0.0 { a.bound.0 / a.bound.1 * 100.0 } else { f32::NAN };
    let line = format!("M|{}|{:.0}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                       a.t0 + 60, a.secs, fmt(1000.0 / shown_ms, 1), fmt(1000.0 / real_ms, 1), fmt(low1, 1), fmt(low01, 1),
                       fmt(real_ms, 2), fmt(shown_ms, 2), stut, fmt(lat, 1), fmt(a.gpu_t, 0), fmt(gpu_w, 0), fmt(a.cpu_t, 0),
                       fmt(a.vram, 1), fmt(bound, 0), clean(&a.fg), "");
    append(&l.key, &line);
    for z in std::mem::take(&mut l.stutters) {
        append(&l.key, &z);
    }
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
    loop {
        std::thread::sleep(Duration::from_secs(1));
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
                a.shown.extend(sh);
                a.real.extend(re);
                if let Some(v) = f.lat {
                    a.lat.push(v as f32);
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
                        cause: p[3].parse().unwrap_or(5).min(5),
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
                    });
                }
            }
            Some("P") if p.len() >= 3 => {
                presets.insert(p[1].parse().unwrap_or(0), p[2].trim().to_string());
            }
            _ => {}
        }
    }
    out.retain(|s| !s.mins.is_empty());
    for s in out.iter_mut() {
        if let Some(pr) = presets.get(&s.start) {
            s.preset = pr.clone();
        }
    }
    notes.sort_by_key(|n| n.t);
    notes.dedup_by(|a, b| a.url == b.url && a.t == b.t);
    (out, notes)
}

/// A game in the list.
#[derive(Clone)]
pub struct Game {
    pub key: String,
    pub title: String,
    pub secs: f32,
    pub sessions: usize,
    pub last: i64,
    pub first: i64,
    pub trend: Vec<f32>, // real FPS per session
}

struct Cache {
    games: Option<(Instant, Arc<Vec<Game>>)>,
    files: HashMap<String, (Instant, Arc<Vec<Sess>>, Arc<Vec<crate::patches::Note>>)>,
}

fn cache() -> &'static Mutex<Cache> {
    static C: OnceLock<Mutex<Cache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Cache { games: None, files: HashMap::new() }))
}

fn forget_cache() {
    let mut c = cache().lock().unwrap();
    c.games = None;
    c.files.clear();
}

/// The sessions of one game, oldest first (read again at most every 5 s).
pub fn load(key: &str) -> Arc<Vec<Sess>> {
    load_all(key).0
}

/// A game's Steam news, oldest first.
pub fn notes(key: &str) -> Arc<Vec<crate::patches::Note>> {
    load_all(key).1
}

fn load_all(key: &str) -> (Arc<Vec<Sess>>, Arc<Vec<crate::patches::Note>>) {
    if let Some((at, v, n)) = cache().lock().unwrap().files.get(key) {
        if at.elapsed() < Duration::from_secs(5) {
            return (v.clone(), n.clone());
        }
    }
    let text = file_of(key).and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
    let (mut v, n) = parse(&text);
    v.sort_by_key(|s| s.start);
    let (v, n) = (Arc::new(v), Arc::new(n));
    cache().lock().unwrap().files.insert(key.to_string(), (Instant::now(), v.clone(), n.clone()));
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
                let ss = load(key);
                if ss.is_empty() {
                    continue;
                }
                let last_title = ss.last().map(|s| s.title.clone()).unwrap_or_default();
                out.push(Game {
                    key: key.to_string(),
                    title: last_title,
                    secs: ss.iter().map(|s| s.sum().secs).sum(),
                    sessions: ss.len(),
                    last: ss.last().map_or(0, |s| s.end()),
                    first: ss.first().map_or(0, |s| s.start),
                    trend: ss.iter().map(|s| s.sum().real).filter(|v| v.is_finite()).collect(),
                });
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

pub fn delete(key: &str) {
    if let Some(p) = file_of(key) {
        let _ = fs::remove_file(p);
    }
    forget_cache();
}

/// Every minute of a game as a spreadsheet file, next to the history.
/// Returns the file written.
pub fn export(key: &str) -> Option<PathBuf> {
    let ss = load(key);
    let title = ss.last().map(|s| s.title.clone()).unwrap_or_else(|| key.to_string());
    let safe: String = title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).collect();
    let p = dir()?.join(format!("{} history.csv", safe.split_whitespace().collect::<Vec<_>>().join(" ")));
    let mut out = String::from("session start,minute end,seconds,shown fps,real fps,real 1% low,real 0.1% low,real ms,shown ms,stutters,latency ms,gpu temp max,gpu power w,cpu temp max,vram gb,gpu bound %,frame generation,gpu,cpu,ram gb,driver,resolution,preset,game version,windows build\n");
    for s in ss.iter() {
        for m in &s.mins {
            let q = |v: f32| fmt(v, 1);
            out += &format!("{},{},{:.0},{},{},{},{},{},{},{},{},{},{},{},{},{},\"{}\",\"{}\",\"{}\",{},{},{},{},\"{}\",\"{}\"\n",
                            stamp(s.start), stamp(m.t), m.secs, q(m.shown), q(m.real), q(m.low1), q(m.low01), fmt(m.real_ms, 2),
                            fmt(m.shown_ms, 2), q(m.stut), q(m.lat), q(m.gpu_t), q(m.gpu_w), q(m.cpu_t), q(m.vram), q(m.gpu_bound),
                            m.fg, s.gpu, s.cpu, s.ram, s.driver, s.res, s.preset, s.version_text(), s.os);
        }
    }
    fs::write(&p, out).ok()?;
    Some(p)
}

// ---- dates ------------------------------------------------------------------------------

/// Local time: (year, month, day, weekday 0 = Sunday, hour, minute).
pub fn local(t: i64) -> (i32, u32, u32, u32, u32, u32) {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    let v = ((t + 11_644_473_600) as u64) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 };
    let mut lf = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe {
        windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime(&ft, &mut lf);
        windows_sys::Win32::System::Time::FileTimeToSystemTime(&lf, &mut st);
    }
    (st.wYear as i32, st.wMonth as u32, st.wDay as u32, st.wDayOfWeek as u32, st.wHour as u32, st.wMinute as u32)
}

pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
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
            let (_, m, _, _, _, _) = local(t);
            MONTHS[(m as usize + 11) % 12].into()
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
pub fn played(secs: f32) -> String {
    let m = (secs / 60.0).round() as i64;
    if m >= 60 { format!("{} h {:02} m", m / 60, m % 60) } else { format!("{m} m") }
}

// ---- the tab's own state ---------------------------------------------------------------

#[derive(Clone, Default)]
pub struct View {
    pub game: Option<String>,
    pub range: u8,            // 0 last session, 1 30 days, 2 all
    pub sess: Option<i64>,    // a session opened (its start)
    pub page: usize,          // table page, newest first
    pub list: usize,          // first game shown in the list
    pub del: bool,            // delete asked once: click again to confirm
    pub note: String,         // a line to show, such as where an export went
}

pub fn view() -> &'static Mutex<View> {
    static V: OnceLock<Mutex<View>> = OnceLock::new();
    V.get_or_init(|| Mutex::new(View { range: 2, ..Default::default() }))
}
