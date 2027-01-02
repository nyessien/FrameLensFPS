// Benchmark mode: record every frame of a short, repeatable run, then save
// the results and the frames.
//
// Ctrl + Shift + B (or START RUN on the Benchmark tab) starts and stops a run.
// While it records, the normal overlay steps aside for a small benchmark
// overlay in one of six looks (A to F). When it ends, a results card shows for
// ten seconds and the run is saved in %APPDATA%\FrameLens FPS\benchmarks:
// one line per run in "<game>.txt", and every frame in "<game> <start>.csv".
// Like everything else, frames come from PresentMon: nothing touches the game.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::draw::{Canvas, Face};

pub const LENGTHS: [i32; 6] = [0, 30, 60, 90, 120, 180];

#[derive(Clone, Default, Debug)]
pub struct Run {
    pub start: i64,
    pub key: String,
    pub title: String,
    pub label: String,
    pub secs: f32,
    pub avg: f32,
    pub real: f32,
    pub low1: f32,
    pub low01: f32,
    pub p99: f32,
    pub ms: f32,
    pub stut: f32,
    pub lat: f32,
    pub bound: f32,
    pub power: f32,
    pub gpu_t: f32,
    pub cpu_t: f32,
    pub driver: String,
    pub fg: bool,
    // 1.87 (empty in older runs)
    pub held: f32,     // % of the run the GPU was held back (power, heat or the card)
    pub hot: f32,      // % of the run it was held back by heat
    pub ping: f32,     // ms, average
    pub above: f32,    // % of the run above the screen's refresh rate
    pub causes: [u32; crate::clues::N_CAUSES], // stutters by likely cause (clues::CAUSES)
    // 2.57 (empty in older runs): how the hardware was tuned, and the figures
    // that show it
    pub tune: String,  // "STOCK", "GPU OC +250", "CPU UV, RAM 6200"...
    pub gclk: f32,     // GPU clock, MHz, average while busy
    pub cpw: f32,      // CPU power, W, average
    pub cv: f32,       // CPU voltage, V, average while a core is flat out
    pub gv: f32,       // GPU voltage, V, average while busy
    pub lsrc: String,  // where latency came from: "Reflex", "XeLL", "PresentMon" (field 30)
    // 1.0.3 (field 31 "2"): lows counted as everywhere else, stutters judged
    // the way the live counter judges them. Older runs' stutters can differ.
    pub v2: bool,
    // 1.0.5 (fields 32, 33): the lows as the percentile too (low1 and low01
    // are the average of the slowest; runs before 1.0.3 had the percentile there)
    pub p1: f32,
    pub p01: f32,
}

impl Run {
    /// The 1% low by the method picked on the LOWS box, else the one the run has.
    pub fn lo1(&self) -> f32 {
        pick_low(self.low1, self.p1)
    }
    pub fn lo01(&self) -> f32 {
        pick_low(self.low01, self.p01)
    }
    /// The method of the figure shown, when it isn't the one picked (an older
    /// run that has only the other): "AVG" or "PCTL".
    pub fn low_other(&self) -> Option<&'static str> {
        other_low(self.low1, self.p1)
    }
}

/// The average (a) or the percentile (p), by the method picked, else whichever there is.
pub fn pick_low(a: f32, p: f32) -> f32 {
    let (want, other) = if crate::frames::low_avg() { (a, p) } else { (p, a) };
    if want.is_finite() { want } else { other }
}

/// "AVG" or "PCTL" when only the method not picked has a figure.
pub fn other_low(a: f32, p: f32) -> Option<&'static str> {
    let avg = crate::frames::low_avg();
    match (avg, a.is_finite(), p.is_finite()) {
        (true, false, true) => Some("PCTL"),
        (false, true, false) => Some("AVG"),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Idle,
    Countdown,
    Recording,
    Results,
}

struct Bench {
    phase: Phase,
    until: Option<Instant>,
    pid: u32,
    key: String,
    exe: String,
    title: String,
    label: String,
    len: i32,
    repeat_left: u32,
    run_no: u32,
    runs_total: u32,
    after: f64,
    started: Option<Instant>,
    start_unix: i64,
    fg: bool,
    shown: Vec<f32>,
    real: Vec<f32>,
    lat: Vec<f32>,
    power: (f32, f32),
    bound: (f32, f32),
    gpu_t: f32,
    cpu_t: f32,
    sampled: Option<Instant>,
    live_low1: f32,
    live_calc: Option<Instant>,
    last: Option<Run>,
    prev: Option<Run>,
    stock: Option<(f32, f32)>, // this label's stock runs: average FPS, 1% low
    note: String,
    ext: Ext,
}

/// Counted once a second during a run (1.87).
#[derive(Clone, Copy)]
struct Ext {
    n: f32,
    held: f32,
    hot: f32,
    above: f32,
    ping: (f32, f32),
    causes: [u32; crate::clues::N_CAUSES],
    seen: i64, // the last stutter counted (its time)
    gclk: (f32, f32),
    cpw: (f32, f32),
    cv: (f32, f32),
    gv: (f32, f32),
    lsrc: [u32; 4],
}

const EXT0: Ext = Ext { n: 0.0, held: 0.0, hot: 0.0, above: 0.0, ping: (0.0, 0.0), causes: [0; crate::clues::N_CAUSES], seen: 0,
                        gclk: (0.0, 0.0), cpw: (0.0, 0.0), cv: (0.0, 0.0), gv: (0.0, 0.0), lsrc: [0; 4] };

static B: Mutex<Bench> = Mutex::new(Bench {
    phase: Phase::Idle, until: None, pid: 0, key: String::new(), exe: String::new(), title: String::new(),
    label: String::new(), len: 60, repeat_left: 0, run_no: 0, runs_total: 0, after: 0.0, started: None, start_unix: 0,
    fg: false, shown: Vec::new(), real: Vec::new(), lat: Vec::new(), power: (0.0, 0.0), bound: (0.0, 0.0),
    gpu_t: f32::NAN, cpu_t: f32::NAN, sampled: None, live_low1: f32::NAN, live_calc: None, last: None, prev: None, stock: None,
    note: String::new(), ext: EXT0,
});

pub fn dir() -> Option<PathBuf> {
    std::env::var("APPDATA").ok().map(|a| PathBuf::from(a).join("FrameLens FPS").join("benchmarks"))
}

pub fn phase() -> Phase {
    B.lock().unwrap().phase
}

/// A line for the Benchmark tab (why a run didn't start, where it went).
pub fn note() -> String {
    B.lock().unwrap().note.clone()
}

/// Start a run (or `n` runs in a row) in the game in front.
pub fn start(n: u32) {
    let (fs, _, _) = crate::frames::current(0.0);
    let mut b = B.lock().unwrap();
    if b.phase != Phase::Idle {
        return;
    }
    let Some(f) = fs else {
        b.note = "Start a game first: a run records the game drawing frames now.".into();
        return;
    };
    let st = crate::settings::get();
    let prof = crate::settings::profile_of(&f.exe);
    b.pid = f.pid;
    b.exe = f.exe.clone();
    b.key = crate::history::key_of(&f.exe);
    b.title = crate::game_title(f.pid, &f.exe);
    // this game's own label, else its profile's preset name, else "Run"
    b.label = if let Some(l) = st.bench_labels.get(&b.key).filter(|l| !l.trim().is_empty()) {
        l.trim().to_string()
    } else {
        prof.as_ref().map(|p| p.preset.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| "Run".into())
    };
    b.len = prof.as_ref().map(|p| p.bench_len).filter(|l| *l > 0).unwrap_or(st.bench_len);
    b.runs_total = n.max(1);
    b.run_no = 0;
    b.repeat_left = n.max(1);
    b.note.clear();
    begin(&mut b, 1);
}

/// Countdown, or straight into recording.
fn begin(b: &mut Bench, countdown: i32) {
    b.run_no += 1;
    b.repeat_left = b.repeat_left.saturating_sub(1);
    if countdown > 0 {
        b.phase = Phase::Countdown;
        b.until = Some(Instant::now() + Duration::from_secs(3));
    } else {
        record(b);
    }
}

fn record(b: &mut Bench) {
    b.phase = Phase::Recording;
    b.started = Some(Instant::now());
    b.start_unix = crate::history::unix_now();
    b.after = crate::frames::now();
    b.shown.clear();
    b.real.clear();
    b.lat.clear();
    b.power = (0.0, 0.0);
    b.ext = EXT0;
    b.bound = (0.0, 0.0);
    b.gpu_t = f32::NAN;
    b.cpu_t = f32::NAN;
    b.sampled = None;
    b.live_low1 = f32::NAN;
    b.fg = crate::frames::current(0.0).0.map_or(false, |f| f.fg.is_some());
    b.until = if b.len > 0 { Some(Instant::now() + Duration::from_secs(b.len as u64)) } else { None };
}

/// Stop: ends a recording (and saves it), or cancels a countdown or a series.
pub fn stop() {
    let mut b = B.lock().unwrap();
    match b.phase {
        Phase::Recording => {
            b.repeat_left = 0;
            finish(&mut b);
        }
        _ => {
            b.phase = Phase::Idle;
            b.repeat_left = 0;
        }
    }
}

/// The hotkey: start a run, or stop the one going.
pub fn toggle() {
    if phase() == Phase::Idle { start(1) } else { stop() }
}

fn nan_max(a: f32, v: Option<f64>) -> f32 {
    match v {
        Some(x) if x.is_finite() => if a.is_finite() { a.max(x as f32) } else { x as f32 },
        _ => a,
    }
}

/// Move on: called every overlay redraw.
pub fn tick() {
    let mut b = B.lock().unwrap();
    let now = Instant::now();
    match b.phase {
        Phase::Idle => {}
        Phase::Countdown => {
            if b.until.map_or(true, |u| now >= u) {
                record(&mut b);
            }
        }
        Phase::Recording => {
            let (sh, re, last) = crate::frames::log_frames(b.pid, b.after);
            b.after = last;
            b.shown.extend(sh);
            b.real.extend(re);
            if b.sampled.map_or(true, |t| t.elapsed() >= Duration::from_secs(1)) {
                b.sampled = Some(now);
                let r = crate::readings().lock().unwrap().clone();
                if let Some(w) = r.gpu_power {
                    b.power.0 += w as f32;
                    b.power.1 += 1.0;
                }
                b.gpu_t = nan_max(b.gpu_t, r.gpu_temp);
                b.cpu_t = nan_max(b.cpu_t, r.cpu_temp);
                // why the GPU was held back, ping, above the refresh rate, stutter causes
                b.ext.n += 1.0;
                if r.gpu_util.map_or(false, |u| u >= 50.0) {
                    match r.limit.as_deref() {
                        Some("TEMP") => { b.ext.held += 1.0; b.ext.hot += 1.0; }
                        Some("POWER") | Some("SLOWDOWN") => b.ext.held += 1.0,
                        _ => {}
                    }
                }
                if let Some(p) = r.ping {
                    b.ext.ping.0 += p as f32;
                    b.ext.ping.1 += 1.0;
                }
                let add = |acc: &mut (f32, f32), v: Option<f64>| if let Some(v) = v { acc.0 += v as f32; acc.1 += 1.0; };
                let busy = r.gpu_util.map_or(false, |u| u >= 50.0);
                if busy {
                    add(&mut b.ext.gclk, r.gpu_clk);
                    add(&mut b.ext.gv, r.gpu_v);
                }
                add(&mut b.ext.cpw, r.cpu_power);
                if r.cpu_max.map_or(false, |m| m >= 90.0) {
                    add(&mut b.ext.cv, r.cpu_v);
                }
                // every stutter since the last look (two in one second count as two)
                for c in crate::clues::since(b.ext.seen) {
                    b.ext.seen = c.unix_ms;
                    if c.unix_ms / 1000 >= b.start_unix {
                        b.ext.causes[crate::clues::cause_ix(c.cause)] += 1;
                    }
                }
                if let Some(f) = crate::frames::current(0.0).0 {
                    if crate::screen::above(f.fps) {
                        b.ext.above += 1.0;
                    }
                    if let Some(l) = f.lat {
                        b.lat.push(l as f32);
                        b.ext.lsrc[(f.lat_src as usize).min(3)] += 1;
                    }
                    if let Some(bn) = f.bottleneck {
                        b.bound.1 += 1.0;
                        if bn == "GPU BOUND" {
                            b.bound.0 += 1.0;
                        }
                    }
                }
            }
            if b.live_calc.map_or(true, |t| t.elapsed() >= Duration::from_millis(500)) && b.shown.len() > 20 {
                b.live_calc = Some(now);
                let mut v = b.shown.clone();
                v.sort_by(|x, y| x.total_cmp(y));
                b.live_low1 = crate::frames::low_sorted(&v, 1.0);
            }
            if b.until.map_or(false, |u| now >= u) {
                finish(&mut b);
            }
        }
        Phase::Results => {
            if b.until.map_or(true, |u| now >= u) {
                if b.repeat_left > 0 {
                    begin(&mut b, 1);
                } else {
                    b.phase = Phase::Idle;
                }
            }
        }
    }
}

/// Stutters in a run, judged the way the live counter judges them: a frame on
/// screen well over the average of the two seconds before it (at least 20
/// frames in), at the Alerts sensitivity; a run of slow frames is one stutter.
pub fn stutters(shown: &[f32]) -> f32 {
    let cfg = crate::frames::STUT_CFG.load(std::sync::atomic::Ordering::Relaxed);
    let (mult, add) = match cfg % 16 { 0 => (3.0f32, 15.0f32), 2 => (1.5, 6.0), _ => (2.0, 10.0) };
    let mut recent: std::collections::VecDeque<f32> = std::collections::VecDeque::new();
    let (mut sum, mut span) = (0.0f64, 0.0f64);
    let (mut stut, mut prev) = (0.0f32, false);
    for &v in shown {
        if !(v.is_finite() && v > 0.0) {
            continue;
        }
        if recent.len() >= 20 {
            let avg = (sum / recent.len() as f64) as f32;
            let hit = v > (avg * mult).max(avg + add);
            if hit && !prev {
                stut += 1.0;
            }
            prev = hit;
        }
        recent.push_back(v);
        sum += v as f64;
        span += v as f64;
        // the two seconds before the next frame
        while span > 2000.0 {
            match recent.pop_front() {
                Some(o) => { sum -= o as f64; span -= o as f64; }
                None => break,
            }
        }
    }
    stut
}

fn finish(b: &mut Bench) {
    let secs = b.started.map_or(0.0, |s| s.elapsed().as_secs_f32());
    let mut s = b.shown.clone();
    if s.len() < 10 {
        b.note = "That run had too few frames to save.".into();
        b.phase = Phase::Idle;
        return;
    }
    s.sort_by(|x, y| x.total_cmp(y));
    // added up in double precision: a long run is hundreds of thousands of frames
    let sum: f64 = b.shown.iter().map(|v| *v as f64).sum();
    let ms = (sum / b.shown.len() as f64) as f32;
    let stut = stutters(&b.shown);
    let real_sum: f64 = b.real.iter().map(|v| *v as f64).sum();
    let real_avg = if b.real.is_empty() || real_sum <= 0.0 { f32::NAN } else { (1000.0 * b.real.len() as f64 / real_sum) as f32 };
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let run = Run {
        start: b.start_unix,
        key: b.key.clone(),
        title: b.title.clone(),
        label: b.label.clone(),
        secs,
        avg: 1000.0 / ms,
        real: real_avg,
        low1: crate::frames::low_sorted_avg(&s, 1.0),
        low01: crate::frames::low_sorted_avg(&s, 0.1),
        p1: crate::frames::low_sorted_pctl(&s, 1.0),
        p01: crate::frames::low_sorted_pctl(&s, 0.1),
        p99: s[s.len() - crate::frames::low_k(s.len(), 1.0)],
        ms,
        stut,
        lat: if b.lat.is_empty() { f32::NAN } else { b.lat.iter().sum::<f32>() / b.lat.len() as f32 },
        bound: if b.bound.1 > 0.0 { b.bound.0 / b.bound.1 * 100.0 } else { f32::NAN },
        power: if b.power.1 > 0.0 { b.power.0 / b.power.1 } else { f32::NAN },
        gpu_t: b.gpu_t,
        cpu_t: b.cpu_t,
        driver: hw.driver.clone(),
        fg: b.fg,
        held: if b.ext.n > 0.0 && hw_has_limit() { b.ext.held / b.ext.n * 100.0 } else { f32::NAN },
        hot: if b.ext.n > 0.0 && hw_has_limit() { b.ext.hot / b.ext.n * 100.0 } else { f32::NAN },
        ping: if b.ext.ping.1 > 0.0 { b.ext.ping.0 / b.ext.ping.1 } else { f32::NAN },
        above: if b.ext.n > 0.0 && crate::screen::hz() > 0 { b.ext.above / b.ext.n * 100.0 } else { f32::NAN },
        causes: b.ext.causes,
        tune: crate::tuning::tag(&crate::tuning::now()),
        gclk: avg(b.ext.gclk),
        cpw: avg(b.ext.cpw),
        cv: avg(b.ext.cv),
        gv: avg(b.ext.gv),
        lsrc: {
            // one source, or mixed when a second had a fifth of the readings
            let n: u32 = b.ext.lsrc[1..].iter().sum();
            let used = (1..4).filter(|&i| b.ext.lsrc[i] > 0 && b.ext.lsrc[i] * 5 >= n).count();
            if used > 1 { "mixed".to_string() }
            else { crate::history::src_name((1..4).max_by_key(|&i| b.ext.lsrc[i]).filter(|&i| b.ext.lsrc[i] > 0).unwrap_or(0) as u8).to_string() }
        },
        v2: true,
    };
    let old = runs(&b.key);
    b.prev = old.iter().filter(|r| r.label == run.label && r.v2).last().cloned();
    // stock runs counted the same way only (1.0.3 on)
    let st: Vec<&Run> = old.iter().filter(|r| r.label == run.label && r.tune == "STOCK" && r.v2).collect();
    b.stock = (!st.is_empty()).then(|| (st.iter().map(|r| r.avg).sum::<f32>() / st.len() as f32,
                                         st.iter().map(|r| r.lo1()).sum::<f32>() / st.len() as f32));
    save(&run, &b.shown, &b.real);
    b.last = Some(run);
    b.phase = Phase::Results;
    b.until = Some(Instant::now() + Duration::from_secs(10));
    b.note = format!("Saved run \u{201c}{}\u{201d}", b.label);
}

fn avg(a: (f32, f32)) -> f32 {
    if a.1 > 0.0 { a.0 / a.1 } else { f32::NAN }
}

/// Whether the GPU says why it's held back (NVIDIA cards).
fn hw_has_limit() -> bool {
    crate::readings().lock().unwrap().limit.is_some()
}

fn f(v: f32, d: usize) -> String {
    if v.is_finite() { format!("{v:.d$}") } else { String::new() }
}

fn save(r: &Run, shown: &[f32], real: &[f32]) {
    let Some(d) = dir() else { return };
    let _ = fs::create_dir_all(&d);
    let clean = |s: &str| s.replace(['|', '\n', '\r'], " ");
    let causes = r.causes.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(",");
    let line = format!("R|{}|{}|{}|{}|{:.1}|{}|{}|{}|{}|{}|{}|{:.0}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                       r.start, clean(&r.key), clean(&r.title), clean(&r.label), r.secs, f(r.avg, 1), f(r.real, 1), f(r.low1, 1),
                       f(r.low01, 1), f(r.p99, 2), f(r.ms, 2), r.stut, f(r.lat, 1), f(r.bound, 0), f(r.power, 0), f(r.gpu_t, 0),
                       f(r.cpu_t, 0), clean(&r.driver), if r.fg { 1 } else { 0 },
                       f(r.held, 0), f(r.hot, 0), f(r.ping, 0), f(r.above, 0), causes,
                       clean(&r.tune), f(r.gclk, 0), f(r.cpw, 0), f(r.cv, 3), f(r.gv, 3), clean(&r.lsrc), if r.v2 { "2" } else { "" },
                       f(r.p1, 1), f(r.p01, 1));
    if let Ok(mut fh) = OpenOptions::new().create(true).append(true).open(d.join(format!("{}.txt", r.key))) {
        let _ = writeln!(fh, "{line}");
    }
    let mut csv = String::from("frame,shown frame ms,real frame ms\n");
    for i in 0..shown.len().max(real.len()) {
        csv += &format!("{},{},{}\n", i + 1, shown.get(i).map(|v| format!("{v:.3}")).unwrap_or_default(),
                        real.get(i).map(|v| format!("{v:.3}")).unwrap_or_default());
    }
    let _ = fs::write(d.join(format!("{} {}.csv", r.key, r.start)), csv);
}

fn num(s: Option<&&str>) -> f32 {
    s.and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(f32::NAN)
}

/// A game's saved runs, oldest first.
pub fn runs(key: &str) -> Vec<Run> {
    let Some(d) = dir() else { return Vec::new() };
    let Ok(t) = fs::read_to_string(d.join(format!("{key}.txt"))) else { return Vec::new() };
    t.lines().filter_map(|l| {
        let p: Vec<&str> = l.split('|').collect();
        if p.first() != Some(&"R") || p.len() < 20 {
            return None;
        }
        Some(Run {
            start: p[1].parse().ok()?,
            key: p[2].into(),
            title: p[3].into(),
            label: p[4].into(),
            secs: num(p.get(5)),
            avg: num(p.get(6)),
            real: num(p.get(7)),
            low1: num(p.get(8)),
            low01: num(p.get(9)),
            p99: num(p.get(10)),
            ms: num(p.get(11)),
            stut: num(p.get(12)),
            lat: num(p.get(13)),
            bound: num(p.get(14)),
            power: num(p.get(15)),
            gpu_t: num(p.get(16)),
            cpu_t: num(p.get(17)),
            driver: p[18].into(),
            fg: p.get(19) == Some(&"1"),
            held: num(p.get(20)),
            hot: num(p.get(21)),
            ping: num(p.get(22)),
            above: num(p.get(23)),
            causes: {
                let mut c = [0u32; crate::clues::N_CAUSES];
                for (i, v) in p.get(24).map_or("", |v| *v).split(',').enumerate().take(crate::clues::N_CAUSES) {
                    c[i] = v.trim().parse().unwrap_or(0);
                }
                c
            },
            tune: p.get(25).map_or(String::new(), |v| v.to_string()),
            gclk: num(p.get(26)),
            cpw: num(p.get(27)),
            cv: num(p.get(28)),
            gv: num(p.get(29)),
            lsrc: p.get(30).map_or(String::new(), |v| v.trim().to_string()),
            v2: p.get(31).map_or(false, |v| v.trim() == "2"),
            p1: num(p.get(32)),
            p01: num(p.get(33)),
        }).map(|mut r| {
            // before 1.0.3 the one figure saved was the percentile
            if !r.v2 && !r.p1.is_finite() {
                (r.p1, r.p01, r.low1, r.low01) = (r.low1, r.low01, f32::NAN, f32::NAN);
            }
            r
        })
    }).collect()
}

/// What RESET NUMBERS kept of a game's cleared runs: (seconds, runs, title,
/// last run). None when nothing was cleared.
pub fn cleared(key: &str) -> Option<(f64, u64, String, i64)> {
    let t = fs::read_to_string(dir()?.join(format!("{key}.txt"))).ok()?;
    let l = t.lines().filter(|l| l.starts_with("T|")).last()?;
    let p: Vec<&str> = l.split('|').collect();
    Some((p.get(1)?.parse().ok()?, p.get(2).and_then(|v| v.parse().ok()).unwrap_or(0),
          p.get(3).map_or(String::new(), |v| v.to_string()), p.get(4).and_then(|v| v.parse().ok()).unwrap_or(0)))
}

/// Games with saved runs: (key, title, runs), newest first.
pub fn games() -> Vec<(String, String, usize, i64)> {
    let mut out = Vec::new();
    if let Some(d) = dir() {
        if let Ok(rd) = fs::read_dir(d) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if let Some(k) = n.strip_suffix(".txt") {
                    let r = runs(k);
                    if let Some(l) = r.last() {
                        out.push((k.to_string(), l.title.clone(), r.len(), l.start));
                    } else if let Some(t) = cleared(k) {
                        // its runs cleared (RESET NUMBERS): still listed, with its time
                        out.push((k.to_string(), t.2, 0, t.3));
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| b.3.cmp(&a.3));
    out
}

/// A run's shown frame times, ms.
pub fn frames_of(r: &Run) -> Vec<f32> {
    let Some(d) = dir() else { return Vec::new() };
    let Ok(t) = fs::read_to_string(d.join(format!("{} {}.csv", r.key, r.start))) else { return Vec::new() };
    t.lines().skip(1).filter_map(|l| l.split(',').nth(1).and_then(|v| v.parse::<f32>().ok())).collect()
}

/// Remove a run and its frames.
pub fn delete(r: &Run) {
    let Some(d) = dir() else { return };
    let _ = fs::remove_file(d.join(format!("{} {}.csv", r.key, r.start)));
    let file = d.join(format!("{}.txt", r.key));
    if let Ok(t) = fs::read_to_string(&file) {
        let keep: String = t.lines().filter(|l| !l.starts_with(&format!("R|{}|", r.start))).map(|l| format!("{l}\n")).collect();
        let _ = crate::write_safe(&file, keep);
    }
}

// ---- on screen ----------------------------------------------------------------------------

/// Whether the normal overlay steps aside now.
pub fn hides_overlay(st: &crate::settings::Settings) -> bool {
    let p = phase();
    // the whole time: countdown, recording and the results card (so the
    // card at the top middle never sits on top of the overlay)
    let _ = st;
    p != Phase::Idle
}

const RED: u32 = 0xFF5252;
const GREEN: u32 = 0x7EE787;
const AMBER: u32 = 0xFFB74D;
const TEXT: u32 = 0xE6EDF3;
const MUTED: u32 = 0x8B98A5;
const PANEL: u32 = 0x0A0D12;
const ACC: u32 = 0x7DD3FC;

fn mmss(s: f32) -> String {
    let s = s.max(0.0) as i64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// The benchmark overlay as it should look now, and where it goes on the
/// screen (monitor left, top, right, bottom). None when there's nothing to show.
pub fn picture(k: f64, mon: (i32, i32, i32, i32), overlay_rect: Option<(i32, i32, i32, i32)>) -> Option<(Canvas, i32, i32)> {
    let b = B.lock().unwrap();
    let px = |v: f64| (v * k).round() as i32;
    let (ml, mt, mr, mb) = mon;
    let mw = mr - ml;
    let centre_x = |w: i32| ml + (mw - w) / 2;
    let gap = px(14.0);
    match b.phase {
        Phase::Idle => None,
        Phase::Countdown => {
            let left = b.until.map_or(0.0, |u| u.saturating_duration_since(Instant::now()).as_secs_f32());
            let n = (left.ceil() as i32).clamp(1, 3).to_string();
            let (w, h) = (px(420.0), px(210.0));
            let mut cv = Canvas::new(w, h);
            cv.round_rect(0, 0, w, h, px(16.0) as f32, PANEL, 0.55);
            cv.text(0, px(6.0), w, px(150.0), &n, Face::OMono, px(120.0), 0xFFFFFF, 1);
            cv.text(0, px(156.0), w, px(30.0), "GET TO YOUR START POINT", Face::OSemi, px(14.0), ACC, 1);
            if b.runs_total > 1 {
                cv.text(0, px(180.0), w, px(24.0), &format!("RUN {} OF {}", b.run_no, b.runs_total), Face::OSemi, px(12.0), MUTED, 1);
            }
            Some((cv, centre_x(w), mt + (mb - mt - h) / 2))
        }
        Phase::Recording => {
            let el = b.started.map_or(0.0, |s| s.elapsed().as_secs_f32());
            let sum: f32 = b.shown.iter().sum();
            let avg = if sum > 0.0 { 1000.0 * b.shown.len() as f32 / sum } else { f32::NAN };
            let avg_t = if avg.is_finite() { format!("{avg:.0}") } else { "\u{2013}".into() };
            let low_t = if b.live_low1.is_finite() { format!("{:.0}", b.live_low1) } else { "\u{2013}".into() };
            let time = if b.len > 0 { format!("{} / {}", mmss(el), mmss(b.len as f32)) } else { mmss(el) };
            let frac = if b.len > 0 { (el / b.len as f32).clamp(0.0, 1.0) } else { 1.0 };
            // the card, at the top middle: a progress ring round the time
            let (w, h) = (px(230.0), px(78.0));
            let mut cv = Canvas::new(w, h);
            cv.round_rect(0, 0, w, h, px(9.0) as f32, PANEL, 0.92);
            let (cx, cy, r) = (px(40.0) as f32, (h / 2) as f32, px(24.0) as f32);
            cv.ring(cx, cy, r, px(5.0) as f32, frac, ACC, 0x1E2630, 1.0);
            cv.text(px(8.0), 0, px(64.0), h, &mmss(el), Face::OMono, px(11.0), TEXT, 1);
            cv.ring(px(80.0) as f32, px(20.0) as f32, px(3.0) as f32, px(4.0) as f32, 1.0, RED, RED, 0.0);
            let rec = if b.runs_total > 1 { format!("RECORDING \u{b7} {} OF {}", b.run_no, b.runs_total) } else { "RECORDING".into() };
            cv.text(px(88.0), px(10.0), px(140.0), px(20.0), &rec, Face::OBold, px(11.0), RED, 0);
            cv.text(px(76.0), px(28.0), px(150.0), px(24.0), &format!("avg {avg_t}   1% {low_t}"), Face::OMono, px(14.0), GREEN, 0);
            let _ = time;
            cv.text(px(76.0), px(52.0), px(150.0), px(18.0), &b.label, Face::OMedium, px(11.0), MUTED, 0);
            Some((cv, centre_x(w), mt + gap))
        }
        Phase::Results => {
            let r = b.last.as_ref()?;
            let change = |a: f32, p: Option<f32>| -> Option<f32> { p.filter(|v| v.is_finite() && *v > 0.0).map(|v| (a / v - 1.0) * 100.0) };
            let ca = change(r.avg, b.prev.as_ref().map(|p| p.avg));
            let cl = change(r.lo1(), b.prev.as_ref().map(|p| p.lo1()));
            let next = if b.repeat_left > 0 {
                let left = b.until.map_or(0.0, |u| u.saturating_duration_since(Instant::now()).as_secs_f32());
                format!("next run in {:.0} s", left.ceil())
            } else {
                String::new()
            };
            let mark = crate::settings::get_normal().credit_mark;
            // a tuned run: what the tuning gains against this label's stock runs
            let tuned = !r.tune.is_empty() && r.tune != "STOCK";
            let extra = if tuned { 18.0 } else { 0.0 };
            let (w, h) = (px(250.0), px(if mark { 146.0 } else { 126.0 } + extra));
            let mut cv = Canvas::new(w, h);
            cv.round_rect(0, 0, w, h, px(9.0) as f32, PANEL, 0.95);
            if mark {
                cv.fill(px(10.0), px(122.0 + extra), w - px(20.0), 1, 0xFFFFFF, 0.07);
                crate::overlay::credit_mark(&mut cv, px(14.0), px(124.0 + extra), w - px(28.0), px(18.0), k);
            }
            if tuned {
                let (t, c) = match b.stock {
                    Some((a, l)) if a > 0.0 && l > 0.0 => {
                        let (ga, gl) = ((r.avg / a - 1.0) * 100.0, (r.lo1() / l - 1.0) * 100.0);
                        (format!("{}: {ga:+.1}% avg, {gl:+.1}% 1% low vs stock", r.tune), if ga >= -0.5 { GREEN } else { AMBER })
                    }
                    _ => (format!("{}: run once at stock to see the gain", r.tune), MUTED),
                };
                cv.text(px(14.0), px(116.0), w - px(20.0), px(18.0), &t, Face::OMedium, px(10.5), c, 0);
            }
            cv.text(px(14.0), px(10.0), w, px(14.0), &format!("RUN SAVED \u{b7} {:.0} s", r.secs), Face::OBold, px(10.0), ACC, 0);
            cv.text(px(14.0), px(24.0), w - px(20.0), px(20.0), &r.label, Face::OBold, px(13.0), TEXT, 0);
            let cw = (w - px(20.0)) / 3;
            for (i, (v, l, c)) in [(r.avg, "AVG", GREEN), (r.lo1(), "1% LOW", AMBER), (r.lo01(), "0.1% LOW", RED)].iter().enumerate() {
                let x = px(10.0) + cw * i as i32;
                cv.text(x, px(46.0), cw, px(28.0), &format!("{:.0}", v), Face::OMono, px(21.0), *c, 1);
                cv.text(x, px(74.0), cw, px(14.0), l, Face::OMedium, px(9.5), MUTED, 1);
            }
            let line = match (ca, cl) {
                (Some(a), Some(l)) => format!("{}{a:.0}% avg, {}{l:.0}% 1% low vs last run", if a >= 0.0 { "+" } else { "" }, if l >= 0.0 { "+" } else { "" }),
                _ => if next.is_empty() { "First run with this label".into() } else { next.clone() },
            };
            let good = ca.map_or(true, |a| a >= -0.5);
            cv.text(px(14.0), px(98.0), w - px(20.0), px(18.0), &line, Face::OMedium, px(11.0), if good { GREEN } else { AMBER }, 0);
            // the top middle, where the recording card was
            let _ = overlay_rect;
            Some((cv, centre_x(w), mt + gap))
        }
    }
}

#[cfg(test)]
mod stutter_tests {
    #[test]
    fn stutters_like_the_live_counter() {
        // steady 7 ms with two hitches of 60 ms (one is two frames long): 2 stutters
        let mut v = vec![7.0f32; 500];
        v[300] = 60.0;
        v[400] = 60.0;
        v[401] = 60.0;
        assert_eq!(super::stutters(&v), 2.0);
        // a loading part, then play: judged against the two seconds before, not
        // the whole run's middle frame
        let mut w = vec![40.0f32; 200];
        w.extend(vec![7.0f32; 600]);
        assert_eq!(super::stutters(&w), 0.0);
    }
}
