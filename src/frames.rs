// The game's frames, from PresentMon: FPS, frame time, lows, latency, frame
// generation (what is shown versus what the game renders) and the frame time
// graph.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const KEEP: usize = 16384; // frames kept per app (30 s at 500 FPS)

#[derive(Clone, Copy)]
pub struct Frame {
    pub ms: f32,   // time since the previous present (generated frames included)
    pub disp: f32, // time the previous frame stayed on screen (NaN: not shown / not reported)
    pub kind: u8,  // 0 unknown, 1 the game's own frame, 2 generated
    pub sim: f32,  // Reflex: time between simulation starts (real frames only), NaN if none
    pub lat: f32,  // latency, ms (NaN if none)
    pub gpu_busy: f32, // how long the GPU worked on it, ms (NaN if not reported)
    pub cpu_busy: f32, // how long the CPU worked on it, ms
    pub end: f64,  // when it was presented, seconds on our clock
    pub pm: f64,   // PresentMon's own time for it, ms (NaN if not reported)
}

/// How late frames reach us after they happen: the latest in each half
/// second, for the last 10 seconds. PresentMon sends frames in batches, so the
/// graph is drawn as far behind as the latest arrival, never less: then its
/// newest end is always filled in and it never has to wait for a batch.
struct Late {
    peaks: [f64; 20],
    at: usize,
    since: f64,
}
static LATE: Mutex<Late> = Mutex::new(Late { peaks: [0.15; 20], at: 0, since: 0.0 });

fn note_late(late: f64, t: f64) {
    let mut l = LATE.lock().unwrap();
    if t - l.since >= 0.5 {
        l.since = t;
        l.at = (l.at + 1) % 20;
        let i = l.at;
        l.peaks[i] = 0.0;
    }
    let i = l.at;
    if late > l.peaks[i] {
        l.peaks[i] = late;
    }
}

/// How far behind live the graph should be, seconds.
pub fn lag() -> f64 {
    let l = LATE.lock().unwrap();
    let peak = l.peaks.iter().cloned().fold(0.0, f64::max);
    peak * 1.25 + 0.02
}

/// The graph's own clock: live time minus the delay. The delay eases to its
/// target, so the graph runs a little faster or slower for a moment rather
/// than stopping or jumping back.
pub fn graph_now() -> f64 {
    static G: Mutex<(f64, f64)> = Mutex::new((-1.0, 0.15)); // last call, delay in use
    let t = now();
    let target = lag().clamp(0.03, 1.0);
    let mut g = G.lock().unwrap();
    let dt = if g.0 < 0.0 { 0.0 } else { (t - g.0).clamp(0.0, 0.25) };
    g.0 = t;
    let d = g.1;
    // rise at a quarter speed (the headroom covers it); fall gently
    g.1 = if target > d { (d + dt * 0.25).min(target) } else { (d - dt * 0.1).max(target) };
    if dt == 0.0 {
        g.1 = target;
    }
    t - g.1
}

/// The whole time a game has been running: play time, average FPS and the
/// 1% low, from a histogram of shown frame times (0.1 ms steps to 200 ms).
pub struct Session {
    start: Instant,
    frames: u64,
    total_ms: f64,
    hist: Vec<u32>,
}

impl Session {
    fn new() -> Session {
        Session { start: Instant::now(), frames: 0, total_ms: 0.0, hist: vec![0; 2001] }
    }
    fn add(&mut self, ms: f32) {
        self.frames += 1;
        self.total_ms += ms as f64;
        self.hist[((ms * 10.0) as usize).min(2000)] += 1;
    }
    fn low1(&self) -> Option<f64> {
        if self.frames < 100 {
            return None;
        }
        let want = (self.frames as f64 * 0.01).max(1.0) as u64;
        let mut n = 0u64;
        for b in (0..self.hist.len()).rev() {
            n += self.hist[b] as u64;
            if n >= want {
                return Some(1000.0 / ((b as f64 + 0.5) / 10.0));
            }
        }
        None
    }
}

/// Frame generation: on / off and its multiplier, from about two seconds of
/// samples so the label holds steady.
#[derive(Default)]
struct FgTracker {
    active: bool,
    on_count: u32,
    off_count: u32,
    ratios: VecDeque<f64>,
    mode: Option<String>,
    fed: Option<Instant>,
}

impl FgTracker {
    fn feed(&mut self, ratio: f64) {
        if ratio >= 1.7 {
            self.on_count += 1;
            self.off_count = 0;
        } else if ratio < 1.35 {
            self.off_count += 1;
            self.on_count = 0;
        }
        if !self.active && self.on_count >= 3 {
            self.active = true;
            self.ratios.clear();
        } else if self.active && self.off_count >= 6 {
            // about 3 seconds without it: frame generation is off
            *self = FgTracker::default();
            return;
        }
        if self.active && ratio >= 1.5 {
            if self.ratios.len() >= 40 {
                self.ratios.pop_front();
            }
            self.ratios.push_back(ratio.min(8.0));
        }
        if self.active && !self.ratios.is_empty() {
            let rs: Vec<f64> = self.ratios.iter().rev().take(8).cloned().collect();
            let mut counts = [0usize; 7];
            for r in &rs {
                counts[(r.round() as usize).clamp(2, 6)] += 1;
            }
            let majors = counts.iter().filter(|&&c| c >= 3usize.max((rs.len() as f64 * 0.15) as usize)).count();
            let off_int = rs.iter().filter(|r| (*r - r.round()).abs() > 0.3).count() as f64 / rs.len() as f64;
            let best = (2..=6).max_by_key(|&i| counts[i]).unwrap_or(2);
            self.mode = Some(if rs.len() >= 6 && (majors >= 2 || off_int > 0.4) { "D".into() } else { format!("{best}\u{d7}") });
        }
    }
}

pub struct Proc {
    off: Option<f64>, // PresentMon clock to ours, seconds
    off_at: f64,      // when that was last set
    pub name: String,
    pub frames: VecDeque<Frame>,
    last: Instant,
    chain: f64,
    fg: FgTracker,
    fg_kind: Option<String>, // from PresentMon's frame type, e.g. "afmf"
    session: Session,
}

#[derive(Default)]
pub struct Shared {
    pub procs: HashMap<u32, Proc>,
    pub status: String,
}

pub fn shared() -> &'static Mutex<Shared> {
    static S: OnceLock<Mutex<Shared>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Shared::default()))
}

/// Seconds since the app started: the clock frames and the graph share.
pub fn now() -> f64 {
    static T0: OnceLock<Instant> = OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// A frame read from PresentMon. Frames come in bursts, so their times are
/// chained from their durations and only gently pulled towards our clock.
pub fn push(pid: u32, app: &str, mut f: Frame, type_text: &str) {
    let arrival = now();
    let mut s = shared().lock().unwrap();
    let p = s.procs.entry(pid).or_insert_with(|| Proc {
        name: app.to_string(),
        frames: VecDeque::with_capacity(KEEP),
        last: Instant::now(),
        chain: arrival,
        off: None,
        off_at: 0.0,
        fg: FgTracker::default(),
        fg_kind: None,
        session: Session::new(),
    });
    if f.disp.is_finite() && f.disp > 0.0 {
        p.session.add(f.disp);
    } else if f.kind != 2 {
        p.session.add(f.ms);
    }
    let end = if f.pm.is_finite() {
        // PresentMon's clock moved onto ours: the smallest gap seen is the
        // true offset (frames that arrive late have a bigger one)
        let o = arrival - f.pm / 1000.0;
        let off = match p.off {
            // the two clocks only drift apart slowly: follow at 1 ms a second at most
            Some(prev) if o >= prev => prev + (o - prev).min((arrival - p.off_at).max(0.0) * 0.001),
            _ => o,
        };
        p.off = Some(off);
        p.off_at = arrival;
        let e = f.pm / 1000.0 + off;
        note_late((arrival - e).clamp(0.0, 1.0), arrival);
        e
    } else {
        let mut e = p.chain + f.ms as f64 / 1000.0;
        if e > arrival {
            e = arrival;
        } else if arrival - e > 0.4 {
            e = arrival - 0.05;
        } else {
            e += (arrival - e) * 0.02;
        }
        e
    };
    p.chain = end;
    f.end = end;
    if f.kind == 2 && p.fg_kind.is_none() && !type_text.is_empty() {
        p.fg_kind = Some(type_text.to_lowercase());
    }
    if p.frames.len() >= KEEP {
        p.frames.pop_front();
    }
    p.frames.push_back(f);
    p.last = Instant::now();
}

/// What the overlay shows about the game's frames.
#[derive(Clone, Default)]
pub struct Stats {
    pub pid: u32,
    pub exe: String,
    pub fps: f64,               // shown on screen
    pub ft: f64,                // shown frame time, ms
    pub rendered: Option<f64>,  // the game's own FPS, when frame generation is on
    pub low1: Option<f64>,
    pub low01: Option<f64>,
    pub lat: Option<f64>,
    pub spike: f64,             // the longest shown frame in the last half second, ms
    pub gpu_busy: Option<f64>,  // ms, last half second
    pub cpu_busy: Option<f64>,
    pub bottleneck: Option<String>, // "GPU BOUND", "CPU BOUND", "CAPPED"
    pub session_s: u64,         // play time, seconds
    pub session_avg: Option<f64>,
    pub session_low1: Option<f64>,
    pub fg: Option<String>,     // "4×", "2×", "D" (dynamic)
    pub fg_name: Option<String>, // "DLSS Multi Frame Generation", ...
}

/// The frame time graph: points (time, ms), oldest first.
#[derive(Clone, Default)]
pub struct Graph {
    pub t0: f64,
    pub t1: f64,
    pub shown: Vec<(f64, f32)>,
    pub rendered: Vec<(f64, f32)>,
}

fn shown_ms(f: &Frame) -> f32 {
    if f.disp.is_finite() && f.disp > 0.0 { f.disp } else { f.ms }
}

/// The threshold between long (real) and short (generated) gaps when frame
/// generation hands Windows a real frame followed at once by generated ones.
fn split_cadence(v: &[f32]) -> f32 {
    if v.len() < 12 {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let top = &s[(s.len() as f64 * 0.8) as usize..];
    let long_med = top[top.len() / 2];
    let thr = 0.3 * long_med;
    let shorts: Vec<f32> = v.iter().cloned().filter(|x| *x < thr).collect();
    let frac = shorts.len() as f64 / v.len() as f64;
    if shorts.is_empty() || !(0.3..=0.9).contains(&frac) {
        return 0.0;
    }
    let mut sh = shorts.clone();
    sh.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if sh[sh.len() / 2] < 0.25 * long_med { thr } else { 0.0 }
}

fn low(frames: &[f32], pct: f64) -> Option<f64> {
    let n = frames.len();
    if n < 10 {
        return None;
    }
    let k = ((n as f64 * pct / 100.0).round() as usize).clamp(1, n);
    let mut v = frames.to_vec();
    let (_, kth, _) = v.select_nth_unstable_by(k - 1, |a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    (*kth > 0.0).then(|| 1000.0 / *kth as f64)
}

/// Is frame i one the game rendered itself?
fn is_real(fr: &VecDeque<Frame>, i: usize, reflex: bool, thr: f32) -> bool {
    let f = &fr[i];
    match f.kind {
        1 => true,
        2 => false,
        _ if reflex => f.sim.is_finite() && f.sim > 0.3,
        _ if thr > 0.0 => f.ms > thr,
        _ => true,
    }
}

fn analyse(p: &mut Proc, pid: u32) -> Option<Stats> {
    if p.last.elapsed() > Duration::from_millis(1500) || p.frames.len() < 3 {
        return None;
    }
    let fr = &p.frames;
    // the last second
    let (mut sum, mut n) = (0.0f64, 0usize);
    let (mut dsum, mut dn) = (0.0f64, 0usize);
    let (mut apps, mut gens, mut sims, mut simsum) = (0usize, 0usize, 0usize, 0.0f64);
    let mut recent = Vec::new();
    for f in fr.iter().rev() {
        sum += f.ms as f64;
        n += 1;
        recent.push(f.ms);
        if f.disp.is_finite() && f.disp > 0.0 {
            dsum += f.disp as f64;
            dn += 1;
        }
        match f.kind {
            1 => apps += 1,
            2 => gens += 1,
            _ => {}
        }
        if f.sim.is_finite() && f.sim > 0.3 {
            sims += 1;
            simsum += f.sim as f64;
        }
        if sum >= 1000.0 {
            break;
        }
    }
    if n < 2 || sum <= 0.0 {
        return None;
    }
    let presented = n as f64 * 1000.0 / sum;
    let mut displayed = if dn >= 5.max(n / 3) { dn as f64 * 1000.0 / dsum } else { presented };
    let thr = split_cadence(&recent);
    let reflex = sims >= 5;
    let rendered = if gens > 0 {
        let r = presented * apps as f64 / (apps + gens).max(1) as f64;
        displayed = displayed.max(r);
        r
    } else if reflex {
        sims as f64 * 1000.0 / simsum
    } else if thr > 0.0 {
        recent.iter().filter(|v| **v > thr).count() as f64 * 1000.0 / sum
    } else {
        displayed
    };
    let ratio = if rendered > 0.0 { presented / rendered } else { 1.0 };
    if p.fg.fed.map_or(true, |t| t.elapsed() > Duration::from_millis(500)) {
        p.fg.fed = Some(Instant::now());
        p.fg.feed(ratio);
    }
    // shown frame time, last half second
    let (mut ssum, mut sn) = (0.0f64, 0usize);
    let (mut lsum, mut ln) = (0.0f64, 0usize);
    let mut spike = 0.0f64;
    let (mut gb, mut gbn, mut cb, mut cbn) = (0.0f64, 0usize, 0.0f64, 0usize);
    // with frame generation on, GPU and CPU busy come from the game's own
    // frames only (generated ones take a millisecond or so and would pull
    // the average down)
    let fg_now = p.fg.active;
    for idx in (0..fr.len()).rev() {
        let f = &fr[idx];
        let counts = !fg_now || is_real(fr, idx, reflex, thr);
        if counts && f.gpu_busy.is_finite() && f.gpu_busy > 0.0 {
            gb += f.gpu_busy as f64;
            gbn += 1;
        }
        if counts && f.cpu_busy.is_finite() && f.cpu_busy > 0.0 {
            cb += f.cpu_busy as f64;
            cbn += 1;
        }
        ssum += shown_ms(f) as f64;
        if f.disp.is_finite() || f.kind != 2 {
            spike = spike.max(shown_ms(f) as f64);
        }
        sn += 1;
        if f.lat.is_finite() {
            lsum += f.lat as f64;
            ln += 1;
        }
        if ssum >= 500.0 {
            break;
        }
    }
    // lows: the last 30 seconds of shown frames
    let mut win = Vec::new();
    let mut t = 0.0f64;
    for f in fr.iter().rev() {
        let v = shown_ms(f);
        if f.disp.is_finite() || f.kind != 2 {
            win.push(v);
        }
        t += f.ms as f64;
        if t >= 30000.0 {
            break;
        }
    }
    let fg_on = p.fg.active;
    let fg_name = fg_on.then(|| {
        let mult = p.fg.mode.clone().unwrap_or_default();
        let multi = mult == "D" || mult.trim_end_matches('\u{d7}').parse::<u32>().map_or(false, |m| m > 2);
        match p.fg_kind.as_deref() {
            Some(k) if k.contains("afmf") => "AMD Fluid Motion Frames".to_string(),
            Some(k) if k.contains("xefg") || k.contains("intel") => "Intel XeSS Frame Generation".to_string(),
            Some(k) if k.contains("fsr") || k.contains("amd") => "AMD FSR Frame Generation".to_string(),
            _ => {
                let nvidia = crate::sensors::names().0.to_lowercase();
                if nvidia.contains("rtx") || nvidia.contains("nvidia") || nvidia.contains("geforce") {
                    if multi { "DLSS Multi Frame Generation".into() } else { "DLSS Frame Generation".into() }
                } else {
                    "Frame generation".into()
                }
            }
        }
    });
    let gpu_busy = (gbn > 0).then(|| gb / gbn as f64);
    let cpu_busy = (cbn > 0).then(|| cb / cbn as f64);
    // what limits the frame rate: compare each part's work with the time per
    // frame the game itself makes (with frame generation, its own frames)
    let frame_ms = if fg_on && rendered > 0.0 { 1000.0 / rendered } else if sn > 0 { ssum / sn as f64 } else { 0.0 };
    let bottleneck = match (gpu_busy, cpu_busy) {
        (Some(g), Some(c)) if frame_ms > 0.0 => Some(if g >= 0.85 * frame_ms {
            "GPU BOUND"
        } else if c >= 0.85 * frame_ms || (c > g && g < 0.75 * frame_ms && c >= 0.6 * frame_ms) {
            "CPU BOUND"
        } else {
            "CAPPED"
        }.to_string()),
        _ => None,
    };
    let ses = &p.session;
    Some(Stats {
        pid,
        gpu_busy,
        cpu_busy,
        bottleneck,
        session_s: ses.start.elapsed().as_secs(),
        session_avg: (ses.total_ms > 0.0 && ses.frames > 30).then(|| ses.frames as f64 * 1000.0 / ses.total_ms),
        session_low1: ses.low1(),
        exe: p.name.clone(),
        fps: displayed,
        ft: if sn > 0 { ssum / sn as f64 } else { 1000.0 / displayed },
        rendered: fg_on.then_some(rendered),
        low1: low(&win, 1.0),
        low01: low(&win, 0.1),
        lat: (ln > 0).then(|| lsum / ln as f64),
        spike,
        fg: if fg_on { p.fg.mode.clone() } else { None },
        fg_name,
    })
}

/// Frames across the graph, newest at the right (as RivaTuner draws it).
pub const SAMPLES: usize = 300;

/// The frame time graph of one app: the last SAMPLES shown frames, one step
/// per frame. PresentMon sends frames in batches, so they wait in a short
/// queue and are let out at their own timestamps: the graph moves on one
/// frame at a time instead of jumping in clumps.
fn graph_of(p: &Proc, _span: f64) -> Graph {
    let t1 = graph_now();
    let fr = &p.frames;
    let n = SAMPLES as f64;
    let mut g = Graph { t0: 0.0, t1: n, ..Default::default() };
    let shown_ok = |f: &Frame| f.disp.is_finite() || f.kind != 2;
    // frames let out so far
    let mut endi = fr.len();
    while endi > 0 && fr[endi - 1].end > t1 {
        endi -= 1;
    }
    // back far enough for SAMPLES shown frames, plus one past the left edge
    let mut start = endi;
    let mut cnt = 0;
    while start > 0 && cnt < SAMPLES + 1 {
        start -= 1;
        if shown_ok(&fr[start]) {
            cnt += 1;
        }
    }
    if cnt < 2 {
        return g;
    }
    let pre = start.saturating_sub(64);
    let recent: Vec<f32> = fr.range(pre..endi).map(|f| f.ms).collect();
    let thr = split_cadence(&recent);
    let reflex = fr.range(pre..endi).filter(|f| f.sim.is_finite() && f.sim > 0.3).count() >= 5;
    // the time between the game's own frames: the presents in between, added up
    let mut acc: Option<f32> = None;
    let mut idx: i64 = -1;
    for i in pre..endi {
        let f = &fr[i];
        if i >= start && shown_ok(f) {
            idx += 1;
            g.shown.push((idx as f64, shown_ms(f)));
        }
        if let Some(a) = acc.as_mut() {
            *a += f.ms;
        }
        if is_real(fr, i, reflex, thr) {
            if let Some(dt) = acc {
                if i >= start && idx >= 0 && dt > 0.3 && dt < 500.0 {
                    g.rendered.push((idx as f64, dt));
                }
            }
            acc = Some(0.0);
        }
    }
    // newest frame at the right edge, slid on smoothly towards the next one by
    // how far the clock has gone between them, so the graph moves at an even
    // speed instead of one whole step whenever frames are let out
    let mut frac = 0.0;
    let mut have_next = false;
    let last_end = fr.range(start..endi).rev().find(|f| shown_ok(f)).map(|f| f.end);
    if let (Some(e0), Some((j, nf))) = (last_end, fr.range(endi..fr.len()).enumerate().find(|(_, f)| shown_ok(f))) {
        let _ = j;
        if nf.end > e0 {
            frac = ((t1 - e0) / (nf.end - e0)).clamp(0.0, 1.0);
            // the next frame too, so the line runs right to the edge
            idx += 1;
            g.shown.push((idx as f64, shown_ms(nf)));
            have_next = true;
        }
    }
    let shift = if have_next { n - idx as f64 + 1.0 - frac } else { n - idx as f64 };
    for p in g.shown.iter_mut().chain(g.rendered.iter_mut()) {
        p.0 += shift;
    }
    g
}

/// Frames of one app that ended after `after` (our clock): shown frame
/// times, the game's own (real) frame times, and the newest frame's end.
/// For the game history log.
pub fn log_frames(pid: u32, after: f64) -> (Vec<f32>, Vec<f32>, f64) {
    let s = shared().lock().unwrap();
    let Some(p) = s.procs.get(&pid) else { return (Vec::new(), Vec::new(), after) };
    let fr = &p.frames;
    let mut start = fr.len();
    while start > 0 && fr[start - 1].end > after - 1.0 {
        start -= 1;
    }
    let pre = start.saturating_sub(64);
    let recent: Vec<f32> = fr.range(pre..fr.len()).rev().take(200).map(|f| f.ms).collect();
    let thr = split_cadence(&recent);
    let reflex = fr.range(pre..fr.len()).filter(|f| f.sim.is_finite() && f.sim > 0.3).count() >= 5;
    let (mut shown, mut real) = (Vec::new(), Vec::new());
    let mut acc: Option<f32> = None;
    let mut last = after;
    for i in pre..fr.len() {
        let f = &fr[i];
        let new = f.end > after;
        if new && (f.disp.is_finite() || f.kind != 2) {
            shown.push(shown_ms(f));
        }
        if let Some(a) = acc.as_mut() {
            *a += f.ms;
        }
        if is_real(fr, i, reflex, thr) {
            if let Some(dt) = acc {
                if new && dt > 0.3 && dt < 2000.0 {
                    real.push(dt);
                }
            }
            acc = Some(0.0);
        }
        if new {
            last = last.max(f.end);
        }
    }
    (shown, real, last)
}

/// The apps drawing frames right now, busiest first: (exe, frames a second).
pub fn active_apps() -> Vec<(String, f64)> {
    let s = shared().lock().unwrap();
    let t = now();
    let mut v: Vec<(String, f64)> = s.procs.values()
        .filter(|p| p.last.elapsed() < Duration::from_millis(1500))
        .map(|p| (p.name.clone(), p.frames.iter().rev().take_while(|f| f.end > t - 1.0).count() as f64))
        .collect();
    v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    v.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
    v
}

/// The game in front: the foreground window's process if it is presenting,
/// else the game picked last time, else whatever presents the most right
/// now. Apps on the ignore list never count.
pub fn current(span: f64) -> (Option<Stats>, Option<Graph>, String) {
    static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let fg_pid = crate::foreground_pid();
    let ignore = crate::settings::get().ignore;
    let ignored = |name: &str| {
        let n = name.to_ascii_lowercase();
        ignore.iter().any(|x| *x == n)
    };
    let mut s = shared().lock().unwrap();
    s.procs.retain(|_, p| p.last.elapsed() < Duration::from_secs(30));
    let live = |p: &Proc| p.last.elapsed() < Duration::from_millis(1500) && !ignored(&p.name);
    let mut pick: Option<u32> = None;
    let last = LAST.load(std::sync::atomic::Ordering::Relaxed);
    if s.procs.get(&fg_pid).map_or(false, |p| live(p)) {
        pick = Some(fg_pid);
    } else if s.procs.get(&last).map_or(false, |p| live(p)) {
        pick = Some(last);
    } else {
        let mut best = 0.0;
        for (pid, p) in s.procs.iter() {
            if !live(p) {
                continue;
            }
            let n = p.frames.iter().rev().take_while(|f| f.end > now() - 1.0).count() as f64;
            if n > best {
                best = n;
                pick = Some(*pid);
            }
        }
    }
    if let Some(p) = pick {
        LAST.store(p, std::sync::atomic::Ordering::Relaxed);
    }
    let status = s.status.clone();
    let Some(pid) = pick else { return (None, None, status) };
    let p = s.procs.get_mut(&pid).unwrap();
    let st = analyse(p, pid);
    let g = (span > 0.0).then(|| graph_of(p, span));
    (st, g, status)
}
