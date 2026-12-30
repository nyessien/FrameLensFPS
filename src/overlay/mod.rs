// The overlay: a click-through, always on top window drawn with per-pixel
// transparency. Each section (Frame, GPU, CPU, System, SSD) is drawn in its
// own style: A glass pill, B list, C rings, D bars, E graph, F no panel.

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::alerts::Popup;
use crate::draw::{self, Canvas, Face, CENTRE, LEFT, RIGHT};
use crate::frames::{Graph, Stats};
use crate::sensors::{Hardware, Readings};
use crate::settings::{self, Settings, GROUPS, METRICS};
use crate::wide;

// one window for each spot on the screen (the PLACES grid): one panel uses
// the window of its spot; split, each spot with sections shows its own
static WINS: [AtomicUsize; 9] = [const { AtomicUsize::new(0) }; 9];
// the benchmark overlay's own window
static BENCH_WIN: AtomicUsize = AtomicUsize::new(0);
// the note beside the overlay saying why a stutter happened
static CAUSE_WIN: AtomicUsize = AtomicUsize::new(0);
/// The CPU thread panel's own window (its own spot, separate from the rest).
static THREADS_WIN: AtomicUsize = AtomicUsize::new(0);
static PACE_WIN: AtomicUsize = AtomicUsize::new(0);
const TIMER_ID: usize = 7;


const DIM: u32 = 0xB4BCC6;
const HEAD: u32 = 0x8C96A0;
const NA: u32 = 0x7C848C;
const AMBER: u32 = 0xFFB74D;
const RED: u32 = 0xFF5252;
const GOOD: u32 = 0x7EE787;
// colour-blind friendly stand-ins (Okabe and Ito's palette): blue, yellow, orange
const CB_GOOD: u32 = 0x56B4E9;
const CB_WARN: u32 = 0xF0E442;
const CB_CRIT: u32 = 0xF26B21;

thread_local! {
    /// Set while the overlay is drawn with colour-blind friendly colours.
    static CB_NOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Use my font for figures: themed readings and names in the overlay font.
    static MINE_NOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Green, amber and red swapped for colour-blind friendly ones when that's on.
fn cb(rgb: u32) -> u32 {
    if !CB_NOW.with(|c| c.get()) {
        return rgb;
    }
    match rgb {
        GOOD => CB_GOOD,
        AMBER => CB_WARN,
        RED => CB_CRIT,
        _ => rgb,
    }
}
/// Animation error, as a share of the frame time: green below, amber, red from
pub const ANIM_AMBER: f64 = 10.0;
pub const ANIM_RED: f64 = 25.0;
const PANEL: u32 = 0x0C1016;

fn hwnd() -> HWND {
    WINS[0].load(Ordering::Relaxed) as HWND
}
fn win(i: usize) -> HWND {
    WINS[i].load(Ordering::Relaxed) as HWND
}

/// A group's heading: the real GPU / CPU names (full, short or plain).
pub fn group_title(g: usize, st: &Settings) -> String {
    let t = group_name(g, st);
    // a tuned GPU or CPU: "OC" / "UV" after its name, when asked for
    if st.tune_tag && (g == 1 || g == 2) {
        let tag = crate::tuning::short(g);
        if !tag.is_empty() {
            return format!("{t} {tag}");
        }
    }
    t
}

fn group_name(g: usize, st: &Settings) -> String {
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let (short_gpu, short_cpu) = crate::sensors::names().clone();
    match (g, st.hw_names) {
        (1, 0) if !hw.gpu_full.is_empty() => hw.gpu_full,
        (1, 1) => short_gpu,
        (1, _) => "GPU".into(),
        (2, 0) if !hw.cpu_full.is_empty() => hw.cpu_full,
        (2, 1) => short_cpu,
        (2, _) => "CPU".into(),
        (3, _) => "System".into(),
        (4, _) => "Cooling".into(),
        (5, 0) if !hw.ssd_name.is_empty() => hw.ssd_name,
        (5, _) => "SSD".into(),
        _ => GROUPS[g].into(),
    }
}

// ---- brand colours for the hardware names ----------------------------------------
//
// The GPU and CPU names take their maker's colour. These markers stand for the
// name's colour (one off from the real colour, so a theme can tell a name from
// a figure); each comes with the true colour for the line under the name.
const B_NV: u32 = 0x76B901; // NVIDIA green
const B_RAD: u32 = 0xED1C25; // Radeon red
const B_RYZ: u32 = 0xF26523; // Ryzen orange
const B_INT: u32 = 0x3D8FD7; // Intel Blue, lifted to read on a dark panel
const B_ARC: u32 = 0x00C7FE; // Intel Energy Blue (Arc)

/// The brand marker for a section's hardware name, or HEAD when it has none.
fn brand_head(g: usize) -> u32 {
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let (short_gpu, short_cpu) = crate::sensors::names().clone();
    let has = |n: &str, w: &[&str]| { let n = n.to_lowercase(); w.iter().any(|x| n.contains(x)) };
    match g {
        1 => {
            let n = format!("{} {}", hw.gpu_full, short_gpu);
            if has(&n, &["nvidia", "geforce", "rtx", "gtx", "quadro"]) { B_NV }
            else if has(&n, &["radeon", "amd"]) { B_RAD }
            else if has(&n, &["arc", "intel"]) { B_ARC }
            else { HEAD }
        }
        2 => {
            let n = format!("{} {}", hw.cpu_full, short_cpu);
            if has(&n, &["ryzen", "amd", "threadripper", "epyc", "athlon"]) { B_RYZ }
            else if has(&n, &["intel", "core", "xeon", "pentium", "celeron"]) { B_INT }
            else { HEAD }
        }
        _ => HEAD,
    }
}

/// The true brand colour for the line under a name.
fn brand_line(m: u32) -> Option<u32> {
    match m {
        B_NV => Some(0x76B900),
        B_RAD => Some(0xED1C24),
        B_RYZ => Some(0xF26522),
        B_INT => Some(0x0068B5),
        B_ARC => Some(0x00C7FD),
        _ => None,
    }
}

/// The brand colour of a section's bar (GPU and CPU), for the settings window too.
pub fn brand_bar(g: usize) -> Option<u32> {
    brand_line(brand_head(g))
}

/// A hardware name at (x, y), `w` wide and `h` tall, with a bar in its maker's
/// colour in front. Returns how much the bar pushes the name along.
fn brand_name_ops(ops: &mut Vec<Op>, c: &Ctx, x: i32, y: i32, w: i32, h: i32, text: &str, px: i32, m: u32) -> i32 {
    match brand_line(m) {
        Some(l) => {
            let (_, th) = draw::measure(text, Face::OBold, px);
            let bw = c.px(8.0).max(3);
            let bh = (th as f64 * 1.05).round() as i32;
            ops.push(Op::Fill { x, y: y + (h - bh) / 2, w: bw, h: bh, rgb: l, a: 1.0 });
            let shift = bw + c.px(7.0);
            ops.push(text_op(x + shift, y, w, h, text, Face::OBold, px, HEAD, LEFT));
            shift
        }
        None => {
            ops.push(text_op(x, y, w, h, text, Face::OBold, px, HEAD, LEFT));
            0
        }
    }
}

// ---- what is shown ----------------------------------------------------------------

#[derive(Clone, Default)]
struct Snap {
    r: Readings,
    fs: Option<Stats>,
    status: String,
    game: String,
    pops: Vec<Popup>,
    levels: HashMap<String, u8>,
    hw: Hardware,
    at: Option<Instant>,
}

struct State {
    snap: Snap,
    hist: HashMap<&'static str, VecDeque<f32>>, // last 30 s, 4 samples a second
    last_sig: String,
    blur: [Option<bool>; 9],
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// The hottest GPU temperature right now and which it is: on a tie hotspot
/// first, then memory, then core.
fn gpu_hottest(r: &crate::sensors::Readings) -> Option<(f64, &'static str)> {
    [(r.gpu_hot, "HOT"), (r.gpu_mem_t, "MEM"), (r.gpu_temp, "CORE")].into_iter()
        .filter_map(|(v, t)| v.filter(|x| x.is_finite() && *x > 0.0).map(|x| (x.round(), t)))
        .fold(None, |best: Option<(f64, &str)>, c| match best { Some(b) if b.0 >= c.0 => Some(b), _ => Some(c) })
}

fn num(key: &str, s: &Snap) -> Option<f64> {
    let r = &s.r;
    let fs = s.fs.as_ref();
    match key {
        "fps" => fs.map(|f| f.fps),
        "ft" => fs.map(|f| f.ft),
        // the last 30 seconds, or the whole session when chosen
        // (since RESET FIGURES, when pressed)
        "avg" => fs.and_then(|f| if crate::settings::ses_of("avg") { f.shown_avg } else { f.avg }),
        "low1" => fs.and_then(|f| if crate::settings::ses_of("low1") { f.shown_low1 } else { f.low1 }),
        "low01" => fs.and_then(|f| if crate::settings::ses_of("low01") { f.shown_low01 } else { f.low01 }),
        "lat" => fs.and_then(|f| f.lat),
        "gpu" => r.gpu_util,
        "gpu_t" => r.gpu_temp,
        "gpu_hot" => r.gpu_hot,
        "gpu_mem" => r.gpu_mem_t,
        "gpu_hi" => gpu_hottest(r).map(|x| x.0),
        "vram" => r.vram_used,
        "gpu_pwr" => r.gpu_power,
        "cpu" => r.cpu_util,
        "cpu_t" => r.cpu_temp,
        "cpu_pwr" => r.cpu_power,
        "ram" => r.ram_used,
        "ssd_t" => r.ssd_temp,
        "ssd_r" => r.ssd_read,
        "ssd_w" => r.ssd_write,
        "ssd_act" => r.ssd_act,
        "gpu_busy" => fs.and_then(|f| f.gpu_busy),
        "anim" => anim_figs(fs, &settings::get()).last().and_then(|f| f.0).map(f64::abs),
        "cpu_busy" => fs.and_then(|f| f.cpu_busy),
        "session" => fs.map(|f| f.session_s as f64),
        "threads" => (!r.threads.is_empty()).then(|| r.threads.len() as f64),
        "stutters" => fs.map(|f| f.stutters as f64).filter(|_| settings::get().stutter_mode > 0),
        "pin16" => r.pin_w,
        "pin16v" => r.pin_v,
        "gpu_clk" => r.gpu_clk,
        "mem_clk" => r.mem_clk,
        "gpu_fan" => r.gpu_fan,
        "cpu_max" => r.cpu_max,
        "cpu_clk" => r.cpu_clk.filter(|_| settings::get().clk_fast).or(r.cpu_clk_avg).or(r.cpu_clk),
        "sys_pwr" => r.sys_pwr,
        "battery" => r.battery,
        "ping" => r.ping,
        "jitter" => r.jitter,
        "loss" => r.loss,
        "ram_t" => r.ram_temp,
        "ram_rd" => r.ram_read,
        "ram_wr" => r.ram_write,
        "fan1" => r.fans[0],
        "fan2" => r.fans[1],
        "fan3" => r.fans[2],
        "fan4" => r.fans[3],
        "fan5" => r.fans[4],
        "fan6" => r.fans[5],
        "fan7" => r.fans[6],
        "fan8" => r.fans[7],
        "ssd_free" => r.free_gb,
        "bottleneck" => fs.and_then(|f| f.bottleneck.as_ref()).map(|_| 1.0),
        "limit" => r.limit.as_ref().map(|_| 1.0),
        "clock" => Some(1.0),
        "self" => crate::selfuse::now().map(|u| u.mb()),
        _ => None,
    }
}

/// The text of a reading (some combine two figures, some are words).
fn shown(key: &str, s: &Snap) -> String {
    shown_with(key, s, &settings::get())
}

fn shown_with(key: &str, s: &Snap, st: &Settings) -> String {
    // on one line (the Glass pill style, side by side): the thread bars take
    // the value's place, drawn by thread_bars
    if key == "cpu" && st.cpu_threads {
        let n = crate::sensors::thread_loads().len();
        if n > 0 {
            return format!("{THREAD_MARK}{}", "0".repeat((n * 2 + 2) / 3));
        }
    }
    let r = &s.r;
    let fs = s.fs.as_ref();
    let pct = |u: Option<f64>, t: Option<f64>| match (u, t) {
        (Some(u), Some(t)) if t > 0.0 => format!(" {:.0}%", u / t * 100.0),
        _ => String::new(),
    };
    match key {
        // the hottest GPU temperature, with which one it is after it (see
        // draw: \x1e), always, so 86°C is never a guess
        "gpu_hi" => match gpu_hottest(r) {
            Some((v, t)) => format!("{:.0}{}\x1e{t}", crate::settings::temp(v), crate::settings::deg()),
            None => "--".into(),
        },
        // with frame generation, when chosen: what frame generation adds, in
        // front of the latency ("+24 ms | 46 ms"; see draw: \x1f)
        "lat" if st.fg_added || st.lat_tag => {
            let t = text_of(key, num(key, s));
            if t == "--" {
                return t;
            }
            let t = match fg_added(s) {
                Some((ms, _)) if st.fg_added => format!("+{ms:.0} ms\x1f{t}"),
                _ => t,
            };
            // what's lowering it, when chosen (see draw: \x1e): Reflex or XeLL
            // as seen in the frames, else Anti-Lag 2 from the game's settings
            let tag = if !st.lat_tag { None } else {
                fs.and_then(|f| match f.lat_src {
                    1 => Some("REFLEX"),
                    3 => Some("XELL"),
                    _ => crate::upmode::al2_on(&f.exe).then_some("AL2"),
                })
            };
            match tag { Some(g) => format!("{t}\x1e{g}"), None => t }
        }
        // with frame generation: the time each frame is shown, then the time
        // between the game's own (real) frames
        "ft" => match fs.and_then(|f| f.rendered.filter(|r| *r > 0.0).map(|r| (f.ft, 1000.0 / r))) {
            Some((shown, rend)) if shown > 0.0 => format!("{shown:.1} \u{b7} {rend:.1} ms"),
            _ => text_of(key, num(key, s)),
        },
        // over the whole session: a small SES after the figure (see draw: \x1e)
        "avg" | "low1" | "low01" => {
            let t = text_of(key, num(key, s));
            if t != "--" && crate::settings::ses_of(key) { format!("{t}\x1eSES") } else { t }
        }
        "bottleneck" => fs.and_then(|f| f.bottleneck.clone().map(|b| match cap_why(f) {
            Some(w) => format!("CAPPED \u{b7} {w}"),
            None => b,
        })).unwrap_or("--".into()),
        "limit" => r.limit.clone().unwrap_or("--".into()),
        "clock" => unsafe {
            let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
            format!("{:02}:{:02}", t.wHour, t.wMinute)
        },
        // drawn as a row of small moving bars, one per thread (see thread_bars);
        // the zeros only reserve the room they need
        "threads" => {
            let n = crate::sensors::thread_loads().len();
            if n == 0 { "--".into() } else { format!("{THREAD_MARK}{}", "0".repeat((n * 2 + 2) / 3)) }
        }
        "stutters" => match fs {
            Some(f) if st.stutter_mode > 0 => match f.stutter_ago {
                None => format!("{}", f.stutters),
                Some(a) if a < 2.0 => format!("{} \u{b7} just now", f.stutters),
                Some(a) if a < 60.0 => format!("{} \u{b7} {:.0} s ago", f.stutters, a.floor()),
                Some(a) if a < 3600.0 => format!("{} \u{b7} {:.0} m ago", f.stutters, (a / 60.0).floor()),
                Some(a) => format!("{} \u{b7} {:.0} h ago", f.stutters, (a / 3600.0).floor()),
            },
            _ => "--".into(),
        },
        "session" => fs.map(|f| {
            let m = f.session_s / 60;
            if m >= 60 { format!("{} h {:02} m", m / 60, m % 60) } else { format!("{m} m") }
        }).unwrap_or("--".into()),
        "vram" | "ram" => {
            let (u, t, gb, pc) = if key == "vram" { (r.vram_used, r.vram_total, st.vram_gb, st.vram_pct) }
                                 else { (r.ram_used, r.ram_total, st.ram_gb, st.ram_pct) };
            match u {
                Some(v) => {
                    let p = pct(u, t);
                    match (gb, pc && !p.is_empty()) {
                        (true, true) => format!("{v:.1} GB{p}"),
                        (false, true) => p.trim().to_string(),
                        _ => format!("{v:.1} GB"),
                    }
                }
                None => "--".into(),
            }
        }
        "pin16v" => r.pin_v.map(|v| format!("{v:.2} V")).unwrap_or("--".into()),
        "self" => match crate::selfuse::now() {
            Some(u) => match (st.self_mb, st.self_cpu) {
                (true, true) => format!("{:.0} MB {:.1}%", u.mb(), u.cpu_pct()),
                (false, true) => format!("{:.1}%", u.cpu_pct()),
                _ => format!("{:.0} MB", u.mb()),
            },
            None => "--".into(),
        },
        // the sign only when it's big enough to notice: + shown too soon, - too late
        // (plain signs: not every overlay font has arrows)
        "anim" => {
            let figs = anim_figs(fs, st);
            if figs.iter().all(|f| f.0.is_none()) {
                "--".into()
            } else {
                let one = |(a, p, signed): &(Option<f64>, Option<f64>, bool)| match a {
                    Some(a) => {
                        let big = *signed && p.map_or(false, |p| p >= ANIM_AMBER);
                        let sign = if !big { "" } else if *a > 0.0 { "+" } else { "-" };
                        format!("{sign}{:.1}", a.abs())
                    }
                    None => "--".into(),
                };
                format!("{} ms", figs.iter().map(one).collect::<Vec<_>>().join(" / "))
            }
        }
        // why the GPU clock is held back, in place of MHz (same width, so the
        // panel keeps its size): HOT too hot, PWR at its power limit (normal
        // under full load), LIM slowed by the card itself
        "gpu_clk" => match r.gpu_clk {
            Some(v) => {
                let why = if st.clk_why && r.gpu_util.map_or(true, |u| u >= 50.0) {
                    match r.limit.as_deref() { Some("TEMP") => Some("HOT"), Some("POWER") => Some("PWR"), Some("SLOWDOWN") => Some("LIM"), _ => None }
                } else { None };
                format!("{v:.0} {}", why.unwrap_or("MHz"))
            }
            None => "--".into(),
        },
        "cpu_clk" => match (r.cpu_clk.filter(|_| st.clk_fast), r.cpu_clk_avg.filter(|_| st.clk_avg)) {
            (Some(f), Some(a)) => format!("{f:.0} / {a:.0} MHz"),
            (Some(f), None) => format!("{f:.0} MHz"),
            (None, Some(a)) => format!("{a:.0} MHz"),
            _ => match r.cpu_clk.or(r.cpu_clk_avg) { Some(v) => format!("{v:.0} MHz"), None => "--".into() },
        },
        k => text_of(k, num(k, s)),
    }
}

/// The animation error figures to show, in order (ms, % of the game's frame
/// time, whether it carries a sign): AVERAGE (the usual size over the last
/// second) and / or REAL (the worst of the game's own frames, + too soon,
/// - too late).
fn anim_figs(fs: Option<&crate::frames::Stats>, st: &Settings) -> Vec<(Option<f64>, Option<f64>, bool)> {
    let Some(f) = fs else { return vec![(None, None, true)] };
    let mut v = Vec::new();
    if st.anim_avg {
        v.push((f.anim_avg, f.anim_avg_pct, false));
    }
    if st.anim_real || !st.anim_avg {
        v.push((f.anim, f.anim_pct, true));
    }
    v
}

/// Readings that only show when they have something to say: the network
/// ones while the game isn't online (if set so), the battery on a PC with
/// none. Keeps the overlay clean.
/// A reading's short name; the power cables say which kind the card has
/// ("16-pin V", "8-pin V").
/// The frame generation tag: whose it is when FrameLens can tell, and how
/// much ("DLSS FG 4×", "FSR FG 2×", "AFMF 2×"), else plain "FG 2×".
/// The frame generation multiplier in a text like "4×", "FG 2×" or "3x".
pub fn fg_mult(t: &str) -> Option<u32> {
    let i = t.find(['\u{d7}', 'x', 'X'])?;
    let d: String = t[..i].chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    d.parse::<u32>().ok().filter(|m| *m >= 2)
}

/// About how much latency frame generation adds: it holds back about one
/// real frame to make the frames in between, plus a little per generated
/// frame (1000 / real FPS, +2 ms at 2×, +3 at 3×, +4 at 4×).
pub fn fg_cost(real_fps: f64, mult: u32) -> Option<f64> {
    (real_fps > 1.0 && mult >= 2).then(|| 1000.0 / real_fps + mult as f64)
}

/// How much of the latency now comes from frame generation: (ms, measured).
/// Measured when this game has been played for ten minutes or more without
/// frame generation at about the same real frame rate (its latency then, from
/// History), and only when that gives a sensible answer; else estimated from
/// the real frame rate. Smoothed over a couple of seconds so it doesn't jump.
fn fg_added(s: &Snap) -> Option<(f64, bool)> {
    let f = s.fs.as_ref()?;
    let mult = fg_mult(f.fg.as_deref()?)?;
    let real = f.rendered.filter(|r| *r > 1.0)?;
    let est = fg_cost(real, mult)?;
    let lat = f.lat.filter(|l| *l > 0.0);
    let mut out = (lat.map_or(est, |l| est.min(l)), false);
    if let (Some(lat), Some(base)) = (lat, fg_off_latency(&f.exe, real)) {
        // a baseline from other scenes or settings can make the difference
        // tiny or huge: only a figure near what frame generation can add counts
        let d = lat - base;
        if d >= est * 0.5 && d <= est * 2.0 {
            out = (d, true);
        }
    }
    Some(smooth_fg(&f.exe, out))
}

/// The figure eased towards each new one (about two seconds), per game.
fn smooth_fg(exe: &str, v: (f64, bool)) -> (f64, bool) {
    static S: Mutex<Option<(String, f64, Instant)>> = Mutex::new(None);
    let mut g = S.lock().unwrap();
    let now = Instant::now();
    let out = match g.as_ref() {
        Some((e, prev, t)) if e == exe && t.elapsed() < Duration::from_secs(10) => {
            let dt = t.elapsed().as_secs_f64();
            let a = 1.0 - (-dt / 2.0).exp();
            prev + (v.0 - prev) * a
        }
        _ => v.0,
    };
    *g = Some((exe.to_string(), out, now));
    (out, v.1)
}

/// What frame generation adds to the latency now, for the Sensors tile.
/// Where the latency now comes from: 0 none, 1 Reflex, 2 PresentMon's
/// estimate, 3 Intel XeLL.
pub fn lat_src_now() -> u8 {
    let g = STATE.lock().unwrap();
    g.as_ref().and_then(|x| x.snap.fs.as_ref().map(|f| f.lat_src)).unwrap_or(0)
}

pub fn fg_added_now() -> Option<(f64, bool)> {
    let g = STATE.lock().unwrap();
    fg_added(&g.as_ref()?.snap)
}

/// This game's average latency with frame generation off, from History, from
/// minutes played at about the same real frame rate as now (within 15%), so a
/// different scene or settings don't decide it. Looked up every half minute
/// at most, or when the frame rate moves to another band.
fn fg_off_latency(exe: &str, real: f64) -> Option<f64> {
    static C: Mutex<Option<(String, i64, Instant, Option<f64>)>> = Mutex::new(None);
    let key = crate::history::key_of(exe);
    let band = (real / 5.0).round() as i64;
    let mut g = C.lock().unwrap();
    if let Some((k, b, t, v)) = g.as_ref() {
        if *k == key && *b == band && t.elapsed() < Duration::from_secs(30) {
            return *v;
        }
    }
    let (mut a, mut n) = (0.0f64, 0.0f64);
    for sess in crate::history::load(&key).iter() {
        for m in &sess.mins {
            let off = fg_mult(&m.fg).is_none();
            let fps = if m.real.is_finite() && m.real > 0.0 { m.real } else { m.shown } as f64;
            let near = fps > 0.0 && (fps / real - 1.0).abs() <= 0.15;
            if off && near && !m.whole() && m.lat.is_finite() && m.lat > 0.0 && m.secs > 0.0 {
                a += (m.lat * m.secs) as f64;
                n += m.secs as f64;
            }
        }
    }
    // at least ten minutes like that, so one odd session doesn't decide it
    let v = (n >= 600.0).then(|| a / n);
    *g = Some((key, band, Instant::now(), v));
    v
}

fn fg_text(f: &Stats) -> Option<String> {
    // frame generation only, as the frames show it (the upscaler mode from
    // settings files is no longer shown: too often wrong)
    let up: Option<String> = None;
    let Some(m) = f.fg.clone() else { return up };
    let n = f.fg_name.as_deref().unwrap_or("");
    let maker = if n.contains("DLSS") { "DLSS" } else if n.contains("FSR") { "FSR" } else if n.contains("XeSS") { "XeSS" } else { "" };
    let who = if !maker.is_empty() { format!("{maker} FG") } else if n.contains("Fluid Motion") { "AFMF".into() } else { "FG".into() };
    Some(match up {
        // the same maker: said once, "DLSS Q · FG 4×"
        Some(u) if !maker.is_empty() && u.starts_with(maker) => format!("{u} \u{b7} FG {m}"),
        Some(u) => format!("{u} \u{b7} {who} {m}"),
        None => format!("{who} {m}"),
    })
}

/// Whether V-Sync is really on for the game in front, and why the frame rate
/// is held. Best first: frames above the refresh rate (then it can't be on),
/// NVIDIA Control Panel forcing it, what the game asks Windows for on every
/// frame, the frames held at the refresh rate, and last the settings file.
#[derive(Clone, Default, Debug)]
pub struct SyncView {
    pub on: Option<bool>,
    pub why: String,         // "forced in NVIDIA Control Panel", ...
    pub cap: Option<String>, // "V-SYNC", "V-SYNC (DRIVER)", "REFLEX 171", "GAME LIMIT 120"
    pub gsync: bool,         // the Reflex point with V-Sync: G-Sync most likely on
}

/// What the V-Sync answer is worked out from.
#[derive(Clone, Default)]
pub struct SyncIn {
    pub hz: f64,
    pub fps: f64,
    pub pace: Option<f64>,
    pub flat: bool,
    pub held: bool,
    pub fg: bool,
    pub sync: Option<u8>,
    pub tear: Option<bool>,
    pub present: u8,
    pub drv: Option<crate::nvdrs::Drv>,
    pub file: Option<bool>,
    pub windowed: bool,
    pub limit: Option<f64>,
    pub rendered: Option<f64>,
}

pub fn sync_view(f: &Stats) -> SyncView {
    let u = crate::upmode::of(&f.exe, None, true);
    decide(&SyncIn {
        hz: crate::screen::hz() as f64,
        fps: f.fps,
        pace: f.pace,
        flat: f.flat,
        held: f.held,
        fg: f.rendered.is_some(),
        sync: f.sync,
        tear: f.tear,
        present: f.present,
        drv: crate::nvdrs::vsync_for(&f.exe),
        file: u.as_ref().and_then(|u| u.vsync),
        windowed: u.as_ref().and_then(|u| u.window) == Some("Windowed"),
        limit: u.as_ref().and_then(|u| match u.limit { Some(Some(l)) => Some(l), _ => None }),
        rendered: f.rendered,
    })
}

pub fn decide(i: &SyncIn) -> SyncView {
    use crate::frames::{near, reflex_point};
    use crate::nvdrs::Drv;
    let hz = i.hz;
    let fps = i.fps;
    let pace = i.pace.unwrap_or(fps);
    let reflex_pt = reflex_point(hz);
    // held there: an even pace at that rate, or (in gameplay, where the
    // game's pace wobbles) the average at that rate and never faster
    let at_hz = hz > 0.0 && ((i.flat && near(pace, hz)) || (i.held && near(fps, hz)));
    let at_reflex = hz > 0.0 && ((i.flat && near(pace, reflex_pt)) || (i.held && near(fps, reflex_pt)))
        && !near(pace, hz) && !near(fps, hz);
    let above = hz > 0.0 && fps > hz * 1.05 && !i.fg;
    let file = i.file;
    let mut v = SyncView::default();
    let (on, why): (Option<bool>, String) = if above {
        (Some(false), if file == Some(true) { "Off: the game ignores its setting here".into() } else { format!("Off: frames go above {hz:.0}") })
    } else if i.drv == Some(Drv::On) || i.drv == Some(Drv::Half) {
        (Some(true), "forced in NVIDIA Control Panel".into())
    } else if i.drv == Some(Drv::Off) {
        (Some(false), "forced off in NVIDIA Control Panel".into())
    } else if i.drv == Some(Drv::Fast) {
        (Some(false), "Fast Sync in NVIDIA Control Panel".into())
    } else if let Some(s) = i.sync {
        if s >= 1 {
            (Some(true), "the game asks for it".into())
        } else if (at_hz || at_reflex) && i.present == 2 {
            (Some(true), "synced by the Windows desktop (windowed)".into())
        } else if at_hz {
            (Some(true), "forced by the driver".into())
        } else if i.tear == Some(true) {
            (Some(false), "the game asks for it off, tearing allowed".into())
        } else {
            (Some(false), "the game asks for it off".into())
        }
    } else if let Some(fv) = file {
        (Some(fv), "the game's settings file".into())
    } else if at_hz {
        (Some(true), format!("frames held at {hz:.0}"))
    } else {
        (None, String::new())
    };
    v.on = on;
    v.why = why;
    // why the frame rate is held: the game's own limit first, then V-Sync
    let rates: Vec<f64> = std::iter::once(fps).chain(i.rendered).collect();
    if let Some(l) = i.limit.filter(|l| (i.flat || i.held) && rates.iter().any(|r| near(*r, *l)) && !(on == Some(true) && near(*l, hz))) {
        v.cap = Some(format!("LIMIT {l:.0}"));
    } else if at_reflex && on != Some(false) {
        v.cap = Some(format!("REFLEX {reflex_pt:.0}"));
        v.gsync = true;
    } else if at_hz && on == Some(true) && !i.windowed {
        // where it comes from (the driver, the game) is on the game page;
        // the overlay keeps it short so the panel keeps its size
        v.cap = Some("V-SYNC".into());
    } else if at_hz {
        v.cap = Some("REFRESH".into());
    }
    v
}

/// The bottleneck as the overlay shows it: a known cap wins over the timings,
/// which can't tell waiting for the screen from work.
pub fn bound_of(f: &Stats) -> Option<String> {
    let b = f.bottleneck.clone()?;
    if sync_view(f).cap.is_some() { Some("CAPPED".into()) } else { Some(b) }
}

fn cap_why(f: &Stats) -> Option<String> {
    sync_view(f).cap
}

/// Text that is the frame generation tag (for the styles that colour it).
fn is_fg_tag(s: &str) -> bool {
    s.starts_with("FG ") || s.contains(" FG ") || s.starts_with("AFMF ")
        || ["DLSS", "FSR", "XeSS", "TSR"].iter().any(|u| s == *u || s.starts_with(&format!("{u} ")))
}

/// Frame generation is on in the game in front (set with each reading): the
/// 1% and 0.1% lows are then of the frames shown, generated ones included,
/// and their labels say "shown" (History keeps the game's own frames).
pub static FG_NOW: AtomicBool = AtomicBool::new(false);

fn short_label(i: usize) -> String {
    match METRICS[i].key {
        "low1" | "low01" if FG_NOW.load(Ordering::Relaxed) => format!("{} shown", METRICS[i].short),
        "pin16v" => crate::sensors::cables().map_or(METRICS[i].short.to_string(), |c| format!("{} V", c.short)),
        // a fan: the name HWiNFO gives it
        _ => crate::settings::metric_short(i),
    }
}

fn idle_hidden(key: &str, s: &Snap, st: &Settings) -> bool {
    match key {
        "ping" | "jitter" | "loss" => st.ping_online && num(key, s).is_none(),
        "battery" => s.r.battery.is_none(),
        // a laptop or built-in graphics chip has no power cable to show
        "pin16v" => crate::sensors::no_cables(),
        _ => false,
    }
}

fn text_of(key: &str, v: Option<f64>) -> String {
    let Some(v) = v else { return "--".into() };
    match key {
        "fps" | "avg" | "low1" | "low01" => format!("{v:.0}"),
        "ft" => format!("{v:.1} ms"),
        "lat" => format!("{v:.0} ms"),
        "gpu" | "cpu" | "ssd_act" => format!("{v:.0}%"),
        "gpu_t" | "gpu_hot" | "gpu_mem" | "gpu_hi" | "cpu_t" | "ssd_t" | "ram_t" => format!("{:.0}{}", crate::settings::temp(v), crate::settings::deg()),
        "ram_rd" | "ram_wr" => format!("{v:.1} {}", crate::sensors::ram_bw_unit()),
        "vram" | "ram" => format!("{v:.1} GB"),
        "gpu_pwr" | "cpu_pwr" | "pin16" => format!("{v:.0} W"),
        "ssd_r" | "ssd_w" => if v >= 1000.0 { format!("{:.1} GB/s", v / 1024.0) } else { format!("{v:.0} MB/s") },
        "gpu_busy" | "cpu_busy" | "anim" => format!("{v:.1} ms"),
        "gpu_clk" | "mem_clk" | "cpu_clk" => format!("{v:.0} MHz"),
        "gpu_fan" | "cpu_max" => format!("{v:.0}%"),
        "sys_pwr" => format!("{v:.0} W"),
        "ping" | "jitter" => format!("{v:.0} ms"),
        "loss" => format!("{v:.0}%"),
        "battery" => format!("{v:.0}%{}", crate::sensors::battery_extra()),
        "fan1" | "fan2" | "fan3" | "fan4" | "fan5" | "fan6" | "fan7" | "fan8" => format!("{v:.0} RPM"),
        "ssd_free" => format!("{v:.0} GB"),
        _ => format!("{v:.0}"),
    }
}

/// The widest figure a reading can show, for the Sensors tiles.
pub fn widest_now(i: usize) -> &'static str {
    widest_of(i, &settings::get())
}

/// The widest text a reading can show in its current format (so the panel
/// keeps its size as numbers change, with no room kept for parts turned off).
fn widest_of(i: usize, st: &Settings) -> &'static str {
    match (METRICS[i].key, st) {
        ("cpu_clk", st) if st.clk_fast && st.clk_avg => "0000 / 0000 MHz",
        ("anim", st) if st.anim_real && st.anim_avg => "0.0 / +00.0 ms",
        ("self", st) => match (st.self_mb, st.self_cpu) {
            (true, true) => "000 MB 0.0%",
            (false, true) => "0.0%",
            _ => "000 MB",
        },
        ("vram" | "ram", st) => {
            let (gb, pc) = if METRICS[i].key == "vram" { (st.vram_gb, st.vram_pct) } else { (st.ram_gb, st.ram_pct) };
            match (gb, pc) {
                (true, true) => "00.0 GB 100%",
                (false, true) => "100%",
                _ => "00.0 GB",
            }
        }
        ("ft", _) if fg_on() => "00.0 \u{b7} 00.0 ms",
        _ => METRICS[i].widest,
    }
}

/// Frame generation is on in the game in front (its own frame rate is known).
fn fg_on() -> bool {
    FG_NOW.load(Ordering::Relaxed)
}

/// Room for a value: its widest form, or the figure itself if that is wider.
fn slot_w(i: usize, text: &str, face: Face, px: i32, st: &Settings) -> i32 {
    // the bottleneck takes just the room of what it says now, so the panel
    // hugs it (no gap beside a short reason, no wait to shrink back)
    if METRICS[i].key == "bottleneck" {
        return draw::measure(text, face, px).0;
    }
    // session time, stutters and animation error: only as wide as the longest
    // they've shown (held, so they never jump back), not the longest they
    // could ever be, which left a wide empty gap after a short figure
    if matches!(METRICS[i].key, "session" | "stutters" | "anim") {
        return fig_w(METRICS[i].key, text, face, px);
    }
    // the widest this figure usually gets (measured as drawn, so superscript
    // units make it snug), wider only for an unusually long figure, and then
    // held like every figure (see fig_w)
    // the latency with what frame generation adds in front: room for +100 | 100
    let fg_room = if text.contains('\x1f') { draw::measure("+100 ms\x1f100 ms", face, px).0 } else { 0 };
    draw::measure(widest_of(i, st), face, px).0.max(fig_w(METRICS[i].key, text, face, px)).max(fg_room)
}

/// A figure's shape: every digit as 0, and a lone digit as two, so 6.9 ms
/// takes the room of 12.0 ms and 7% the room of 70%.
fn digit_shape(s: &str) -> String {
    let ch: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 2);
    let mut i = 0;
    while i < ch.len() {
        if ch[i].is_ascii_digit() {
            let start = i;
            while i < ch.len() && ch[i].is_ascii_digit() {
                i += 1;
            }
            let after_point = start > 0 && ch[start - 1] == '.';
            let n = i - start;
            for _ in 0..if n == 1 && !after_point { 2 } else { n } {
                out.push('0');
            }
        } else {
            out.push(ch[i]);
            i += 1;
        }
    }
    out
}

/// How long a box keeps its room after a figure gets narrower: just enough
/// that a value flicking across a digit boundary doesn't make it twitch.
const SHRINK_AFTER: Duration = Duration::from_millis(500);

thread_local! {
    /// Room held for each figure: (width, narrower since).
    static FIG_HELD: std::cell::RefCell<HashMap<(String, i32, u32), (i32, Option<Instant>)>> = std::cell::RefCell::new(HashMap::new());
    static FIG_EDITS: std::cell::Cell<u32> = std::cell::Cell::new(0);
    /// The section being drawn: each keeps its own room, so the GPU's "Util"
    /// never takes the room of the CPU's "Util" (and its thread bars)
    static FIG_G: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
}

/// The room a changing figure takes, so the overlay doesn't twitch as digits
/// come and go: measured by its shape (every digit as the widest digit, a lone
/// digit as two), growing at once when it truly needs more room (100 to 1000
/// FPS) and shrinking half a second after it gets narrower (only a figure
/// losing a digit gets narrower, so the box follows at once without
/// flickering when a value sits on a boundary, like 99 and 100). `key`
/// names the figure (a reading, a label), so each holds its own room.
fn fig_w(key: &str, text: &str, face: Face, px: i32) -> i32 {
    // the bottleneck hugs what it says now: no room kept for a longer reason
    if key.eq_ignore_ascii_case("bottleneck") || ["CAPPED", "CPU BOUND", "GPU BOUND"].iter().any(|b| text.starts_with(b)) {
        return draw::measure(text, face, px).0;
    }
    let shape = digit_shape(text);
    let w = draw::measure(&shape, face, px).0
        .max(draw::measure(&shape.replace('0', "8"), face, px).0)
        .max(draw::measure(text, face, px).0);
    FIG_HELD.with(|m| {
        let mut m = m.borrow_mut();
        // a setting changed (a reading switched between % and thread bars,
        // GB and %...): every figure takes the room it needs now
        let edits = crate::settings::EDITS.load(std::sync::atomic::Ordering::Relaxed);
        if m.len() > 400 || FIG_EDITS.with(|c| c.replace(edits)) != edits {
            m.clear();
        }
        let g = FIG_G.with(|c| c.get());
        let e = m.entry((format!("{g}/{key}"), px, draw::measure_tag())).or_insert((w, None));
        if w >= e.0 {
            *e = (w, None);
        } else {
            match e.1 {
                Some(t) if t.elapsed() >= SHRINK_AFTER => *e = (w, None),
                Some(_) => {}
                None => e.1 = Some(Instant::now()),
            }
        }
        e.0
    })
}


/// How full a bar or ring is, 0..1.
fn frac_of(key: &str, v: Option<f64>, s: &Snap) -> f32 {
    let Some(v) = v else { return 0.0 };
    let hw = &s.hw;
    let f = match key {
        "fps" | "avg" | "low1" | "low01" => v / (hw.refresh_hz.max(60) as f64),
        "ft" => v / 33.3,
        "lat" => v / 100.0,
        "gpu" | "cpu" | "ssd_act" => v / 100.0,
        "gpu_t" | "cpu_t" => v / 100.0,
        "gpu_hot" | "gpu_mem" | "gpu_hi" => v / 110.0,
        "ssd_t" => v / hw.ssd_crit.unwrap_or(85.0),
        "vram" => v / s.r.vram_total.or(hw.gpu_vram_gb).unwrap_or(16.0),
        "ram" => v / s.r.ram_total.or(hw.ram_gb).unwrap_or(32.0),
        "gpu_pwr" => v / hw.gpu_power_limit.unwrap_or(360.0),
        "cpu_pwr" => v / 162.0,
        "ssd_r" | "ssd_w" => v / 7000.0,
        "anim" => anim_figs(s.fs.as_ref(), &settings::get()).last().and_then(|f| f.1).unwrap_or(0.0) / 50.0,
        "gpu_busy" | "cpu_busy" => {
            // against the time per frame the game makes
            let f = s.fs.as_ref();
            let ms = f.and_then(|f| f.rendered).map(|r| 1000.0 / r).or(f.map(|f| f.ft)).unwrap_or(16.7);
            v / ms
        }
        "pin16" => v / crate::sensors::cables().map_or(600.0, |c| c.rated),
        "pin16v" => (v - 11.0) / 1.5,
        "gpu_clk" => v / 3200.0,
        "mem_clk" => v / 16000.0,
        "cpu_clk" => v / 5500.0,
        "gpu_fan" | "cpu_max" => v / 100.0,
        "sys_pwr" => v / 850.0,
        "battery" => v / 100.0,
        "ping" => v / 200.0,
        "jitter" => v / 50.0,
        "loss" => v / 20.0,
        "ram_t" => v / 85.0,
        "ram_rd" | "ram_wr" => v / 100.0,
        "fan1" | "fan2" | "fan3" | "fan4" | "fan5" | "fan6" | "fan7" | "fan8" => v / 2200.0,
        "ssd_free" => v / s.r.disk_gb.unwrap_or(1000.0),
        "self" => v / 500.0,
        _ => 0.0,
    };
    f.clamp(0.0, 1.0) as f32
}

fn colour_of(key: &str, txt: &str, s: &Snap, st: &Settings) -> u32 {
    if txt == "--" {
        return NA;
    }
    match (key, txt) {
        ("limit", "POWER") | ("limit", "SLOWDOWN") => return AMBER,
        ("limit", "TEMP") => return RED,
        ("limit", _) => return 0x8C96A0,
        // ping in its own colours: good, so-so, bad
        ("gpu_clk", t) if t.ends_with(" HOT") => return RED,
        ("gpu_clk", t) if t.ends_with(" LIM") => return AMBER,
        ("ping", _) => {
            return match s.r.ping {
                Some(p) if p > 100.0 => RED,
                Some(p) if p >= 50.0 => AMBER,
                Some(_) => GOOD,
                None => NA,
            };
        }
        ("loss", _) => {
            return match s.r.loss {
                Some(l) if l >= 2.0 => RED,
                Some(l) if l > 0.0 => AMBER,
                Some(_) => GOOD,
                None => NA,
            };
        }
        ("bottleneck", "CPU BOUND") => return 0xCE93D8,
        ("bottleneck", v) if v.starts_with("CAPPED") => return 0x4FC3F7,
        ("anim", _) => {
            // always in its own colours: how big next to the frame time
            // both shown: the worse of the two
            let worst = anim_figs(s.fs.as_ref(), st).iter().filter_map(|f| f.1).fold(None, |m: Option<f64>, p| Some(m.map_or(p, |m| m.max(p))));
            return match worst {
                Some(p) if p >= ANIM_RED => RED,
                Some(p) if p >= ANIM_AMBER => AMBER,
                Some(_) => GOOD,
                None => NA,
            };
        }
        ("stutters", _) => {
            // red the moment it happens, amber for a minute after
            match s.fs.as_ref().and_then(|f| f.stutter_ago) {
                Some(a) if a < 2.0 => return RED,
                Some(a) if a < 60.0 => return AMBER,
                _ => {}
            }
        }
        _ => {}
    }
    if SECTOR_NOW.with(|c| c.get()) && s.levels.get(key).map_or(true, |&l| l == 0) {
        if let Some(c) = sector_colour(key, s) {
            return c;
        }
    }
    // a hidden sensor only shows while it is past a limit, so it always takes
    // the alert colour
    let hidden = !st.on[settings::metric(key)];
    if st.notify_colour || hidden {
        match s.levels.get(key) {
            Some(2) => return RED,
            Some(1) => return AMBER,
            _ => {}
        }
    }
    if st.hud_colours {
        st.accent()
    } else {
        METRICS[settings::metric(key)].colour
    }
}

// ---- layout ---------------------------------------------------------------------

enum Op {
    // the frame time graph panel's live part: drawn again every redraw
    FtgArea { x: i32, y: i32, w: i32, h: i32, compact: bool },
    // the CPU's thread bars: drawn live in a small window of their own
    // (boxed: the section's own row of boxed bars; else bars in a line's room)
    ThreadsArea { x: i32, y: i32, w: i32, h: i32, boxed: bool, align: u8 },
    Text { x: i32, y: i32, w: i32, h: i32, s: String, face: Face, px: i32, rgb: u32, align: u8 },
    Fill { x: i32, y: i32, w: i32, h: i32, rgb: u32, a: f32 },
    Line { pts: Vec<(f32, f32)>, width: f32, rgb: u32, a: f32 },
    Ring { cx: f32, cy: f32, r: f32, th: f32, frac: f32, rgb: u32 },
    Poly { pts: Vec<(f32, f32)>, rgb: u32, a: f32 },
    // a rounded rectangle (Mini cards' tiles)
    Round { x: i32, y: i32, w: i32, h: i32, r: f32, rgb: u32, a: f32 },
    // what follows sits left (3), in the middle (1) or right (2) of a row
    // whose packed width is the second number; 0 ends the group
}

/// A section: its size, what to draw, and how its panel looks.
struct Block {
    w: i32,
    h: i32,
    ops: Vec<Op>,
    panel: u8, // 0 none (style F), 1 panel, 2 pill
    edge: u32, // colour of the left edge (0 none)
    lvl: u8,   // the worst alert among its readings (themed styles)
    aux: (i32, i32), // Glass bubble: the bubble's size and the capsule's height
}

struct Ctx<'a> {
    k: f64,
    st: &'a Settings,
    s: &'a Snap,
    graph: Option<&'a Graph>,
    hist: &'a HashMap<&'static str, VecDeque<f32>>,
}

impl Ctx<'_> {
    fn px(&self, v: f64) -> i32 {
        (v * self.k).round() as i32
    }
}

fn text_op(x: i32, y: i32, w: i32, h: i32, s: &str, face: Face, px: i32, rgb: u32, align: u8) -> Op {
    Op::Text { x, y, w, h, s: s.to_string(), face, px, rgb, align }
}


/// One section in one style.
/// The panel behind a style: 0 none, 1 glass, 6 retro LCD, 7 light.
fn panel_of(style: i32) -> u8 {
    match style {
        5 | 8 => 0,
        6 => 6,
        7 => 7,
        _ => 1,
    }
}

/// A colour made dark enough to read on a light panel.
fn darken(rgb: u32, f: f32) -> u32 {
    let ch = |s: u32| ((((rgb >> s) & 0xFF) as f32 * f) as u32).min(255) << s;
    ch(16) | ch(8) | ch(0)
}

// ---- themed styles (J onwards) ------------------------------------------------------
//
// A themed style lays a section out like the List style (the glass styles in
// one line, compact like the Glass pill), then paints its own panel and swaps
// the fonts and colours. The frame time bar is left as it is.

const FIRST_THEME: i32 = 9;
const T_GLASS_BUBBLE: u8 = 8;
const T_STARSHIP: u8 = 9;
const T_GALAXY: u8 = 11;
const T_WHEEL: u8 = 13;
const T_SECTOR: u8 = 14;
const T_EINK: u8 = 15;
const T_SLATE: u8 = 16;
const T_ALINE: u8 = 17;
const T_MOON: u8 = 18;
const T_COMIC: u8 = 19;
const T_RALLY: u8 = 20;
const T_NIGHT: u8 = 21;
const T_LENS: u8 = 22;
const T_STAINED: u8 = 23;
const T_RAIN: u8 = 24;
const T_FORGE: u8 = 25;
const T_KENTE: u8 = 26;
const T_ADIRE: u8 = 27;
const T_BOGOLAN: u8 = 28;

/// A themed style's theme number (the style numbers skip removed themes).
pub fn theme_of_style(style: i32) -> Option<u8> {
    match style {
        9..=13 => Some((style - FIRST_THEME) as u8),
        15 => Some(T_GLASS_BUBBLE),
        16 => Some(T_STARSHIP),
        17 => Some(T_GALAXY),
        19 => Some(T_WHEEL),
        20 => Some(T_SECTOR),
        26 => Some(T_EINK),
        27 => Some(T_SLATE),
        28 => Some(T_ALINE),
        29 => Some(T_MOON),
        30 => Some(T_COMIC),
        31 => Some(T_RALLY),
        32 => Some(T_NIGHT),
        33 => Some(T_LENS),
        34 => Some(T_STAINED),
        35 => Some(T_RAIN),
        36 => Some(T_FORGE),
        37 => Some(T_KENTE),
        38 => Some(T_ADIRE),
        39 => Some(T_BOGOLAN),
        _ => None,
    }
}

/// Whether a section is drawn compact: Glass compact, or a style the Compact
/// button squeezes while it is on.
fn compact_of(st: &Settings, g: usize) -> bool {
    // the vertical layout is one combined panel: never compact
    if st.combined_now() {
        return false;
    }
    let style = st.style_of(g);
    // since 2.49 the horizontal layout is always the slim line (Glass pill is
    // a slim pill of its own)
    settings::compactable(style)
}
const TAG_GOLD: u32 = 0xFFD54F; // the FG tag's colour in the normal styles
const CHIP_INK: u32 = 0x07090C; // text on a chip (FG, bottleneck) in the List style
const CHIP_LIGHT: u32 = 0x07090D; // a themed chip's text, light
const CHIP_DARK: u32 = 0x07090E; // a themed chip's text, dark

fn is_glass(t: u8) -> bool {
    t == T_GLASS_BUBBLE
}

struct Theme {
    head: u8,      // font for section headings
    label: u8,     // font for names
    num: u8,       // font for the figures
    big: u8,       // font for the FPS
    label_rgb: u32,
    head_rgb: u32,
    num_rgb: u32,
    fps_rgb: u32,
    tag_bg: u32,   // 0: the tag is just coloured text
    tag_fg: u32,
    warn: u32,
    crit: u32,
    pad: f64,      // extra room around the section for the panel's decoration
    shadow: bool,  // a soft shadow under the text (see-through panels)
}

fn theme(t: u8) -> Theme {
    use draw::*;
    match t {
        // sci-fi
        0 => Theme { head: TF_SHARETECH, label: TF_SHARETECH, num: TF_ORBITRON, big: TF_ORBITRON, label_rgb: 0x7FD9E6, head_rgb: 0x3EF2FF, num_rgb: 0xE8FBFF,
                     fps_rgb: 0x3EF2FF, tag_bg: 0x3EF2FF, tag_fg: 0x07131A, warn: 0xFFB020, crit: 0xFF3B6B, pad: 5.0, shadow: false },
        // horror
        1 => Theme { head: TF_CREEPSTER, label: TF_ELITE, num: TF_ELITE, big: TF_ELITE, label_rgb: 0xB8AC94, head_rgb: 0xD9CBB0, num_rgb: 0xE9DFC9,
                     fps_rgb: 0xE9DFC9, tag_bg: 0x3B2F2A, tag_fg: 0xE9DFC9, warn: 0xFF8A3A, crit: 0xFF2A2A, pad: 6.0, shadow: false },
        // cartoon
        2 => Theme { head: TF_BANGERS, label: TF_FREDOKA, num: TF_FREDOKA, big: TF_FREDOKA, label_rgb: 0x14121F, head_rgb: 0x14121F, num_rgb: 0x14121F,
                     fps_rgb: 0x14121F, tag_bg: 0xFF5DA2, tag_fg: 0xFFFFFF, warn: 0xB34700, crit: 0xD7261E, pad: 7.0, shadow: false },
        // retro arcade
        3 => Theme { head: TF_PRESSSTART, label: TF_VT323, num: TF_VT323, big: TF_PRESSSTART, label_rgb: 0xCCCCCC, head_rgb: 0x00E5FF, num_rgb: 0xFFFFFF,
                     fps_rgb: 0xFFE600, tag_bg: 0x00E5FF, tag_fg: 0x000000, warn: 0xFF9F1C, crit: 0xFF2E4D, pad: 6.0, shadow: false },
        // military / tactical
        4 => Theme { head: TF_SHARETECH, label: TF_SHARETECH, num: TF_STENCIL, big: TF_STENCIL, label_rgb: 0x8FD97E, head_rgb: 0x9DFF8A, num_rgb: 0xE4FFDE,
                     fps_rgb: 0xE4FFDE, tag_bg: 0, tag_fg: 0x9DFF8A, warn: 0xFFB020, crit: 0xFF4A3A, pad: 6.0, shadow: false },
        // starship bridge console
        T_STARSHIP => Theme { head: TF_RAJDHANI, label: TF_RAJDHANI, num: TF_RAJDHANI, big: TF_RAJDHANI, label_rgb: 0xFFB347, head_rgb: 0xFFB347, num_rgb: 0xFFE2B0,
                     fps_rgb: 0xFFE2B0, tag_bg: 0xFFB347, tag_fg: 0x1A1208, warn: 0xFFD04D, crit: 0xFF4D4D, pad: 6.0, shadow: false },
        // galaxy
        T_GALAXY => Theme { head: TF_AUDIOWIDE, label: TF_MANROPE, num: TF_AUDIOWIDE, big: TF_AUDIOWIDE, label_rgb: 0xC9B6FF, head_rgb: 0xC9B6FF, num_rgb: 0xEDE6FF,
                     fps_rgb: 0xFFFFFF, tag_bg: 0xB48CFF, tag_fg: 0x0B0420, warn: 0xFFC86B, crit: 0xFF7AB6, pad: 6.0, shadow: false },
        // racing: steering wheel dash
        T_WHEEL => Theme { head: TF_SHARETECH, label: TF_SHARETECH, num: TF_ORBITRON, big: TF_ORBITRON, label_rgb: 0x8A939C, head_rgb: 0xC6F432, num_rgb: 0xE6EDF3,
                     fps_rgb: 0xC6F432, tag_bg: 0xC6F432, tag_fg: 0x0B0F14, warn: 0xFFB74D, crit: 0xFF5252, pad: 6.0, shadow: false },
        // racing: sector colours (live timing)
        T_SECTOR => Theme { head: TF_RAJDHANI, label: TF_RAJDHANI, num: TF_RAJDHANI, big: TF_RAJDHANI, label_rgb: 0xA7ADB8, head_rgb: 0xFFFFFF, num_rgb: 0xFFFFFF,
                     fps_rgb: 0xFFFFFF, tag_bg: 0xFFFFFF, tag_fg: 0x15151E, warn: 0xFFB020, crit: 0xFF3B3B, pad: 6.0, shadow: false },
        // e-ink: a calm off-white panel like an e-reader, a serif FPS and thin rules
        T_EINK => Theme { head: TF_EINK_BOLD, label: TF_EINK_SEMI, num: TF_EINK_BOLD, big: TF_SERIF, label_rgb: 0x34332F, head_rgb: 0x1D1D1B, num_rgb: 0x1D1D1B,
                     fps_rgb: 0x1D1D1B, tag_bg: 0x1D1D1B, tag_fg: 0xE9E7DF, warn: 0x9A5600, crit: 0xB3261E, pad: 7.0, shadow: false },
        // slate card: a calm charcoal card with an accent line on top
        T_SLATE => Theme { head: TF_MANROPE, label: TF_MANROPE, num: TF_RAJDHANI, big: TF_RAJDHANI, label_rgb: 0x93A1AE, head_rgb: 0x8AA0B4,
                     num_rgb: 0xE8EDF2, fps_rgb: 0xFFFFFF, tag_bg: 0x2B333C, tag_fg: 0xFFD54F, warn: 0xFFB74D, crit: 0xFF5A5A, pad: 6.0, shadow: false },
        // accent line: one accent line and a shadow fading to the right
        T_ALINE => Theme { head: TF_MANROPE, label: TF_MANROPE, num: TF_RAJDHANI, big: TF_RAJDHANI, label_rgb: 0xC9D3DC, head_rgb: 0x9CC4E4,
                     num_rgb: 0xFFFFFF, fps_rgb: 0xFFFFFF, tag_bg: 0, tag_fg: 0xFFD54F, warn: 0xFFB74D, crit: 0xFF6B6B, pad: 5.0, shadow: true },
        // moonbase: lunar grey panels, a small moon, thin widely spaced type
        T_MOON => Theme { head: TF_SHARETECH, label: TF_MANROPE, num: TF_SHARETECH, big: TF_MANROPE, label_rgb: 0xA5A7A2, head_rgb: 0xC9CBC4,
                     num_rgb: 0xF1F1EC, fps_rgb: 0xF7F7F2, tag_bg: 0x5A5D62, tag_fg: 0xF1F1EC, warn: 0xF2C14E, crit: 0xFF6E5E, pad: 7.0, shadow: false },
        // comic: a comic book panel, halftone dots, black caption headings
        T_COMIC => Theme { head: TF_BANGERS, label: TF_FREDOKA, num: TF_FREDOKA, big: TF_BANGERS, label_rgb: 0x333333, head_rgb: 0xFFFFFF,
                     num_rgb: 0x111111, fps_rgb: 0xE8202A, tag_bg: 0x111111, tag_fg: 0xFFD93B, warn: 0xD35400, crit: 0xC0141C, pad: 9.0, shadow: false },
        // rally: a white livery with blue and orange stripes
        T_RALLY => Theme { head: TF_RAJDHANI, label: TF_MANROPE, num: TF_RAJDHANI, big: TF_BANGERS, label_rgb: 0x6B6660, head_rgb: 0xE65F00,
                     num_rgb: 0x1B1B1B, fps_rgb: 0x0D47A1, tag_bg: 0x0D47A1, tag_fg: 0xFFFFFF, warn: 0xC25400, crit: 0xC62828, pad: 8.0, shadow: false },
        // night endurance: black, a glowing headlight and a yellow stripe
        T_NIGHT => Theme { head: TF_RAJDHANI, label: TF_MANROPE, num: TF_RAJDHANI, big: TF_AUDIOWIDE, label_rgb: 0x8A93A4, head_rgb: 0x9AA3B4,
                     num_rgb: 0xEEF1F6, fps_rgb: 0xFFE24A, tag_bg: 0xFFE24A, tag_fg: 0x07080C, warn: 0xFFB74D, crit: 0xFF5A5A, pad: 7.0, shadow: false },
        // lens: each section its own thick drop of glass
        T_LENS => Theme { head: TF_MANROPE, label: TF_MANROPE, num: TF_MANROPE, big: TF_MANROPE, label_rgb: 0xE6EEF5, head_rgb: 0xFFFFFF, num_rgb: 0xFFFFFF,
                     fps_rgb: 0xFFFFFF, tag_bg: 0xE8ECF4, tag_fg: 0x0E1116, warn: 0xFFC24D, crit: 0xFF5A7A, pad: 7.0, shadow: true },
        // stained glass: a coloured pane per section in dark lead
        T_STAINED => Theme { head: TF_RAJDHANI, label: TF_MANROPE, num: TF_RAJDHANI, big: TF_RAJDHANI, label_rgb: 0xF2E6D8, head_rgb: 0xFFF4D0,
                     num_rgb: 0xFFFFFF, fps_rgb: 0xFFF4D0, tag_bg: 0x141414, tag_fg: 0xFFF4D0, warn: 0xFFD54F, crit: 0xFF9E9E, pad: 8.0, shadow: true },
        // rain: cool clear glass with drops and streaks running down
        T_RAIN => Theme { head: TF_MANROPE, label: TF_MANROPE, num: TF_MANROPE, big: TF_MANROPE, label_rgb: 0xB8C7D6, head_rgb: 0xD6E4F2, num_rgb: 0xEEF4FA,
                     fps_rgb: 0xFFFFFF, tag_bg: 0x9FD0FF, tag_fg: 0x0B1620, warn: 0xFFC24D, crit: 0xFF6B7A, pad: 6.0, shadow: true },
        // forgeplate: worn bronze plate, brass rivets, stencil headings, amber figures
        T_FORGE => Theme { head: TF_STENCIL, label: TF_RAJDHANI, num: TF_RAJDHANI, big: TF_STENCIL, label_rgb: 0xD9CBB2, head_rgb: 0xE3C48E,
                     num_rgb: 0xF2E6D0, fps_rgb: 0xF0B04A, tag_bg: 0xF0B04A, tag_fg: 0x1A120B, warn: 0xFFC857, crit: 0xFF7A3A, pad: 8.0, shadow: false },
        // kente (Ghana): woven gold, green, red and black strips along the edge
        T_KENTE => Theme { head: TF_RAJDHANI, label: TF_MANROPE, num: TF_RAJDHANI, big: TF_RAJDHANI, label_rgb: 0xD9CCB0, head_rgb: 0xE8B21E,
                     num_rgb: 0xF6EEDC, fps_rgb: 0xE8B21E, tag_bg: 0xE8B21E, tag_fg: 0x15110A, warn: 0xFFC857, crit: 0xFF6A5A, pad: 10.0, shadow: false },
        // adire (Nigeria): indigo with pale resist-dye rings and zigzags
        T_ADIRE => Theme { head: TF_RAJDHANI, label: TF_MANROPE, num: TF_RAJDHANI, big: TF_RAJDHANI, label_rgb: 0xB8C6E0, head_rgb: 0xC9D6EC,
                     num_rgb: 0xEEF2FA, fps_rgb: 0xFFFFFF, tag_bg: 0xC9D6EC, tag_fg: 0x121B2F, warn: 0xF2C879, crit: 0xF49A8C, pad: 10.0, shadow: false },
        // bogolan (Mali): mud brown with painted cream marks
        T_BOGOLAN => Theme { head: TF_RAJDHANI, label: TF_MANROPE, num: TF_RAJDHANI, big: TF_RAJDHANI, label_rgb: 0xCDBB9C, head_rgb: 0xE0A35A,
                     num_rgb: 0xF1E6D0, fps_rgb: 0xE9DCC3, tag_bg: 0xE0A35A, tag_fg: 0x2A1A10, warn: 0xF0B860, crit: 0xEF7D5E, pad: 10.0, shadow: false },
        // liquid glass, clear (also compact and bubble)
        _ => Theme { head: TF_MANROPE, label: TF_MANROPE, num: TF_MANROPE, big: TF_MANROPE, label_rgb: 0xE4E9F2, head_rgb: 0xFFFFFF, num_rgb: 0xFFFFFF,
                     fps_rgb: 0xFFFFFF, tag_bg: 0xE8ECF4, tag_fg: 0x0E1116, warn: 0xFFC24D, crit: 0xFF5A7A, pad: 5.0, shadow: true },
    }
}


/// Measure text in a themed style's own fonts while `f` lays it out.
fn measuring_as<R>(t: Option<u8>, k: f64, f: impl FnOnce() -> R) -> R {
    let m = t.map(|t| {
        let th = theme(t);
        draw::MeasureAs { head: th.head, label: th.label, num: th.num, big: th.big, big_px: (24.0 * k).round() as i32, scale: theme_font_scale,
                          mine: MINE_NOW.with(|c| c.get()) }
    });
    draw::measure_as(m);
    let r = f();
    draw::measure_as(None);
    r
}



thread_local! {
    /// The overlay's scale, for telling the big FPS from the other figures.
    static THEME_K: std::cell::Cell<f64> = const { std::cell::Cell::new(1.0) };
}

fn shift_ops(ops: &mut [Op], dx: i32, dy: i32) {
    for op in ops.iter_mut() {
        match op {
            Op::FtgArea { x, y, .. } | Op::ThreadsArea { x, y, .. } | Op::Text { x, y, .. } | Op::Fill { x, y, .. } | Op::Round { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            Op::Line { pts, .. } | Op::Poly { pts, .. } => {
                for p in pts.iter_mut() {
                    p.0 += dx as f32;
                    p.1 += dy as f32;
                }
            }
            Op::Ring { cx, cy, .. } => {
                *cx += dx as f32;
                *cy += dy as f32;
            }
        }
    }
}



/// Mini cards' frame part in the vertical panel: a big FPS card (FG tag inside)
/// beside a grid of the other frame cards, on the side away from the screen's
/// edge (fps_pos 2: the cards on the left). FPS alone: the card in the middle.
fn cards_frame_vertical(c: &Ctx, fps: String, fps_rgb: u32, fg: Option<String>, small: Vec<(String, String, u32)>,
                        (lab_px, val_px, padx, pady, gap): (i32, i32, i32, i32, i32)) -> Block {
    let st = c.st;
    let edge = c.px(10.0);
    let top = c.px(8.0);
    let alpha = 1.0;
    let tile_rgb = 0x1B232D;
    let lab_h = lab_px + c.px(3.0);
    let mut ops = Vec::new();
    // the small cards: each fits its own name and figure, three to a row
    let sizes: Vec<(i32, i32)> = small.iter().map(|(l, v, _)| {
        let lw = draw::measure(l, Face::OSemi, lab_px).0;
        let vw = fig_w(l, v, Face::OMono, val_px);
        (lw.max(vw) + 2 * padx, pady + lab_h + val_px + c.px(4.0) + pady)
    }).collect();
    let cols = 3.min(small.len().max(1));
    let mut grid_w = 0;
    let mut grid_h = 0;
    let mut spots = Vec::new();
    for (r, row) in sizes.chunks(cols).enumerate() {
        let mut x = 0;
        let row_h = row.iter().map(|s| s.1).max().unwrap_or(0);
        for (n, s) in row.iter().enumerate() {
            spots.push((x, grid_h, s.0, s.1, r * cols + n));
            x += s.0 + gap;
        }
        grid_w = grid_w.max(x - gap);
        grid_h += row_h + gap;
    }
    grid_h = (grid_h - gap).max(0);
    // the big card: the same FPS size as the other styles
    let fps_px = c.px(34.0 * st.fps_size as f64 / 100.0);
    let fps_w = fig_w("fps", &fps, Face::OMono, fps_px).max(draw::measure("000", Face::OMono, fps_px).0);
    let tag_px = c.px(10.0);
    let tag_w = fg.as_ref().map_or(0, |t| draw::measure(t, Face::OBold, tag_px).0 + c.px(10.0));
    let lab_w = draw::measure("FPS", Face::OSemi, lab_px).0;
    let big_w = fps_w.max(tag_w).max(lab_w) + 2 * padx + c.px(6.0);
    let big_nat_h = pady + lab_h + fps_px + c.px(4.0) + if fg.is_some() { tag_px + c.px(10.0) } else { 0 } + pady;
    let big_h = big_nat_h.max(grid_h);
    // the width this part is asked to fill in the panel (to line up with the rest)
    let natural = edge * 2 + big_w + if small.is_empty() { 0 } else { gap * 2 + grid_w };
    BASE_W.with(|v| v.set(natural));
    let w = natural.max(COMB_W.with(|v| v.get()));
    let (bx, gx) = if small.is_empty() {
        ((w - big_w) / 2, 0)
    } else if st.fps_pos == 2 {
        (w - edge - big_w, edge)
    } else {
        (edge, w - edge - grid_w)
    };
    // the big card, its contents centred down it
    ops.push(Op::Round { x: bx, y: top, w: big_w, h: big_h, r: c.px(6.0) as f32, rgb: tile_rgb, a: alpha });
    let mut cy = top + (big_h - big_nat_h) / 2 + pady;
    ops.push(text_op(bx, cy, big_w, lab_px + c.px(2.0), "FPS", Face::OSemi, lab_px, DIM, CENTRE));
    cy += lab_h;
    ops.push(text_op(bx, cy, big_w, fps_px + c.px(4.0), &fps, Face::OMono, fps_px, fps_rgb, CENTRE));
    cy += fps_px + c.px(6.0);
    if let Some(t) = &fg {
        let tw = tag_w - c.px(10.0);
        let tx = bx + (big_w - tag_w) / 2;
        ops.push(Op::Fill { x: tx, y: cy, w: tag_w, h: tag_px + c.px(5.0), rgb: TAG_GOLD, a: 1.0 });
        ops.push(text_op(tx + c.px(5.0), cy, tw, tag_px + c.px(5.0), t, Face::OBold, tag_px, CHIP_INK, LEFT));
    }
    // the small cards
    for (x, y, tw, th, i) in spots {
        let (l, v, cl) = &small[i];
        let (x, y) = (gx + x, top + y);
        ops.push(Op::Round { x, y, w: tw, h: th, r: c.px(6.0) as f32, rgb: tile_rgb, a: alpha });
        if *cl == RED || *cl == AMBER {
            ops.push(Op::Fill { x: x + c.px(6.0), y: y + th - c.px(2.0), w: tw - c.px(12.0), h: c.px(2.0), rgb: *cl, a: 1.0 });
        }
        ops.push(text_op(x + padx, y + pady, tw - 2 * padx, lab_px + c.px(2.0), l, Face::OSemi, lab_px, DIM, LEFT));
        ops.push(text_op(x + padx, y + pady + lab_h, tw - 2 * padx, val_px + c.px(4.0), v, Face::OMono, val_px, *cl, LEFT));
    }
    let lvl = small.iter().map(|(_, _, cl)| if *cl == RED { 2 } else if *cl == AMBER { 1 } else { 0 }).max().unwrap_or(0);
    Block { w, h: top + big_h + c.px(8.0), ops, panel: 0, edge: 0, lvl, aux: (0, 0) }
}

/// How many of `n` shift lights are lit: the GPU's load (the FPS against the
/// refresh rate when there's no GPU reading).
fn lights_lit(c: &Ctx, n: usize) -> usize {
    let f = match c.s.r.gpu_util {
        Some(u) => (u / 100.0) as f32,
        None => frac_of("fps", num("fps", c.s), c.s),
    };
    ((f.clamp(0.0, 1.0) * n as f32).round() as usize).min(n)
}

fn light_rgb(i: usize, n: usize) -> u32 {
    let f = i as f32 / n as f32;
    if f < 0.4 { 0x7EE787 } else if f < 0.7 { 0xFFB74D } else { 0xFF5252 }
}

/// A row of round shift lights from (x, y), each `d` across.
fn lights_ops(ops: &mut Vec<Op>, x: f32, y: f32, d: f32, gap: f32, n: usize, lit: usize) {
    for i in 0..n {
        let cx = x + d / 2.0 + i as f32 * (d + gap);
        ops.push(Op::Ring { cx, cy: y + d / 2.0, r: d / 4.0, th: d / 2.0, frac: if i < lit { 1.0 } else { 0.0 }, rgb: light_rgb(i, n) });
    }
}

/// Compact steering wheel: five shift lights.
fn mini_lights(c: &Ctx, h: i32) -> (i32, Vec<Op>) {
    let d = (h as f32 * 0.34).max(5.0);
    let gap = (d * 0.35).max(2.0);
    let n = 5;
    let mut ops = Vec::new();
    lights_ops(&mut ops, 0.0, (h as f32 - d) / 2.0, d, gap, n, lights_lit(c, n));
    (((d + gap) * n as f32 - gap).ceil() as i32, ops)
}

/// Steering wheel's frame section: shift lights over a big FPS, the other frame figures beside it.
fn wheel_block(c: &Ctx, items: &[usize], horizontal: bool) -> Block {
    let st = c.st;
    let s = c.s;
    let fs = s.fs.as_ref();
    let scale = (st.fps_size as f64 / 100.0).clamp(0.85, 3.0);
    let n = 10;
    let ld = c.px(9.0 * scale) as f32;
    let lg = (ld * 0.4).max(2.0);
    let w = ((ld + lg) * n as f32 - lg).ceil() as i32;
    let mut ops = Vec::new();
    lights_ops(&mut ops, 0.0, 0.0, ld, lg, n, lights_lit(c, n));
    let fps = shown_with("fps", s, st);
    let top = ld as i32 + c.px(6.0);
    let big = c.px(40.0 * scale);
    ops.push(text_op(0, top, w, big, &fps, Face::OMono, (big as f64 * 0.95) as i32, colour_of("fps", &fps, s, st), CENTRE));
    let small = c.px(10.0 * scale.min(1.4));
    let tag = if st.fg_tag { fs.and_then(fg_text) } else { None };
    let ty = top + big + c.px(2.0);
    match &tag {
        Some(t) => ops.push(text_op(0, ty, w, small + c.px(4.0), t, Face::OBold, small, TAG_GOLD, CENTRE)),
        None => ops.push(text_op(0, ty, w, small + c.px(4.0), "FPS", Face::OSemi, small, HEAD, CENTRE)),
    }
    beside(c, ops, w, ty + small + c.px(4.0), items, horizontal)
}

/// A gauge (`lw` by `lh`) with the frame section's other figures in a column beside it.
fn beside(c: &Ctx, mut ops: Vec<Op>, lw: i32, lh: i32, items: &[usize], horizontal: bool) -> Block {
    let rest: Vec<usize> = items.iter().cloned().filter(|&i| METRICS[i].key != "fps").collect();
    let cap = (!rest.is_empty()).then(|| section_base(c, 0, &rest, horizontal));
    let gap = c.px(10.0);
    let hh = lh.max(cap.as_ref().map_or(0, |b| b.h));
    shift_ops(&mut ops, 0, (hh - lh) / 2);
    let mut w = lw;
    if let Some(mut cb) = cap {
        shift_ops(&mut cb.ops, lw + gap, (hh - cb.h) / 2);
        ops.extend(cb.ops);
        w = lw + gap + cb.w;
    }
    Block { w, h: hh, ops, panel: 0, edge: 0, lvl: 0, aux: (0, 0) }
}

// ---- sector colours ---------------------------------------------------------------

const SEC_PURPLE: u32 = 0x7B2FF1; // markers colour_of hands the Sector colours style
const SEC_GREEN: u32 = 0x1FA347;
const SEC_YELLOW: u32 = 0xE5C51B;

thread_local! {
    /// Set while a Sector colours section is laid out.
    static SECTOR_NOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A marker's cell colour and the text colour on it.
fn sector_cell(rgb: u32) -> Option<(u32, u32)> {
    match rgb {
        SEC_PURPLE => Some((0x6B2BD9, 0xFFFFFF)),
        SEC_GREEN => Some((0x15893C, 0xFFFFFF)),
        SEC_YELLOW => Some((0xD9B310, 0x15151E)),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct SecRec {
    best: f64,
    sum: f64,
    n: u32,
    at: Instant,
}

/// Purple: as good as the best this session; green: better than the session's
/// average; yellow: worse. Only for readings where higher or lower is plainly better.
fn sector_colour(key: &str, s: &Snap) -> Option<u32> {
    static SEC: Mutex<Option<(String, u64, HashMap<String, SecRec>)>> = Mutex::new(None);
    let dir = match key {
        "fps" | "avg" | "low1" | "low01" => 1.0,
        "ft" | "lat" | "gpu_t" | "cpu_t" | "gpu_hot" | "gpu_mem" | "gpu_hi" | "ssd_t" => -1.0,
        _ => return None,
    };
    let v = num(key, s)?;
    if !v.is_finite() || v <= 0.0 {
        return None;
    }
    let (exe, ses) = s.fs.as_ref().map_or((String::new(), 0), |f| (f.exe.clone(), f.session_s));
    let mut g = SEC.lock().unwrap();
    // a new game or a new session starts afresh
    if g.as_ref().map_or(true, |(e, last, _)| *e != exe || ses < *last) {
        *g = Some((exe.clone(), ses, HashMap::new()));
    }
    let (_, last, map) = g.as_mut().unwrap();
    *last = ses;
    let r = map.entry(key.to_string()).or_insert(SecRec { best: v, sum: 0.0, n: 0, at: Instant::now() - Duration::from_secs(2) });
    if r.at.elapsed() >= Duration::from_secs(1) {
        r.sum += v;
        r.n += 1;
        r.at = Instant::now();
        if (v - r.best) * dir > 0.0 {
            r.best = v;
        }
    }
    if r.n < 5 {
        return None;
    }
    let avg = r.sum / r.n as f64;
    Some(if (v - r.best * (1.0 - 0.005 * dir)) * dir >= 0.0 { SEC_PURPLE } else if (v - avg) * dir > 0.0 { SEC_GREEN } else { SEC_YELLOW })
}

/// Glass bubble's frame section: the FPS in a round bubble, the other frame
/// figures in a capsule beside it.
fn bubble_block(c: &Ctx, items: &[usize], horizontal: bool, compact: bool) -> Block {
    let st = c.st;
    let s = c.s;
    let fs = s.fs.as_ref();
    let fps = shown_with("fps", s, st);
    if compact {
        // compact: a small bubble with just the FPS, a slim capsule beside it
        let rest: Vec<usize> = items.iter().cloned().filter(|&i| METRICS[i].key != "fps").collect();
        let cap = (!rest.is_empty()).then(|| section_base(c, 0, &rest, true));
        let d = c.px(40.0 * (st.fps_size as f64 / 100.0).clamp(0.85, 2.0)).max(cap.as_ref().map_or(0, |b| b.h + c.px(8.0)));
        let df = d as f64;
        let mut ops = vec![text_op(0, 0, d, d, &fps, Face::OMono, (df * 0.40) as i32, colour_of("fps", &fps, s, st), CENTRE)];
        let gap = c.px(6.0);
        let (mut w, mut cap_h) = (d, 0);
        // with frame generation and REAL ticked: "| 50" opens the capsule, in the
        // FPS's size and colour; the FG tag closes it (as the other compact styles)
        let real = if st.real_fps { fs.and_then(|f| f.rendered).map(|r| format!("{r:.0}")) } else { None };
        let tag = if st.fg_tag { fs.and_then(fg_text) } else { None };
        let cap = cap.or_else(|| (real.is_some() || tag.is_some()).then(|| Block { w: c.px(20.0), h: c.px(28.0), ops: Vec::new(),
                                                                              panel: 0, edge: 0, lvl: 0, aux: (0, 0) }));
        if let Some(mut cb) = cap {
            let pad = cb.ops.iter().filter_map(|o| match o { Op::Text { x, .. } => Some(*x), _ => None }).min().unwrap_or(c.px(10.0)).max(c.px(8.0));
            let fpx = (df * 0.40) as i32;
            let mut pre = Vec::new();
            let mut px_at = pad;
            if let Some(rv) = &real {
                let lw = c.px(1.5).max(1);
                pre.push(Op::Fill { x: px_at, y: cb.h / 2 - fpx * 2 / 5, w: lw, h: fpx * 4 / 5, rgb: HEAD, a: 0.7 });
                px_at += lw + c.px(7.0);
                let rw = draw::measure(&digit_shape(rv), Face::OMono, fpx).0;
                pre.push(text_op(px_at, 0, rw, cb.h, rv, Face::OMono, fpx, colour_of("fps", &fps, s, st), LEFT));
                px_at += rw + c.px(12.0);
            }
            let shift = px_at - pad;
            shift_ops(&mut cb.ops, shift, 0);
            cb.ops.extend(pre);
            cb.w += shift;
            if let Some(t) = &tag {
                let tpx = c.px(10.5);
                let tw = draw::measure(t, Face::OBold, tpx).0;
                let tx = cb.w - pad + c.px(16.0);
                cb.ops.push(text_op(tx, 0, tw, cb.h, t, Face::OBold, tpx, TAG_GOLD, LEFT));
                cb.w = tx + tw + pad;
            }
            shift_ops(&mut cb.ops, d + gap, (d - cb.h) / 2);
            ops.extend(cb.ops);
            w = d + gap + cb.w;
            cap_h = cb.h;
        }
        return Block { w, h: d, ops, panel: 0, edge: 0, lvl: 0, aux: (d, cap_h) };
    }
    let d = c.px(78.0 * (st.fps_size as f64 / 100.0).clamp(0.85, 3.0));
    let mut ops = Vec::new();
    let df = d as f64;
    ops.push(text_op(0, (df * 0.14) as i32, d, (df * 0.46) as i32, &fps, Face::OMono, (df * 0.36) as i32,
                     colour_of("fps", &fps, s, st), CENTRE));
    let tag = if st.fg_tag { fs.and_then(fg_text) } else { None };
    // stacked, the real FPS has its own row beside the bubble
    let real = if st.real_fps && horizontal { fs.and_then(|f| f.rendered).map(|r| format!("real {r:.0}")) } else { None };
    let small = c.px(11.0).max((df * 0.13) as i32);
    match &tag {
        Some(t) => ops.push(text_op(0, (df * 0.60) as i32, d, (df * 0.15) as i32, t, Face::OBold, small, TAG_GOLD, CENTRE)),
        None => ops.push(text_op(0, (df * 0.60) as i32, d, (df * 0.15) as i32, "FPS", Face::OSemi, small, DIM, CENTRE)),
    }
    if let Some(r) = &real {
        ops.push(text_op(0, (df * 0.75) as i32, d, (df * 0.13) as i32, r, Face::OSemi, (small as f64 * 0.9) as i32, DIM, CENTRE));
    }
    let rest: Vec<usize> = items.iter().cloned().filter(|&i| METRICS[i].key != "fps").collect();
    // the frame time bar was removed in 1.48 (the frame time graph took its place)
    let cap = (!rest.is_empty()).then(|| section_base(c, 0, &rest, horizontal));
    let gap = c.px(6.0);
    let hh = d.max(cap.as_ref().map_or(0, |b| b.h));
    shift_ops(&mut ops, 0, (hh - d) / 2);
    let mut w = d;
    let mut cap_h = 0;
    if let Some(mut cb) = cap {
        shift_ops(&mut cb.ops, d + gap, (hh - cb.h) / 2);
        ops.extend(cb.ops);
        w = d + gap + cb.w;
        cap_h = cb.h;
    }
    Block { w, h: hh, ops, panel: 0, edge: 0, lvl: 0, aux: (d, cap_h) }
}

/// A piece of liquid glass: see-through (Windows blurs what's behind when the
/// background is Glass), a rim catching the light, a shine and colour fringes.
fn glass_piece(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, r: f32, k: f64, light: bool, alpha: f32, lvl: u8) {
    if w <= 2 || h <= 2 {
        return;
    }
    let lift = ((2.0 * k).round() as i32).max(1);
    cv.round_rect(x, y + lift, w, h, r, 0x000000, 0.12);
    if light {
        cv.round_rect(x, y, w, h, r, 0xF4F6FA, (0.50 + alpha * 0.35).min(0.9));
    } else {
        cv.round_rect(x, y, w, h, r, 0x0A0C14, (0.08 + alpha * 0.34).min(0.8));
        cv.round_rect(x, y, w, h, r, 0xFFFFFF, 0.07);
    }
    match lvl {
        2 => cv.round_rect(x, y, w, h, r, 0xFF3B5C, 0.36),
        1 => cv.round_rect(x, y, w, h, r, 0xFFB020, 0.28),
        _ => {}
    }
    cv.glass_rim(x, y, w, h, r, (1.4 * k as f32).max(1.0), if light { 0.95 } else { 0.85 }, if light { 0.38 } else { 0.24 }, true);
}

/// A soft round glow (the galaxy's nebula), fading to nothing at its edge.
fn blob(cv: &mut Canvas, cx: f32, cy: f32, rx: f32, ry: f32, rgb: u32, a: f32) {
    let (x0, x1) = ((cx - rx) as i32, (cx + rx) as i32 + 1);
    let (y0, y1) = ((cy - ry) as i32, (cy + ry) as i32 + 1);
    for yy in y0..y1 {
        for xx in x0..x1 {
            let dx = (xx as f32 + 0.5 - cx) / rx;
            let dy = (yy as f32 + 0.5 - cy) / ry;
            let d = dx * dx + dy * dy;
            if d < 1.0 {
                let f = 1.0 - d;
                cv.fill(xx, yy, 1, 1, rgb, a * f * f);
            }
        }
    }
}


thread_local! {
    /// The vertical panel's parts (top and height of each, from the panel's
    /// top), for styles that draw each section apart: (width, height, parts).
    static COMB_PARTS: std::cell::RefCell<Option<(i32, i32, Vec<(i32, i32)>)>> = const { std::cell::RefCell::new(None) };
}

/// The parts of a panel of this size: each section of the vertical panel, or
/// the whole panel as one.
fn comb_parts(w: i32, h: i32) -> Vec<(i32, i32)> {
    COMB_PARTS.with(|c| c.borrow().as_ref().filter(|(cw, chh, _)| *cw == w && *chh == h).map(|(_, _, p)| p.clone()))
        .unwrap_or_else(|| vec![(0, h)])
}

/// Lens: one thick drop of glass, a bright top edge and a shade at its foot.
fn lens_drop(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, k: f64, a: f32, lvl: u8) {
    let px = |v: f64| ((v * k).round() as i32).max(1);
    let r = (h as f32 / 2.0).min(px(18.0) as f32);
    cv.round_rect(x, y, w, h, r, 0x0A1520, (a * 0.5).max(0.3));
    cv.round_rect(x, y, w, h, r, 0xFFFFFF, 0.13);
    let ri = r as i32;
    cv.fade(x + ri / 2, y + h - h / 3, w - ri, h / 3 - px(1.0), 0x000000, 0.0, 0.2, true);
    cv.fade(x + ri * 3 / 5, y + px(1.0), w - ri * 6 / 5, px(7.0), 0xFFFFFF, 0.5, 0.0, true);
    cv.fill(x + ri, y + px(1.0), w - 2 * ri, px(1.0), 0xFFFFFF, 0.7);
    cv.round_frame(x, y, w, h, r, (k as f32).max(1.0), 0xFFFFFF, 0.45);
    if lvl > 0 {
        cv.round_frame(x, y, w, h, r, (2.0 * k as f32).max(1.0), if lvl == 2 { 0xFF5A7A } else { 0xFFC24D }, 0.9);
    }
}


/// A small sample of a themed style, for its tile on the Look tab.
pub fn theme_sample(t: u8, w: i32, h: i32, k: f64) -> Canvas {
    let mut cv = Canvas::new(w, h);
    let th = theme(t);
    THEME_K.with(|c| c.set(k));
    if is_glass(t) || matches!(t, T_LENS | T_STAINED | T_RAIN) {
        // a little made up sunset behind, so the glass shows
        cv.fill(0, 0, w, h, 0x4A4FD8, 1.0);
        cv.fade(0, h / 4, w, h - h / 4, 0xF0866A, 0.0, 1.0, true);
        cv.round_rect(w * 3 / 5, h / 6, h / 2, h / 2, h as f32 / 4.0, 0xFFD27A, 1.0);
        cv.round_rect(-w / 5, h * 3 / 4, w * 4 / 5, h, h as f32 / 2.0, 0x14513F, 1.0);
    }
    if t == T_GLASS_BUBBLE {
        let m = (2.0 * k) as i32;
        let d = h - 2 * m;
        glass_piece(&mut cv, m, m, d, d, d as f32 / 2.0, k * 0.6, false, 0.9, 0);
        let cx = m + d + m * 2;
        let ch = (d as f32 * 0.66) as i32;
        glass_piece(&mut cv, cx, (h - ch) / 2, w - cx - m, ch, ch as f32 / 2.0, k * 0.6, false, 0.9, 0);
        theme_text(&mut cv, t, m, m, d, d, "144", Face::OMono, (d as f64 * 0.42) as i32, 0xFFFFFF, draw::CENTRE);
        theme_text(&mut cv, t, cx + (4.0 * k) as i32, 0, w - cx - (8.0 * k) as i32, h, "GPU 97%", Face::OSemi, (10.0 * k) as i32, DIM, draw::CENTRE);
        return cv;
    }
    theme_panel_paint(&mut cv, t, 0, 0, 0, w, h, k * 0.6, 0.9, 0, (0, 0));
    if t == T_WHEEL || t == T_SECTOR {
        let m = (6.0 * k) as i32;
        let lead = if t == T_WHEEL {
            let d = (h as f32 * 0.22) as i32;
            for i in 0..5 {
                let cx = m as f32 + d as f32 / 2.0 + i as f32 * (d as f32 * 1.35);
                cv.ring(cx, h as f32 / 2.0, d as f32 / 4.0, d as f32 / 2.0, if i < 4 { 1.0 } else { 0.0 }, light_rgb(i * 2, 10), 0xFFFFFF, 0.14);
            }
            (d as f32 * 1.35 * 5.0) as i32
        } else {
            theme_text(&mut cv, t, m + (4.0 * k) as i32, 0, w / 3, h, "FPS", Face::OSemi, (11.0 * k) as i32, DIM, draw::LEFT);
            w / 3
        };
        let x0 = m + lead + (6.0 * k) as i32;
        let fill = if t == T_SECTOR { SEC_PURPLE } else { 0xFFFFFF };
        theme_text(&mut cv, t, x0, 0, w - x0 - m, h, "144", Face::OMono, (20.0 * k) as i32, fill, draw::RIGHT);
        return cv;
    }
    let pad = (th.pad * k * 0.6) as i32 + (4.0 * k) as i32 + if is_glass(t) { (4.0 * k) as i32 } else { 0 };
    let lw = (w - 2 * pad) * 2 / 5;
    theme_text(&mut cv, t, pad, 0, lw, h, "FPS", Face::OSemi, (11.0 * k) as i32, DIM, draw::LEFT);
    theme_text(&mut cv, t, pad + lw, 0, w - 2 * pad - lw, h, "144", Face::OMono, (24.0 * k) as i32, 0xFFFFFF, draw::RIGHT);
    cv
}

thread_local! {
    /// The width a stacked section starts from (0: as narrow as its contents).
    static VMIN: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    /// Combined panel: the width a section is asked to fill (0: its own).
    static COMB_W: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    /// The width the last section laid out came to before any widening.
    static BASE_W: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    /// The combined panel would be taller than the screen: threads in two columns.
    static THR_TWO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set while a compact section is laid out: its FPS, latency and
    /// animation error get small names (FPS, LAT, ANIM) in front.
    static COMPACT_NOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set while a section is laid out when its latency is PresentMon's (LAT*).
    static LAT_STAR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The small name a compact section puts in front of a value, if any.
fn compact_name(key: &str) -> Option<&'static str> {
    if !COMPACT_NOW.with(|c| c.get()) {
        return None;
    }
    match key {
        "fps" => Some("FPS"),
        "lat" => Some(if LAT_STAR.with(|c| c.get()) { "LAT*" } else { "LAT" }),
        "anim" => Some("ANIM"),
        _ => None,
    }
}

/// A figure's name in the slim line: short, in capitals.
fn tiny_name(i: usize) -> String {
    match METRICS[i].key {
        "lat" => (if LAT_STAR.with(|c| c.get()) { "LAT*" } else { "LAT" }).into(),
        "gpu_hot" => "HOT".into(),
        "gpu_mem" => "MEM".into(),
        "gpu_hi" => "HIGHEST".into(),
        "anim" => "ANIM".into(),
        "mem_clk" => "MEM CLK".into(),
        "avg" => "AVG".into(),
        "low1" => "1% LOW".into(),
        "low01" => "0.1% LOW".into(),
        "ram_t" => "TEMP".into(),
        "ram_rd" => "READ".into(),
        "ram_wr" => "WRITE".into(),
        _ => short_label(i).to_uppercase(),
    }
}

/// The unit a shown figure ends with ("°C", "GB", "%"), to spot two that
/// could be confused.
fn unit_of(v: &str) -> String {
    v.trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == ' ').trim().to_string()
}

/// A section sized to what it holds: laid out once to find the narrowest
/// width its contents need, then again at that width so values on the right
/// all line up on the same edge.
fn section_base(c: &Ctx, g: usize, items: &[usize], horizontal: bool) -> Block {
    VMIN.with(|v| v.set(0));
    let first = section_base_at(c, g, items, horizontal);
    BASE_W.with(|v| v.set(first.w));
    VMIN.with(|v| v.set(first.w.max(COMB_W.with(|v| v.get()))));
    let b = section_base_at(c, g, items, horizontal);
    VMIN.with(|v| v.set(0));
    b
}


/// The game's name (and a pop-up for each alert).
fn title_block(c: &Ctx, game: &str) -> Block {
    let pad = c.px(10.0);
    let h = c.px(26.0);
    let mut ops = Vec::new();
    let x = pad + c.px(4.0);
    // a small controller mark: a rounded bar with two dots
    let (gw, _) = draw::measure(game, Face::OBold, c.px(14.0));
    ops.push(Op::Fill { x, y: pad + h / 2 - c.px(4.0), w: c.px(14.0), h: c.px(8.0), rgb: c.st.accent(), a: 1.0 });
    ops.push(text_op(x + c.px(22.0), pad, gw, h, game, Face::OBold, c.px(14.0), 0xE6EDF3, LEFT));
    Block { w: x + c.px(22.0) + gw + pad, h: h + 2 * pad, ops, panel: 1, edge: c.st.accent(), lvl: 0, aux: (0, 0) }
}

fn popup_block(c: &Ctx, p: &Popup) -> Block {
    FIG_G.with(|v| v.set(100));
    let pad = c.px(9.0);
    let mut ops = Vec::new();
    // level 0: a note from FrameLens itself (lime), not an alert
    let cl = match p.level { 0 => 0xC6F432, 2 => RED, _ => AMBER };
    let cap = format!("{}{}", match p.level { 0 => "FRAMELENS", 2 => "CRITICAL", _ => "WARNING" },
                      if p.hidden { " \u{b7} NOT ON YOUR OVERLAY" } else { "" });
    let x = pad + c.px(4.0);
    let (cw, _) = draw::measure(&cap, Face::OBold, c.px(10.0));
    ops.push(text_op(x, pad, cw, c.px(14.0), &cap, Face::OBold, c.px(10.0), cl, LEFT));
    let (tw, _) = draw::measure(&p.title, Face::OBold, c.px(14.0));
    let vw = fig_w(&p.title, &p.value, Face::OMono, c.px(14.0));
    ops.push(text_op(x, pad + c.px(14.0), tw, c.px(20.0), &p.title, Face::OBold, c.px(14.0), 0xE6EDF3, LEFT));
    ops.push(text_op(x + tw + c.px(8.0), pad + c.px(14.0), vw, c.px(20.0), &p.value, Face::OMono, c.px(14.0), cl, LEFT));
    Block { w: (x + tw + c.px(8.0) + vw).max(x + cw) + pad, h: c.px(34.0) + 2 * pad, ops,
            panel: match p.level { 0 => 1, 2 => 3, _ => 4 }, edge: cl, lvl: 0, aux: (0, 0) }
}

// Everything the overlay shows, as one picture.
thread_local! {
    /// The frame section's top and height in the last overlay drawn on this thread.
    static FRAME_SPOT: std::cell::Cell<Option<(i32, i32)>> = const { std::cell::Cell::new(None) };
}
/// The frame section's place in the overlay window, for the likely cause note.
static FRAME_IN_WIN: Mutex<Option<(i32, i32)>> = Mutex::new(None);

/// The stutter flash: a red outline in the shape of the panel it surrounds.
fn flash_outline(cv: &mut Canvas, panel: u8, x: i32, y: i32, w: i32, h: i32, k: f64, aux: (i32, i32)) {
    let px = |v: f64| ((v * k).round() as i32).max(1);
    let t = (2.0 * k as f32).max(2.0);
    let line = |cv: &mut Canvas, pts: &[(f32, f32)]| {
        let mut p = pts.to_vec();
        p.push(p[0]);
        cv.polyline(&p, t, RED, 1.0);
    };
    let (x0, y0, x1, y1) = (x as f32 + t / 2.0, y as f32 + t / 2.0, (x + w) as f32 - t / 2.0, (y + h) as f32 - t / 2.0);
    match theme_of_panel(panel) {
        Some((T_GLASS_BUBBLE, 0)) if aux.0 > 0 => {
            // round the bubble
            let pad = px(theme(T_GLASS_BUBBLE).pad);
            let d = aux.0;
            cv.round_frame(x + pad, y + (h - d) / 2, d, d, d as f32 / 2.0, t, RED, 1.0);
        }
        Some((T_GLASS_BUBBLE, _)) => {
            let s = px(2.0);
            let (pw, ph) = (w - 2 * s, h - 2 * s);
            cv.round_frame(x + s, y + s, pw, ph, (ph.min(pw) as f32 / 2.0).min(px(22.0) as f32), t, RED, 1.0);
        }
        Some((0, _)) => {
            let c = px(12.0) as f32;
            line(cv, &[(x0 + c, y0), (x1, y0), (x1, y1 - c), (x1 - c, y1), (x0, y1), (x0, y0 + c)]);
        }
        Some((T_STARSHIP, _)) => {
            let c = px(12.0) as f32;
            line(cv, &[(x0, y0), (x1, y0), (x1, y1), (x0 + c, y1), (x0, y1 - c)]);
        }
        Some((1, _)) => cv.round_frame(x, y, w, h, px(3.0) as f32, t, RED, 1.0),
        Some((2, _)) => {
            // the cartoon card sits above its hard shadow
            let s = px(4.0);
            cv.round_frame(x, y, w - s, h - s, px(14.0) as f32, t, RED, 1.0);
        }
        Some((T_GALAXY, _)) => cv.round_frame(x, y, w, h, px(12.0) as f32, t, RED, 1.0),
        Some((T_LENS, _)) => cv.round_frame(x, y, w, h, (h as f32 / 2.0).min(px(18.0) as f32), t, RED, 1.0),
        Some((T_STAINED, _)) => cv.round_frame(x, y, w, h, px(8.0) as f32, t, RED, 1.0),
        Some((T_RAIN, _)) => cv.round_frame(x, y, w, h, px(10.0) as f32, t, RED, 1.0),
        Some((T_FORGE, _)) => {
            let c = (px(9.0) as f32).min(h as f32 / 3.0);
            line(cv, &[(x0 + c, y0), (x1, y0), (x1, y1 - c), (x1 - c, y1), (x0, y1), (x0, y0 + c)]);
        }
        Some((T_EINK, _)) => cv.round_frame(x, y, w, h, px(3.0) as f32, t, RED, 1.0),
        Some(_) => cv.round_frame(x, y, w, h, 0.0, t, RED, 1.0),
        None => {
            let r = match panel {
                1 => px(6.0) as f32,
                7 => px(5.0) as f32,
                2 => (h.min(px(34.0)) as f32) / 2.0,
                _ => 0.0,
            };
            cv.round_frame(x, y, w, h, r, t, RED, 1.0);
        }
    }
}

// ---- the frame time graph: its own panel ----------------------------------------
//
// A line of the last 300 frame times, like RivaTuner's graph, in a panel of
// its own that can sit first or after any section. Its frame times come from
// RTSS (when it runs and shows the game) or from PresentMon.

const FTG_N: usize = 300;

struct FtgData {
    pts: Vec<(f32, f32)>, // x 0..1 (newest at 1), frame time in ms
    src: String,
    avg: f32,
    max: f32,
}

fn ftg_data(st: &Settings, s: &Snap) -> Option<FtgData> {
    let pid = s.fs.as_ref()?.pid;
    let mut pts: Vec<(f32, f32)> = Vec::new();
    // RTSS only: it times every frame itself and runs smoother than PresentMon's batches
    let _ = st;
    let (status, v) = crate::rtss::frame_times(pid, FTG_N);
    let src = match status {
        crate::rtss::Status::Ok => {
            let n = v.len();
            pts = v.iter().enumerate().map(|(i, ms)| (1.0 - (n - 1 - i) as f32 / (FTG_N - 1) as f32, *ms)).collect();
            "RTSS".to_string()
        }
        crate::rtss::Status::NotRunning => "RTSS NOT RUNNING \u{b7} START IT TO SEE THE GRAPH".to_string(),
        crate::rtss::Status::NoGame => "RTSS ISN'T SHOWING THIS GAME".to_string(),
    };
    let seen: Vec<f32> = pts.iter().filter(|p| p.0 >= 0.0).map(|p| p.1).collect();
    if seen.is_empty() {
        return Some(FtgData { pts, src, avg: 0.0, max: 0.0 });
    }
    let avg = seen.iter().sum::<f32>() / seen.len() as f32;
    let max = seen.iter().cloned().fold(0.0, f32::max);
    Some(FtgData { pts, src, avg, max })
}

/// For the Sensors tab: where the graph's figures come from right now.
pub fn ftg_status(st: &Settings) -> String {
    let snap = STATE.lock().unwrap().as_ref().map(|s| s.snap.clone());
    let Some(snap) = snap.filter(|s| s.fs.is_some()) else {
        let _ = st;
        return "RTSS \u{b7} waiting for a game".into();
    };
    match ftg_data(st, &snap) {
        Some(d) if d.src == "RTSS" => format!("RTSS \u{b7} {} frames", d.pts.len()),
        Some(d) => d.src.to_lowercase().replace("rtss", "RTSS"),
        None => "Waiting for frames".into(),
    }
}

/// The top of the graph in ms: a round number above the frames shown. It goes
/// up at once for a spike and comes down two seconds after it has passed.
fn ftg_top(avg: f32, max: f32) -> f32 {
    const STEPS: [f32; 9] = [10.0, 20.0, 33.3, 50.0, 100.0, 200.0, 500.0, 1000.0, 5000.0];
    let want_ms = (avg * 2.0).max(max * 1.1).max(8.0);
    let want = STEPS.iter().cloned().find(|s| *s >= want_ms).unwrap_or(5000.0);
    FTG_TOP.with(|c| {
        let (cur, since) = c.get();
        let next = if want > cur || cur == 0.0 {
            (want, None)
        } else if want < cur {
            match since {
                Some(t) if t.elapsed().as_secs_f32() > 2.0 => (want, None),
                Some(t) => (cur, Some(t)),
                None => (cur, Some(Instant::now())),
            }
        } else {
            (cur, None)
        };
        c.set(next);
        next.0
    })
}

/// The panel the graph uses: the style of the section it follows.
fn ftg_style(st: &Settings) -> (i32, usize) {
    let g = if st.ftg_slot <= 0 { 0 } else { (st.ftg_slot - 1) as usize };
    (st.style_of(g), g)
}

/// The line's colour on a given panel.
fn ftg_rgb(st: &Settings, panel: u8) -> u32 {
    match theme_of_panel(panel) {
        Some((T_EINK, _)) => 0x1D1D1B,
        Some((T_COMIC, _)) => 0xE8202A,
        Some((T_RALLY, _)) => 0x0D47A1,
        Some((t, _)) => theme(t).fps_rgb,
        None if panel == 7 => 0xB36200,
        None if panel == 6 => 0x1C2214,
        None => if st.hud_colours { st.accent() } else { METRICS[settings::metric("ft")].colour },
    }
}


thread_local! {
    /// Mini cards: each tile's width, held while its figure is briefly narrower.
    static CARD_W: std::cell::RefCell<HashMap<(usize, String), (i32, Option<Instant>)>> = std::cell::RefCell::new(HashMap::new());
    /// Figure widths held by held_w.
    static HELD: std::cell::RefCell<HashMap<usize, (i32, Option<Instant>)>> = std::cell::RefCell::new(HashMap::new());
    static LAST_SUP: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Superscript switched on or off: forget every held width so the overlay
/// fits its new figures straight away.
fn units_changed(sup: bool) {
    if LAST_SUP.with(|c| c.replace(Some(sup))) != Some(sup) {
        CARD_W.with(|m| m.borrow_mut().clear());
        HELD.with(|m| m.borrow_mut().clear());
        FIG_HELD.with(|m| m.borrow_mut().clear());
    }
}

/// A figure's width that grows at once and shrinks half a second after it
/// gets narrower (see fig_w).
fn held_w(key: usize, w: i32) -> i32 {
    HELD.with(|m| {
        let mut m = m.borrow_mut();
        // a setting changed: take the room needed now (see fig_w)
        thread_local! { static SEEN: std::cell::Cell<u32> = const { std::cell::Cell::new(u32::MAX) }; }
        let edits = crate::settings::EDITS.load(std::sync::atomic::Ordering::Relaxed);
        if SEEN.with(|c| c.replace(edits)) != edits {
            m.clear();
        }
        let e = m.entry(key).or_insert((w, None));
        if w >= e.0 {
            *e = (w, None);
        } else {
            match e.1 {
                Some(t) if t.elapsed() >= SHRINK_AFTER => *e = (w, None),
                Some(_) => {}
                None => e.1 = Some(Instant::now()),
            }
        }
        e.0
    })
}

/// The tall graph's scale column, outside its box.
const TALL_SCALE: f64 = 34.0;

thread_local! {
    /// The height the frame time graph's panel should come to, to line up
    /// with the panels beside it (0: its own height).
    static FTG_H: std::cell::Cell<i32> = std::cell::Cell::new(0);
}

/// The FT reading is already in the overlay (so the graph needn't repeat it).
fn ft_reading_shown(st: &Settings) -> bool {
    st.ft_number && METRICS.iter().position(|m| m.key == "ft").map_or(false, |i| st.on.get(i).copied().unwrap_or(false))
}

/// The frame time colour, as the FT reading uses it in this style.
fn ft_rgb(st: &Settings) -> u32 {
    let (style, _) = ftg_style(st);
    match theme_of_style(style) {
        Some(t) => theme(t).num_rgb,
        None => METRICS.iter().find(|m| m.key == "ft").map_or(0xFFB74D, |m| m.colour),
    }
}

/// The moving part: the line, its scale and the figures above it.
fn ftg_live_ops(c: &Ctx, x: i32, y: i32, w: i32, h: i32, compact: bool, panel: u8, d: &FtgData) -> Vec<Op> {
    let mut ops = Vec::new();
    let (gx, gy, gw, gh) = if compact {
        (x, y, w, h)
    } else {
        (x, y + c.px(22.0), w, h - c.px(22.0))
    };
    let top = ftg_top(d.avg, d.max);
    let light = panel == 7;
    let guide = if light { 0x000000 } else { 0xFFFFFF };
    // the line fills its box; the tall graph's scale sits outside it, on the right
    let col = if compact { 0 } else { c.px(TALL_SCALE) };
    let small = c.px(9.5);
    let fmt = |v: f32| if v < 20.0 && v.fract() != 0.0 { format!("{v:.1}") } else { format!("{v:.0}") };
    let fs = c.s.fs.as_ref();
    let shown_ms = fs.map(|f| f.ft as f32).filter(|v| *v > 0.0);
    // with frame generation: the time between the game's own frames, from
    // PresentMon (the line itself is drawn as before, from RTSS)
    let rend_ms = fs.and_then(|f| f.rendered).filter(|r| *r > 0.0).map(|r| 1000.0 / r as f32);
    if !compact {
        ops.push(text_op(gx + gw - col, gy, col - c.px(3.0), c.px(12.0), &fmt(top), Face::OSemi, small, DIM, RIGHT));
    }
    ops.push(Op::Fill { x: gx, y: gy + gh / 2, w: gw - col, h: 1, rgb: guide, a: 0.16 });
    if !compact {
        // the middle number only where there's room for three
        if gh >= c.px(50.0) {
            ops.push(text_op(gx + gw - col, gy + gh / 2 - c.px(6.0), col - c.px(3.0), c.px(12.0), &fmt(top / 2.0), Face::OSemi, small, DIM, RIGHT));
        }
        ops.push(text_op(gx + gw - col, gy + gh - c.px(13.0), col - c.px(3.0), c.px(12.0), "ms", Face::OSemi, small, DIM, RIGHT));
        let lx = if c.st.names { c.px(26.0) } else { 0 };
        // the frame time you see, and the worst recent frame
        let n = |v: Option<f32>| v.filter(|v| *v > 0.0).map_or("--".into(), |v| format!("{v:.1}"));
        let avg = shown_ms.or((d.avg > 0.0).then_some(d.avg));
        let tries: Vec<String> = match (avg, d.max > 0.0, rend_ms) {
            (Some(_), true, Some(r)) => vec![format!("{} \u{b7} {r:.1} ms \u{b7} max {} ms", n(avg), n(Some(d.max))),
                                             format!("{} \u{b7} {r:.1} ms", n(avg)),
                                             format!("{} ms", n(avg))],
            (Some(_), false, Some(r)) => vec![format!("{} \u{b7} {r:.1} ms", n(avg)), format!("{} ms", n(avg))],
            (Some(_), true, None) => vec![format!("{} ms \u{b7} max {} ms", n(avg), n(Some(d.max))),
                                    format!("{} \u{b7} max {} ms", n(avg), n(Some(d.max))),
                                    format!("{} ms", n(avg))],
            (Some(_), false, None) => vec![format!("{} ms", n(avg))],
            _ => vec!["--".into()],
        };
        // wide theme fonts (the pixel ones) get the shorter forms, so the
        // figures never run past the panel; measured in the theme's own fonts
        let avail = w - lx;
        let th = theme_of_panel(panel).map(|p| p.0);
        let txt = measuring_as(th, c.k, || {
            let fig_w = |t: &str| (draw::measure(t, Face::OMono, c.px(11.0)).0 as f32 * 1.1) as i32;
            tries.iter().find(|t| fig_w(t) <= avail).unwrap_or(tries.last().unwrap()).clone()
        });
        ops.push(text_op(x + lx, y, w - lx, c.px(18.0), &txt, Face::OMono, c.px(11.0), 0xE6EDF3, RIGHT));
    }
    if d.pts.len() < 2 {
        // compact has no room for the source line: say why it's empty
        if d.src != "RTSS" {
            let t = if d.src.contains("NOT RUNNING") { "START RTSS" } else { "RTSS NOT ON THIS GAME" };
            ops.push(text_op(gx, gy, gw, gh, t, Face::OSemi, small, DIM, CENTRE));
        }
        return ops;
    }
    let rgb = ftg_rgb(c.st, panel);
    let yof = |ms: f32| (gy + gh) as f32 - (ms / top).clamp(0.0, 1.0) * (gh - c.px(2.0)) as f32;
    let pw = (gw - col) as f32;
    let xof = |xf: f32| gx as f32 + xf * pw;
    let pts: Vec<(f32, f32)> = d.pts.iter().filter(|p| p.0 >= -0.01).map(|p| (xof(p.0.max(0.0)), yof(p.1))).collect();
    if pts.len() < 2 {
        return ops;
    }
    // a soft fill under the line, the line, then spikes in red
    let mut area = pts.clone();
    area.push((pts[pts.len() - 1].0, (gy + gh) as f32));
    area.push((pts[0].0, (gy + gh) as f32));
    ops.push(Op::Poly { pts: area, rgb, a: 0.14 });
    ops.push(Op::Line { pts: pts.clone(), width: (1.5 * c.k) as f32, rgb, a: 1.0 });
    let spike = (d.avg * 2.0).max(d.avg + 8.0);
    let seen: Vec<&(f32, f32)> = d.pts.iter().filter(|p| p.0 >= -0.01).collect();
    for i in 1..seen.len() {
        if seen[i].1 > spike {
            ops.push(Op::Line { pts: vec![pts[i - 1], pts[i]], width: (2.0 * c.k) as f32, rgb: RED, a: 1.0 });
            if i + 1 < pts.len() {
                ops.push(Op::Line { pts: vec![pts[i], pts[i + 1]], width: (2.0 * c.k) as f32, rgb: RED, a: 1.0 });
            }
        }
    }
    ops
}

/// The live part on its own, on top of a kept picture.
fn draw_ftg(cv: &mut Canvas, at: FtgAt, st: &Settings, snap: &Snap) {
    let Some(d) = ftg_data(st, snap) else { return };
    let k = ov_k(st);
    THEME_K.with(|t| t.set(k));
    let hist = HashMap::new();
    let c = Ctx { k, st, s: snap, graph: None, hist: &hist };
    let ops = ftg_live_ops(&c, at.x, at.y, at.w, at.h, at.compact, at.panel, &d);
    paint_ops(cv, &ops, 0, 0, at.panel, at.shadow);
}

fn compose(st: &Settings, s: &Snap, graph: Option<&Graph>, hist: &HashMap<&'static str, VecDeque<f32>>) -> Canvas {
    compose_sel(st, s, graph, hist, &|_| true, true, true, st.place).unwrap()
}

/// The overlay, or (split) one spot's part of it: the sections `pick` keeps,
/// plus the game name and pop-ups when `extras`. None when there's nothing.
/// The overlay's scale: its size setting times the screen's scaling, times
/// the fit for a short screen (a handheld or small laptop), so a tall panel
/// never runs off the bottom.
fn ov_k(st: &Settings) -> f64 {
    // on a second screen it can be larger than in the game (nothing to cover there)
    let big = if st.show_on == 1 { [1.0, 1.4, 1.8][st.show_size.clamp(0, 2) as usize] } else { 1.0 };
    st.scale as f64 / 100.0 * mon_dpi(st) * FIT.with(|f| f.get()) * big
}

/// The scaling of the screen the overlay is on (1.0 = 100%), so it's the
/// same size on a second screen with other scaling.
fn mon_dpi(st: &Settings) -> f64 {
    use windows_sys::Win32::UI::HiDpi::GetDpiForMonitor;
    let (mut x, mut y) = (0u32, 0u32);
    let ok = unsafe { GetDpiForMonitor(target_monitor(st), 0, &mut x, &mut y) } == 0;
    let d = if ok && x >= 48 { x } else { unsafe { GetDpiForSystem() } };
    d.max(96) as f64 / 96.0
}

/// Every screen, the main one first, then left to right: (monitor, its area).
pub fn screens() -> Vec<(HMONITOR, RECT)> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, r: *mut RECT, data: LPARAM) -> BOOL {
        let v = &mut *(data as *mut Vec<(HMONITOR, RECT)>);
        v.push((m, *r));
        1
    }
    let mut v: Vec<(HMONITOR, RECT)> = Vec::new();
    unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(add), &mut v as *mut _ as LPARAM) };
    // the main screen sits at 0,0
    v.sort_by_key(|(_, r)| (!(r.left == 0 && r.top == 0), r.left, r.top));
    v
}

/// The screen the overlay goes on: the main one, or the second screen picked
/// on the Place tab (back to the main one if that screen is gone).
fn target_monitor(st: &Settings) -> HMONITOR {
    if st.show_on == 1 {
        let all = screens();
        if let Some((m, _)) = all.get(st.show_mon.max(1) as usize) {
            return *m;
        }
    }
    unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) }
}

fn target_h(st: &Settings) -> i32 {
    unsafe {
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(target_monitor(st), &mut mi);
        mi.rcMonitor.bottom - mi.rcMonitor.top
    }
}

thread_local! {
    /// Shrinks the overlay when its panel would be taller than the screen (1 = as set).
    static FIT: std::cell::Cell<f64> = const { std::cell::Cell::new(1.0) };
}

fn compose_sel(st0: &Settings, s: &Snap, graph: Option<&Graph>, hist: &HashMap<&'static str, VecDeque<f32>>,
               pick: &dyn Fn(usize) -> bool, extras: bool, fallback: bool, spot: i32) -> Option<Canvas> {
    let cv = compose_sel_at(st0, s, graph, hist, pick, extras, fallback, spot)?;
    // the panel at its natural size, against 92% of the screen's height
    let scr_h = target_h(st0).max(400) as f64;
    let f = FIT.with(|f| f.get());
    let natural = cv.h as f64 / f;
    let want = (scr_h * 0.92 / natural.max(1.0)).clamp(0.5, 1.0);
    if (want - f).abs() < 0.03 || !extras {
        return Some(cv);
    }
    FIT.with(|c| c.set(want));
    compose_sel_at(st0, s, graph, hist, pick, extras, fallback, spot)
}

thread_local! {
    /// Making the CPU thread panel on its own (its own window): only that
    /// panel, in the overlay's style.
    static THR_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Where each panel and pop-up sits in the last picture made (x, y, w, h).
    static SHAPES: std::cell::RefCell<Vec<(i32, i32, i32, i32)>> = std::cell::RefCell::new(Vec::new());
    /// The panels with a glass pane behind them in the last picture made: the
    /// panel's box, and its shape inside the box (rounded boxes x, y, w, h, radius).
    static GLASS_AT: std::cell::RefCell<Vec<((i32, i32, i32, i32), Vec<(i32, i32, i32, i32, i32)>)>> = std::cell::RefCell::new(Vec::new());
}

fn compose_sel_at(st0: &Settings, s: &Snap, graph: Option<&Graph>, hist: &HashMap<&'static str, VecDeque<f32>>,
               pick: &dyn Fn(usize) -> bool, extras: bool, fallback: bool, spot: i32) -> Option<Canvas> {
    // vertical: the frame figures sit on the side away from the screen's edge
    // (left spots: to the FPS's left; right and centre spots: to its right)
    let mut st_v = st0.clone();
    if st0.combined_now() {
        st_v.fps_pos = if spot.clamp(0, 8) % 3 == 0 { 2 } else { 0 };
    }
    let st = &st_v;
    let k = ov_k(st);
    THEME_K.with(|t| t.set(k));
    // compact: when every section is compact they all go side by side in one line
    let compact = (0..GROUPS.len()).all(|g| compact_of(st, g));
    let horiz = st.horizontal;
    let _ = compact;
    let c = Ctx { k, st, s, graph, hist };
    let mut blocks: Vec<Block> = Vec::new();
    // the CPU thread panel on its own: just that panel, in the style's panel
    let thr_only = THR_ONLY.with(|v| v.get());
    let pick: &dyn Fn(usize) -> bool = if thr_only { &|_| false } else { pick };
    if thr_only {
        // its own panel in the style's look (as the CPU section's would be)
        let mut b = threads_block(&c, 0);
        b.panel = theme_of_style(st.style_all).map_or(panel_of(st.style_all), |t| theme_panel(t, 2));
        b.edge = if b.panel == 1 { st.accent() } else { 0 };
        blocks.push(b);
    }
    // where the frame time graph's panels and the game's name sit in the list
    let mut ftg_idx: Vec<usize> = Vec::new();
    let mut title_idx: Option<usize> = None;
    if extras && st.game_name && s.fs.is_some() && !s.game.is_empty() {
        title_idx = Some(blocks.len());
        blocks.push(title_block(&c, &s.game));
    }
    // the frame panel goes first, after a chosen section, or last
    let mut order: Vec<usize> = (1..GROUPS.len()).collect();
    order.insert((st.frame_slot.max(0) as usize).min(order.len()), 0);
    let order_all = order.clone();
    // where the sections start (after the game's name), for the combined panel
    let combine_from = blocks.len();
    let mut frame_block: Option<usize> = None;
    // the frame time graph's panel: first, or after the section it follows
    let ftg_anchor = ftg_style(st).1;
    let ftg_here = st.ftg_on && st.on[settings::metric("ft")] && s.fs.is_some() && pick(ftg_anchor);
    if ftg_here && st.ftg_slot <= 0 {
        ftg_idx.push(blocks.len());
        blocks.push(ftg_block(&c, None));
    }
    for g in order {
        if !pick(g) {
            continue;
        }
        // sensors you've turned off still show, in amber or red, while they
        // are past a warning or critical limit
        let alerting = |i: usize| s.levels.get(METRICS[i].key).map_or(false, |l| *l > 0);
        let items: Vec<usize> = (0..METRICS.len())
            .filter(|&i| (st.on[i] || alerting(i)) && METRICS[i].group == g && !idle_hidden(METRICS[i].key, s, st)).collect();
        if items.is_empty() {
            // nothing on in the section it follows: the graph still takes its place
            if ftg_here && st.ftg_slot > 0 && g == ftg_anchor {
                ftg_idx.push(blocks.len());
                blocks.push(ftg_block(&c, None));
            }
            continue;
        }
        if g == 0 {
            frame_block = Some(blocks.len());
        }
        blocks.push(section(&c, g, &items, horiz));
        if ftg_here && st.ftg_slot > 0 && g == ftg_anchor {
            ftg_idx.push(blocks.len());
            blocks.push(ftg_block(&c, None));
        }
    }
    // combined (vertical): every section, the graph and the CPU threads in one
    // panel, one style, each part as wide as the widest so the figures line up
    if st.combined_now() && blocks.len() > combine_from {
        blocks.truncate(combine_from);
        let build = |mins: &[i32]| -> (Vec<Block>, Vec<i32>, Option<usize>) {
            let (mut out, mut bases, mut fb) = (Vec::new(), Vec::new(), None);
            let add = |b: Block, base: i32, out: &mut Vec<Block>, bases: &mut Vec<i32>| {
                out.push(b);
                bases.push(base);
            };
            // the graph takes the width the other parts set; it only asks for
            // its smallest readable width, so turning it on never widens the panel
            let ftg = |n: usize| -> Block {
                let least = c.px(160.0);
                let first = ftg_block(&c, Some(least));
                match mins.get(n).filter(|&&m| m > 0) {
                    Some(&m) => {
                        let pad = (first.w - least) / 2;
                        ftg_block(&c, Some(m - 2 * pad))
                    }
                    None => first,
                }
            };
            if ftg_here && st.ftg_slot <= 0 {
                let b = ftg(out.len());
                let w = b.w;
                add(b, w, &mut out, &mut bases);
            }
            for &g in &order_all {
                if !pick(g) {
                    continue;
                }
                let alerting = |i: usize| s.levels.get(METRICS[i].key).map_or(false, |l| *l > 0);
                let items: Vec<usize> = (0..METRICS.len()).filter(|&i| (st.on[i] || alerting(i)) && METRICS[i].group == g
                                                                    && !idle_hidden(METRICS[i].key, s, &st)).collect();
                if !items.is_empty() {
                    if g == 0 {
                        fb = Some(out.len());
                    }
                    let n = out.len();
                    // ask for the extra width this part needs to match the widest
                    COMB_W.with(|v| v.set(mins.get(n).cloned().unwrap_or(0)));
                    BASE_W.with(|v| v.set(0));
                    let b = section(&c, g, &items, false);
                    COMB_W.with(|v| v.set(0));
                    let base = BASE_W.with(|v| v.get());
                    add(b, base, &mut out, &mut bases);
                }
                if g == 2 && st.thr_panel {
                    let n = out.len();
                    let b = threads_block(&c, mins.get(n).cloned().unwrap_or(0));
                    let w = b.w;
                    add(b, w, &mut out, &mut bases);
                }
                if ftg_here && st.ftg_slot > 0 && g == ftg_anchor {
                    let b = ftg(out.len());
                    let w = b.w;
                    add(b, w, &mut out, &mut bases);
                }
            }
            (out, bases, fb)
        };
        // taller than the screen with the threads in one column: two columns
        let scr_h = target_h(st0).max(480);
        let mut result = None;
        for two in [false, true] {
            THR_TWO.with(|v| v.set(two));
            let (first, bases, _) = build(&[]);
            let widest = first.iter().map(|b| b.w).max().unwrap_or(0);
            // each part's inner width plus what it lacks of the widest
            let mins: Vec<i32> = first.iter().zip(&bases).map(|(b, base)| if b.w < widest && *base > 0 { base + (widest - b.w) } else { 0 }).collect();
            let built = build(&mins);
            let tall: i32 = built.0.iter().map(|b| b.h + c.px(3.0)).sum();
            let fits = tall <= scr_h - c.px(40.0) - (st.gap.max(0) as f64 * c.k) as i32 * 2;
            result = Some(built);
            if fits || !st.thr_panel {
                break;
            }
        }
        THR_TWO.with(|v| v.set(false));
        let (parts, _, fb) = result.unwrap();
        if !parts.is_empty() {
            let style = st.style_all;
            let dark_text = matches!(style, 7) || matches!(theme_of_style(style), Some(2) | Some(T_EINK) | Some(T_COMIC) | Some(T_RALLY));
            let w = parts.iter().map(|b| b.w).max().unwrap_or(0);
            let lvl = parts.iter().map(|b| b.lvl).max().unwrap_or(0);
            // the panel: the style's own (Mini cards' tiles sit on a plain dark one)
            let panel = parts.iter().map(|b| b.panel).find(|&p| p != 0 && p != 3 && p != 4)
                .unwrap_or(if style == 21 { 1 } else { 0 });
            let edge = parts.iter().map(|b| b.edge).find(|&e| e != 0).unwrap_or(if panel == 1 { st.accent() } else { 0 });
            // Lens and Stained glass draw each part apart: a wider gap for the
            // drops, the lead between the panes, and no lines
            let apart = matches!(theme_of_style(style), Some(T_LENS) | Some(T_STAINED));
            let gap_in = c.px(if theme_of_style(style) == Some(T_LENS) { 7.0 } else { 3.0 });
            let mut ops = Vec::new();
            let mut y = 0;
            let mut spans = Vec::new();
            for (i, b) in parts.into_iter().enumerate() {
                spans.push((y, b.h));
                if i > 0 && !apart {
                    // a thin line between parts, in the style's own ink
                    ops.push(Op::Fill { x: c.px(10.0), y: y - gap_in / 2 - 1, w: w - c.px(20.0), h: 1,
                                        rgb: if dark_text { 0x000000 } else { 0xFFFFFF }, a: 0.14 });
                }
                let bh = b.h;
                let mut o = b.ops;
                shift_ops(&mut o, 0, y);
                ops.extend(o);
                y += bh + gap_in;
            }
            if fb.is_some() {
                frame_block = Some(blocks.len());
            }
            COMB_PARTS.with(|cp| *cp.borrow_mut() = apart.then(|| (w, y - gap_in, spans)));
            blocks.push(Block { w, h: y - gap_in, ops, panel, edge, lvl, aux: (0, 0) });
        }
    }
    if blocks.is_empty() && !fallback && !(extras && !s.pops.is_empty()) {
        return None;
    }
    if blocks.is_empty() && fallback {
        blocks.push(Block { w: c.px(160.0), h: c.px(36.0), ops: vec![text_op(c.px(14.0), 0, c.px(140.0), c.px(36.0),
                            "No sensors on", Face::OSemi, c.px(13.0), DIM, LEFT)], panel: 1, edge: st.accent(), lvl: 0, aux: (0, 0) });
    }
    // side by side and not compact: every panel as tall as the tallest, the
    // frame time graph fitted to that height (its figures stay on top), so
    // the tops and bottoms of the row line up. The contents sit in the middle.
    if horiz && !st.combined_now() && (0..GROUPS.len()).all(|g| !compact_of(st, g)) {
        let tallest = blocks.iter().enumerate()
            .filter(|(i, b)| title_idx != Some(*i) && !ftg_idx.contains(i) && b.w > 0)
            .map(|(_, b)| b.h).max().unwrap_or(0);
        if tallest > 0 {
            for &i in &ftg_idx {
                FTG_H.with(|v| v.set(tallest));
                let nb = ftg_block(&c, None);
                FTG_H.with(|v| v.set(0));
                if let Some(b) = blocks.get_mut(i) {
                    *b = nb;
                }
            }
        }
        let target = blocks.iter().enumerate().filter(|(i, b)| title_idx != Some(*i) && b.w > 0).map(|(_, b)| b.h).max().unwrap_or(0);
        for (i, b) in blocks.iter_mut().enumerate() {
            // the game's name stays a slim tag; Glass bubble keeps its round shape
            if title_idx == Some(i) || b.w == 0 || b.h >= target || b.aux.0 > 0 {
                continue;
            }
            let dy = (target - b.h) / 2;
            shift_ops(&mut b.ops, 0, dy);
            b.h = target;
        }
    }
    if extras {
        for p in &s.pops {
            blocks.push(popup_block(&c, p));
        }
    }
    // stack them: down the screen, or across it
    let gap = c.px(6.0);
    // the space after each block
    let gaps: Vec<i32> = (0..blocks.len()).map(|i| if i + 1 >= blocks.len() { 0 } else { gap }).collect();
    // side by side: a line wider than the screen wraps onto another row
    // instead of running off the edge
    let max_w = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(0) }
        .max(640) - c.px(16.0) - (st.gap.max(0) as f64 * c.k) as i32 * 2;
    let mut row_of = vec![0usize; blocks.len()];
    let (mut row_w, mut row_h, mut rx) = (vec![0i32], vec![0i32], 0i32);
    if horiz {
        for (bi, b) in blocks.iter().enumerate() {
            let mut r = row_w.len() - 1;
            if rx > 0 && rx + b.w > max_w {
                row_w.push(0);
                row_h.push(0);
                r += 1;
                rx = 0;
            }
            row_of[bi] = r;
            rx += b.w + if rx + b.w + gap > max_w { 0 } else { gaps[bi] };
            row_w[r] = row_w[r].max(rx);
            row_h[r] = row_h[r].max(b.h);
        }
    }
    let row_y: Vec<i32> = row_h.iter().scan(0, |acc, h| { let y = *acc; *acc += h + gap; Some(y) }).collect();
    let (w, h) = if horiz {
        (row_w.iter().cloned().max().unwrap_or(10), row_h.iter().sum::<i32>() + gap * (row_h.len() as i32 - 1))
    } else {
        (blocks.iter().map(|b| b.w).max().unwrap_or(10),
         blocks.iter().map(|b| b.h).sum::<i32>() + gap * (blocks.len() as i32 - 1))
    };
    let mut cv = Canvas::new(w.max(8), h.max(8));
    let alpha = if st.background == 2 { 1.0 } else { st.tint as f32 / 100.0 };
    let (mut x_run, mut y_next) = (0, 0);
    let flash = stutter_flash(s, st).filter(|(_, on)| *on).is_some();
    SHAPES.with(|sh| sh.borrow_mut().clear());
    GLASS_AT.with(|g| g.borrow_mut().clear());
    for (bi, b) in blocks.iter().enumerate() {
        let y = y_next;
        // stacked: each panel only as wide as what it holds, lined up on the
        // screen's side (right spots on the right, left on the left, centre
        // spots centred); side by side: each only as tall as what it holds
        let bw = b.w;
        let bh = b.h;
        if horiz && bi > 0 && row_of[bi] != row_of[bi - 1] {
            x_run = 0;
        }
        // side by side: panels line up along the top of their row, so the FPS
        // sits at the top edge beside a tall frame time graph
        let y = if horiz { row_y[row_of[bi]] } else { y };
        let x = if horiz { x_run } else {
            match spot.clamp(0, 8) % 3 {
                0 => 0,
                1 => (w - b.w).max(0) / 2,
                _ => (w - b.w).max(0),
            }
        };
        let cx = 0;
        let cy = 0;
        SHAPES.with(|sh| sh.borrow_mut().push((x, y, bw, bh)));
        if b.panel != 0 && bw > 0 && bh > 0 {
            // where its glass pane goes: the panel's own shape, inside its box
            let shapes: Vec<(i32, i32, i32, i32, i32)> = match (b.panel, theme_of_panel(b.panel)) {
                (2, _) => vec![(0, 0, bw, bh, b.h.min(c.px(34.0)) / 2)],
                (_, Some((T_GLASS_BUBBLE, 0))) if b.aux.0 > 0 => {
                    let pad = c.px(theme(T_GLASS_BUBBLE).pad);
                    let d = b.aux.0;
                    let mut v = vec![(pad, (bh - d) / 2, d, d, d / 2)];
                    if b.aux.1 > 0 {
                        let cx0 = pad + d + c.px(6.0) - c.px(2.0);
                        let ch = b.aux.1;
                        v.push((cx0, (bh - ch) / 2, bw - c.px(theme(T_GLASS_BUBBLE).pad) + c.px(2.0) - cx0, ch, (ch / 2).min(c.px(22.0))));
                    }
                    v
                }
                (_, Some((T_GLASS_BUBBLE, _))) => {
                    let s2 = c.px(2.0);
                    let (pw, ph) = (bw - 2 * s2, bh - 2 * s2);
                    vec![(s2, s2, pw, ph, (ph.min(pw) / 2).min(c.px(22.0)))]
                }
                _ => vec![(0, 0, bw, bh, ((6.0 * k) as i32).min(bh / 2))],
            };
            GLASS_AT.with(|g| g.borrow_mut().push(((x, y, bw, bh), shapes)));
        }
        let r = (6.0 * k) as f32;
        if let Some((t, g)) = theme_of_panel(b.panel) {
            theme_panel_paint(&mut cv, t, g, x, y, bw, bh, k, alpha, b.lvl, b.aux);
        }
        match b.panel {
            1 => cv.round_rect(x, y, bw, bh, r, PANEL, alpha),
            2 => cv.round_rect(x + cx, y + cy, if horiz { b.w } else { b.w.min(w) }, b.h, b.h.min(c.px(34.0)) as f32 / 2.0,
                               0xFFFFFF, (alpha * 0.32).max(0.12)),
            3 => cv.round_rect(x, y, bw, bh, r, 0x300A0A, 0.92),
            4 => cv.round_rect(x, y, bw, bh, r, 0x2A2008, 0.92),
            6 => {
                // G: an LCD screen in a dark frame
                let t = c.px(3.0).max(2);
                cv.round_rect(x, y, bw, bh, r.min(c.px(4.0) as f32), 0x3B4430, 1.0);
                cv.fill(x + t, y + t, bw - 2 * t, bh - 2 * t, 0x9EAE7E, 1.0);
                cv.fill(x + t, y + t, bw - 2 * t, c.px(2.0), 0x7E8E60, 1.0);
            }
            7 => cv.round_rect(x, y, bw, bh, r.min(c.px(5.0) as f32), 0xE9EDF1, 0.96),
            _ => {}
        }
        // accent lines: on the left, on both sides, or none
        if b.edge != 0 && b.panel != 0 && b.panel != 2 && b.panel < 6 && st.edge_lines != 2 {
            let lw = c.px(3.0).max(2);
            cv.fill(x, y + c.px(2.0), lw, bh - c.px(4.0), b.edge, 1.0);
            if st.edge_lines == 1 {
                cv.fill(x + bw - lw, y + c.px(2.0), lw, bh - c.px(4.0), b.edge, 1.0);
            }
        }
        let shadow = b.panel == 0;
        let (ox0, oy0) = (x + cx, y + cy);
        paint_ops(&mut cv, &b.ops, ox0, oy0, b.panel, shadow);
        // a stutter just happened: the frame section flashes
        if Some(bi) == frame_block {
            // where the frame section is, for the likely cause note beside it
            FRAME_SPOT.with(|f| f.set(Some((y, bh))));
        }
        if flash && Some(bi) == frame_block {
            match st.stutter_flash {
                2 => {
                    let d = c.px(10.0);
                    cv.ring((x + bw - c.px(9.0) - d / 2) as f32, (y + c.px(9.0) + d / 2) as f32, d as f32 / 4.0, d as f32 / 2.0,
                            1.0, RED, RED, 0.0);
                }
                0 => {
                    // an outline that follows the panel's own shape
                    flash_outline(&mut cv, b.panel, x, y, bw, bh, k, b.aux);
                }
                _ => {}
            }
        }
        if horiz {
            x_run += b.w + gaps[bi];
        } else {
            y_next += b.h + gap;
        }
        let _ = y;
    }
    if flash && st.stutter_flash == 1 {
        // a red frame round each panel and pop-up (the window is shaped to
        // them, so a frame round the whole window would be cut off)
        let t = c.px(2.0).max(2);
        for (x, y, w, h) in SHAPES.with(|sh| sh.borrow().clone()) {
            cv.fill(x, y, w, t, RED, 1.0);
            cv.fill(x, y + h - t, w, t, RED, 1.0);
            cv.fill(x, y, t, h, RED, 1.0);
            cv.fill(x + w - t, y, t, h, RED, 1.0);
        }
    }
    Some(cv)
}

/// The CPU threads as a part of the combined panel: each thread's clock and
/// load, two columns, in the panel's style. `min_w` widens it to line up.
fn threads_block(c: &Ctx, min_w: i32) -> Block {
    let t = theme_of_style(c.st.style_all);
    measuring_as(t, c.k, || threads_block_at(c, min_w))
}

fn threads_block_at(c: &Ctx, min_w: i32) -> Block {
    let st = c.st;
    let th = crate::winsens::cpu_threads();
    let tpad = theme_of_style(st.style_all).map_or(0, |t| c.px(theme(t).pad));
    let pad = c.px(10.0) + if st.combined_now() { c.px(5.0) } else { tpad };
    let (lab_px, num_px, head_px) = (c.px(10.5), c.px(12.0), c.px(11.0));
    let n = th.len();
    // room for the widest name and figures, whatever the font's digits
    // a processor with performance and efficiency cores (Intel 12th gen and
    // later): each thread says which kind it is
    let kinds = crate::winsens::e_cores();
    let name = |i: usize| match kinds.get(i) {
        Some(true) => format!("CPU {i} E"),
        Some(false) => format!("CPU {i} P"),
        None => format!("CPU {i}"),
    };
    let lab_w = (0..n.max(1)).map(|i| draw::measure(&name(i), Face::OMedium, lab_px).0).max().unwrap_or(0) + c.px(2.0);
    let clk_w = ["0000 MHz", "8888 MHz", "5555 MHz"].iter().map(|t| draw::measure(t, Face::OMono, num_px).0).max().unwrap_or(0);
    let pct_w = ["100%", "88%"].iter().map(|t| draw::measure(t, Face::OMono, num_px).0).max().unwrap_or(0);
    let gap = c.px(6.0);
    let item_w = lab_w + gap + clk_w + gap + pct_w;
    let row_h = c.px(17.0);
    let title_h = c.px(18.0);
    // one column, all the way down; two only when one wouldn't fit the screen
    let scr_h = target_h(&settings::get()).max(480);
    let col_gap = c.px(16.0);
    let cols = if THR_ONLY.with(|v| v.get()) && st.thr_across && n > 0 {
        // on its own and across: as many columns as fit the screen
        let scr_w = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(0) }.max(640);
        (((scr_w as f64 * 0.94) as i32 - 2 * pad + col_gap) / (item_w + col_gap)).max(1).min(n as i32) as usize
    } else if THR_TWO.with(|v| v.get()) || n as i32 * row_h > scr_h * 55 / 100 { 2 } else { 1 };
    let rows = if n == 0 { 0 } else { (n + cols - 1) / cols };
    let content = cols as i32 * item_w + (cols as i32 - 1) * col_gap;
    let w = (2 * pad + content).max(min_w);
    // the column sits in the middle of the panel
    let x0 = (w - content) / 2;
    let mut ops = vec![text_op(pad + c.px(4.0), pad, w - 2 * pad, title_h,
                               if n == 0 { "CPU THREADS \u{b7} WAITING" } else { "CPU THREADS" }, Face::OBold, head_px, HEAD, LEFT)];
    let across = THR_ONLY.with(|v| v.get()) && st.thr_across;
    for (i, (clk, use_)) in th.iter().enumerate() {
        // across: fill each row left to right; down: each column top to bottom
        let (col, r) = if across { (i % cols, i / cols) } else { (i / rows.max(1), i % rows.max(1)) };
        let x = x0 + col as i32 * (item_w + col_gap);
        let y = pad + title_h + r as i32 * row_h;
        ops.push(text_op(x, y, lab_w, row_h, &name(i), Face::OMedium, lab_px, DIM, LEFT));
        let ct = if clk.is_finite() { format!("{clk:.0} MHz") } else { "-- MHz".into() };
        ops.push(text_op(x + lab_w + gap, y, clk_w, row_h, &ct, Face::OMono, num_px, 0xE6EDF3, RIGHT));
        let uc = if *use_ >= 90.0 { RED } else if *use_ >= 70.0 { AMBER } else { GOOD };
        ops.push(text_op(x + lab_w + gap + clk_w + gap, y, pct_w, row_h, &format!("{use_:.0}%"), Face::OMono, num_px, uc, RIGHT));
    }
    Block { w, h: 2 * pad + title_h + rows as i32 * row_h, ops, panel: 0, edge: 0, lvl: 0, aux: (0, 0) }
}

/// Marks the threads reading's value: painted as bars, not text.
pub const THREAD_MARK: char = '\u{E001}';

/// One small bar per CPU thread in the value's box, like Steam's overlay:
/// thin, side by side, rising from a base line where idle threads show as dots.
#[derive(Clone, Copy)]
struct ThrAt {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    boxed: bool,
    align: u8,
}

thread_local! {
    /// Where the thread bars go in the picture being made (drawn live after).
    static THR_AT: std::cell::Cell<Option<ThrAt>> = const { std::cell::Cell::new(None) };
}

fn thr_mark(x: i32, y: i32, w: i32, h: i32, boxed: bool, align: u8, _panel: u8, _shadow: bool) {
    THR_AT.with(|t| t.set(Some(ThrAt { x, y, w, h, boxed, align })));
}

/// The thread bars, live: boxed (the section's row) or in a line's room.
fn draw_thr(cv: &mut Canvas, at: ThrAt) {
    if at.boxed {
        let th = threads_shown();
        if th.is_empty() {
            return;
        }
        let n = th.len() as i32;
        let k = THEME_K.with(|c| c.get());
        let gap = (2.0 * k).round().max(1.0) as i32;
        let bw = ((at.w - gap * (n - 1)) / n).max(2);
        let dot = ((2.0 * k).round() as i32).max(1);
        let mut bx = at.x;
        for u in &th {
            let rgb = if *u >= 90.0 { RED } else if *u >= 70.0 { AMBER } else { 0x5FD3F3 };
            cv.fill(bx, at.y, bw, at.h, 0xFFFFFF, 0.06);
            let fh = (((*u / 100.0) * at.h as f64).round() as i32).max(dot);
            cv.fill(bx, at.y + at.h - fh, bw, fh, rgb, 1.0);
            bx += bw + gap;
        }
    } else {
        thread_bars(cv, at.x, at.y, at.w, at.h, 0x5FD3F3, at.align);
    }
}

fn thread_bars(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, rgb: u32, align: u8) {
    let th = threads_shown();
    if th.is_empty() {
        return;
    }
    let n = th.len() as i32;
    let k = THEME_K.with(|c| c.get());
    let gap = (1.0 * k).round().max(1.0) as i32;
    // share the value's room out between the bars, as tall as the line
    let bw = ((w - gap * (n - 1)) / n).clamp(2, ((6.0 * k).round() as i32).max(2));
    let total = n * bw + (n - 1) * gap;
    let bh = ((h as f64) * 0.86).round() as i32;
    let base = y + (h + bh) / 2;
    let mut bx = match align { draw::RIGHT => x + w - total, draw::CENTRE => x + (w - total) / 2, _ => x };
    let dot = bw.min(2).max(1);
    for u in &th {
        let fh = (((*u / 100.0) * bh as f64).round() as i32).max(dot);
        let c = if *u >= 90.0 { RED } else if *u >= 70.0 { AMBER } else { let _ = rgb; 0x5FD3F3 };
        cv.fill(bx, base - fh, bw, fh, c, 1.0);
        bx += bw + gap;
    }
}

/// The thread bars' heights as drawn: each eases towards the latest reading
/// (taken four times a second), stepped 30 times a second so the bars glide
/// like Steam's instead of jumping, without redrawing more than needed.
fn threads_shown() -> Vec<f64> {
    static S: std::sync::Mutex<(Vec<f64>, Option<std::time::Instant>)> = std::sync::Mutex::new((Vec::new(), None));
    let target = crate::sensors::thread_loads();
    let mut g = S.lock().unwrap();
    if g.0.len() != target.len() {
        g.0 = target.clone();
        g.1 = Some(std::time::Instant::now());
        return g.0.clone();
    }
    let due = g.1.map_or(true, |t| t.elapsed().as_millis() >= 33);
    if due {
        for (v, t) in g.0.iter_mut().zip(&target) {
            let d = t - *v;
            *v = if d.abs() < 0.8 { *t } else { *v + d * 0.30 };
        }
        g.1 = Some(std::time::Instant::now());
    }
    g.0.clone()
}

/// A stutter in the last second and a half: its size, and whether the
/// overlay should flash (Count and flash).
fn stutter_flash(s: &Snap, st: &Settings) -> Option<(f32, bool)> {
    if st.stutter_mode == 0 {
        return None;
    }
    let f = s.fs.as_ref()?;
    let a = f.stutter_ago?;
    (a < 1.5).then_some((f.stutter_ms, st.stutter_mode == 2 && a < 1.0))
}


thread_local! {
    /// Where the frame time graph sat in the last picture painted on this
    /// thread: x, y, w, h, panel, shadow.
    /// The frame section's picture without its graph lines: when only the
    /// graph moves, it is copied back and just the lines are drawn again.
    static GCACHE: std::cell::RefCell<Vec<GCache>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Where the frame time graph panel's live part sat in the last picture.
    static FTG_AT: std::cell::Cell<Option<FtgAt>> = const { std::cell::Cell::new(None) };
    /// The graph's scale: its top in ms, and since when a lower one would do.
    static FTG_TOP: std::cell::Cell<(f32, Option<Instant>)> = const { std::cell::Cell::new((0.0, None)) };
}

#[derive(Clone, Copy)]
struct FtgAt {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    panel: u8,
    shadow: bool,
    compact: bool,
}

/// A spot's picture without its moving parts (the bar, the graph): when only
/// they move, it is copied back and just they are drawn again.
struct GCache {
    spot: i32,
    base: Vec<u32>,
    cv: Canvas,
    ftg: Option<FtgAt>,
    pos: (i32, i32),
    // the frame time graph in a small window of its own: only it is redrawn
    // as the line moves, not the whole panel
    live: Option<(Canvas, Vec<u32>, FtgAt, (i32, i32))>,
    thr: Option<(Canvas, Vec<u32>, ThrAt, (i32, i32))>,
}

/// The small window the CPU's thread bars are drawn in.
static THR_WIN: AtomicUsize = AtomicUsize::new(0);


/// Glass blur on a small window, set only when it changes: setting it again
/// on every redraw makes Windows redo the blur, which can flash.
unsafe fn blur_once(h: HWND, slot: usize, on: bool) {
    static SET: Mutex<[Option<bool>; 4]> = Mutex::new([None; 4]);
    let mut g = SET.lock().unwrap();
    if g[slot] != Some(on) {
        g[slot] = Some(on);
        set_blur(h, on);
    }
}

fn thr_hide() {
    let h = THR_WIN.load(Ordering::Relaxed) as HWND;
    unsafe {
        if !h.is_null() && IsWindowVisible(h) != 0 {
            ShowWindow(h, SW_HIDE);
        }
    }
}

/// A clear patch the size of a moving part, for its small live window. The
/// panel keeps its own picture there (no hole), and the small window holds
/// only what moves, drawn on clear: laid over the panel it looks exactly as
/// if drawn on it, and if the two are ever a frame apart there's no hole to
/// flash through, just the panel as it is.
fn cut_patch(cv: &Canvas, x: i32, y: i32, w: i32, h: i32, m: i32) -> Option<(Canvas, i32, i32)> {
    let (rx, ry) = ((x - m).max(0), (y - m).max(0));
    let (rw, rh) = ((x + w + m).min(cv.w) - rx, (y + h + m).min(cv.h) - ry);
    if rw <= 0 || rh <= 0 {
        return None;
    }
    Some((Canvas::new(rw, rh), rx, ry))
}

/// The thread bars moved: redraw just their small window.
fn thr_redraw() -> bool {
    let h = THR_WIN.load(Ordering::Relaxed) as HWND;
    if h.is_null() {
        return false;
    }
    GCACHE.with(|c| {
        let mut c = c.borrow_mut();
        let Some((tcv, tbase, at, pos)) = c.iter_mut().find_map(|g| g.thr.as_mut()) else { return false };
        if tbase.len() != tcv.px.len() {
            return false;
        }
        tcv.px.copy_from_slice(tbase);
        draw_thr(tcv, *at);
        unsafe { draw::present_layered(h, tcv, pos.0, pos.1) };
        true
    })
}

/// The small window the moving frame time graph is drawn in.
static LIVE_WIN: AtomicUsize = AtomicUsize::new(0);

fn live_hide() {
    let h = LIVE_WIN.load(Ordering::Relaxed) as HWND;
    unsafe {
        if !h.is_null() && IsWindowVisible(h) != 0 {
            ShowWindow(h, SW_HIDE);
        }
    }
}

fn paint_ops(cv: &mut Canvas, ops: &[Op], ox0: i32, oy0: i32, panel: u8, shadow: bool) {
    // thread bars stand without the CPU's "Util" label: a label on the same
    // row gives its room to the bars, one just above them goes
    let util = short_label(crate::settings::metric("cpu"));
    let mut skip = vec![false; ops.len()];
    let mut stretch: HashMap<usize, (i32, i32)> = HashMap::new();
    for (i, op) in ops.iter().enumerate() {
        let Op::Text { x, y, w, h, s, .. } = op else { continue };
        if !s.starts_with(THREAD_MARK) {
            continue;
        }
        for (j, o2) in ops.iter().enumerate() {
            let Op::Text { x: x2, y: y2, w: w2, h: h2, s: s2, rgb, .. } = o2 else { continue };
            if j == i || *rgb != DIM || s2.trim_end_matches('*') != util {
                continue;
            }
            let same_row = ((y2 + h2 / 2) - (y + h / 2)).abs() <= h / 2 + 1 && x2 + w2 <= x + 4;
            let above = y2 + h2 <= y + 3 && y - (y2 + h2) < *h && x2 + w2 > x - 4 && x2 < &(x + w);
            if same_row {
                skip[j] = true;
                stretch.insert(i, (*x2, x + w - x2));
            } else if above {
                skip[j] = true;
            }
        }
    }
    for (idx, op) in ops.iter().enumerate() {
        if skip[idx] {
            continue;
        }
        if let (Some(&(nx, nw)), Op::Text { y: oy, h: oh, align, .. }) = (stretch.get(&idx), op) {
            thr_mark(ox0 + nx, oy0 + oy, nw, *oh, false, *align, panel, shadow);
            continue;
        }
        match op {
            Op::FtgArea { x, y, w, h, compact } => {
                FTG_AT.with(|g| g.set(Some(FtgAt { x: ox0 + x, y: oy0 + y, w: *w, h: *h, panel, shadow, compact: *compact })));
            }
            Op::Text { x: ox, y: oy, w: ow, h: oh, s, align, .. } if s.starts_with(THREAD_MARK) => {
                thr_mark(ox0 + ox, oy0 + oy, *ow, *oh, false, *align, panel, shadow);
            }
            Op::ThreadsArea { x, y, w, h, boxed, align } => {
                thr_mark(ox0 + x, oy0 + y, *w, *h, *boxed, *align, panel, shadow);
            }
            Op::Text { x: ox, y: oy, w: ow, h: oh, s, face, px, rgb, align } if panel >= 20 => {
                theme_text(cv, theme_of_panel(panel).unwrap().0, ox0 + ox, oy0 + oy, *ow, *oh, s, *face, *px, *rgb, *align);
            }
            Op::Text { x: ox, y: oy, w: ow, h: oh, s, face, px, rgb, align } => {
                // LCD: dark digits in the LCD font (alerts stay amber or red, darker);
                // light: every colour darkened to read on light grey
                let alert = *rgb == RED || *rgb == AMBER;
                let (f2, px2, rgb2) = match panel {
                    6 => {
                        let dim = *rgb == DIM || *rgb == HEAD;
                        // a little larger, but never wider than its space
                        let mut p2 = (*px as f32 * 1.35) as i32;
                        let w0 = draw::measure(s, Face::Lcd, p2).0;
                        if w0 > *ow && w0 > 0 {
                            p2 = ((p2 as f32) * (*ow as f32 / w0 as f32)).floor().max(6.0) as i32;
                        }
                        (Face::Lcd, p2,
                         if alert { darken(cb(*rgb), 0.55) } else if dim { 0x4A5638 } else { 0x1C2214 })
                    }
                    7 => (*face, *px, if *rgb == DIM || *rgb == HEAD { 0x5C6775 } else { darken(cb(*rgb), 0.55) }),
                    _ => (*face, *px, cb(*rgb)),
                };
                cv.text_a(ox0 + ox, oy0 + oy, *ow, *oh, s, f2, px2, rgb2, *align, 1.0, shadow);
            }
            Op::Fill { x: ox, y: oy, w: ow, h: oh, rgb, a } => {
                cv.fill(ox0 + ox, oy0 + oy, *ow, *oh, cb(*rgb), *a);
            }
            Op::Round { x: ox, y: oy, w: ow, h: oh, r, rgb, a } => {
                cv.round_rect(ox0 + ox, oy0 + oy, *ow, *oh, *r, *rgb, *a);
            }
            Op::Line { pts, width, rgb, a } => {
                let p: Vec<(f32, f32)> = pts.iter().map(|(px, py)| (px + ox0 as f32, py + oy0 as f32)).collect();
                cv.polyline(&p, *width, cb(*rgb), *a);
            }
            Op::Poly { pts, rgb, a } => {
                let p: Vec<(f32, f32)> = pts.iter().map(|(px, py)| (px + ox0 as f32, py + oy0 as f32)).collect();
                cv.fill_poly(&p, cb(*rgb), *a);
            }
            Op::Ring { cx: rx, cy: ry, r, th, frac, rgb } => {
                cv.ring(rx + ox0 as f32, ry + oy0 as f32, *r, *th, *frac, cb(*rgb), 0xFFFFFF, 0.14);
            }
        }
    }
}

/// A reading's alert level now: 0 fine, 1 warning, 2 critical (for the dashboard).
pub fn level_now(key: &str) -> u8 {
    STATE.lock().unwrap().as_ref().and_then(|s| s.snap.levels.get(key).copied()).unwrap_or(0)
}

/// A reading as the overlay shows it now (for the settings window).
pub fn text_now(key: &str) -> String {
    if key == "threads" || (key == "cpu" && settings::get().cpu_threads) {
        let n = crate::sensors::thread_loads().len();
        return if n == 0 { "--".into() } else { format!("{n} threads") };
    }
    text_plain(key)
}

/// A reading's figure as a number, even where the overlay shows it another
/// way (CPU use as thread bars): for the Sensors tiles.
pub fn text_plain(key: &str) -> String {
    let g = STATE.lock().unwrap();
    match g.as_ref() {
        Some(state) => {
            let mut st = settings::get();
            st.cpu_threads = false;
            shown_with(key, &state.snap, &st)
        }
        None => "--".into(),
    }
}

/// The overlay's picture for the settings window's preview.
pub fn preview(st: &Settings) -> Canvas {
    let g = STATE.lock().unwrap();
    match g.as_ref() {
        Some(state) => {
            let (_, graph, _) = crate::frames::current(3.0);
            compose(st, &state.snap, graph.as_ref(), &state.hist)
        }
        None => compose(st, &Snap::default(), None, &HashMap::new()),
    }
}

/// The overlay as it would sit on screen: each part with its spot (one part,
/// or with Split one per spot in use), for the settings window's previews.
pub fn preview_parts(st: &Settings) -> Vec<(i32, Canvas)> {
    if !st.split {
        return vec![(st.place.clamp(0, 8), preview(st))];
    }
    let g = STATE.lock().unwrap();
    let empty = HashMap::new();
    let (snap, hist) = match g.as_ref() {
        Some(state) => (state.snap.clone(), &state.hist),
        None => (Snap::default(), &empty),
    };
    let (_, graph, _) = crate::frames::current(3.0);
    let frame_spot = st.split_at[0];
    let mut out = Vec::new();
    for spot in 0..9i32 {
        let here = (0..GROUPS.len()).any(|g| st.split_at[g] == spot) || spot == frame_spot;
        if !here {
            continue;
        }
        let pick = |g: usize| st.split_at[g] == spot;
        if let Some(cv) = compose_sel(st, &snap, graph.as_ref(), hist, &pick, spot == frame_spot, spot == frame_spot, spot) {
            out.push((spot, cv));
        }
    }
    out
}

// ---- the window ---------------------------------------------------------------

// ---- glass panes ------------------------------------------------------------------
//
// Windows frosts the whole of a window, gaps and all. So the overlay's own
// windows are never frosted: each panel and pop-up gets a frosted pane of its
// own, exactly its size, just behind it. Glass on or off only shows or hides
// the panes, and a pane is only moved when its panel moves or changes size.

struct Pane {
    h: HWND,
    spot: usize,
    /// where it is now (x, y, w, h) and its shape, when shown
    at: Option<((i32, i32, i32, i32), Vec<(i32, i32, i32, i32, i32)>)>,
}

/// Every pane made (spot, window), for the tests.
static PANE_LIST: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

thread_local! {
    static PANES: std::cell::RefCell<Vec<Pane>> = const { std::cell::RefCell::new(Vec::new()) };
}

unsafe fn new_pane() -> HWND {
    let cls = wide("FrameLensFPSOverlay");
    let h = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        cls.as_ptr(), wide("FrameLens FPS glass").as_ptr(), WS_POPUP,
        0, 0, 10, 10, null_mut(), null_mut(), GetModuleHandleW(null()), null(),
    );
    if !h.is_null() {
        set_blur(h, true);
    }
    h
}

/// The panes behind one spot's window: one per glass panel in the picture
/// just made (`glass` false: none), the rest hidden.
unsafe fn panes_for(spot: usize, main: HWND, wx: i32, wy: i32, glass: bool) {
    let glass = glass && !PANES_OFF.load(Ordering::Relaxed);
    let want: Vec<((i32, i32, i32, i32), Vec<(i32, i32, i32, i32, i32)>)> = if glass {
        GLASS_AT.with(|g| g.borrow().iter().map(|((x, y, w, h), sh)| ((wx + x, wy + y, *w, *h), sh.clone())).collect())
    } else {
        Vec::new()
    };
    PANES.with(|pp| {
        let mut pp = pp.borrow_mut();
        let have = pp.iter().filter(|p| p.spot == spot).count();
        for _ in have..want.len() {
            let h = new_pane();
            if h.is_null() {
                break;
            }
            pp.push(Pane { h, spot, at: None });
            PANE_LIST.lock().unwrap().push((spot, h as usize));
        }
        let mut n = 0;
        for p in pp.iter_mut().filter(|p| p.spot == spot) {
            match want.get(n) {
                Some(w) => {
                    if p.at.as_ref() != Some(w) {
                        let ((x, y, bw, bh), shapes) = w;
                        let resized = p.at.as_ref().map_or(true, |a| a.0 .2 != *bw || a.0 .3 != *bh || a.1 != *shapes);
                        if resized {
                            // its shape: the panel's rounded corners (a bubble: the
                            // bubble and its capsule); Windows owns the region after
                            let rgn = CreateRectRgn(0, 0, 0, 0);
                            if !rgn.is_null() {
                                for &(sx, sy, sw, sh, sr) in shapes {
                                    let part = CreateRoundRectRgn(sx, sy, sx + sw + 1, sy + sh + 1, 2 * sr, 2 * sr);
                                    if !part.is_null() {
                                        CombineRgn(rgn, rgn, part, RGN_OR);
                                        DeleteObject(part);
                                    }
                                }
                                if SetWindowRgn(p.h, rgn, 0) == 0 {
                                    DeleteObject(rgn);
                                }
                            }
                        }
                        // all but see-through, so Windows keeps it on screen
                        let mut cv = Canvas::new((*bw).max(1), (*bh).max(1));
                        cv.px.fill(0x0100_0000);
                        draw::present_layered(p.h, &cv, *x, *y);
                        p.at = Some(w.clone());
                    }
                    if IsWindowVisible(p.h) == 0 {
                        // shown straight into its place under the panel, never above it
                        SetWindowPos(p.h, main, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    }
                }
                None => {
                    if IsWindowVisible(p.h) != 0 {
                        ShowWindow(p.h, SW_HIDE);
                    }
                }
            }
            n += 1;
        }
    });
}

/// Hide the panes of the spots `keep` says no to.
fn panes_hide(keep: &dyn Fn(usize) -> bool) {
    PANES.with(|pp| {
        for p in pp.borrow().iter() {
            if !keep(p.spot) {
                unsafe {
                    if IsWindowVisible(p.h) != 0 {
                        ShowWindow(p.h, SW_HIDE);
                    }
                }
            }
        }
    });
}

/// Put the overlay's windows back in order above the game, in one go (so
/// nothing shows above what should cover it for even a moment): the small
/// windows on top, then each spot's window with its glass panes just under it.
unsafe fn restack() {
    let mut order: Vec<HWND> = Vec::new();
    let vis = |w: HWND| !w.is_null() && IsWindowVisible(w) != 0;
    for w in [PACE_WIN.load(Ordering::Relaxed), THREADS_WIN.load(Ordering::Relaxed), CAUSE_WIN.load(Ordering::Relaxed),
              THR_WIN.load(Ordering::Relaxed), LIVE_WIN.load(Ordering::Relaxed)] {
        if vis(w as HWND) {
            order.push(w as HWND);
        }
    }
    let panes: Vec<(usize, HWND)> = PANES.with(|pp| pp.borrow().iter().map(|p| (p.spot, p.h)).collect());
    for i in 0..9 {
        let w = win(i);
        if vis(w) {
            order.push(w);
            for &(sp, ph) in &panes {
                if sp == i && vis(ph) {
                    order.push(ph);
                }
            }
        }
    }
    if order.is_empty() {
        return;
    }
    let mut d = BeginDeferWindowPos(order.len() as i32);
    let mut prev = HWND_TOPMOST;
    for w in order {
        if d.is_null() {
            return;
        }
        d = DeferWindowPos(d, w, prev, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        prev = w;
    }
    if !d.is_null() {
        EndDeferWindowPos(d);
    }
    panes_check();
}

/// Set when Windows didn't keep a pane under its panel (it would frost over
/// the figures): the panes are dropped and the panel's own window is frosted
/// whole instead, as before 2.44.
static PANES_OFF: AtomicBool = AtomicBool::new(false);

/// Every pane on show must sit under its spot's window; if one doesn't, the
/// panes are given up (see PANES_OFF).
unsafe fn panes_check() {
    let panes: Vec<(usize, HWND)> = PANES.with(|pp| pp.borrow().iter().map(|p| (p.spot, p.h)).collect());
    for (sp, ph) in panes {
        let main = win(sp);
        if main.is_null() || IsWindowVisible(ph) == 0 || IsWindowVisible(main) == 0 {
            continue;
        }
        // walk down from the panel: the pane must come after it
        let mut w = GetWindow(main, GW_HWNDNEXT);
        let mut below = false;
        for _ in 0..400 {
            if w.is_null() {
                break;
            }
            if w == ph {
                below = true;
                break;
            }
            w = GetWindow(w, GW_HWNDNEXT);
        }
        if !below && !PANES_OFF.swap(true, Ordering::Relaxed) {
            crate::log("glass panes: a pane went above its panel; frosting the panel's window instead");
            panes_hide(&|_| false);
            refresh(true);
            return;
        }
    }
}

/// The lowest small window on show (the graph, thread bars, notes): a spot's
/// window shown goes just under it, so it never covers them for a moment.
unsafe fn small_floor() -> HWND {
    for w in [LIVE_WIN.load(Ordering::Relaxed), THR_WIN.load(Ordering::Relaxed), CAUSE_WIN.load(Ordering::Relaxed),
              THREADS_WIN.load(Ordering::Relaxed), PACE_WIN.load(Ordering::Relaxed)] {
        let w = w as HWND;
        if !w.is_null() && IsWindowVisible(w) != 0 {
            return w;
        }
    }
    HWND_TOPMOST
}

/// Windows' blur behind the window (the frosted glass look), on or off.
unsafe fn set_blur(h: HWND, on: bool) {
    #[repr(C)]
    struct Accent {
        state: u32,
        flags: u32,
        colour: u32,
        anim: u32,
    }
    #[repr(C)]
    struct Data {
        attr: u32,
        data: *mut c_void,
        size: usize,
    }
    let u = LoadLibraryW(wide("user32.dll").as_ptr());
    if let Some(f) = GetProcAddress(u, b"SetWindowCompositionAttribute\0".as_ptr()) {
        let f: unsafe extern "system" fn(HWND, *mut Data) -> i32 = std::mem::transmute(f);
        let mut a = Accent { state: if on { 3 } else { 0 }, flags: 0, colour: 0, anim: 0 };
        let mut d = Data { attr: 19, data: &mut a as *mut _ as *mut c_void, size: std::mem::size_of::<Accent>() };
        f(h, &mut d);
    }
}

// ---- readings with no data ------------------------------------------------------
//
// A reading that has never had data steps out of the overlay after 5 seconds
// (no sensor for it, or HWiNFO64 isn't running); one that has had data stays
// through a gap and only steps out after a minute without any. It comes back
// the moment it has data again. The frame readings always stay.

static DATA_SEEN: Mutex<Option<HashMap<&'static str, (Instant, Option<Instant>)>>> = Mutex::new(None);

fn track_data(s: &Snap) {
    let mut g = DATA_SEEN.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    let now = Instant::now();
    for x in METRICS {
        if x.group == 0 || settings::is_text(x.key) {
            continue;
        }
        let e = m.entry(x.key).or_insert((now, None));
        if num(x.key, s).is_some() {
            e.1 = Some(now);
        }
    }
}

/// No data to show for this reading (see above); false while still finding out.
pub fn no_data(key: &str) -> bool {
    let g = DATA_SEEN.lock().unwrap();
    let Some(m) = g.as_ref() else { return false };
    match m.get(key) {
        Some((first, None)) => first.elapsed().as_secs_f64() >= 5.0,
        Some((_, Some(last))) => last.elapsed().as_secs_f64() >= 60.0,
        None => false,
    }
}

/// The settings with readings that have no data turned off, when chosen.
pub fn without_no_data(mut st: Settings) -> Settings {
    if st.hide_na {
        for (i, x) in METRICS.iter().enumerate() {
            if st.on[i] && no_data(x.key) {
                st.on[i] = false;
            }
        }
    }
    st
}

/// Take a fresh reading of everything (four times a second).
fn take_snap(st: &Settings) -> Snap {
    let (fs, _, status) = crate::frames::current(0.0);
    let r = crate::readings().lock().unwrap().clone();
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let game = fs.as_ref().map(|f| {
        crate::game_title(f.pid, &f.exe)
    }).unwrap_or_default();
    let (mut pops, levels) = crate::alerts::check(st, &r, fs.as_ref(), &hw, &game);
    // testing only (FLFPS_FAKE_POP): two critical pop-ups wider than the panel
    if crate::testenv("FLFPS_FAKE_POP").is_ok() {
        pops.push(Popup { level: 2, title: "FPS drops below \u{b7} DEATH STRANDING DIRECTOR'S CUT".into(), value: "24".into(), hidden: false });
        pops.push(Popup { level: 2, title: "Latency \u{b7} DEATH STRANDING DIRECTOR'S CUT".into(), value: "113 ms".into(), hidden: true });
    }
    // a short note for two seconds after RESET FIGURES
    let reset = crate::frames::RESET_NOTE.load(Ordering::Relaxed);
    let now_s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if reset > 0 && now_s.saturating_sub(reset) < 2 {
        pops.push(Popup { level: 0, title: "Frame figures reset".into(), value: String::new(), hidden: false });
    }
    Snap { r, fs, status, game, pops, levels, hw, at: Some(Instant::now()) }
}

/// Redraw just the moving parts from the kept picture. False when there's none.
fn graph_redraw(st: &Settings, snap: &Snap, spot: i32) -> bool {
    GCACHE.with(|c| {
        let mut c = c.borrow_mut();
        let Some(gc) = c.iter_mut().find(|g| g.spot == spot) else { return false };
        if let Some((lcv, lbase, f, lpos)) = gc.live.as_mut() {
            // just the graph's own small window
            let lh = LIVE_WIN.load(Ordering::Relaxed) as HWND;
            if lh.is_null() || lbase.len() != lcv.px.len() {
                return false;
            }
            lcv.px.copy_from_slice(lbase);
            draw_ftg(lcv, *f, st, snap);
            unsafe { draw::present_layered(lh, lcv, lpos.0, lpos.1) };
            return true;
        }
        if gc.base.len() != gc.cv.px.len() {
            return false;
        }
        let h = win(spot as usize);
        if h.is_null() {
            return false;
        }
        gc.cv.px.copy_from_slice(&gc.base);
        if let Some(f) = gc.ftg {
            draw_ftg(&mut gc.cv, f, st, snap);
        }
        unsafe { draw::present_layered(h, &gc.cv, gc.pos.0, gc.pos.1) };
        true
    })
}

/// For four seconds after a stutter: a small note beside the overlay with
/// its likely cause.
fn draw_cause(st: &Settings) {
    static SHOWN: std::sync::Mutex<Option<(i64, i32, i32)>> = std::sync::Mutex::new(None);
    let h = CAUSE_WIN.load(Ordering::Relaxed) as HWND;
    if h.is_null() {
        return;
    }
    let shown = st.overlay && !crate::bench::hides_overlay(st) && FULL_NOW.load(Ordering::Relaxed);
    let cause = crate::clues::latest().filter(|c| c.at.elapsed().as_secs_f32() < 4.0 && st.stutter_mode > 0 && st.stutter_why && shown);
    // the card's lines: heading, its right-hand note, the big line, the small one, colour, key
    let c: Option<(String, String, String, String, u32, i64)> = match cause {
        Some(c) => Some((format!("STUTTER {:.0} ms", c.ms), "likely cause".into(), crate::clues::CAUSES[c.cause as usize].into(),
                         c.evidence.clone(), crate::clues::CAUSE_RGB[c.cause as usize], c.unix_ms)),
        None => crate::screen::tip_now(st).filter(|_| shown).map(|t| (format!("FPS ABOVE {} HZ", crate::screen::hz()), "tip".into(),
                         t, "Above the refresh rate: tearing or extra lag".into(), 0x4FC3F7, -1)),
    };
    // a learning run (App settings, Hardware): a quiet note with its progress
    let c = c.or_else(|| crate::tuning::learning().filter(|_| shown).map(|(secs, _, _)| {
        let wait = crate::tuning::learn_wait();
        let m = |s: f64| { let s = s.max(0.0) as i64; format!("{}:{:02}", s / 60, s % 60) };
        ("LEARNING STOCK".into(), format!("{} / {}", m(secs), m(crate::tuning::LEARN_SECS)),
         "Keep the game running at stock".into(),
         if wait.is_empty() { "Counts while the GPU is busy. Nothing is changed".into() }
         else if wait.starts_with("Paused") { "Paused: tuning isn't at stock (see Hardware)".into() }
         else { wait.split(':').next().unwrap_or("").to_string() },
         0x7FDBFF, -2 - secs as i64 - if wait.is_empty() { 0 } else { 1_000_000 })
    }));
    unsafe {
        let spot = if st.split { st.split_at[0] } else { st.place };
        let ow = win(spot as usize);
        let Some(c) = c.filter(|_| !ow.is_null() && IsWindowVisible(ow) != 0) else {
            if IsWindowVisible(h) != 0 {
                ShowWindow(h, SW_HIDE);
            }
            *SHOWN.lock().unwrap() = None;
            return;
        };
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetWindowRect(ow, &mut r);
        let k = ov_k(st);
        let px = |v: f64| (v * k).round() as i32;
        let (w, hh) = (px(260.0), px(66.0));
        let mon = MonitorFromWindow(ow, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        // beside the overlay: on the left if there's room, else on the right
        let x = if r.left - w - px(8.0) >= mi.rcMonitor.left { r.left - w - px(8.0) } else { r.right + px(8.0) };
        // level with the frame section (the stutter's own section), kept on screen
        let fy = FRAME_IN_WIN.lock().unwrap().map_or(0, |f| f.0);
        let y = (r.top + fy).min(mi.rcMonitor.bottom - hh).max(mi.rcMonitor.top);
        let key = (c.5, x, y);
        if *SHOWN.lock().unwrap() == Some(key) {
            return;
        }
        *SHOWN.lock().unwrap() = Some(key);
        let rgb = c.4;
        let mut cv = Canvas::new(w, hh);
        cv.round_rect(0, 0, w, hh, px(4.0) as f32, 0x0A0D12, 0.92);
        cv.fill(0, 0, px(3.0), hh, rgb, 1.0);
        cv.text(px(12.0), px(6.0), w - px(20.0), px(16.0), &c.0, Face::OMono, px(11.0), if c.5 < 0 { rgb } else { RED }, LEFT);
        cv.text(px(12.0), px(6.0), w - px(22.0), px(16.0), &c.1, Face::OMedium, px(10.0), DIM, RIGHT);
        let big = if c.5 < 0 { px(12.5) } else { px(14.0) };
        cv.text(px(12.0), px(22.0), w - px(20.0), px(22.0), &c.2, Face::OBold, big, rgb, LEFT);
        cv.text(px(12.0), px(44.0), w - px(20.0), px(16.0), &c.3, Face::OMedium, px(11.0), 0xB4BCC6, LEFT);
        draw::present_layered(h, &cv, x, y);
        if IsWindowVisible(h) == 0 {
            ShowWindow(h, SW_SHOWNOACTIVATE);
        }
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

// ---- frame pacing: FPS, frame time and latency on one timeline -------------------------
//
// One panel in its own small window: shown and real FPS on top (shaded by what
// holds the game back), the real frames' time and PC latency below, all over
// the same 1, 2 or 5 minutes, with each stutter marked through all three.
// Sampled four times a second from what FrameLens already reads (PresentMon);
// drawn again only when a new sample comes.

struct PaceSample {
    at: Instant,
    shown: f32,
    real: f32,
    ft: f32,
    lat: f32,
    bound: u8, // 1 GPU, 2 CPU, 0 neither (capped or unknown)
}

struct Pace {
    s: VecDeque<PaceSample>,
    stut: VecDeque<(Instant, f32, u8)>, // when, frame ms, cause
    last_cause: i64,
    pid: u32,
    fg: bool,
}

static PACE: Mutex<Option<Pace>> = Mutex::new(None);

fn pace_sample(s: &Snap) {
    let mut g = PACE.lock().unwrap();
    let p = g.get_or_insert_with(|| Pace { s: VecDeque::new(), stut: VecDeque::new(), last_cause: 0, pid: 0, fg: false });
    let Some(f) = s.fs.as_ref() else { return };
    // a new game starts its own timeline
    if f.pid != p.pid {
        p.s.clear();
        p.stut.clear();
        p.pid = f.pid;
    }
    let now = Instant::now();
    let real = f.rendered.unwrap_or(f.fps) as f32;
    p.fg = f.rendered.is_some();
    p.s.push_back(PaceSample {
        at: now,
        shown: f.fps as f32,
        real,
        ft: if real > 0.0 { 1000.0 / real } else { f32::NAN },
        lat: f.lat.map_or(f32::NAN, |v| v as f32),
        bound: match f.bottleneck.as_deref() { Some("GPU BOUND") => 1, Some("CPU BOUND") => 2, _ => 0 },
    });
    while p.s.front().map_or(false, |x| x.at.elapsed().as_secs_f64() > 302.0) {
        p.s.pop_front();
    }
    if let Some(c) = crate::clues::latest() {
        if c.unix_ms != p.last_cause && c.at.elapsed().as_secs_f32() < 5.0 {
            p.last_cause = c.unix_ms;
            p.stut.push_back((c.at, c.ms, c.cause));
        }
    }
    while p.stut.front().map_or(false, |x| x.0.elapsed().as_secs_f64() > 302.0) {
        p.stut.pop_front();
    }
}

/// The frame pacing panel's scale (its 560 × 236 to pixels): its size as a
/// share of its screen's height (12, 16, 21 or 26%), at most 40% of the
/// screen's width, and never so small its labels can't be read.
fn pace_k(st: &Settings) -> f64 {
    let (sw, sh) = unsafe {
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(target_monitor(st), &mut mi);
        ((mi.rcMonitor.right - mi.rcMonitor.left).max(640) as f64, (mi.rcMonitor.bottom - mi.rcMonitor.top).max(480) as f64)
    };
    let share = [0.12, 0.16, 0.21, 0.26][st.pace_size.clamp(0, 3) as usize];
    let k = (sh * share / 236.0).min(sw * 0.40 / 560.0);
    k.max(0.70 * mon_dpi(st))
}


/// The CPU thread panel: every logical processor's clock and use, from
/// Windows, in its own window at its own spot, one under another or across.
fn draw_threads(st: &Settings, show: bool, snap: &Snap, hist: &HashMap<&'static str, VecDeque<f32>>) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let h = THREADS_WIN.load(Ordering::Relaxed) as HWND;
    if h.is_null() {
        return;
    }
    unsafe {
        let th = if show && st.thr_panel { crate::winsens::cpu_threads() } else { Vec::new() };
        if !show || !st.thr_panel {
            if IsWindowVisible(h) != 0 {
                ShowWindow(h, SW_HIDE);
            }
            LAST.lock().unwrap().clear();
            return;
        }
        // redraw only when something on it changed (the style included)
        let sig = format!("{:?}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}", th.iter().map(|(c, u)| (c.round() as i64, u.round() as i64)).collect::<Vec<_>>(),
                          st.thr_spot, st.thr_across, st.scale, st.gap, st.nudge_x * 10000 + st.nudge_y,
                          st.style_of(2), st.accent(), st.background, st.horizontal, st.combined_now());
        {
            let mut l = LAST.lock().unwrap();
            if *l == sig && IsWindowVisible(h) != 0 {
                return;
            }
            *l = sig;
        }
        // in the overlay's own style (the CPU section's, when mixing by section)
        let mut sc = st.clone();
        sc.style_all = st.style_of(2);
        sc.mix = false;
        THR_ONLY.with(|v| v.set(true));
        let made = compose_sel(&sc, snap, None, hist, &|_| false, false, false, st.thr_spot.clamp(0, 8));
        THR_ONLY.with(|v| v.set(false));
        if let Some(cv) = made {
            let (x, y) = place_xy(st, st.thr_spot.clamp(0, 8), cv.w, cv.h);
            draw::present_layered(h, &cv, x, y);
            if IsWindowVisible(h) == 0 {
                ShowWindow(h, SW_SHOWNOACTIVATE);
            }
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            return;
        }
        let k = ov_k(st);
        let px = |v: f64| (v * k).round() as i32;
        let (lab_px, num_px, head_px) = (px(11.0), px(12.5), px(11.0));
        let n = th.len();
        let lab_w = draw::measure(&format!("CPU {}", n.saturating_sub(1).max(10)), Face::OMedium, lab_px).0;
        let clk_w = draw::measure("0000 MHz", Face::OMono, num_px).0;
        let pct_w = draw::measure("100%", Face::OMono, num_px).0;
        let gap = px(8.0);
        let item_w = lab_w + gap + clk_w + gap + pct_w;
        let pad = px(10.0);
        let row_h = px(19.0);
        let title_h = px(20.0);
        let mon = target_monitor(st);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let scr_w = mi.rcMonitor.right - mi.rcMonitor.left;
        let scr_h = mi.rcMonitor.bottom - mi.rcMonitor.top;
        // how many columns: across, as many as fit the screen; down, more than
        // one only when the list would be taller than most of the screen
        let col_gap = px(18.0);
        let cols = if n == 0 {
            1
        } else if st.thr_across {
            (((scr_w as f64 * 0.94) as i32 - 2 * pad + col_gap) / (item_w + col_gap)).max(1).min(n as i32) as usize
        } else {
            let fit = (((scr_h as f64 * 0.8) as i32 - title_h - 2 * pad) / row_h).max(4) as usize;
            let by_count = if n > 16 { 2 } else { 1 };
            by_count.max((n + fit - 1) / fit)
        };
        let rows = if n == 0 { 1 } else { (n + cols - 1) / cols };
        let w = 2 * pad + cols as i32 * item_w + (cols as i32 - 1) * col_gap;
        let hh = 2 * pad + title_h + rows as i32 * row_h;
        let w = w.max(draw::measure("CPU THREADS \u{b7} WAITING", Face::OBold, head_px).0 + 2 * pad);
        let mut cv = Canvas::new(w, hh);
        cv.round_rect(0, 0, w, hh, px(4.0) as f32, 0x0A0D12, if st.background == 2 { 0.96 } else { 0.86 });
        cv.fill(0, 0, px(3.0), hh, st.accent(), 1.0);
        cv.text(pad, pad - px(2.0), w - 2 * pad, title_h, if n == 0 { "CPU THREADS \u{b7} WAITING" } else { "CPU THREADS" },
                Face::OBold, head_px, HEAD, LEFT);
        for (i, (clk, use_)) in th.iter().enumerate() {
            // across: fill each row left to right; down: fill each column top to bottom
            let (c, r) = if st.thr_across { (i % cols, i / cols) } else { (i / rows, i % rows) };
            let x = pad + c as i32 * (item_w + col_gap);
            let y = pad + title_h + r as i32 * row_h;
            cv.text(x, y, lab_w, row_h, &format!("CPU {i}"), Face::OMedium, lab_px, DIM, LEFT);
            let ct = if clk.is_finite() { format!("{clk:.0} MHz") } else { "-- MHz".into() };
            cv.text(x + lab_w + gap, y, clk_w, row_h, &ct, Face::OMono, num_px, 0xE6EDF3, RIGHT);
            let uc = if *use_ >= 90.0 { RED } else if *use_ >= 70.0 { AMBER } else { GOOD };
            cv.text(x + lab_w + gap + clk_w + gap, y, pct_w, row_h, &format!("{use_:.0}%"), Face::OMono, num_px, uc, RIGHT);
        }
        let (x, y) = place_xy(st, st.thr_spot.clamp(0, 8), w, hh);
        draw::present_layered(h, &cv, x, y);
        if IsWindowVisible(h) == 0 {
            ShowWindow(h, SW_SHOWNOACTIVATE);
        }
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// The benchmark overlay, when a run is counting down, recording or done.
fn draw_bench(st: &Settings) {
    let h = BENCH_WIN.load(Ordering::Relaxed) as HWND;
    if h.is_null() {
        return;
    }
    unsafe {
        let mon = target_monitor(st);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let m = mi.rcMonitor;
        let k = ov_k(st);
        // where the normal overlay is, for the badge that sits beside it
        let spot = if st.split { st.split_at[0] } else { st.place };
        let ow = win(spot as usize);
        let orect = if !ow.is_null() && IsWindowVisible(ow) != 0 {
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            GetWindowRect(ow, &mut r);
            Some((r.left, r.top, r.right, r.bottom))
        } else {
            None
        };
        match crate::bench::picture(k, (m.left, m.top, m.right, m.bottom), orect) {
            Some((cv, x, y)) => {
                draw::present_layered(h, &cv, x, y);
                if IsWindowVisible(h) == 0 {
                    ShowWindow(h, SW_SHOWNOACTIVATE);
                }
                SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            None => {
                if IsWindowVisible(h) != 0 {
                    ShowWindow(h, SW_HIDE);
                }
            }
        }
    }
}

/// Where a picture of this size goes for a spot on the screen.
unsafe fn place_xy(st: &Settings, spot: i32, w: i32, h: i32) -> (i32, i32) {
    let mon = target_monitor(st);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(mon, &mut mi);
    let m = mi.rcMonitor;
    let d = mon_dpi(st);
    let gap = (st.gap as f64 * d).round() as i32;
    let x = match spot % 3 {
        0 => m.left + gap,
        1 => (m.left + m.right - w) / 2,
        _ => m.right - w - gap,
    } + (st.nudge_x as f64 * d) as i32;
    let y = match spot / 3 {
        0 => m.top + gap,
        1 => (m.top + m.bottom - h) / 2,
        _ => m.bottom - h - gap,
    } + (st.nudge_y as f64 * d) as i32;
    (x, y)
}

/// Redraw: values are read four times a second; the graph moves every frame.
/// The overlay's own thread: it draws there, so a busy settings window (or a
/// dialog) can never hold the overlay up.
static OVERLAY_TID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
const WM_FORCE: u32 = WM_APP + 6;

/// Redraw the overlay. From another thread it asks the overlay's thread to.
pub fn refresh(force: bool) {
    let tid = OVERLAY_TID.load(Ordering::Relaxed);
    if tid != 0 && unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() } != tid {
        let h = hwnd();
        if !h.is_null() {
            unsafe { PostMessageW(h, WM_FORCE, force as usize, 0) };
        }
        return;
    }
    refresh_here(force);
}

fn refresh_here(force: bool) {
    if hwnd().is_null() {
        return;
    }
    // a game profile switched on or off: new colours and font, full redraw
    let force = force || {
        let changed = settings::PROFILE_CHANGED.swap(false, std::sync::atomic::Ordering::Relaxed);
        if changed {
            settings::side_effects();
        }
        changed
    };
    let st = settings::get();
    crate::frames::STUT_CFG.store((st.stutter_mode.clamp(0, 2) * 16 + st.stutter_sens.clamp(0, 2)) as u32,
                                  std::sync::atomic::Ordering::Relaxed);
    // a new stutter: show it straight away, not at the next quarter second
    static SEEN_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let seq = crate::frames::STUT_SEQ.load(std::sync::atomic::Ordering::Relaxed);
    let new_stutter = SEEN_SEQ.swap(seq, std::sync::atomic::Ordering::Relaxed) != seq;
    let mut g = STATE.lock().unwrap();
    let state = g.get_or_insert_with(|| State { snap: Snap::default(), hist: HashMap::new(), last_sig: String::new(), blur: [None; 9] });
    let stale = new_stutter || state.snap.at.map_or(true, |t| t.elapsed().as_millis() >= 250);
    let t_snap = Instant::now();
    STEPS.with(|s| s.set((0.0, 0.0, 0.0)));
    if stale || force {
        state.snap = take_snap(&st);
        for m in METRICS {
            if settings::is_text(m.key) {
                continue;
            }
            if let Some(v) = num(m.key, &state.snap) {
                let q = state.hist.entry(m.key).or_default();
                if q.len() >= 120 {
                    q.pop_front();
                }
                q.push_back(v as f32);
            }
        }
    }
    if stale || force {
        track_data(&state.snap);
        FG_NOW.store(state.snap.fs.as_ref().map_or(false, |f| f.rendered.is_some()), Ordering::Relaxed);
    }
    // readings with nothing to show step out (HIDE READINGS WITH NO DATA)
    let st = without_no_data(st);
    let game_on = state.snap.fs.is_some();
    let snap_ms = t_snap.elapsed().as_secs_f64() * 1000.0;
    let t_side = Instant::now();
    // a benchmark run: its own overlay, and the normal one steps aside
    crate::bench::tick();
    draw_bench(&st);
    draw::set_sup_units(st.units_sup);
    units_changed(st.units_sup);
    crate::screen::tick(state.snap.fs.as_ref().map(|f| f.pid), state.snap.fs.as_ref().map(|f| f.fps));
    track(&st, &state.snap, game_on);
    let view = pick_view(&st, game_on);
    // quiet mode holds Windows notifications back while the game runs
    let hold = game_on && st.overlay && st.game_mode != 0 && st.quiet_hold;
    if QUIET_HOLD.swap(hold, Ordering::Relaxed) && !hold {
        crate::hud::release_held();
    }
    let show = view == View::Full;
    FULL_NOW.store(show, Ordering::Relaxed);
    draw_cause(&st);
    draw_threads(&st, show && !st.combined_now(), &state.snap, &state.hist);
    if stale || force {
        pace_sample(&state.snap);
    }
    draw_pace(&st, show && game_on, stale || force);
    let side_ms = t_side.elapsed().as_secs_f64() * 1000.0;
    STEPS.with(|s| s.set((snap_ms, side_ms, 0.0)));
    let t_pic = Instant::now();
    struct PicTime(Instant);
    impl Drop for PicTime {
        fn drop(&mut self) {
            let ms = self.0.elapsed().as_secs_f64() * 1000.0;
            STEPS.with(|s| { let (a, b, _) = s.get(); s.set((a, b, ms)); });
        }
    }
    let _pic = PicTime(t_pic);
    // quiet, strip or summary: a small picture of its own
    static LAST_VIEW: Mutex<Option<View>> = Mutex::new(None);
    let changed = LAST_VIEW.lock().unwrap().replace(view) != Some(view);
    if !show && view != View::Off {
        live_hide();
        thr_hide();
        panes_hide(&|_| false);
        if stale || force || changed || (view == View::Small && util_moving()) {
            draw_little(&st, &state.snap, view, &mut state.blur);
        }
        state.last_sig.clear();
        return;
    }
    unsafe {
        if !show {
            state.last_sig.clear();
            live_hide();
            thr_hide();
            panes_hide(&|_| false);
            for i in 0..9 {
                let h = win(i);
                if !h.is_null() && IsWindowVisible(h) != 0 {
                    ShowWindow(h, SW_HIDE);
                }
            }
            return;
        }
    }
    // the frame time graph panel moves every redraw too
    let ftg_on = st.ftg_on && st.on[settings::metric("ft")] && game_on;
    crate::draw::OUTLINE.store(st.outline && st.style_all == 5, Ordering::Relaxed);
    let live_on = ftg_on;
    // the thread bars glide too: let every check reach them, graph or not
    let bars_on = st.cpu_threads && st.on[settings::metric("cpu")];
    if !live_on && !bars_on && !force && !stale {
        return;
    }
    let vals: Vec<String> = METRICS.iter().map(|m| shown_with(m.key, &state.snap, &st)).collect();
    let flash = stutter_flash(&state.snap, &st);
    let bars: String = if bars_on {
        threads_shown().iter().map(|v| ((v / 4.0).round() as u8 + b'a') as char).collect()
    } else {
        String::new()
    };
    let sig = format!("{}|{}|{}|{}|{:?}|{}", vals.join("|"), state.snap.pops.len(), state.snap.game, state.snap.status,
                      flash.map(|(_, f)| f), bars.len());
    // the thread bars moved: only their own small window is redrawn
    static LAST_BARS: Mutex<String> = Mutex::new(String::new());
    let bars_moved = { let mut l = LAST_BARS.lock().unwrap(); let m = *l != bars; *l = bars.clone(); m };
    if !force && sig == state.last_sig && bars_moved && !bars.is_empty() {
        thr_redraw();
    }
    if !live_on && !force && sig == state.last_sig {
        return;
    }
    // only the bar or the graph moved: redraw just the spots that hold them
    let graph_only = live_on && !force && sig == state.last_sig;
    if graph_only {
        // the graph moves 60 times a second: moves fall due every 1/60 s; a redraw that comes within
        // 3 ms of the next one due takes it, so 60 a second holds even when
        // redraws come every 11 ms (180 Hz, every 2nd refresh)
        static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
        let every = Duration::from_secs_f64(1.0 / 60.0);
        let now = Instant::now();
        let mut n = NEXT.lock().unwrap();
        if let Some(due) = *n {
            if now + Duration::from_millis(3) < due {
                return;
            }
            // behind by more than a move (a pause): start again from now
            *n = Some(if now > due + every { now + every } else { due + every });
        } else {
            *n = Some(now + every);
        }
    }
    state.last_sig = sig;
    let frame_spot = if st.split { st.split_at[0] } else { st.place };
    let ftg_spot = if st.split { st.split_at[ftg_style(&st).1] } else { st.place };
    // which spots show what
    let mut used = [false; 9];
    let mut thr_any = false;
    // with every sensor off, "No sensors on" shows where the frame section sits
    let nothing = !(0..METRICS.len()).any(|i| st.on[i] || state.snap.levels.get(METRICS[i].key).map_or(false, |l| *l > 0));
    for spot in 0..9i32 {
        let here = if st.split {
            (0..GROUPS.len()).any(|g| st.split_at[g] == spot) || spot == frame_spot
        } else {
            spot == st.place
        };
        if !here {
            continue;
        }
        let ftg_here = ftg_on && spot == ftg_spot;
        let live_here = ftg_here;
        if graph_only && !live_here {
            used[spot as usize] = true;
            continue;
        }
        // only the moving parts moved: copy back the rest of the picture, draw them
        if graph_only && graph_redraw(&st, &state.snap, spot) {
            used[spot as usize] = true;
            continue;
        }
        FTG_AT.with(|g| g.set(None));
        THR_AT.with(|g| g.set(None));
        // the picture is made without the moving parts, kept, then they go on top
        let g_for = None;
        FRAME_SPOT.with(|f| f.set(None));
        let cv = if st.split {
            let pick = |g: usize| st.split_at[g] == spot;
            compose_sel(&st, &state.snap, g_for, &state.hist, &pick, spot == frame_spot, nothing && spot == frame_spot, spot)
        } else {
            Some(compose(&st, &state.snap, g_for, &state.hist))
        };
        let Some(mut cv) = cv else { continue };
        if spot == frame_spot {
            *FRAME_IN_WIN.lock().unwrap() = FRAME_SPOT.with(|f| f.get());
        }
        let ftg_at = if ftg_here { FTG_AT.with(|g| g.get()) } else { None };
        let base = ftg_at.is_some().then(|| cv.px.clone());
        // the thread bars go in a small window of their own too
        let th_h = THR_WIN.load(Ordering::Relaxed) as HWND;
        let mut thr: Option<(Canvas, Vec<u32>, ThrAt, (i32, i32))> = None;
        if let (Some(t), false) = (THR_AT.with(|g| g.get()), th_h.is_null()) {
            if let Some((mut tcv, rx, ry)) = cut_patch(&cv, t.x, t.y, t.w, t.h, (2.0 * ov_k(&st)).round() as i32) {
                let tbase = tcv.px.clone();
                let t2 = ThrAt { x: t.x - rx, y: t.y - ry, ..t };
                draw_thr(&mut tcv, t2);
                thr = Some((tcv, tbase, t2, (rx, ry)));
            }
        }
        // the graph goes in its own small window: cut its patch out of the
        // panel (left clear there) and keep it to draw the line on
        let lh = LIVE_WIN.load(Ordering::Relaxed) as HWND;
        let mut live: Option<(Canvas, Vec<u32>, FtgAt, (i32, i32))> = None;
        if let (Some(f), false) = (ftg_at, lh.is_null()) {
            let m = (3.0 * ov_k(&st)).round() as i32;
            if let Some((lcv, rx, ry)) = cut_patch(&cv, f.x, f.y, f.w, f.h, m) {
                let lbase = lcv.px.clone();
                let f2 = FtgAt { x: f.x - rx, y: f.y - ry, ..f };
                live = Some((lcv, lbase, f2, (rx, ry)));
            }
        } else if let Some(f) = ftg_at {
            draw_ftg(&mut cv, f, &st, &state.snap);
        }
        used[spot as usize] = true;
        let h = win(spot as usize);
        if h.is_null() {
            continue;
        }
        unsafe {
            let (x, y) = place_xy(&st, spot, cv.w, cv.h);
            // the panel first, then what moves on it (neither has a hole the
            // other must fill, so the order can't flash; this way a moved
            // panel never shows the old line on its new place)
            draw::present_layered(h, &cv, x, y);
            let mut raise = false;
            if let Some((lcv, _, f2, (rx, ry))) = live.as_mut() {
                draw_ftg(lcv, *f2, &st, &state.snap);
                let (lx, ly) = (x + *rx, y + *ry);
                draw::present_layered(lh, lcv, lx, ly);
                *rx = lx;
                *ry = ly;
                if IsWindowVisible(lh) == 0 {
                    ShowWindow(lh, SW_SHOWNOACTIVATE);
                    raise = true;
                }
            } else if spot == ftg_spot {
                live_hide();
            }
            if let Some((tcv, _, _, (rx, ry))) = thr.as_mut() {
                let (tx, ty) = (x + *rx, y + *ry);
                draw::present_layered(th_h, tcv, tx, ty);
                *rx = tx;
                *ry = ty;
                if IsWindowVisible(th_h) == 0 {
                    ShowWindow(th_h, SW_SHOWNOACTIVATE);
                    raise = true;
                }
                thr_any = true;
            }
            let base = if live.is_some() || thr.is_some() { Some(base.unwrap_or_default()) } else { base };
            GCACHE.with(|c| {
                let mut c = c.borrow_mut();
                c.retain(|g| g.spot != spot);
                if let Some(base) = base {
                    c.push(GCache { spot, base, cv, ftg: ftg_at, pos: (x, y), live, thr });
                }
            });
            // the overlay's own window is never frosted (its glass is the panes),
            // unless Windows wouldn't keep the panes under it
            let blur = st.background == 0 && PANES_OFF.load(Ordering::Relaxed);
            if state.blur[spot as usize] != Some(blur) {
                state.blur[spot as usize] = Some(blur);
                set_blur(h, blur);
            }
            if IsWindowVisible(h) == 0 {
                // shown straight into its place, under the graph and notes
                SetWindowPos(h, small_floor(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                raise = true;
            }
            panes_for(spot as usize, h, x, y, st.background == 0);
            if raise {
                restack();
            }
        }
    }
    panes_hide(&|sp| used[sp]);
    unsafe {
        for i in 0..9 {
            let h = win(i);
            if !used[i] && !h.is_null() && IsWindowVisible(h) != 0 {
                ShowWindow(h, SW_HIDE);
            }
        }
    }
    // forget the moving parts of spots the overlay left: the thread bars and
    // the graph would otherwise keep being drawn where it used to be
    GCACHE.with(|c| c.borrow_mut().retain(|g| used[g.spot.clamp(0, 8) as usize]));
    if !ftg_on || !used[ftg_spot.clamp(0, 8) as usize] {
        live_hide();
    }
    if !thr_any && !graph_only {
        thr_hide();
    }
}

// ---- pacing: redraw in step with the monitor --------------------------------------
//
// A thread waits for each screen refresh (DwmFlush) and asks the overlay to
// redraw on every n-th one (about 100 a second at most: every 2nd at 180 Hz).
// Only one request waits at a time, so messages never pile up. If that stops
// working the 15 ms timer takes over.

const WM_PACE: u32 = WM_APP + 5;
static PACE_WAITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PACE_LAST: Mutex<Option<Instant>> = Mutex::new(None);

fn paced() -> bool {
    PACE_LAST.lock().unwrap().map_or(false, |t| t.elapsed().as_millis() < 100)
}

fn pace_thread(h: usize) {
    use windows_sys::Win32::Graphics::Dwm::DwmFlush;
    let mut n: u64 = 0;
    loop {
        let t = Instant::now();
        let ok = unsafe { DwmFlush() } == 0;
        let took = t.elapsed().as_secs_f64();
        FLUSH_MAX_MS.fetch_max((took * 1000.0) as u64, Ordering::Relaxed);
        if !ok || took < 0.0015 {
            // no refresh to wait for (or it didn't wait): fall back to the timer
            std::thread::sleep(std::time::Duration::from_millis(50));
            continue;
        }
        n += 1;
        let hz = crate::sensors::hardware().lock().unwrap().refresh_hz.max(60) as u64;
        let every = (hz + 99) / 100;
        if n % every != 0 {
            continue;
        }
        if !PACE_WAITING.swap(true, Ordering::AcqRel) {
            unsafe { PostMessageW(h as HWND, WM_PACE, 0, 0) };
        }
    }
}

/// The longest the screen kept the pacer waiting since the last redraw (ms).
static FLUSH_MAX_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

thread_local! {
    /// How long the parts of the last redraw took (ms): the readings, the side
    /// windows (benchmark, likely cause, threads) and the overlay picture.
    static STEPS: std::cell::Cell<(f64, f64, f64)> = const { std::cell::Cell::new((0.0, 0.0, 0.0)) };
}

/// A pause of over 200 ms between redraws: say in the log what was going on.
fn log_pause(gap: f64, prev_took: f64, prev_steps: (f64, f64, f64)) {
    let flush = FLUSH_MAX_MS.load(Ordering::Relaxed) as f64;
    // the game in front, or something else
    let (game_front, front) = unsafe {
        let fg = GetForegroundWindow();
        let mut pid = 0u32;
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(fg, &mut pid);
        let game = crate::frames::current(0.0).0;
        let is_game = game.as_ref().map_or(false, |f| f.pid == pid);
        let iconic = !fg.is_null() && windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(fg) != 0;
        (is_game, if is_game { "the game".to_string() } else if fg.is_null() { "nothing (desktop switch)".into() }
                  else if iconic { "a minimised window".into() } else { "another window".into() })
    };
    let cause = if prev_took >= 150.0 {
        let (a, b, c) = prev_steps;
        format!("a redraw was slow ({prev_took:.0} ms: readings {a:.0}, side windows {b:.0}, overlay picture {c:.0})")
    } else if flush >= 150.0 {
        "the screen itself paused (alt-tab, a fullscreen or resolution switch, or the display waking)".to_string()
    } else if !game_front {
        "the overlay was waiting while another window was in front".to_string()
    } else {
        "FrameLens' window thread was busy (the settings window or a dialog)".to_string()
    };
    crate::log(&format!("overlay pause {gap:.0} ms: {cause} \u{b7} in front: {front}"));
}

/// How smooth the last minute was, for the debug log.
struct Timing {
    since: Option<Instant>,
    last: Option<Instant>,
    n: u32,
    gap_max: f64,
    gaps_long: u32,
    slow_max: f64,
    slow: u32,
}
static TIMING: Mutex<Timing> = Mutex::new(Timing { since: None, last: None, n: 0, gap_max: 0.0, gaps_long: 0, slow_max: 0.0, slow: 0 });

fn timed_refresh() {
    static PREV: Mutex<(f64, (f64, f64, f64))> = Mutex::new((0.0, (0.0, 0.0, 0.0)));
    let t = Instant::now();
    // a long pause since the last redraw: find out why before this one starts
    if let Some(l) = TIMING.lock().unwrap().last {
        let gap = t.duration_since(l).as_secs_f64() * 1000.0;
        if gap > 200.0 {
            let (pt, ps) = *PREV.lock().unwrap();
            log_pause(gap, pt, ps);
        }
    }
    FLUSH_MAX_MS.store(0, Ordering::Relaxed);
    refresh(false);
    let took = t.elapsed().as_secs_f64() * 1000.0;
    *PREV.lock().unwrap() = (took, STEPS.with(|s| s.get()));
    let mut m = TIMING.lock().unwrap();
    if let Some(l) = m.last {
        let gap = t.duration_since(l).as_secs_f64() * 1000.0;
        m.gap_max = m.gap_max.max(gap);
        if gap > 30.0 {
            m.gaps_long += 1;
        }
    }
    m.last = Some(t);
    m.n += 1;
    m.slow_max = m.slow_max.max(took);
    if took > 8.0 {
        m.slow += 1;
    }
    let since = *m.since.get_or_insert(t);
    let el = since.elapsed().as_secs_f64();
    if el >= 60.0 {
        crate::log(&format!("overlay: {:.0} redraws a second ({}), longest gap {:.0} ms, gaps over 30 ms {}, slowest redraw {:.1} ms, over 8 ms {}",
                            m.n as f64 / el, if paced() { "in step with the screen" } else { "timer" }, m.gap_max, m.gaps_long,
                            m.slow_max, m.slow));
        *m = Timing { since: Some(Instant::now()), last: m.last, n: 0, gap_max: 0.0, gaps_long: 0, slow_max: 0.0, slow: 0 };
    }
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PACE => {
            PACE_WAITING.store(false, Ordering::Release);
            *PACE_LAST.lock().unwrap() = Some(Instant::now());
            timed_refresh();
            0
        }
        WM_FORCE => {
            refresh_here(wp != 0);
            0
        }
        WM_TIMER => {
            if !paced() {
                timed_refresh();
            }
            static TICK: AtomicUsize = AtomicUsize::new(0);
            if TICK.fetch_add(1, Ordering::Relaxed) % 30 == 0 {
                // stay above the game: every window at once, in its order (one
                // at a time, a panel would cover the graph on it for a moment)
                let _ = h;
                restack();
            }
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

pub fn create() {
    // the overlay gets a thread of its own, with its own message loop
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        OVERLAY_TID.store(windows_sys::Win32::System::Threading::GetCurrentThreadId(), Ordering::Relaxed);
        create_here();
        let _ = tx.send(());
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    });
    let _ = rx.recv();
}

fn create_here() {
    unsafe {
        let inst = GetModuleHandleW(null());
        let cls = wide("FrameLensFPSOverlay");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
        };
        RegisterClassW(&wc);
        // on top, click through, never takes focus, not in the taskbar;
        // one for each spot (the first one keeps the clock for all of them)
        for i in 0..9 {
            let h = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                cls.as_ptr(), wide("FrameLens FPS overlay").as_ptr(), WS_POPUP,
                0, 0, 10, 10, null_mut(), null_mut(), inst, null(),
            );
            WINS[i].store(h as usize, Ordering::Relaxed);
        }
        let bh = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            cls.as_ptr(), wide("FrameLens FPS benchmark").as_ptr(), WS_POPUP,
            0, 0, 10, 10, null_mut(), null_mut(), inst, null(),
        );
        BENCH_WIN.store(bh as usize, Ordering::Relaxed);
        let ch = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            cls.as_ptr(), wide("FrameLens FPS stutter").as_ptr(), WS_POPUP,
            0, 0, 10, 10, null_mut(), null_mut(), inst, null(),
        );
        let lw = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            cls.as_ptr(), wide("FrameLens FPS graph").as_ptr(), WS_POPUP,
            0, 0, 10, 10, null_mut(), null_mut(), inst, null(),
        );
        LIVE_WIN.store(lw as usize, Ordering::Relaxed);
        let tw2 = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            cls.as_ptr(), wide("FrameLens FPS thread bars").as_ptr(), WS_POPUP,
            0, 0, 10, 10, null_mut(), null_mut(), inst, null(),
        );
        THR_WIN.store(tw2 as usize, Ordering::Relaxed);
        let tw = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            cls.as_ptr(), wide("FrameLens FPS threads").as_ptr(), WS_POPUP,
            0, 0, 10, 10, null_mut(), null_mut(), inst, null(),
        );
        THREADS_WIN.store(tw as usize, Ordering::Relaxed);
        let pw = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            cls.as_ptr(), wide("FrameLens FPS frame pacing").as_ptr(), WS_POPUP,
            0, 0, 10, 10, null_mut(), null_mut(), inst, null(),
        );
        PACE_WIN.store(pw as usize, Ordering::Relaxed);
        CAUSE_WIN.store(ch as usize, Ordering::Relaxed);
        let h = hwnd();
        SetTimer(h, TIMER_ID, 15, None);
        let hv = h as usize;
        std::thread::spawn(move || pace_thread(hv)); // the graph moves about 64 times a second; values 4× a second
        refresh(true);
    }
}

// ---- quiet mode, desktop mode and peek (1.74) --------------------------------------
//
// While a game runs the overlay can stay small (just the FPS) or out of sight
// until something goes wrong; with no game running it can show a slim strip
// of sensors or nothing, after a short summary of the game that just closed.
// Everything here comes from readings FrameLens already takes: nothing new
// looks at the game. Whether a game has closed is told from Windows' list of
// running processes (EnumProcesses), which never opens the game.

/// Held down: the full overlay shows whatever quiet or desktop mode says.
pub static PEEK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Quiet mode is holding Windows notifications back until the game closes.
/// The full overlay is what's showing (not quiet, strip or summary).
static FULL_NOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static QUIET_HOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Debug)]
enum View {
    Off,
    Full,
    Small,   // just the FPS
    Quiet,   // nothing until a problem
    Strip,   // a few sensors on the desktop
    Summary, // the game that just closed
}

#[derive(Clone)]
struct Problem {
    key: String,
    title: String,
    value: String,
    note: String,
    level: u8,
}

#[derive(Clone)]
struct Card {
    tip: Option<String>, // the frame cap line, when it applies
    game: String,
    secs: u64,
    avg: f64,
    low1: f64,
    gpu_t: f64,
    cpu_t: f64,
    stut: u32,
    lat: f64,
    alerts: u32,
    worst: Option<(u8, String)>,
}

struct Track {
    pid: u32,
    game: String,
    secs: u64,
    avg: f64,
    low1: f64,
    gpu_t: f64,
    cpu_t: f64,
    stut: u32,
    lat: (f64, f64),
    waiting: bool,
    checked: Option<Instant>,
    card: Option<(Card, Instant)>,
    // quiet mode
    problem: Option<(Problem, Instant)>,
    stut_seq: u32,
    low_since: Option<Instant>,
    // alerts: when each warning started, when each card last went, and this game's tally
    warn_since: HashMap<String, Instant>,
    gone_at: HashMap<String, Instant>,
    prev_lv: HashMap<String, u8>,
    warn_dot: bool,
    alerts: u32,
    worst: Option<(u8, String)>,
}

static TRACK: Mutex<Option<Track>> = Mutex::new(None);

fn fresh_track() -> Track {
    Track { pid: 0, game: String::new(), secs: 0, avg: f64::NAN, low1: f64::NAN, gpu_t: f64::NAN, cpu_t: f64::NAN, stut: 0,
            lat: (0.0, 0.0), waiting: false, checked: None, card: None, problem: None,
            stut_seq: crate::frames::STUT_SEQ.load(Ordering::Relaxed), low_since: None,
            warn_since: HashMap::new(), gone_at: HashMap::new(), prev_lv: HashMap::new(), warn_dot: false, alerts: 0, worst: None }
}

/// Whether a process is still running, from Windows' list of process ids
/// (nothing is opened).
fn pid_alive(pid: u32) -> bool {
    let mut ids = vec![0u32; 4096];
    let mut got = 0u32;
    let ok = unsafe {
        windows_sys::Win32::System::ProcessStatus::K32EnumProcesses(ids.as_mut_ptr(), (ids.len() * 4) as u32, &mut got)
    };
    if ok == 0 {
        return true;
    }
    ids[..(got as usize / 4).min(ids.len())].contains(&pid)
}

fn fmax(a: f64, b: Option<f64>) -> f64 {
    match b {
        Some(v) if v.is_finite() => if a.is_finite() { a.max(v) } else { v },
        _ => a,
    }
}

/// Keep up with the game: what its summary will say, whether it has closed,
/// and (quiet mode) whether something is wrong right now.
fn track(st: &Settings, s: &Snap, game_on: bool) {
    let mut g = TRACK.lock().unwrap();
    let t = g.get_or_insert_with(fresh_track);
    let now = Instant::now();
    if let (true, Some(f)) = (game_on, s.fs.as_ref()) {
        if f.pid != t.pid {
            // another game (or the same one started again): start afresh
            let seq = t.stut_seq;
            *t = fresh_track();
            t.stut_seq = seq;
            t.pid = f.pid;
        }
        t.game = s.game.clone();
        t.secs = f.session_s;
        if let Some(a) = f.session_avg {
            t.avg = a;
        }
        if let Some(l) = f.session_low1 {
            t.low1 = l;
        }
        t.stut = f.stutters;
        if let Some(l) = f.lat {
            t.lat.0 += l;
            t.lat.1 += 1.0;
        }
        t.gpu_t = fmax(t.gpu_t, s.r.gpu_temp);
        t.cpu_t = fmax(t.cpu_t, s.r.cpu_temp);
        t.waiting = true;
        t.card = None;
    } else if t.waiting && t.checked.map_or(true, |c| c.elapsed() >= Duration::from_secs(1)) {
        // no game in front: has it closed, or is it just behind another window?
        t.checked = Some(now);
        if !pid_alive(t.pid) {
            t.waiting = false;
            let short = st.summary_skip && t.secs < 120;
            if st.desk_summary && !short && !t.game.is_empty() {
                let lat = if t.lat.1 > 0.0 { t.lat.0 / t.lat.1 } else { f64::NAN };
                let c = Card { game: t.game.clone(), secs: t.secs, avg: t.avg, low1: t.low1, gpu_t: t.gpu_t, cpu_t: t.cpu_t,
                               stut: t.stut, lat, alerts: t.alerts, worst: t.worst.clone(),
                               tip: crate::screen::summary_line(t.pid, st) };
                t.card = Some((c, now + Duration::from_secs(st.summary_secs.clamp(15, 180) as u64)));
            }
        }
    }
    if t.card.as_ref().map_or(false, |c| now >= c.1) {
        t.card = None;
    }
    // quiet mode: what's wrong right now (held 10 seconds after it settles)
    let mut found: Option<Problem> = None;
    let seq = crate::frames::STUT_SEQ.load(Ordering::Relaxed);
    let new_stutter = seq != t.stut_seq;
    t.stut_seq = seq;
    let name_of = |key: &str| METRICS.iter().find(|m| m.key == key).map_or(key.to_uppercase(), |m| {
        let g = group_title(m.group, st);
        let full = METRICS.iter().position(|x| x.key == m.key).map_or(m.full.to_string(), crate::settings::metric_full);
        if m.group == 0 || g.is_empty() { full.to_uppercase() } else { format!("{} {}", g, full.to_lowercase()).to_uppercase() }
    });
    // a card that has gone can't come back for a minute (a reading bouncing on its limit)
    let cooling = |t: &Track, key: &str| t.gone_at.get(key).map_or(false, |g| g.elapsed() < Duration::from_secs(60));
    let showing = t.problem.as_ref().map(|p| p.0.key.clone());
    t.warn_dot = false;
    if game_on {
        // every alert is still checked (and counted for the summary), whatever quiet mode shows
        let mut keys: Vec<(&String, &u8)> = s.levels.iter().collect();
        keys.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for (key, lv) in &keys {
            let before = t.prev_lv.get(key.as_str()).copied().unwrap_or(0);
            if **lv > before {
                t.alerts += 1;
            }
            if **lv > 0 && t.worst.as_ref().map_or(true, |w| **lv > w.0) {
                let plain = METRICS.iter().find(|m| m.key == key.as_str()).map_or(key.to_string(), |m| {
                    let g = group_title(m.group, st);
                    let full = METRICS.iter().position(|x| x.key == m.key).map_or(m.full.to_string(), crate::settings::metric_full);
                    if m.group == 0 || g.is_empty() { full } else { format!("{} {}", g, full.to_lowercase()) }
                });
                t.worst = Some((**lv, format!("{plain} {}", shown_with(key, s, st))));
            }
            if **lv > 0 {
                t.warn_since.entry(key.to_string()).or_insert(now);
            } else {
                t.warn_since.remove(key.as_str());
            }
        }
        t.prev_lv = s.levels.iter().map(|(k, v)| (k.clone(), *v)).collect();
        for (key, lv) in &keys {
            let lv = **lv;
            if lv == 0 || st.quiet_alerts == 0 {
                continue;
            }
            let same = showing.as_deref() == Some(key.as_str());
            if !same && cooling(t, key) {
                continue;
            }
            let lasting = t.warn_since.get(key.as_str()).map_or(false, |w| w.elapsed() >= Duration::from_secs(10));
            let card = if lv == 2 {
                true
            } else if st.quiet_alerts == 2 && lasting {
                // a lasting warning: the small FPS's dot turns amber; with nothing
                // else on screen it gets the card
                t.warn_dot = true;
                st.game_mode == 2
            } else {
                false
            };
            if card && found.is_none() {
                found = Some(Problem { key: key.to_string(), title: name_of(key), value: shown_with(key, s, st), level: lv,
                                       note: if lv == 2 { "past your critical limit".into() } else { "past your warning limit".into() } });
            }
        }
        if st.quiet_drops && found.is_none() {
            if let Some(f) = s.fs.as_ref() {
                let usual = f.session_avg.unwrap_or(0.0);
                let low = usual > 20.0 && f.session_s > 60 && f.fps < usual * 0.6;
                if low {
                    let since = *t.low_since.get_or_insert(now);
                    if since.elapsed() >= Duration::from_secs(2) && (showing.as_deref() == Some("drop") || !cooling(t, "drop")) {
                        found = Some(Problem { key: "drop".into(), title: "FPS DROP".into(), value: format!("{:.0} FPS", f.fps),
                                               note: format!("usual {:.0}", usual), level: 1 });
                    }
                } else {
                    t.low_since = None;
                }
                if found.is_none() && new_stutter {
                    found = Some(Problem { key: "stutter".into(), title: "STUTTER".into(), value: format!("{:.0} ms", f.stutter_ms),
                                           note: format!("{} this session", f.stutters), level: 1 });
                }
            }
        }
    }
    match found {
        Some(p) => t.problem = Some((p, now + Duration::from_secs(10))),
        None => {
            let ended = t.problem.as_ref().map_or(false, |p| now >= p.1) || (!game_on && t.problem.is_some());
            if ended {
                if let Some((p, _)) = t.problem.take() {
                    t.gone_at.insert(p.key, now);
                }
            }
        }
    }
}

/// What the overlay shows right now.
fn pick_view(st: &Settings, game_on: bool) -> View {
    if !st.overlay {
        return View::Off;
    }
    if crate::bench::hides_overlay(st) {
        return View::Off;
    }
    if PEEK.load(Ordering::Relaxed) {
        return View::Full;
    }
    if game_on {
        return match st.game_mode {
            1 | 3 => View::Small,
            2 => View::Quiet,
            _ => View::Full,
        };
    }
    if TRACK.lock().unwrap().as_ref().map_or(false, |t| t.card.is_some()) {
        return View::Summary;
    }
    match st.desk_mode {
        1 => View::Strip,
        2 => View::Off,
        _ => View::Full,
    }
}

/// The overlay's scale, as the full overlay works it out.
fn little_k(st: &Settings) -> f64 {
    ov_k(st)
}

fn little_panel(cv: &mut Canvas, st: &Settings, k: f64, bar: u32) {
    let (w, h) = (cv.w, cv.h);
    cv.round_rect(0, 0, w, h, (5.0 * k) as f32, 0x0A0D12, if st.background == 2 { 0.96 } else { 0.88 });
    cv.round_rect(0, 0, (3.0 * k).max(2.0) as i32, h, 1.0, bar, 1.0);
}

fn level_rgb(lv: u8, st: &Settings) -> u32 {
    match (lv, st.cb_safe) {
        (2, true) => CB_CRIT,
        (2, false) => RED,
        (1, true) => CB_WARN,
        (1, false) => AMBER,
        (_, true) => CB_GOOD,
        _ => GOOD,
    }
}


/// SMALL FPS AND UTIL's levels (GPU, CPU, busiest thread), each gliding to
/// its latest reading like the thread bars, and whether they're still moving.
static UTIL: Mutex<([f64; 3], Option<Instant>, bool)> = Mutex::new(([0.0; 3], None, false));

fn util_eased(gpu: f64, cpu: f64, busiest: f64) -> (f64, f64, f64) {
    let mut g = UTIL.lock().unwrap();
    let target = [gpu, cpu, busiest];
    let due = g.1.map_or(true, |t| t.elapsed().as_millis() >= 33);
    if due {
        let mut moving = false;
        for (v, t) in g.0.iter_mut().zip(target) {
            let d = t - *v;
            *v = if d.abs() < 0.4 { t } else { moving = true; *v + d * 0.30 };
        }
        g.1 = Some(Instant::now());
        g.2 = moving;
    }
    (g.0[0], g.0[1], g.0[2])
}

/// The bars are gliding and a step is due (30 a second).
fn util_moving() -> bool {
    let g = UTIL.lock().unwrap();
    g.2 && g.1.map_or(true, |t| t.elapsed().as_millis() >= 33)
}

/// The slim sensors strip for the desktop.
fn strip_picture(st: &Settings, s: &Snap) -> Canvas {
    let k = little_k(st);
    let px = |v: f64| (v * k).round() as i32;
    let r = &s.r;
    let pct = |v: Option<f64>| v.map_or("--".to_string(), |v| format!("{v:.0}%"));
    let deg = |v: Option<f64>| v.map_or("--".to_string(), |v| format!("{:.0}\u{b0}", crate::settings::temp(v)));
    let mut parts: Vec<(Option<u32>, &str, String)> = Vec::new();
    if st.strip_parts & 1 != 0 {
        parts.push((brand_bar(1), "GPU", format!("{} {}", pct(r.gpu_util), deg(r.gpu_temp))));
    }
    if st.strip_parts & 2 != 0 {
        parts.push((brand_bar(2), "CPU", format!("{} {}", pct(r.cpu_util), deg(r.cpu_temp))));
    }
    if st.strip_parts & 4 != 0 {
        parts.push((None, "RAM", r.ram_used.map_or("--".into(), |v| format!("{v:.1} GB"))));
    }
    if st.strip_parts & 8 != 0 {
        parts.push((None, "SSD", deg(r.ssd_temp)));
    }
    if parts.is_empty() {
        parts.push((None, "SENSORS", "none ticked".into()));
    }
    let (lp, vp) = (px(10.0), px(12.0));
    let (pad, gap, h) = (px(12.0), px(14.0), px(26.0));
    let widths: Vec<(i32, i32, i32)> = parts.iter().map(|(b, l, v)| {
        (if b.is_some() { px(4.0) + px(5.0) } else { 0 }, draw::measure(l, Face::OSemi, lp).0, fig_w(l, v, Face::OMono, vp))
    }).collect();
    let w = pad * 2 + widths.iter().map(|(b, l, v)| b + l + px(6.0) + v).sum::<i32>() + gap * (parts.len() as i32 - 1);
    let mut cv = Canvas::new(w, h);
    little_panel(&mut cv, st, k, st.accent());
    let mut x = pad;
    for ((b, l, v), (bw, lw, vw)) in parts.iter().zip(widths) {
        if let Some(c) = b {
            cv.fill(x, (h - px(11.0)) / 2, px(4.0), px(11.0), *c, 1.0);
        }
        x += bw;
        cv.text(x, 0, lw + px(2.0), h, l, Face::OSemi, lp, DIM, LEFT);
        x += lw + px(6.0);
        cv.text(x, 0, vw + px(2.0), h, v, Face::OMono, vp, 0xE6EDF3, LEFT);
        x += vw + gap;
    }
    cv
}

/// The summary card of the game that just closed: wide and short, the game's
/// name on its own row, six figures in a line, the alerts underneath.
fn summary_picture(st: &Settings) -> Option<Canvas> {
    let (c, until) = TRACK.lock().unwrap().as_ref().and_then(|t| t.card.clone())?;
    let k = little_k(st);
    let px = |v: f64| (v * k).round() as i32;
    let mark = if st.credit_mark { px(20.0) } else { 0 };
    let (w, h) = (px(560.0), px(if c.tip.is_some() { 144.0 } else { 124.0 }) + mark);
    let mut cv = Canvas::new(w, h);
    cv.fill(0, 0, w, h, 0x0A0D12, if st.background == 2 { 0.96 } else { 0.92 });
    // the frame cap tip, under everything (only when it applies)
    if let Some(t) = &c.tip {
        cv.text(px(15.0), px(122.0), w - px(29.0), px(16.0), t, Face::OSemi, px(9.5), 0x4FC3F7, LEFT);
    }
    cv.fill(0, 0, px(3.0).max(2), h, st.accent(), 1.0);
    let x = px(15.0);
    let iw = w - x - px(14.0);
    let line = |cv: &mut Canvas, y: i32| cv.fill(px(3.0), y, w - px(3.0), 1, 0xFFFFFF, 0.08);
    // the name row
    cv.text(x, px(8.0), iw, px(14.0), "SESSION ENDED", Face::OBold, px(9.5), st.accent(), LEFT);
    let mins = c.secs / 60;
    let played = if mins >= 60 { format!("Played {} h {} min", mins / 60, mins % 60) } else { format!("Played {} min", mins.max(1)) };
    cv.text(x, px(8.0), iw, px(14.0), &played, Face::OSemi, px(9.5), HEAD, RIGHT);
    let np = px(16.0);
    let mut name = c.game.clone();
    while draw::measure(&name, Face::OBold, np).0 > iw && name.chars().count() > 4 {
        let n = name.chars().count();
        name = name.chars().take(n - 2).collect::<String>().trim_end().to_string() + "\u{2026}";
        name = name.replace("\u{2026}\u{2026}", "\u{2026}");
    }
    cv.text(x, px(22.0), iw, px(24.0), &name, Face::OBold, np, 0xFFFFFF, LEFT);
    line(&mut cv, px(52.0));
    // six figures in a row
    let n = |v: f64, d: &str| if v.is_finite() { format!("{v:.0}{d}") } else { "--".into() };
    let cells: [(Option<u32>, &str, String, u32); 6] = [
        (None, "AVG FPS", n(c.avg, ""), 0xFFFFFF),
        (None, "1% LOW", n(c.low1, ""), 0xFFFFFF),
        (brand_bar(1), "GPU PEAK", n(crate::settings::temp(c.gpu_t), crate::settings::deg()), 0xFFFFFF),
        (brand_bar(2), "CPU PEAK", n(crate::settings::temp(c.cpu_t), crate::settings::deg()), 0xFFFFFF),
        (None, "STUTTERS", c.stut.to_string(), if c.stut > 0 { level_rgb(1, st) } else { 0xFFFFFF }),
        (None, "LATENCY", n(c.lat, " ms"), 0xFFFFFF),
    ];
    let cw = (w - px(3.0)) / 6;
    for (i, (b, l, v, col)) in cells.iter().enumerate() {
        let cx = px(3.0) + i as i32 * cw;
        if i > 0 {
            cv.fill(cx, px(52.0), 1, px(46.0), 0xFFFFFF, 0.05);
        }
        let mut lx = cx + px(12.0);
        if let Some(bc) = b {
            cv.fill(lx, px(62.0), px(3.0), px(9.0), *bc, 1.0);
            lx += px(7.0);
        }
        cv.text(lx, px(59.0), cw - px(14.0), px(14.0), l, Face::OSemi, px(8.5), HEAD, LEFT);
        cv.text(cx + px(12.0), px(74.0), cw - px(14.0), px(20.0), v, Face::OMono, px(15.0), *col, LEFT);
    }
    line(&mut cv, px(98.0));
    // the alerts, and the countdown
    let fy = px(102.0);
    let left = until.saturating_duration_since(Instant::now()).as_secs();
    let right = format!("In your game history \u{b7} closes in {}:{:02}", left / 60, left % 60);
    let rw = draw::measure(&right, Face::OMedium, px(9.5)).0;
    cv.text(x + iw - rw, fy, rw + px(2.0), px(16.0), &right, Face::OMedium, px(9.5), HEAD, LEFT);
    let aw = iw - rw - px(12.0);
    match (&c.worst, c.alerts) {
        (Some((lv, what)), n) if n > 0 => {
            let lead = format!("Alerts during the session: {n} \u{b7} worst ");
            let lw = draw::measure(&lead, Face::OMedium, px(9.5)).0;
            cv.text(x, fy, lw + px(2.0), px(16.0), &lead, Face::OMedium, px(9.5), HEAD, LEFT);
            let tag = format!("{what} ({})", if *lv == 2 { "critical" } else { "warning" });
            cv.text(x + lw, fy, (aw - lw).max(0), px(16.0), &tag, Face::OSemi, px(9.5), level_rgb(*lv, st), LEFT);
        }
        _ => cv.text(x, fy, aw, px(16.0), "No alerts during the session", Face::OMedium, px(9.5), HEAD, LEFT),
    }
    if mark > 0 {
        // the FrameLens mark, under a thin line above the countdown bar
        let my = h - mark - px(3.0);
        cv.fill(px(3.0), my, w - px(3.0), 1, 0xFFFFFF, 0.06);
        credit_mark(&mut cv, x, my + px(2.0), iw, mark - px(3.0), k);
    }
    let total = st.summary_secs.clamp(15, 180) as f64;
    let f = (left as f64 / total).clamp(0.0, 1.0);
    cv.fill(px(3.0), h - px(3.0), w - px(3.0), px(2.0), 0xFFFFFF, 0.08);
    cv.fill(px(3.0), h - px(3.0), ((w - px(3.0)) as f64 * f) as i32, px(2.0), st.accent(), 1.0);
    Some(cv)
}

/// The small FrameLens mark on result cards: the lens logo and the name, faint,
/// right-aligned in the box given.
pub fn credit_mark(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, k: f64) {
    let px = |v: f64| ((v * k).round() as i32).max(1);
    let fp = px(9.5);
    let t = "FrameLens FPS";
    let tw = draw::measure(t, Face::OSemi, fp).0;
    let d = px(10.0);
    let tx = x + w - tw;
    let (cx, cy) = ((tx - px(5.0) - d / 2) as f32, (y + h / 2) as f32);
    cv.ring(cx, cy, d as f32 / 2.0, (1.4 * k as f32).max(1.0), 1.0, 0xE6EDF3, 0xE6EDF3, 0.0);
    cv.round_rect(cx as i32 - px(1.7), cy as i32 - px(1.7), px(3.4), px(3.4), px(1.7) as f32, 0xC6F432, 0.9);
    cv.text_a(tx, y, tw + px(2.0), h, t, Face::OSemi, fp, 0xE6EDF3, LEFT, 0.55, false);
}

/// Draw a quiet, strip or summary picture in the overlay's own spot and hide
/// everything else. Returns false when there's nothing to show.
fn draw_little(st: &Settings, s: &Snap, view: View, blur: &mut [Option<bool>; 9]) {
    let cv = match view {
        View::Small => quiet_picture(st, s, true),
        View::Quiet => quiet_picture(st, s, false),
        View::Strip => Some(strip_picture(st, s)),
        View::Summary => summary_picture(st),
        _ => None,
    };
    let spot = if st.split { st.split_at[0] } else { st.place }.clamp(0, 8);
    unsafe {
        for i in 0..9 {
            let h = win(i);
            if (i as i32 != spot || cv.is_none()) && !h.is_null() && IsWindowVisible(h) != 0 {
                ShowWindow(h, SW_HIDE);
            }
        }
        let Some(cv) = cv else { return };
        let h = win(spot as usize);
        if h.is_null() {
            return;
        }
        GCACHE.with(|c| c.borrow_mut().retain(|g| g.spot != spot));
        let (x, y) = if view == View::Small {
            // the small FPS views: always the top right, 25 px from the right, 8 from the top
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(target_monitor(st), &mut mi);
            let d = mon_dpi(st);
            (mi.rcMonitor.right - cv.w - (25.0 * d).round() as i32, mi.rcMonitor.top + (8.0 * d).round() as i32)
        } else {
            place_xy(st, spot, cv.w, cv.h)
        };
        draw::present_layered(h, &cv, x, y);
        if blur[spot as usize] != Some(false) {
            blur[spot as usize] = Some(false);
            set_blur(h, false);
        }
        if IsWindowVisible(h) == 0 {
            ShowWindow(h, SW_SHOWNOACTIVATE);
        }
    }
}

/// Testing only: where the overlay's windows are now, one "name x y w h" each.
pub fn test_rects() -> String {
    let mut out = Vec::new();
    unsafe {
        let mut add = |name: String, h: HWND| {
            if h.is_null() || IsWindowVisible(h) == 0 {
                return;
            }
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            out.push(format!("{name} {} {} {} {}", r.left, r.top, r.right - r.left, r.bottom - r.top));
        };
        for i in 0..9 {
            add(format!("main{i}"), win(i));
        }
        add("thr".into(), THR_WIN.load(Ordering::Relaxed) as HWND);
        add("live".into(), LIVE_WIN.load(Ordering::Relaxed) as HWND);
        add("threads".into(), THREADS_WIN.load(Ordering::Relaxed) as HWND);
        let panes = PANE_LIST.lock().unwrap().clone();
        for &(sp, ph) in &panes {
            add(format!("pane{sp}"), ph as HWND);
        }
        // the order on screen, top first
        let mut names = Vec::new();
        let mut w = GetTopWindow(null_mut());
        for _ in 0..2000 {
            if w.is_null() {
                break;
            }
            if IsWindowVisible(w) != 0 {
                let mut nm = None;
                for i in 0..9 {
                    if win(i) == w { nm = Some(format!("main{i}")); }
                }
                if w == LIVE_WIN.load(Ordering::Relaxed) as HWND { nm = Some("live".into()); }
                if w == THR_WIN.load(Ordering::Relaxed) as HWND { nm = Some("thr".into()); }
                if w == CAUSE_WIN.load(Ordering::Relaxed) as HWND { nm = Some("cause".into()); }
                for &(sp, ph) in &panes {
                    if ph as HWND == w { nm = Some(format!("pane{sp}")); }
                }
                if let Some(n) = nm { names.push(n); }
            }
            w = GetWindow(w, GW_HWNDNEXT);
        }
        out.push(format!("ORDER {}", names.join(">")));
        out.push(format!("PANES_OFF {}", PANES_OFF.load(Ordering::Relaxed)));
    }
    out.join(" | ")
}

// ---- parts kept in their own files ----------------------------------------------

mod themes;
use themes::*;
mod sections;
use sections::*;
mod quiet;
use quiet::*;
