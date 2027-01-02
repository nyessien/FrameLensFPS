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
    pub anim: f32, // animation error, ms: + shown too soon, - too late (NaN if not reported)
    pub lat_src: u8, // where lat came from: 0 none, 1 PC latency, 2 display latency, 3 Intel XeLL
    pub sync: u8,    // the sync interval the game asked for: 0 V-Sync off, 1+ on, 255 not reported
    pub tear: u8,    // tearing allowed: 0 no, 1 yes, 255 not reported
    pub mode: u8,    // how it reached the screen: 0 not reported, 1 straight to the screen, 2 through the desktop, 3 other
}

/// PresentMon's present mode, in three kinds.
pub fn present_kind(v: &str) -> u8 {
    let l = v.to_lowercase();
    if l.is_empty() || l == "unknown" || l == "na" {
        0
    } else if l.starts_with("hardware") {
        1
    } else if l.starts_with("composed") {
        2
    } else {
        3
    }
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

/// How many of n frames make up the slowest pct% (at least one). Every low in
/// the app (live, SESSION, History, Benchmark) counts it the same way.
pub fn low_k(n: usize, pct: f64) -> usize {
    ((n as f64 * pct / 100.0).round() as usize).clamp(1, n.max(1))
}

// The 1% and 0.1% lows, two ways (the LOWS box's PCTL / AVG switch):
//  - PCTL (the default): the percentile, the frame only 1% / 0.1% of frames
//    were slower than, as FPS (FrameLens 1.0.1's way, and PresentMon's)
//  - AVG: the average of the slowest 1% / 0.1% of frames, as FPS (what
//    FrameView and CapFrameX call "1% low"; FrameLens 1.0.3 to 1.0.5)
// Benchmark and History save both, so the switch changes them all at once.

/// The method the live figures use: true AVG, false PCTL (set from settings).
pub static LOW_AVG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn low_avg() -> bool {
    LOW_AVG.load(std::sync::atomic::Ordering::Relaxed)
}

/// The pct% low (FPS) of frame times sorted fastest first, by the method picked.
pub fn low_sorted(sorted: &[f32], pct: f64) -> f32 {
    if low_avg() { low_sorted_avg(sorted, pct) } else { low_sorted_pctl(sorted, pct) }
}

/// The percentile: the k-th slowest frame, as FPS.
pub fn low_sorted_pctl(sorted: &[f32], pct: f64) -> f32 {
    if sorted.is_empty() {
        return f32::NAN;
    }
    let k = low_k(sorted.len(), pct);
    let ms = sorted[sorted.len() - k];
    if ms > 0.0 { 1000.0 / ms } else { f32::NAN }
}

/// The average of the slowest k frames, as FPS.
pub fn low_sorted_avg(sorted: &[f32], pct: f64) -> f32 {
    if sorted.is_empty() {
        return f32::NAN;
    }
    let k = low_k(sorted.len(), pct);
    let sum: f64 = sorted[sorted.len() - k..].iter().map(|v| *v as f64).sum();
    if sum > 0.0 { (1000.0 * k as f64 / sum) as f32 } else { f32::NAN }
}

/// Frame times counted into steps of 0.1% of their size, from 0.1 ms to 5 s,
/// so a long game's lows come out within a fraction of an FPS at any frame
/// rate without keeping every frame.
#[derive(Clone)]
pub struct Hist {
    pub frames: u64,
    bins: Vec<u32>,
}

const HIST_STEP: f64 = 1000.0; // steps per e-fold: 0.1% apart
const HIST_MIN: f64 = 0.1;     // ms
const HIST_MAX: f64 = 5000.0;  // ms

impl Hist {
    pub fn new() -> Hist {
        let n = ((HIST_MAX / HIST_MIN).ln() * HIST_STEP).ceil() as usize + 1;
        Hist { frames: 0, bins: vec![0; n] }
    }
    pub fn add(&mut self, ms: f32) {
        if !(ms.is_finite() && ms > 0.0) {
            return;
        }
        let v = (ms as f64).clamp(HIST_MIN, HIST_MAX);
        let b = ((v / HIST_MIN).ln() * HIST_STEP).round() as usize;
        let last = self.bins.len() - 1;
        self.bins[b.min(last)] += 1;
        self.frames += 1;
    }
    /// Take one frame back out (a rolling span's oldest frame leaving it).
    pub fn sub(&mut self, ms: f32) {
        if !(ms.is_finite() && ms > 0.0) {
            return;
        }
        let v = (ms as f64).clamp(HIST_MIN, HIST_MAX);
        let b = (((v / HIST_MIN).ln() * HIST_STEP).round() as usize).min(self.bins.len() - 1);
        if self.bins[b] > 0 && self.frames > 0 {
            self.bins[b] -= 1;
            self.frames -= 1;
        }
    }
    /// Add another count's frames to this one.
    pub fn merge(&mut self, o: &Hist) {
        for (a, b) in self.bins.iter_mut().zip(&o.bins) {
            *a += *b;
        }
        self.frames += o.frames;
    }
    /// The pct% low (FPS) by the method picked, once there are at least `min` frames.
    pub fn low(&self, pct: f64, min: u64) -> Option<f64> {
        if low_avg() { self.low_mean(pct, min) } else { self.low_pctl(pct, min) }
    }
    /// The percentile: the step the k-th slowest frame falls in, as FPS.
    pub fn low_pctl(&self, pct: f64, min: u64) -> Option<f64> {
        if self.frames < min.max(1) {
            return None;
        }
        let want = low_k(self.frames as usize, pct) as u64;
        let mut n = 0u64;
        for b in (0..self.bins.len()).rev() {
            n += self.bins[b] as u64;
            if n >= want {
                let ms = HIST_MIN * (b as f64 / HIST_STEP).exp();
                return (ms > 0.0).then(|| 1000.0 / ms);
            }
        }
        None
    }
    /// The average of the slowest k frames, as FPS.
    pub fn low_mean(&self, pct: f64, min: u64) -> Option<f64> {
        if self.frames < min.max(1) {
            return None;
        }
        // the slowest `want` frames, from the top step down: their average
        let want = low_k(self.frames as usize, pct) as u64;
        let (mut n, mut sum) = (0u64, 0.0f64);
        for b in (0..self.bins.len()).rev() {
            let c = self.bins[b] as u64;
            if c == 0 {
                continue;
            }
            let take = c.min(want - n);
            sum += take as f64 * HIST_MIN * (b as f64 / HIST_STEP).exp();
            n += take;
            if n >= want {
                return (sum > 0.0).then(|| 1000.0 * n as f64 / sum);
            }
        }
        None
    }
}

/// The whole time a game has been running: play time, average FPS and the
/// lows, from the shown frame times.
pub struct Session {
    start: Instant,
    frames: u64,
    total_ms: f64,
    hist: Hist,
}

/// The frame figures started again (RESET FIGURES): a second count from that
/// moment, for the readings on screen. The session's own count (History, the
/// summary card) carries on untouched.
struct View {
    ses: Session,
    n: u64,   // frames since
    at: i64,  // when (Unix seconds)
}

/// How far back Average FPS and the lows reach: 0 the whole session (or
/// since RESET FIGURES), else the last so many seconds, rolling.
pub static SPAN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// The spans offered, seconds (0: the whole session).
pub const SPANS: [u32; 6] = [0, 30, 60, 120, 300, 900];
/// The longest span: how much is kept so a new pick shows straight away.
const SPAN_KEEP: f64 = 900.0;

pub fn span() -> u32 {
    SPAN.load(std::sync::atomic::Ordering::Relaxed)
}

/// The last 15 minutes of shown frames (our clock in seconds, frame times in
/// ms), and a running count
/// of the ones inside the span picked, so the figures roll without sorting.
/// Nothing older than RESET FIGURES counts.
struct Roll {
    buf: VecDeque<(f64, f32)>,
    wn: usize,      // the newest wn frames of buf are inside the span
    total: f64,     // their total ms
    hist: Hist,
    span: u32,      // the span they were counted for
    since: f64,     // RESET FIGURES (our clock), 0: never
}

impl Roll {
    fn new() -> Roll {
        Roll { buf: VecDeque::new(), wn: 0, total: 0.0, hist: Hist::new(), span: 0, since: 0.0 }
    }
    fn cutoff(&self, now: f64) -> f64 {
        (now - self.span as f64).max(self.since)
    }
    /// Count again from the kept frames (a new span, or a reset).
    fn rebuild(&mut self, span: u32, now: f64) {
        self.span = span;
        self.hist = Hist::new();
        self.wn = 0;
        self.total = 0.0;
        if span == 0 {
            return;
        }
        let cut = self.cutoff(now);
        for &(t, ms) in self.buf.iter().rev() {
            if t < cut {
                break;
            }
            self.hist.add(ms);
            self.total += ms as f64;
            self.wn += 1;
        }
    }
    fn add(&mut self, t: f64, ms: f32) {
        if !(ms.is_finite() && ms > 0.0) {
            return;
        }
        let want = span();
        if want != self.span {
            self.rebuild(want, t);
        }
        self.buf.push_back((t, ms));
        if self.span > 0 {
            self.hist.add(ms);
            self.total += ms as f64;
            self.wn += 1;
        }
        self.trim(t);
    }
    /// Frames older than the span leave the count; older than 15 minutes leave.
    fn trim(&mut self, now: f64) {
        if self.span > 0 {
            let cut = self.cutoff(now);
            while self.wn > 0 {
                let (t, ms) = self.buf[self.buf.len() - self.wn];
                if t >= cut {
                    break;
                }
                self.hist.sub(ms);
                self.total -= ms as f64;
                self.wn -= 1;
            }
        }
        while let Some(&(t, _)) = self.buf.front() {
            if t >= now - SPAN_KEEP {
                break;
            }
            if self.buf.len() == self.wn {
                // (only when the span is the longest: still counted, so out it goes)
                let (_, ms) = self.buf[0];
                self.hist.sub(ms);
                self.total -= ms as f64;
                self.wn -= 1;
            }
            self.buf.pop_front();
        }
    }
    fn avg(&self) -> Option<f64> {
        (self.total > 0.0 && self.wn > 30).then(|| self.wn as f64 * 1000.0 / self.total)
    }
}

/// When the figures were last reset (Unix seconds), for the overlay's short note.
pub static RESET_NOTE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Start Average FPS, 1% low and 0.1% low again from now (every app drawing
/// frames). Nothing happens, and no note shows, when nothing is drawing.
pub fn reset_figures() {
    let mut s = shared().lock().unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut any = false;
    for p in s.procs.values_mut() {
        if p.last.elapsed() <= Duration::from_millis(1500) {
            p.view = Some(View { ses: Session::new(), n: 0, at: now });
            p.roll.since = self::now();
            let sp = p.roll.span;
            p.roll.rebuild(sp, self::now());
            any = true;
        }
    }
    if any {
        RESET_NOTE.store(now as u64, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Back to the whole session (the × on RESET): the session's own count never
/// stopped, so this only drops the second one.
pub fn clear_reset() {
    let mut s = shared().lock().unwrap();
    for p in s.procs.values_mut() {
        p.view = None;
        p.roll.since = 0.0;
        let sp = p.roll.span;
        p.roll.rebuild(sp, self::now());
    }
}

impl Session {
    fn new() -> Session {
        Session { start: Instant::now(), frames: 0, total_ms: 0.0, hist: Hist::new() }
    }
    fn add(&mut self, ms: f32) {
        if !(ms.is_finite() && ms > 0.0) {
            return;
        }
        self.frames += 1;
        self.total_ms += ms as f64;
        self.hist.add(ms);
    }
    fn low1(&self) -> Option<f64> {
        self.hist.low(1.0, 100)
    }
    fn low01(&self) -> Option<f64> {
        self.hist.low(0.1, 1000)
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
            // the multiplier in use now (dynamic frame generation moves between
            // them, so the label follows the most recent couple of seconds)
            let rs: Vec<f64> = self.ratios.iter().rev().take(4).cloned().collect();
            let mut counts = [0usize; 9];
            for r in &rs {
                counts[(r.round() as usize).clamp(2, 8)] += 1;
            }
            let newest = rs.first().map_or(2, |r| (r.round() as usize).clamp(2, 8));
            let top = *counts.iter().max().unwrap_or(&0);
            // a tie goes to the newest
            let best = if counts[newest] == top { newest } else { (2..=8).max_by_key(|&i| counts[i]).unwrap_or(2) };
            self.mode = Some(format!("{best}\u{d7}"));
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
    view: Option<View>,
    roll: Roll,
    stut: Stutter,
    diag: Diag,
}


/// For the debug log only: what PresentMon sends for the game in front, by
/// frame type (0 unlabelled, 1 the game's own, 2 generated), every 10 seconds.
#[derive(Default)]
struct Diag {
    start: f64,
    n: [u32; 3],     // frames
    an: [u32; 3],    // ... with an animation error value
    asum: [f64; 3],  // sum of its size, ms
    amax: [f32; 3],  // biggest, ms (with its sign)
    ms: f64,         // time covered, ms
    disp: f64,       // on-screen time of frames that were shown, ms
    dn: u32,
    lat: [u32; 4],   // frames whose latency came from: nowhere, PC latency, display latency, XeLL
}

// ---- stutters ----------------------------------------------------------------------------
//
// A stutter is a real frame that takes over `mult` times the average of the
// last 2 seconds and at least `add` ms more (with frame generation, a gap
// between frames on screen judged the same way). Two slow frames in a row
// count once. Every stutter counts, starting, loading and menus included.

/// The stutter warning's setting, kept here so the frame thread needn't read
/// the settings: mode (0 off, 1 count, 2 count and flash) * 16 + sensitivity
/// (0 gentle, 1 normal, 2 strict).
pub static STUT_CFG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(2 * 16 + 1);
/// Goes up by one with every stutter (any game), so the overlay redraws at once.
pub static STUT_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[derive(Default)]
struct Stutter {
    recent: VecDeque<(f64, f32)>, // (time, real frame ms), the last 2 seconds
    sum: f64,                    // their total (double precision: added and taken off for hours on end)
    prev_hit: bool,
    gaps: bool,                  // judging gaps on screen (frame generation on)
    gen_at: f64,                 // when a generated frame was last seen
    count: u32,
    last_at: Option<f64>,
    last_ms: f32,
    busy: VecDeque<(f32, f32)>,  // the last few frames' (CPU busy, GPU busy)
    pend: Option<(StutterEvent, u8)>, // a stutter still gathering its frames' work, frames left
}

/// The larger of two busy times, NaN only when neither is known.
fn bmax(a: f32, b: f32) -> f32 {
    match (a.is_finite() && a > 0.0, b.is_finite() && b > 0.0) {
        (true, true) => a.max(b),
        (true, false) => a,
        (false, true) => b,
        _ => f32::NAN,
    }
}

fn push_event(e: StutterEvent) {
    let mut v = events().lock().unwrap();
    if v.len() < 500 {
        v.push(e);
    }
}

/// One stutter, waiting to be given a likely cause.
#[derive(Clone, Debug)]
pub struct StutterEvent {
    pub pid: u32,
    pub unix_ms: i64,
    pub ms: f32,       // the real frame's time
    pub cpu_busy: f32, // that frame's CPU and GPU work, ms (NaN if unknown)
    pub gpu_busy: f32,
}

fn events() -> &'static Mutex<Vec<StutterEvent>> {
    static E: std::sync::OnceLock<Mutex<Vec<StutterEvent>>> = std::sync::OnceLock::new();
    E.get_or_init(|| Mutex::new(Vec::new()))
}

/// Stutters seen since the last call.
pub fn take_stutters() -> Vec<StutterEvent> {
    std::mem::take(&mut *events().lock().unwrap())
}

fn stutter_check(p: &mut Proc, pid: u32, f: &Frame, t: f64) {
    // always judged, so History has the count even when the overlay's
    // warning is off (the overlay only shows it when that is on)
    let cfg = STUT_CFG.load(std::sync::atomic::Ordering::Relaxed);
    let st = &mut p.stut;
    if f.kind == 2 {
        st.gen_at = t;
    }
    // A stutter's CPU and GPU work is the most any frame around it took:
    // with frame generation on, the frame after the gap is often a generated
    // one (a millisecond of work), and the game's own late frame, which holds
    // the real cause, comes a frame or two later.
    if let Some((e, left)) = st.pend.as_mut() {
        e.cpu_busy = bmax(e.cpu_busy, f.cpu_busy);
        e.gpu_busy = bmax(e.gpu_busy, f.gpu_busy);
        *left -= 1;
        if *left == 0 {
            if let Some((e, _)) = st.pend.take() {
                push_event(e);
            }
        }
    }
    st.busy.push_back((f.cpu_busy, f.gpu_busy));
    while st.busy.len() > 3 {
        st.busy.pop_front();
    }
    // With frame generation on, the game's own frames can't be picked out
    // reliably (PresentMon doesn't always label generated ones), and a guess
    // that's wrong turns normal frames into stutters. A real hitch always
    // leaves a gap on screen, as nothing new can be generated until the
    // late frame arrives, so the gaps between frames shown are judged.
    let gaps = p.fg.active || t - st.gen_at < 3.0;
    if gaps != st.gaps {
        st.gaps = gaps;
        st.recent.clear();
        st.sum = 0.0;
        st.prev_hit = false;
    }
    let real = if gaps && f.disp.is_finite() && f.disp > 0.0 { f.disp } else { f.ms };
    while let Some(&(ot, ov)) = st.recent.front() {
        if ot < t - 2.0 {
            st.recent.pop_front();
            st.sum -= ov as f64;
        } else {
            break;
        }
    }
    let (mult, add) = match cfg % 16 { 0 => (3.0, 15.0), 2 => (1.5, 6.0), _ => (2.0, 10.0) };
    // every stutter counts: starting, loading, menus and play alike
    if st.recent.len() >= 20 {
        let avg = (st.sum / st.recent.len() as f64) as f32;
        {
            let hit = real > (avg * mult).max(avg + add);
            if hit && !st.prev_hit {
                st.count += 1;
                st.last_at = Some(t);
                st.last_ms = real;
                STUT_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let unix_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64).unwrap_or(0);
                if let Some((e, _)) = st.pend.take() {
                    push_event(e);
                }
                // this frame and the two before it now; the next 4 as they come
                let (cb, gb) = st.busy.iter().fold((f32::NAN, f32::NAN), |(c, g), (a, b)| (bmax(c, *a), bmax(g, *b)));
                st.pend = Some((StutterEvent { pid, unix_ms, ms: real, cpu_busy: cb, gpu_busy: gb }, 4));

            }
            st.prev_hit = hit;
        }
    }
    st.recent.push_back((t, real));
    st.sum += real as f64;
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
        view: None,
        roll: Roll::new(),
        stut: Stutter::default(),
        diag: Diag::default(),
    });
    if f.disp.is_finite() && f.disp > 0.0 {
        p.session.add(f.disp);
        if let Some(v) = p.view.as_mut() {
            v.ses.add(f.disp);
        }
        p.roll.add(arrival, f.disp);
    } else if f.kind != 2 {
        p.session.add(f.ms);
        if let Some(v) = p.view.as_mut() {
            v.ses.add(f.ms);
        }
        p.roll.add(arrival, f.ms);
    }
    if let Some(v) = p.view.as_mut() {
        v.n += 1;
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
    stutter_check(p, pid, &f, arrival);
    diag_frame(p, pid, &f, arrival);
    if p.frames.len() >= KEEP {
        p.frames.pop_front();
    }
    p.frames.push_back(f);
    p.last = Instant::now();
}

fn diag_frame(p: &mut Proc, pid: u32, f: &Frame, t: f64) {
    if crate::foreground_pid() != pid {
        p.diag = Diag::default();
        return;
    }
    let d = &mut p.diag;
    if d.start == 0.0 {
        d.start = t;
    }
    let k = (f.kind as usize).min(2);
    d.n[k] += 1;
    d.ms += f.ms as f64;
    if f.disp.is_finite() && f.disp > 0.0 {
        d.disp += f.disp as f64;
        d.dn += 1;
    }
    d.lat[(f.lat_src as usize).min(3)] += 1;
    if f.anim.is_finite() {
        d.an[k] += 1;
        d.asum[k] += f.anim.abs() as f64;
        if f.anim.abs() > d.amax[k].abs() {
            d.amax[k] = f.anim;
        }
    }
    if t - d.start < 10.0 {
        return;
    }
    let total: u32 = d.n.iter().sum();
    // the game's own frames: labelled ones, else (frame generation on, no
    // labels) the ones PresentMon gave an animation error, else all
    let real = if d.n[1] + d.n[2] > 0 { d.n[1] } else if p.fg.active && d.an[0] > 0 { d.an[0] } else { d.n[0] };
    let fmt = |i: usize| {
        if d.an[i] == 0 {
            format!("{} frames, anim none", d.n[i])
        } else {
            format!("{} frames, anim on {} avg {:.2} worst {:+.2} ms", d.n[i], d.an[i], d.asum[i] / d.an[i] as f64, d.amax[i])
        }
    };
    crate::log(&format!(
        "anim check {}: FG {} | game's own: {} | generated: {} | unlabelled: {} | game frame {:.2} ms, on screen {:.2} ms | latency: PC latency on {}, XeLL on {}, display latency on {}, none on {}",
        p.name, p.fg.mode.clone().filter(|_| p.fg.active).unwrap_or_else(|| "off".into()),
        fmt(1), fmt(2), fmt(0),
        if real > 0 { d.ms / real as f64 } else { 0.0 },
        if d.dn > 0 { d.disp / d.dn as f64 } else if total > 0 { d.ms / total as f64 } else { 0.0 },
        d.lat[1], d.lat[3], d.lat[2], d.lat[0]));
    *d = Diag { start: t, ..Diag::default() };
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
    pub lat: Option<f64>,
    pub lat_src: u8,            // where the latest latency came from: 1 Reflex (LAT), 2 PresentMon (LAT*), 3 Intel XeLL (LAT)
    pub spike: f64,             // the longest shown frame in the last half second, ms
    pub gpu_busy: Option<f64>,  // ms, last half second
    pub cpu_busy: Option<f64>,
    pub bottleneck: Option<String>, // "GPU BOUND", "CPU BOUND", "CAPPED"
    pub session_s: u64,         // play time, seconds
    pub session_avg: Option<f64>,
    pub session_low1: Option<f64>,
    /// The session figures as shown: since a reset (RESET FIGURES), else the
    /// same as the session's; and when that reset was (Unix seconds)
    pub shown_avg: Option<f64>,
    pub shown_low1: Option<f64>,
    pub shown_low01: Option<f64>,
    pub reset_at: Option<i64>,
    /// the average FPS over the last 30 seconds (the same frames as the lows)
    pub fg: Option<String>,     // "4×", "3×", "2×": the multiplier in use now
    pub fg_name: Option<String>, // "DLSS Multi Frame Generation", ...
    pub stutters: u32,          // this session
    pub stutter_ago: Option<f64>, // seconds since the last one
    pub stutter_ms: f32,
    pub anim: Option<f64>,      // worst animation error in the last second, ms (+ too soon, - too late),
                                // the game's own frames only
    pub anim_pct: Option<f64>,  // the same, as a share of the game's own frame time, %
    pub anim_avg: Option<f64>,  // the average size over the last second, ms
    pub anim_avg_pct: Option<f64>, // ... as a share of the game's own frame time, %
    pub flat: bool,             // the game's own frames come at an even pace (a cap of some kind)
    pub held: bool,             // held at the refresh rate (or Reflex's point), even with an uneven pace
    pub pace: Option<f64>,      // ... at this rate, frames per second
    pub sync: Option<u8>,       // what the game asks for over the last two seconds: 0 V-Sync off, 1+ on
    pub tear: Option<bool>,     // tearing allowed
    pub present: u8,            // 1 straight to the screen, 2 through the desktop, 3 other, 0 not reported
}

/// The rate Reflex holds a game at with G-Sync and V-Sync on: a little under
/// the refresh rate (about 171 at 180 Hz, 138 at 144 Hz).
pub fn reflex_point(hz: f64) -> f64 {
    hz - hz * hz / 3600.0
}

/// a is within 3% (at least 2) of b.
pub fn near(a: f64, b: f64) -> bool {
    b > 0.0 && (a - b).abs() <= (b * 0.03).max(2.0)
}

/// The frame time graph: points (time, ms), oldest first.
#[derive(Clone, Default)]
pub struct Graph {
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
    // the slowest k put at the front (in any order): the k-th of them, or their average
    let k = low_k(n, pct);
    let mut v = frames.to_vec();
    v.select_nth_unstable_by(k - 1, |a, b| b.total_cmp(a));
    if !low_avg() {
        let ms = v[k - 1] as f64;
        return (ms > 0.0).then(|| 1000.0 / ms);
    }
    let sum: f64 = v[..k].iter().map(|x| *x as f64).sum();
    (sum > 0.0).then(|| 1000.0 * k as f64 / sum)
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
    // the span picked may have changed, and old frames leave it with time
    {
        let t = now();
        if p.roll.span != span() {
            let sp = span();
            p.roll.rebuild(sp, t);
        }
        p.roll.trim(t);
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
    let mut ratio = if rendered > 0.0 { presented / rendered } else { 1.0 };
    // no frame labelled generated, and the game ships no frame generation
    // (no DLSS or XeSS frame generation, no FSR 3): an uneven rhythm or the
    // game's own timing isn't frame generation. Labelled frames (the driver's
    // own, like AFMF or Smooth Motion) still count
    // While the game's files are still being looked at (its first 20 seconds
    // or so), an unlabelled guess waits: it shows once the files say the game
    // can generate frames, or the 20 seconds are up
    if gens == 0 && ratio > 1.0 && p.fg_kind.is_none() {
        match crate::tech::ships_fg(&p.name) {
            Some(false) => ratio = 1.0,
            None if p.session.start.elapsed().as_secs() < 20 => ratio = 1.0,
            _ => {}
        }
    }
    if p.fg.fed.map_or(true, |t| t.elapsed() > Duration::from_millis(500)) {
        p.fg.fed = Some(Instant::now());
        p.fg.feed(ratio);
    }
    // shown frame time, last half second
    let (mut ssum, mut sn) = (0.0f64, 0usize);
    let (mut lsum, mut ln) = (0.0f64, 0usize);
    let mut lat_src = 0u8;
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
            if ln == 0 {
                lat_src = f.lat_src;
            }
            lsum += f.lat as f64;
            ln += 1;
        }
        if ssum >= 500.0 {
            break;
        }
    }
    // lows: the last 30 seconds of shown frames (only since a reset)
    let mut win = Vec::new();
    let mut t = 0.0f64;
    let since_n = p.view.as_ref().map(|v| v.n as usize);
    for (i, f) in fr.iter().rev().enumerate() {
        if since_n.map_or(false, |n| i >= n) {
            break;
        }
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
        let multi = mult.trim_end_matches('\u{d7}').parse::<u32>().map_or(false, |m| m > 2);
        match p.fg_kind.as_deref() {
            Some(k) if k.contains("afmf") => "AMD Fluid Motion Frames".to_string(),
            Some(k) if k.contains("xefg") || k.contains("intel") => "Intel XeSS Frame Generation".to_string(),
            Some(k) if k.contains("fsr") || k.contains("amd") => "AMD FSR Frame Generation".to_string(),
            _ => {
                let gpu = crate::sensors::names().0.to_lowercase();
                let nvidia = gpu.contains("rtx") || gpu.contains("nvidia") || gpu.contains("geforce");
                // what the game ships settles it where it can (only DLSS's,
                // only FSR's...); with both, an NVIDIA card most likely runs DLSS's
                match crate::tech::fg_maker(&p.name, nvidia) {
                    Some("FSR") => "AMD FSR Frame Generation".into(),
                    Some("XeSS") => "Intel XeSS Frame Generation".into(),
                    Some(_) => if multi { "DLSS Multi Frame Generation".into() } else { "DLSS Frame Generation".into() },
                    // nothing settles it (both shipped, or none found): on an
                    // NVIDIA card it's DLSS's, the one the driver runs
                    None if nvidia => {
                        if multi { "DLSS Multi Frame Generation".into() } else { "DLSS Frame Generation".into() }
                    }
                    None => "Frame generation".into(),
                }
            }
        }
    });
    let gpu_busy = (gbn > 0).then(|| gb / gbn as f64);
    let cpu_busy = (cbn > 0).then(|| cb / cbn as f64);
    // what limits the frame rate: compare each part's work with the time per
    // frame the game itself makes (with frame generation, its own frames)
    let frame_ms = if fg_on && rendered > 0.0 { 1000.0 / rendered } else if sn > 0 { ssum / sn as f64 } else { 0.0 };
    // a frame cap shows as the game's own frames coming at an even pace: the
    // spread of their times over the last two seconds, as a share of the middle
    let flat = {
        // the time between the game's own frames (with frame generation, from
        // one real frame to the next)
        // from each frame's own time since the one before (PresentMon's
        // MsBetweenPresents), not from when frames reached FrameLens: they come
        // in batches, so arrival times jump about even when the game is steady
        let mut v: Vec<f32> = Vec::new();
        let mut t = 0.0f64;
        let mut acc: Option<f32> = None; // time since the newer real frame
        for idx in (0..fr.len()).rev() {
            let f = &fr[idx];
            let real = !fg_now || is_real(fr, idx, reflex, thr);
            if real {
                if let Some(a) = acc {
                    v.push(a);
                }
                acc = Some(f.ms);
            } else if let Some(a) = acc.as_mut() {
                *a += f.ms;
            }
            t += f.ms as f64;
            if t >= 2000.0 {
                break;
            }
        }
        v.retain(|x| x.is_finite() && *x > 0.0);
        if v.len() >= 30 {
            v.sort_by(|a, b| a.total_cmp(b));
            let (p10, p50, p90) = (v[v.len() / 10], v[v.len() / 2], v[v.len() * 9 / 10]);
            (p50 > 0.0 && (p90 - p10) / p50 < 0.06, (p50 > 0.0).then(|| 1000.0 / p50 as f64))
        } else {
            (false, None)
        }
    };
    let (flat, pace) = flat;
    // how the frames reached the screen over the last two seconds (the most
    // common answer, so one odd frame doesn't change it)
    let (sync, tear, present) = {
        let (mut sc, mut tc, mut mc) = ([0u32; 5], [0u32; 2], [0u32; 4]);
        let mut t = 0.0f64;
        for f in fr.iter().rev() {
            if (f.sync as usize) < 5 { sc[f.sync as usize] += 1; }
            if f.tear < 2 { tc[f.tear as usize] += 1; }
            if (f.mode as usize) < 4 && f.mode > 0 { mc[f.mode as usize] += 1; }
            t += f.ms as f64;
            if t >= 2000.0 {
                break;
            }
        }
        let top = |c: &[u32]| c.iter().enumerate().filter(|(_, n)| **n > 0).max_by_key(|(_, n)| **n).map(|(i, _)| i);
        (top(&sc).map(|i| i as u8), top(&tc).map(|i| i == 1), top(&mc).map_or(0, |i| i as u8))
    };
    // held at the refresh rate, or at Reflex's point just under it: capped,
    // whatever the CPU time says (many games wait for the screen inside their
    // own CPU work, so that time looks busy while it's only waiting)
    let hz = crate::screen::hz() as f64;
    // held at the refresh rate in gameplay too, where the game's own pace
    // wobbles: over the last two seconds the average sits at the refresh
    // rate (or Reflex's point) and frames are almost never shown faster than
    // one refresh. The time each frame stayed on screen is used when
    // PresentMon gives it: with V-Sync that stays locked to the refresh.
    let held = {
        let (mut v, mut sum, mut t, mut disp) = (Vec::new(), 0.0f64, 0.0f64, 0usize);
        for f in fr.iter().rev() {
            if f.disp.is_finite() && f.disp > 0.0 {
                disp += 1;
            }
            if f.disp.is_finite() || f.kind != 2 {
                let m = shown_ms(f) as f64;
                if m > 0.0 && m < 1000.0 {
                    v.push(m);
                    sum += m;
                }
            }
            t += f.ms as f64;
            if t >= 2000.0 {
                break;
            }
        }
        if hz > 0.0 && v.len() >= 60 && sum > 0.0 {
            let avg = v.len() as f64 * 1000.0 / sum;
            v.sort_by(|a, b| a.total_cmp(b));
            let p10 = v[v.len() / 10];
            let slack = if disp * 2 > v.len() { 0.97 } else { 0.95 };
            let never_faster = p10 >= 1000.0 / hz * slack;
            never_faster && (near(avg, hz) || near(avg, reflex_point(hz)))
        } else {
            false
        }
    };
    let at_refresh = held || (flat && hz > 0.0 && pace.map_or(false, |p| near(p, hz) || near(p, reflex_point(hz))));
    let bottleneck = match (gpu_busy, cpu_busy) {
        (Some(g), Some(c)) if frame_ms > 0.0 => {
            // even pacing with time to spare: something holds the rate (a cap,
            // V-Sync or Reflex), even when a GPU running slower to save power
            // fills most of the time
            // held at the refresh rate: capped, even with the GPU close to full
            // (it can't go faster than the screen), so the cap is what limits it
            let capped = (flat && g < 0.92 * frame_ms && c < 0.92 * frame_ms) || at_refresh;
            Some(if capped {
                "CAPPED"
            } else if g >= 0.85 * frame_ms {
                "GPU BOUND"
            } else if c >= 0.85 * frame_ms || (c > g && g < 0.75 * frame_ms && c >= 0.6 * frame_ms) {
                "CPU BOUND"
            } else {
                "CAPPED"
            }.to_string())
        }
        _ => None,
    };
    // animation error, from the last second of the game's own frames (with
    // frame generation on, PresentMon only gives it for those): the worst one,
    // kept with its sign, and the average size. Each is also given as a share
    // of the game's own frame time (FG off: the worst against its own frame).
    let fg_real = fg_on && rendered > 0.0;
    let game_ms = if fg_real { 1000.0 / rendered } else if displayed > 0.0 { 1000.0 / displayed } else { 16.7 };
    let (mut aw, mut apct, mut asum, mut an, mut at) = (f32::NAN, -1.0f64, 0.0f64, 0usize, 0.0f64);
    for idx in (0..fr.len()).rev() {
        let f = &fr[idx];
        if f.anim.is_finite() && (!fg_real || is_real(fr, idx, reflex, thr)) {
            let base = if fg_real { game_ms } else { shown_ms(f) as f64 };
            let pc = if base > 0.05 { f.anim.abs() as f64 / base * 100.0 } else { 0.0 };
            // the most noticeable one: biggest next to its frame time
            if !aw.is_finite() || pc > apct {
                aw = f.anim;
                apct = pc;
            }
            asum += f.anim.abs() as f64;
            an += 1;
        }
        at += f.ms as f64;
        if at >= 1000.0 {
            break;
        }
    }
    let aavg = (an > 0).then(|| asum / an as f64);
    let ses = &p.session;
    let rolling = span() > 0 && p.roll.span == span();
    Some(Stats {
        pid,
        gpu_busy,
        cpu_busy,
        bottleneck,
        session_s: ses.start.elapsed().as_secs(),
        session_avg: (ses.total_ms > 0.0 && ses.frames > 30).then(|| ses.frames as f64 * 1000.0 / ses.total_ms),
        session_low1: ses.low1(),
        // a rolling span counts its own frames; else the whole session (or since a reset)
        shown_avg: if rolling { p.roll.avg() } else { let s = p.view.as_ref().map_or(ses, |v| &v.ses); (s.total_ms > 0.0 && s.frames > 30).then(|| s.frames as f64 * 1000.0 / s.total_ms) },
        shown_low1: if rolling { p.roll.hist.low(1.0, 100) } else { p.view.as_ref().map_or(ses, |v| &v.ses).low1() },
        shown_low01: if rolling { p.roll.hist.low(0.1, 1000) } else { p.view.as_ref().map_or(ses, |v| &v.ses).low01() },
        reset_at: p.view.as_ref().map(|v| v.at),
        flat,
        held: at_refresh,
        pace,
        sync,
        tear,
        present,
        exe: {
            if reflex && lat_src != 3 { crate::tech::note_reflex(&p.name); }
            if lat_src == 3 { crate::tech::note_xell(&p.name); }
            p.name.clone()
        },
        fps: displayed,
        // over the same last second as the FPS, so the two always agree
        ft: if displayed > 0.0 { 1000.0 / displayed } else if sn > 0 { ssum / sn as f64 } else { 16.7 },
        rendered: fg_on.then_some(rendered),
        low1: low(&win, 1.0),
        lat: (ln > 0).then(|| lsum / ln as f64),
        lat_src,
        spike,
        fg: if fg_on { p.fg.mode.clone() } else { None },
        fg_name,
        stutters: p.stut.count,
        stutter_ago: p.stut.last_at.map(|t| (now() - t).max(0.0)),
        stutter_ms: p.stut.last_ms,
        anim: aw.is_finite().then_some(aw as f64),
        anim_pct: (aw.is_finite() && apct >= 0.0).then_some(apct.min(999.0)),
        anim_avg: aavg,
        anim_avg_pct: aavg.map(|v| (v / game_ms * 100.0).min(999.0)),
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
    let mut g = Graph::default();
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

/// The game being measured right now (0 for none): the GPU readings follow
/// the graphics card this process draws on.
pub static GAME_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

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
    // (before the frames are locked: the games list has its own lock)
    let hints = game_hints();
    let mut s = shared().lock().unwrap();
    s.procs.retain(|_, p| p.last.elapsed() < Duration::from_secs(30));
    let live = |p: &Proc| p.last.elapsed() < Duration::from_millis(1500) && !ignored(&p.name);
    let mut pick: Option<u32> = None;
    let last = LAST.load(std::sync::atomic::Ordering::Relaxed);
    // every app drawing frames is scored, and the best is the game: being in
    // front, sending its frames straight to the screen (as fullscreen games
    // do; browsers and launchers go through the desktop), being on a
    // launcher's list or the game Steam says is running, a game frame rate,
    // and having been the game a moment ago. Nothing here opens any app.
    let mut best = (i32::MIN, 0.0f64);
    for (pid, p) in s.procs.iter() {
        if !live(p) {
            continue;
        }
        let n = p.frames.iter().rev().take_while(|f| f.end > now() - 1.0).count() as f64;
        let sc = game_score(p, *pid == fg_pid, *pid == last, n, &hints);
        if (sc, n) > best {
            best = (sc, n);
            pick = Some(*pid);
        }
    }
    if let Some(p) = pick {
        LAST.store(p, std::sync::atomic::Ordering::Relaxed);
    }
    GAME_PID.store(pick.unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
    let status = s.status.clone();
    let Some(pid) = pick else { return (None, None, status) };
    let p = s.procs.get_mut(&pid).unwrap();
    let st = analyse(p, pid);
    let g = (span > 0.0).then(|| graph_of(p, span));
    (st, g, status)
}

/// What the game picker goes by besides the frames: the exes launchers list,
/// the one Steam says is running, and whether Windows reports a fullscreen
/// game. Worked out at most once a second.
#[derive(Clone, Default)]
struct Hints {
    known: std::collections::HashSet<String>,
    steam: Vec<String>,
    fullscreen: bool,
}

fn game_hints() -> Hints {
    static H: Mutex<Option<(Instant, Hints)>> = Mutex::new(None);
    if let Some((at, h)) = H.lock().unwrap().as_ref() {
        if at.elapsed() < Duration::from_secs(1) {
            return h.clone();
        }
    }
    let list = crate::games::cached();
    let mut known = std::collections::HashSet::new();
    for g in list.iter() {
        // only what a launcher lists (a game FrameLens once took by mistake
        // doesn't vouch for itself)
        if g.launcher.is_empty() {
            continue;
        }
        known.insert(g.key.clone());
        for e in &g.exes {
            known.insert(e.clone());
        }
    }
    // the game Steam says it's running (its registry note), by its folder's exes
    let steam = steam_running(&list);
    // Windows' own note: a fullscreen Direct3D app, or presentation mode
    let fullscreen = unsafe {
        let mut q = 0;
        windows_sys::Win32::UI::Shell::SHQueryUserNotificationState(&mut q) == 0 && (q == 3 || q == 2)
    };
    let h = Hints { known, steam, fullscreen };
    *H.lock().unwrap() = Some((Instant::now(), h.clone()));
    h
}

/// The exes in the folder of the game Steam has running now, if any.
fn steam_running(list: &[crate::games::Game]) -> Vec<String> {
    static C: Mutex<Option<(u32, Vec<String>)>> = Mutex::new(None);
    let id = crate::patches::reg_dword(windows_sys::Win32::System::Registry::HKEY_CURRENT_USER, r"Software\Valve\Steam", "RunningAppID").unwrap_or(0);
    if id == 0 {
        return Vec::new();
    }
    if let Some((cid, v)) = C.lock().unwrap().as_ref() {
        if *cid == id {
            return v.clone();
        }
    }
    let v = list.iter().find(|g| g.appid == id.to_string() && !g.folder.is_empty())
        .map(|g| crate::games::folder_exes(std::path::Path::new(&g.folder))).unwrap_or_default();
    *C.lock().unwrap() = Some((id, v.clone()));
    v
}

fn game_score(p: &Proc, front: bool, was: bool, fps: f64, h: &Hints) -> i32 {
    let key = crate::history::key_of(&p.name);
    let recent: Vec<&Frame> = p.frames.iter().rev().take(30).collect();
    let direct = !recent.is_empty() && recent.iter().filter(|f| f.mode == 1).count() * 2 > recent.len();
    let mut sc = 0;
    if front { sc += 3; }
    if direct { sc += 3; }
    if h.known.contains(&key) { sc += 2; }
    if h.steam.contains(&key) { sc += 3; }
    if front && h.fullscreen { sc += 1; }
    if was { sc += 1; }
    if fps >= 20.0 { sc += 1; }
    sc
}

#[cfg(test)]
mod low_tests {
    use super::*;

    #[test]
    fn stutter_takes_the_real_frames_work() {
        let mut p = Proc {
            name: "t".into(), frames: VecDeque::new(), last: Instant::now(), chain: 0.0, off: None, off_at: 0.0,
            fg: FgTracker::default(), fg_kind: None, session: Session::new(), view: None, roll: Roll::new(),
            stut: Stutter::default(), diag: Diag::default(),
        };
        let fr = |kind: u8, disp: f32, cb: f32, gb: f32| {
            let n = f32::NAN;
            Frame { ms: disp, disp, kind, sim: n, lat: n, gpu_busy: gb, cpu_busy: cb, end: 0.0, pm: f64::NAN, anim: n, lat_src: 0, sync: 255, tear: 255, mode: 0 }
        };
        let mut t = 0.0;
        // frame generation x2: the game's frames work 6 ms, generated ones under 1
        for i in 0..60 {
            t += 0.007;
            let f = if i % 2 == 0 { fr(1, 7.0, 6.0, 6.0) } else { fr(2, 7.0, 0.8, 0.8) };
            stutter_check(&mut p, 777, &f, t);
        }
        // a 60 ms gap shown on a generated frame; the game's late frame follows
        t += 0.060;
        stutter_check(&mut p, 777, &fr(2, 60.0, 0.8, 0.8), t);
        assert!(take_stutters().iter().all(|e| e.pid != 777), "held until its frames are in");
        for f in [fr(1, 7.0, 55.0, 3.0), fr(2, 7.0, 0.8, 0.8), fr(1, 7.0, 6.0, 6.0), fr(2, 7.0, 0.8, 0.8)] {
            t += 0.007;
            stutter_check(&mut p, 777, &f, t);
        }
        let e: Vec<StutterEvent> = take_stutters().into_iter().filter(|e| e.pid == 777).collect();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].cpu_busy, 55.0);
        assert!(e[0].gpu_busy < 0.3 * e[0].ms, "GPU idle: {}", e[0].gpu_busy);
    }

    #[test]
    fn rolling_span() {
        SPAN.store(60, std::sync::atomic::Ordering::Relaxed);
        let mut r = Roll::new();
        // 120 s at 10 ms, then 60 s at 20 ms: the last minute is all 20 ms
        let mut t = 0.0;
        while t < 120.0 { r.add(t, 10.0); t += 0.01; }
        while t < 180.0 { r.add(t, 20.0); t += 0.02; }
        let avg = r.avg().unwrap();
        assert!((avg - 50.0).abs() < 0.5, "last minute average {avg}");
        assert!((r.hist.low(1.0, 100).unwrap() - 50.0).abs() < 0.5);
        // a reset keeps only what comes after it
        r.since = t;
        r.rebuild(60, t);
        assert_eq!(r.wn, 0);
        // a longer span reaches back into the 10 ms frames straight away
        r.since = 0.0;
        r.rebuild(120, t);
        let avg2 = r.avg().unwrap();
        assert!(avg2 > 50.0 && avg2 < 100.0, "two minutes mix {avg2}");
        // the running count matches a fresh one
        let (wn, tot) = (r.wn, r.total);
        r.rebuild(120, t);
        assert_eq!(wn, r.wn);
        assert!((tot - r.total).abs() < 1e-3);
        SPAN.store(0, std::sync::atomic::Ordering::Relaxed);
    }

    #[test]
    fn lows_both_ways() {
        // 990 frames at 5 ms, 10 at 20 ms: the slowest 1% (10 frames) are 20 ms either way
        let mut v: Vec<f32> = vec![5.0; 990];
        v.extend(vec![20.0; 10]);
        v.sort_by(|a, b| a.total_cmp(b));
        assert!((low_sorted_avg(&v, 1.0) - 50.0).abs() < 1e-4);
        assert!((low_sorted_pctl(&v, 1.0) - 50.0).abs() < 1e-4);
        // 1980 at 5 ms and 20 slow ones of 10 and 30 ms: the slowest 1% average
        // 20 ms (AVG 50), and the 20th slowest is 10 ms (PCTL 100)
        let mut w: Vec<f32> = vec![5.0; 1980];
        w.extend(vec![10.0; 10]);
        w.extend(vec![30.0; 10]);
        w.sort_by(|a, b| a.total_cmp(b));
        assert!((low_sorted_avg(&w, 1.0) - 50.0).abs() < 1e-4);
        assert!((low_sorted_pctl(&w, 1.0) - 100.0).abs() < 1e-4);
    }

    #[test]
    fn session_matches_exact_within_a_tenth_of_a_percent() {
        let mut h = Hist::new();
        let mut v = Vec::new();
        // 500 FPS with some hitches, and a 600 ms freeze (no 200 ms cap)
        for i in 0..20000u32 {
            let ms = 2.0 + (i % 7) as f32 * 0.013 + if i % 250 == 0 { 9.0 } else { 0.0 };
            h.add(ms);
            v.push(ms);
        }
        h.add(600.0);
        v.push(600.0);
        v.sort_by(|a, b| a.total_cmp(b));
        for pct in [1.0, 0.1] {
            let (ea, ep) = (low_sorted_avg(&v, pct) as f64, low_sorted_pctl(&v, pct) as f64);
            let (ha, hp) = (h.low_mean(pct, 1).unwrap(), h.low_pctl(pct, 1).unwrap());
            assert!((ha / ea - 1.0).abs() < 0.001, "avg {pct}: {ha} vs {ea}");
            assert!((hp / ep - 1.0).abs() < 0.001, "pctl {pct}: {hp} vs {ep}");
        }
        // the freeze alone is the 0.01% low: 1000 / 600
        assert!((h.low_mean(0.001, 1).unwrap() - 1000.0 / 600.0).abs() < 0.01);
        assert!((h.low_pctl(0.001, 1).unwrap() - 1000.0 / 600.0).abs() < 0.01);
    }

    #[test]
    fn k_is_shared() {
        assert_eq!(low_k(150, 1.0), 2);
        assert_eq!(low_k(10, 0.1), 1);
        assert_eq!(low_k(0, 1.0), 1);
    }
}
