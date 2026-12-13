// The overlay: a click-through, always on top window drawn with per-pixel
// transparency. Each section (Frame, GPU, CPU, System, SSD) is drawn in its
// own style: A glass pill, B list, C rings, D bars, E graph, F no panel.

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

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
const TIMER_ID: usize = 7;


const DIM: u32 = 0xB4BCC6;
const HEAD: u32 = 0x8C96A0;
const NA: u32 = 0x7C848C;
const AMBER: u32 = 0xFFB74D;
const RED: u32 = 0xFF5252;
const PANEL: u32 = 0x0C1016;

fn hwnd() -> HWND {
    WINS[0].load(Ordering::Relaxed) as HWND
}
fn win(i: usize) -> HWND {
    WINS[i].load(Ordering::Relaxed) as HWND
}

/// A group's heading: the real GPU / CPU names (full, short or plain).
pub fn group_title(g: usize, st: &Settings) -> String {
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

fn num(key: &str, s: &Snap) -> Option<f64> {
    let r = &s.r;
    let fs = s.fs.as_ref();
    match key {
        "fps" => fs.map(|f| f.fps),
        "ft" => fs.map(|f| f.ft),
        "low1" => fs.and_then(|f| f.low1),
        "low01" => fs.and_then(|f| f.low01),
        "lat" => fs.and_then(|f| f.lat),
        "gpu" => r.gpu_util,
        "gpu_t" => r.gpu_temp,
        "gpu_hot" => r.gpu_hot,
        "gpu_mem" => r.gpu_mem_t,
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
        "cpu_busy" => fs.and_then(|f| f.cpu_busy),
        "session" => fs.map(|f| f.session_s as f64),
        "pin16" => r.pin_w,
        "pin16v" => r.pin_v,
        "gpu_clk" => r.gpu_clk,
        "mem_clk" => r.mem_clk,
        "gpu_fan" => r.gpu_fan,
        "cpu_max" => r.cpu_max,
        "cpu_clk" => r.cpu_clk.filter(|_| settings::get().clk_fast).or(r.cpu_clk_avg).or(r.cpu_clk),
        "sys_pwr" => r.sys_pwr,
        "pump" => r.pump,
        "rad_fans" => r.rad_fans,
        "case_fans" => r.case_fans,
        "ssd_free" => r.free_gb,
        "bottleneck" => fs.and_then(|f| f.bottleneck.as_ref()).map(|_| 1.0),
        "limit" => r.limit.as_ref().map(|_| 1.0),
        "clock" => Some(1.0),
        _ => None,
    }
}

/// The text of a reading (some combine two figures, some are words).
fn shown(key: &str, s: &Snap) -> String {
    shown_with(key, s, &settings::get())
}

fn shown_with(key: &str, s: &Snap, st: &Settings) -> String {
    let r = &s.r;
    let fs = s.fs.as_ref();
    let pct = |u: Option<f64>, t: Option<f64>| match (u, t) {
        (Some(u), Some(t)) if t > 0.0 => format!(" {:.0}%", u / t * 100.0),
        _ => String::new(),
    };
    match key {
        "bottleneck" => fs.and_then(|f| f.bottleneck.clone()).unwrap_or("--".into()),
        "limit" => r.limit.clone().unwrap_or("--".into()),
        "clock" => unsafe {
            let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
            format!("{:02}:{:02}", t.wHour, t.wMinute)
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
        "cpu_clk" => match (r.cpu_clk.filter(|_| st.clk_fast), r.cpu_clk_avg.filter(|_| st.clk_avg)) {
            (Some(f), Some(a)) => format!("{f:.0} / {a:.0} MHz"),
            (Some(f), None) => format!("{f:.0} MHz"),
            (None, Some(a)) => format!("{a:.0} MHz"),
            _ => match r.cpu_clk.or(r.cpu_clk_avg) { Some(v) => format!("{v:.0} MHz"), None => "--".into() },
        },
        k => text_of(k, num(k, s)),
    }
}

fn text_of(key: &str, v: Option<f64>) -> String {
    let Some(v) = v else { return "--".into() };
    match key {
        "fps" | "low1" | "low01" => format!("{v:.0}"),
        "ft" => format!("{v:.1} ms"),
        "lat" => format!("{v:.0} ms"),
        "gpu" | "cpu" | "ssd_act" => format!("{v:.0}%"),
        "gpu_t" | "gpu_hot" | "gpu_mem" | "cpu_t" | "ssd_t" => format!("{v:.0}\u{b0}C"),
        "vram" | "ram" => format!("{v:.1} GB"),
        "gpu_pwr" | "cpu_pwr" | "pin16" => format!("{v:.0} W"),
        "ssd_r" | "ssd_w" => if v >= 1000.0 { format!("{:.1} GB/s", v / 1024.0) } else { format!("{v:.0} MB/s") },
        "gpu_busy" | "cpu_busy" => format!("{v:.1} ms"),
        "gpu_clk" | "mem_clk" | "cpu_clk" => format!("{v:.0} MHz"),
        "gpu_fan" | "cpu_max" => format!("{v:.0}%"),
        "sys_pwr" => format!("{v:.0} W"),
        "pump" | "rad_fans" | "case_fans" => format!("{v:.0} RPM"),
        "ssd_free" => format!("{v:.0} GB"),
        _ => format!("{v:.0}"),
    }
}

/// The widest text a reading can show in its current format (so the panel
/// keeps its size as numbers change, with no room kept for parts turned off).
fn widest_of(i: usize, st: &Settings) -> &'static str {
    match (METRICS[i].key, st) {
        ("cpu_clk", st) if st.clk_fast && st.clk_avg => "0000 / 0000 MHz",
        ("vram" | "ram", st) => {
            let (gb, pc) = if METRICS[i].key == "vram" { (st.vram_gb, st.vram_pct) } else { (st.ram_gb, st.ram_pct) };
            match (gb, pc) {
                (true, true) => "00.0 GB 100%",
                (false, true) => "100%",
                _ => "00.0 GB",
            }
        }
        _ => METRICS[i].widest,
    }
}

/// Room for a value: its widest form, or the text itself if that is wider.
fn slot_w(i: usize, text: &str, face: Face, px: i32, st: &Settings) -> i32 {
    draw::measure(widest_of(i, st), face, px).0.max(draw::measure(text, face, px).0)
}

/// The short text inside a ring.
fn ring_text(v: &str) -> String {
    if let Some(n) = v.strip_suffix(" MHz") {
        if let Ok(m) = n.parse::<f64>() {
            return format!("{:.1}G", m / 1000.0);
        }
    }
    if let Some(n) = v.strip_suffix(" RPM") {
        if let Ok(m) = n.parse::<f64>() {
            return if m >= 1000.0 { format!("{:.1}k", m / 1000.0) } else { format!("{m:.0}") };
        }
    }
    v.replace(" GB", "").replace(" MB/s", "").replace(" ms", "").replace(" W", "W").replace(" V", "V")
}

/// How full a bar or ring is, 0..1.
fn frac_of(key: &str, v: Option<f64>, s: &Snap) -> f32 {
    let Some(v) = v else { return 0.0 };
    let hw = &s.hw;
    let f = match key {
        "fps" | "low1" | "low01" => v / (hw.refresh_hz.max(60) as f64),
        "ft" => v / 33.3,
        "lat" => v / 100.0,
        "gpu" | "cpu" | "ssd_act" => v / 100.0,
        "gpu_t" | "cpu_t" => v / 100.0,
        "gpu_hot" | "gpu_mem" => v / 110.0,
        "ssd_t" => v / hw.ssd_crit.unwrap_or(85.0),
        "vram" => v / s.r.vram_total.or(hw.gpu_vram_gb).unwrap_or(16.0),
        "ram" => v / s.r.ram_total.or(hw.ram_gb).unwrap_or(32.0),
        "gpu_pwr" => v / hw.gpu_power_limit.unwrap_or(360.0),
        "cpu_pwr" => v / 162.0,
        "ssd_r" | "ssd_w" => v / 7000.0,
        "gpu_busy" | "cpu_busy" => {
            // against the time per frame the game makes
            let f = s.fs.as_ref();
            let ms = f.and_then(|f| f.rendered).map(|r| 1000.0 / r).or(f.map(|f| f.ft)).unwrap_or(16.7);
            v / ms
        }
        "pin16" => v / 600.0,
        "pin16v" => (v - 11.0) / 1.5,
        "gpu_clk" => v / 3200.0,
        "mem_clk" => v / 16000.0,
        "cpu_clk" => v / 5500.0,
        "gpu_fan" | "cpu_max" => v / 100.0,
        "sys_pwr" => v / 850.0,
        "pump" => v / 3000.0,
        "rad_fans" | "case_fans" => v / 2200.0,
        "ssd_free" => v / s.r.disk_gb.unwrap_or(1000.0),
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
        ("bottleneck", "CPU BOUND") => return 0xCE93D8,
        ("bottleneck", "CAPPED") => return 0x4FC3F7,
        _ => {}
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
        crate::settings::accent_now()
    } else {
        METRICS[settings::metric(key)].colour
    }
}

// ---- layout ---------------------------------------------------------------------

enum Op {
    GraphArea { x: i32, y: i32, w: i32, h: i32 },
    Text { x: i32, y: i32, w: i32, h: i32, s: String, face: Face, px: i32, rgb: u32, align: u8 },
    Fill { x: i32, y: i32, w: i32, h: i32, rgb: u32, a: f32 },
    Line { pts: Vec<(f32, f32)>, width: f32, rgb: u32, a: f32 },
    Ring { cx: f32, cy: f32, r: f32, th: f32, frac: f32, rgb: u32 },
    Poly { pts: Vec<(f32, f32)>, rgb: u32, a: f32 },
    // what follows sits left (3), in the middle (1) or right (2) of a row
    // whose packed width is the second number; 0 ends the group
    Mark(u8, i32),
}

/// A section: its size, what to draw, and how its panel looks.
struct Block {
    w: i32,
    h: i32,
    ops: Vec<Op>,
    panel: u8, // 0 none (style F), 1 panel, 2 pill
    edge: u32, // colour of the left edge (0 none)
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

// ---- the frame time bar --------------------------------------------------------------
//
// A vertical bar beside the frame figures. Half height is the recent average
// frame time and the top is twice that, so it reads the same at any FPS: half
// is normal, the top is a stutter. Each redraw takes the slowest frame since
// the last one, so short spikes aren't missed; the bar drops back gently and
// a white tick holds the slowest recent frame for a second.

const C_SHOWN: u32 = 0x4FC3F7;
const C_REAL: u32 = 0xFFB74D;
const C_GOOD: u32 = 0x7EE787;
const C_TRACK: u32 = 0x1A2129;

#[derive(Clone, Copy, Default)]
struct BarVals {
    real: f32,       // 0..1 of the bar's height
    real_peak: f32,
    shown: f32,
    shown_peak: f32,
    real_ms: f32,    // the frame time the bar is showing, for the number
    fg: bool,
}

struct BarState {
    pid: u32,
    after: f64,
    at: Option<Instant>,
    v: BarVals,
    real_peak_t: f64,
    shown_peak_t: f64,
}

static BAR: Mutex<BarState> = Mutex::new(BarState {
    pid: 0, after: 0.0, at: None, v: BarVals { real: 0.0, real_peak: 0.0, shown: 0.0, shown_peak: 0.0, real_ms: 0.0, fg: false },
    real_peak_t: 0.0, shown_peak_t: 0.0,
});

thread_local! {
    /// Set while only the moving parts of the bar are drawn over the kept picture.
    static BAR_LIVE_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Move the bar on: called once per redraw.
fn bar_update(snap: &Snap) {
    let Some(fs) = snap.fs.as_ref() else { return };
    let mut b = BAR.lock().unwrap();
    let t = crate::frames::now();
    if b.pid != fs.pid {
        b.pid = fs.pid;
        b.after = t - 0.05;
        b.v = BarVals::default();
    }
    let (shown, real, last) = crate::frames::log_frames(fs.pid, b.after);
    b.after = last;
    let dt = b.at.map_or(0.0, |a| a.elapsed().as_secs_f32()).min(0.25);
    b.at = Some(Instant::now());
    let fg = fs.fg.is_some();
    // averages: shown from the FPS, real from the game's own frame rate
    let shown_avg = if fs.fps > 0.0 { 1000.0 / fs.fps as f32 } else { 16.7 };
    let real_avg = if fg { fs.rendered.filter(|r| *r > 0.0).map_or(shown_avg, |r| 1000.0 / r as f32) } else { shown_avg };
    let worst = |v: &[f32]| v.iter().cloned().fold(f32::NAN, |a, x| if a.is_nan() || x > a { x } else { a });
    let real_src = if fg { real } else { shown.clone() };
    let mut v = b.v;
    v.fg = fg;
    // up at once, down gently (the whole height in about 0.6 s)
    let step = |cur: f32, new: f32| if new.is_finite() && new >= cur { new } else { (cur - dt * 1.6).max(if new.is_finite() { new } else { 0.0 }) };
    let r = worst(&real_src);
    let sh = worst(&shown);
    let rn = if r.is_finite() { (r / (2.0 * real_avg)).clamp(0.0, 1.0) } else { f32::NAN };
    let sn = if sh.is_finite() { (sh / (2.0 * shown_avg)).clamp(0.0, 1.0) } else { f32::NAN };
    if r.is_finite() && (rn >= v.real || v.real_ms == 0.0) {
        v.real_ms = r;
    } else if r.is_finite() {
        v.real_ms += (r - v.real_ms) * 0.2;
    }
    v.real = step(v.real, rn);
    v.shown = step(v.shown, sn);
    // the peak tick: held for a second, then drifts down
    if v.real >= v.real_peak {
        v.real_peak = v.real;
        b.real_peak_t = t;
    } else if t - b.real_peak_t > 1.0 {
        v.real_peak = (v.real_peak - dt * 0.6).max(v.real);
    }
    if v.shown >= v.shown_peak {
        v.shown_peak = v.shown;
        b.shown_peak_t = t;
    } else if t - b.shown_peak_t > 1.0 {
        v.shown_peak = (v.shown_peak - dt * 0.6).max(v.shown);
    }
    b.v = v;
}

/// Green when steady, amber for a slow frame, red for a stutter.
fn bar_rgb(v: f32) -> u32 {
    if v < 0.7 { C_GOOD } else if v < 0.95 { AMBER } else { RED }
}

/// How wide the bar is for the chosen look.
fn bar_w(c: &Ctx) -> i32 {
    let fg = BAR.lock().unwrap().v.fg;
    match c.st.bar_style {
        1 => c.px(34.0),
        2 => c.px(14.0),
        3 => c.px(28.0),
        _ => if fg { c.px(15.0) } else { c.px(7.0) },
    }
}

/// The bar in its area. The track and labels are the still part; the fills,
/// ticks and number are the live part, drawn again every redraw.
fn bar_ops(c: &Ctx, x: i32, y: i32, w: i32, h: i32, ops: &mut Vec<Op>) {
    ops.push(Op::GraphArea { x, y, w, h });
    let live_only = BAR_LIVE_ONLY.with(|b| b.get());
    let still = !live_only;
    let live = live_only || c.graph.is_some();
    let v = BAR.lock().unwrap().v;
    let fill = |ops: &mut Vec<Op>, bx: i32, bw: i32, frac: f32, rgb: u32| {
        let fh = ((h as f32) * frac.clamp(0.0, 1.0)).round() as i32;
        if fh > 0 {
            ops.push(Op::Fill { x: bx, y: y + h - fh, w: bw, h: fh, rgb, a: 1.0 });
        }
    };
    let tick = |ops: &mut Vec<Op>, bx: i32, bw: i32, frac: f32, ext: i32| {
        if frac > 0.01 {
            let ty = y + h - ((h as f32) * frac.clamp(0.0, 1.0)).round() as i32;
            ops.push(Op::Fill { x: bx - ext, y: (ty - c.px(1.0)).max(y), w: bw + 2 * ext, h: c.px(2.0).max(2), rgb: 0xFFFFFF, a: 0.95 });
        }
    };
    match c.st.bar_style {
        1 => {
            // marks: 0, your average (half way) and twice it (the top)
            let bw = c.px(10.0);
            let bx = x + w - bw;
            let lp = c.px(8.5);
            if still {
                let lw = w - bw - c.px(4.0);
                ops.push(text_op(x, y - c.px(2.0), lw, c.px(12.0), "2\u{d7}", Face::OMono, lp, DIM, RIGHT));
                ops.push(text_op(x, y + h / 2 - c.px(6.0), lw, c.px(12.0), "avg", Face::OMono, lp, DIM, RIGHT));
                ops.push(text_op(x, y + h - c.px(10.0), lw, c.px(12.0), "0", Face::OMono, lp, DIM, RIGHT));
                ops.push(Op::Fill { x: bx, y, w: bw, h, rgb: C_TRACK, a: 1.0 });
            }
            if live {
                fill(ops, bx, bw, v.real, bar_rgb(v.real));
                ops.push(Op::Fill { x: bx - c.px(4.0), y: y + h / 2, w: bw + c.px(8.0), h: c.px(1.0).max(1), rgb: 0xFFFFFF, a: 0.55 });
                tick(ops, bx, bw, v.real_peak, 0);
            }
        }
        2 => {
            // LED: twelve segments, green, then amber, then red at the top
            let n = 12;
            let gap = c.px(2.0).max(1);
            let sh = ((h - gap * (n - 1)) / n).max(1);
            for i in 0..n {
                let lvl = (i as f32 + 0.5) / n as f32;
                let rgb = if lvl < 0.6 { C_GOOD } else if lvl < 0.85 { AMBER } else { RED };
                let sy = y + h - (i + 1) * sh - i * gap;
                if still {
                    ops.push(Op::Fill { x, y: sy, w, h: sh, rgb, a: 0.13 });
                }
                if live {
                    let on = lvl <= v.real || (v.real_peak - lvl).abs() < 0.5 / n as f32;
                    if on {
                        ops.push(Op::Fill { x, y: sy, w, h: sh, rgb, a: 1.0 });
                    }
                }
            }
        }
        3 => {
            // number: the frame time above a bar that fades green to red
            let bw = c.px(18.0);
            let bx = x + (w - bw) / 2;
            let top_h = c.px(13.0);
            let bot_h = c.px(11.0);
            let (by, bh) = (y + top_h, (h - top_h - bot_h).max(c.px(10.0)));
            if still {
                ops.push(Op::Fill { x: bx, y: by, w: bw, h: bh, rgb: C_TRACK, a: 1.0 });
                ops.push(text_op(x, by + bh + c.px(1.0), w, bot_h, "ms", Face::OMono, c.px(8.5), DIM, CENTRE));
            }
            if live {
                let fh = ((bh as f32) * v.real.clamp(0.0, 1.0)).round() as i32;
                // the fade, in strips from the bottom up to the fill's top
                let strips = 16;
                for i in 0..strips {
                    let s0 = bh * i / strips;
                    let s1 = bh * (i + 1) / strips;
                    if s0 >= fh {
                        break;
                    }
                    let lvl = (i as f32 + 0.5) / strips as f32;
                    let rgb = if lvl < 0.5 { mix(C_GOOD, AMBER, lvl / 0.5) } else { mix(AMBER, RED, (lvl - 0.5) / 0.5) };
                    let top = s1.min(fh);
                    ops.push(Op::Fill { x: bx, y: by + bh - top, w: bw, h: top - s0, rgb, a: 1.0 });
                }
                let ty = by + bh - ((bh as f32) * v.real_peak.clamp(0.0, 1.0)).round() as i32;
                if v.real_peak > 0.01 {
                    ops.push(Op::Fill { x: bx, y: (ty - c.px(1.0)).max(by), w: bw, h: c.px(2.0).max(2), rgb: 0xFFFFFF, a: 0.95 });
                }
                if v.real_ms > 0.0 {
                    let t = if v.real_ms >= 100.0 { format!("{:.0}", v.real_ms) } else { format!("{:.1}", v.real_ms) };
                    ops.push(text_op(x - c.px(4.0), y - c.px(1.0), w + c.px(8.0), top_h, &t, Face::OMono, c.px(9.5), bar_rgb(v.real), CENTRE));
                }
            }
        }
        _ => {
            // real and shown: blue for shown frames, orange for real ones
            // (one bar in the state colour without frame generation)
            if v.fg {
                let bw = (w - c.px(3.0)) / 2;
                let (sx, rx) = (x, x + w - bw);
                if still {
                    ops.push(Op::Fill { x: sx, y, w: bw, h, rgb: C_TRACK, a: 1.0 });
                    ops.push(Op::Fill { x: rx, y, w: bw, h, rgb: C_TRACK, a: 1.0 });
                }
                if live {
                    fill(ops, sx, bw, v.shown, C_SHOWN);
                    fill(ops, rx, bw, v.real, if v.real >= 0.95 { RED } else { C_REAL });
                    tick(ops, rx, bw, v.real_peak, c.px(2.0));
                }
            } else {
                if still {
                    ops.push(Op::Fill { x, y, w, h, rgb: C_TRACK, a: 1.0 });
                }
                if live {
                    fill(ops, x, w, v.real, bar_rgb(v.real));
                    tick(ops, x, w, v.real_peak, c.px(2.0));
                }
            }
        }
    }
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| -> u32 {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// A small history line for one reading (style E outside the Frame section).
fn spark_ops(c: &Ctx, key: &str, rgb: u32, x: i32, y: i32, w: i32, h: i32, ops: &mut Vec<Op>) {
    ops.push(Op::Fill { x, y: y + h - 1, w, h: 1, rgb: 0xFFFFFF, a: 0.1 });
    let Some(hv) = c.hist.get(key) else { return };
    if hv.len() < 2 {
        return;
    }
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for v in hv {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    let pad = ((hi - lo) * 0.2).max(1.0);
    let (lo, hi) = (lo - pad, hi + pad);
    let n = hv.len();
    let pts: Vec<(f32, f32)> = hv.iter().enumerate()
        .map(|(i, v)| (x as f32 + i as f32 / (120 - 1) as f32 * w as f32 + (120 - n.min(120)) as f32 / 119.0 * w as f32,
                       (y + h - 2) as f32 - (v - lo) / (hi - lo) * (h - 4) as f32))
        .collect();
    ops.push(Op::Line { pts, width: (1.3 * c.k) as f32, rgb, a: 1.0 });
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

fn section(c: &Ctx, g: usize, items: &[usize], horizontal: bool) -> Block {
    let st = c.st;
    let s = c.s;
    let style = st.style_of(g);
    let k = c.k;
    let mut ops = Vec::new();
    let pad = c.px(10.0);
    let label = |i: usize| -> String { METRICS[i].short.to_string() };
    let key = |i: usize| METRICS[i].key;
    let val = |i: usize| shown_with(key(i), s, st);
    let col = |i: usize| colour_of(key(i), &val(i), s, st);
    let names = st.names;
    let heading = if g == 0 { String::new() } else { group_title(g, st).to_uppercase() };
    let head_px = c.px(11.0);
    let lab_px = c.px(13.0);
    let val_px = c.px(15.0);
    let big_px = c.px(34.0);
    let fs = s.fs.as_ref();
    let frame = g == 0;
    let has_fps = items.iter().any(|&i| key(i) == "fps");
    let graph_on = frame && st.ft_graph && st.on[settings::metric("ft")] && fs.is_some();
    // the frame time number can be turned off while the graph stays
    let items: Vec<usize> = items.iter().cloned().filter(|&i| !(key(i) == "ft" && !st.ft_number)).collect();
    let edge = if style == 5 { 0 } else { crate::settings::accent_now() };
    // in one-line layouts the FPS goes first, in the middle or last
    let items: Vec<usize> = if style == 0 || horizontal {
        let mut v: Vec<usize> = items.iter().cloned().filter(|&i| key(i) != "fps").collect();
        if let Some(f) = items.iter().cloned().find(|&i| key(i) == "fps") {
            let at = match st.fps_pos { 1 => v.len() / 2, 2 => v.len(), _ => 0 };
            v.insert(at, f);
        }
        v
    } else {
        items
    };

    // extra frame figures: frame generation
    let fg_tag = fs.and_then(|f| f.fg.clone()).map(|m| format!("FG {m}"));
    let real = if frame { fs.and_then(|f| f.rendered).map(|r| format!("{r:.0}")) } else { None };

    if style == 0 {
        // ---- A: a pill of values only ----
        let mut x = c.px(14.0);
        let h = c.px(34.0);
        if !heading.is_empty() && names {
            let (w, _) = draw::measure(&heading, Face::OBold, head_px);
            ops.push(text_op(x, 0, w, h, &heading, Face::OBold, head_px, HEAD, LEFT));
            x += w + c.px(10.0);
        }
        for (n, &i) in items.iter().enumerate() {
            if n > 0 {
                x += c.px(12.0);
            }
            let big = key(i) == "fps";
            let px = if big { c.px(20.0 * st.fps_size as f64 / 100.0) } else { c.px(14.0) };
            let w = slot_w(i, &val(i), Face::OMono, px, st);
            ops.push(text_op(x, 0, w, h, &val(i), Face::OMono, px, col(i), if big { LEFT } else { RIGHT }));
            x += w;
        }
        if let Some(t) = fg_tag.as_ref().filter(|_| frame && has_fps) {
            let (w, _) = draw::measure(t, Face::OBold, head_px);
            x += c.px(10.0);
            ops.push(text_op(x, 0, w, h, t, Face::OBold, head_px, 0xFFD54F, LEFT));
            x += w;
        }
        let mut w = x + c.px(14.0);
        if graph_on {
            let bw = bar_w(c);
            let bx = x + c.px(8.0);
            bar_ops(c, bx, c.px(6.0), bw, h - c.px(12.0), &mut ops);
            w = bx + bw + c.px(14.0);
        }
        return Block { w, h, ops, panel: 2, edge: 0 };
    }

    if horizontal {
        // ---- one line across the screen ----
        let line_h = if frame && has_fps { c.px(40.0 * (st.fps_size as f64 / 100.0).max(1.0)) } else { c.px(28.0) };
        let mut x = pad + c.px(4.0);
        let mut extra_h = 0;
        if !heading.is_empty() {
            let (w, _) = draw::measure(&heading, Face::OBold, head_px);
            ops.push(text_op(x, pad, w, line_h, &heading, Face::OBold, head_px, HEAD, LEFT));
            x += w + c.px(10.0);
        }
        for (n, &i) in items.iter().enumerate() {
            if n > 0 {
                x += c.px(14.0);
            }
            let big = key(i) == "fps";
            let shadow_names = names && !(style == 2 && !big);
            if shadow_names {
                let (lw, _) = draw::measure(&label(i), Face::OSemi, lab_px);
                ops.push(text_op(x, pad, lw, line_h, &label(i), Face::OSemi, lab_px, DIM, LEFT));
                x += lw + c.px(6.0);
            }
            match style {
                2 if !big && !settings::is_text(key(i)) => {
                    // C: a ring with the value inside
                    let d = c.px(34.0);
                    let cy = pad as f32 + line_h as f32 / 2.0;
                    ops.push(Op::Ring { cx: x as f32 + d as f32 / 2.0, cy, r: d as f32 / 2.0 - 3.0 * k as f32,
                                        th: 4.0 * k as f32, frac: frac_of(key(i), num(key(i), s), s), rgb: col(i) });
                    let short = ring_text(&val(i)); let _ = val(i).replace(" GB", "").replace(" MB/s", "").replace(" ms", "").replace(" W", "W");
                    ops.push(text_op(x, pad, d, line_h, &short, Face::OMono, c.px(10.0), 0xFFFFFF, CENTRE));
                    if names {
                        let (lw, _) = draw::measure(&label(i), Face::OSemi, c.px(11.0));
                        ops.push(text_op(x + d + c.px(4.0), pad, lw, line_h, &label(i), Face::OSemi, c.px(11.0), DIM, LEFT));
                        x += lw + c.px(4.0);
                    }
                    x += d;
                }
                3 if !big && !settings::is_text(key(i)) => {
                    // D: a short bar, then the value
                    let bw = c.px(46.0);
                    let by = pad + line_h / 2 - c.px(2.0);
                    ops.push(Op::Fill { x, y: by, w: bw, h: c.px(5.0), rgb: 0xFFFFFF, a: 0.12 });
                    let f = frac_of(key(i), num(key(i), s), s);
                    ops.push(Op::Fill { x, y: by, w: (bw as f32 * f) as i32, h: c.px(5.0), rgb: col(i), a: 1.0 });
                    x += bw + c.px(6.0);
                    let vw = slot_w(i, &val(i), Face::OMono, val_px, st);
                    ops.push(text_op(x, pad, vw, line_h, &val(i), Face::OMono, val_px, col(i), RIGHT));
                    x += vw;
                }
                8 if !big && !settings::is_text(key(i)) => {
                    // I: the value with a thin bar under it
                    let vw = slot_w(i, &val(i), Face::OMono, val_px, st).max(c.px(46.0));
                    ops.push(text_op(x, pad, vw, line_h - c.px(6.0), &val(i), Face::OMono, val_px, 0xFFFFFF, LEFT));
                    let by = pad + line_h - c.px(5.0);
                    ops.push(Op::Fill { x, y: by, w: vw, h: c.px(3.0), rgb: 0xFFFFFF, a: 0.25 });
                    let f = frac_of(key(i), num(key(i), s), s);
                    ops.push(Op::Fill { x, y: by, w: (vw as f32 * f) as i32, h: c.px(3.0), rgb: col(i), a: 1.0 });
                    x += vw;
                }
                4 if !big && !frame && !settings::is_text(key(i)) => {
                    // E: value with a little history line
                    let sw = c.px(60.0);
                    let vw = slot_w(i, &val(i), Face::OMono, c.px(13.0), st);
                    ops.push(text_op(x, pad, vw.max(sw), line_h / 2, &val(i), Face::OMono, c.px(13.0), col(i), LEFT));
                    spark_ops(c, key(i), col(i), x, pad + line_h / 2, sw, line_h / 2, &mut ops);
                    x += vw.max(sw);
                }
                _ => {
                    let px = if big { ((big_px as f64) * st.fps_size as f64 / 100.0) as i32 } else { val_px };
                    let vw = slot_w(i, &val(i), Face::OMono, px, st);
                    ops.push(text_op(x, pad, vw, line_h, &val(i), Face::OMono, px, col(i), if big { LEFT } else { RIGHT }));
                    x += vw;
                }
            }
            if big {
                if let Some(t) = &fg_tag {
                    let (w, _) = draw::measure(t, Face::OBold, head_px);
                    x += c.px(8.0);
                    ops.push(Op::Fill { x, y: pad + line_h / 2 - c.px(8.0), w: w + c.px(10.0), h: c.px(16.0), rgb: 0xFFD54F, a: 1.0 });
                    ops.push(text_op(x + c.px(5.0), pad + line_h / 2 - c.px(8.0), w, c.px(16.0), t, Face::OBold, head_px, 0x07090C, LEFT));
                    x += w + c.px(10.0);
                }
                if let Some(rv) = &real {
                    x += c.px(10.0);
                    let lw = draw::measure("REAL", Face::OSemi, c.px(11.0)).0;
                    ops.push(text_op(x, pad, lw, line_h, "REAL", Face::OSemi, c.px(11.0), DIM, LEFT));
                    x += lw + c.px(4.0);
                    let vw = draw::measure("000", Face::OMono, val_px).0;
                    ops.push(text_op(x, pad, vw, line_h, rv, Face::OMono, val_px, 0x4FC3F7, LEFT));
                    x += vw;
                }
            }
        }
        if graph_on {
            x += c.px(12.0);
            let bw = bar_w(c);
            bar_ops(c, x, pad + c.px(2.0), bw, line_h - c.px(4.0), &mut ops);
            x += bw;
            extra_h = 0;
        }
        return Block { w: x + pad, h: line_h + 2 * pad + extra_h, ops, panel: panel_of(style), edge };
    }

    // ---- vertical: label left, value right ----
    let mut w = c.px(190.0);
    let mut y = pad;
    let has = |k: &str| items.iter().any(|&i| key(i) == k);
    if !heading.is_empty() {
        let (hw, _) = draw::measure(&heading, Face::OBold, head_px);
        w = w.max(hw + 2 * pad + c.px(6.0));
        ops.push(text_op(pad + c.px(4.0), y, hw, c.px(16.0), &heading, Face::OBold, head_px, HEAD, LEFT));
        if has("limit") {
            // why the GPU isn't boosting higher, as a tag beside its name
            let t = format!("LIMIT \u{b7} {}", shown("limit", s));
            let cl = colour_of("limit", &shown("limit", s), s, st);
            let (tw, _) = draw::measure(&t, Face::OBold, c.px(10.0));
            let x = pad + c.px(4.0) + hw + c.px(10.0);
            ops.push(Op::Fill { x, y: y + c.px(1.0), w: tw + c.px(10.0), h: 1, rgb: cl, a: 1.0 });
            ops.push(Op::Fill { x, y: y + c.px(15.0), w: tw + c.px(10.0), h: 1, rgb: cl, a: 1.0 });
            ops.push(Op::Fill { x, y: y + c.px(1.0), w: 1, h: c.px(14.0), rgb: cl, a: 1.0 });
            ops.push(Op::Fill { x: x + tw + c.px(10.0), y: y + c.px(1.0), w: 1, h: c.px(15.0), rgb: cl, a: 1.0 });
            ops.push(text_op(x + c.px(5.0), y + c.px(1.0), tw, c.px(14.0), &t, Face::OBold, c.px(10.0), cl, LEFT));
            w = w.max(x + tw + c.px(10.0) + pad);
        }
        y += c.px(18.0);
    }
    let fps_on = has("fps");
    let mut items: Vec<usize> = items.iter().cloned()
        .filter(|&i| !(key(i) == "limit" && !heading.is_empty()) && !(key(i) == "bottleneck" && fps_on) && key(i) != "session")
        .collect();
    // words after numbers (rings and bars first)
    items.sort_by_key(|&i| settings::is_text(key(i)));
    let inner_x = pad + c.px(4.0);
    let inner_w = |w: i32| w - inner_x - pad;
    // FPS first, big, with the other frame figures beside it in columns,
    // centred on the number. Its size and side (left of the figures, between
    // them or right of them) come from the Look tab.
    let fps_px = ((big_px as f64) * st.fps_size as f64 / 100.0).round() as i32;
    let fpos = st.fps_pos.clamp(0, 2) as u8;
    let fps_i = items.iter().cloned().find(|&i| key(i) == "fps");
    let mut rest: Vec<usize> = items.iter().cloned().filter(|&i| key(i) != "fps").collect();
    let mut real_done = false;
    if let Some(i) = fps_i {
        let vw = draw::measure("000", Face::OMono, fps_px).0;
        let fh = (fps_px as f64 * 1.3) as i32;
        let lab_w = if names { draw::measure("FPS", Face::OSemi, c.px(12.0)).0 } else { 0 };
        let fps_w = vw + c.px(4.0) + if names { c.px(4.0) + lab_w } else { 0 };
        // the other frame figures (numbers only; words stay as rows below)
        let side_keys: Vec<usize> = rest.iter().cloned().filter(|&i| !settings::is_text(key(i))).collect();
        let mut parts: Vec<(String, String, u32)> = side_keys.iter().map(|&i| (label(i), val(i), col(i))).collect();
        if let Some(rv) = &real {
            parts.push(("Real".into(), rv.clone(), 0x4FC3F7));
        }
        real_done = true;
        rest.retain(|i| !side_keys.contains(i));
        let lh = c.px(16.0);
        let ncols = if parts.is_empty() { 0 } else if fpos == 1 || parts.len() > 4 { 2 } else { 1 };
        let per = if ncols == 0 { 1 } else { (parts.len() + ncols - 1) / ncols };
        let cols: Vec<Vec<(String, String, u32)>> = parts.chunks(per.max(1)).map(|x| x.to_vec()).collect();
        let col_w = |cv: &[(String, String, u32)]| -> i32 {
            cv.iter().map(|(l, v, _)| {
                (if names { draw::measure(l, Face::OSemi, c.px(11.0)).0 + c.px(4.0) } else { 0 })
                    + draw::measure(v, Face::OMono, c.px(12.0)).0
            }).max().unwrap_or(0)
        };
        let col_h = per as i32 * lh;
        let row_h = fh.max(if cols.is_empty() { 0 } else { col_h });
        // the pieces in order: 0 is the FPS, 1.. the columns
        let order: Vec<usize> = if cols.is_empty() {
            vec![0]
        } else {
            match fpos {
                0 => std::iter::once(0).chain(1..=cols.len()).collect(),
                2 => (1..=cols.len()).chain(std::iter::once(0)).collect(),
                _ => {
                    let mut v = vec![1, 0];
                    v.extend(2..=cols.len());
                    v
                }
            }
        };
        let mut x = inner_x;
        let gapx = c.px(18.0);
        let mut fps_x = inner_x;
        for (n, piece) in order.iter().enumerate() {
            if n > 0 {
                x += gapx;
            }
            if *piece == 0 {
                fps_x = x;
                let fy = y + (row_h - fh) / 2;
                ops.push(text_op(x, fy, vw + c.px(4.0), fh, &val(i), Face::OMono, fps_px, col(i), LEFT));
                if names {
                    ops.push(text_op(x + vw + c.px(8.0), fy + fh / 2 - c.px(2.0), lab_w, fh / 2, "FPS", Face::OSemi,
                                     c.px(12.0), DIM, LEFT));
                }
                x += fps_w;
            } else {
                let cvv = &cols[piece - 1];
                let cy = y + (row_h - cvv.len() as i32 * lh) / 2;
                for (r, (l, v, cl)) in cvv.iter().enumerate() {
                    let ly = cy + r as i32 * lh;
                    let mut lx = x;
                    if names {
                        let lw = draw::measure(l, Face::OSemi, c.px(11.0)).0;
                        ops.push(text_op(lx, ly, lw, lh, l, Face::OSemi, c.px(11.0), DIM, LEFT));
                        lx += lw + c.px(4.0);
                    }
                    let vw2 = draw::measure(v, Face::OMono, c.px(12.0)).0;
                    ops.push(text_op(lx, ly, vw2, lh, v, Face::OMono, c.px(12.0), *cl, LEFT));
                }
                x += col_w(cvv);
            }
        }
        w = w.max(x + pad);
        y += row_h;
        // frame generation and the bottleneck on a line under the number
        let mut chips: Vec<(String, u32)> = Vec::new();
        if let Some(t) = &fg_tag {
            chips.push((t.clone(), 0xFFD54F));
        }
        if has("bottleneck") {
            let t = shown_with("bottleneck", s, st);
            if t != "--" {
                let cl = colour_of("bottleneck", &t, s, st);
                chips.push((t, cl));
            }
        }
        if fs.is_none() && !s.status.is_empty() {
            chips.push((s.status.clone(), 0));
        }
        if !chips.is_empty() {
            let mut xx = fps_x;
            let ch = c.px(18.0);
            for (t, bg) in chips {
                let (tw, _) = draw::measure(&t, Face::OBold, head_px);
                if bg == 0 {
                    let (sw, _) = draw::measure(&t, Face::OMedium, c.px(11.0));
                    ops.push(text_op(xx, y, sw, ch, &t, Face::OMedium, c.px(11.0), HEAD, LEFT));
                    xx += sw + c.px(8.0);
                } else {
                    ops.push(Op::Fill { x: xx, y: y + c.px(1.0), w: tw + c.px(10.0), h: c.px(16.0), rgb: bg, a: 1.0 });
                    ops.push(text_op(xx + c.px(5.0), y + c.px(1.0), tw, c.px(16.0), &t, Face::OBold, head_px, 0x07090C, LEFT));
                    xx += tw + c.px(14.0);
                }
            }
            w = w.max(xx + pad);
            y += ch + c.px(4.0);
        }
    }
    if frame && style == 4 && fps_i.is_none() {
        // graph style without FPS: the other frame figures on one line
        let mut x = inner_x;
        let mut parts: Vec<(String, String, u32)> = rest.iter().map(|&i| (label(i), val(i), col(i))).collect();
        if let Some(rv) = &real {
            parts.push(("Real".into(), rv.clone(), 0x4FC3F7));
        }
        real_done = true;
        let lh = c.px(18.0);
        for (l, v, cl) in parts {
            if names {
                let lw = draw::measure(&l, Face::OSemi, c.px(11.0)).0;
                ops.push(text_op(x, y, lw, lh, &l, Face::OSemi, c.px(11.0), DIM, LEFT));
                x += lw + c.px(4.0);
            }
            let vw = draw::measure(&v, Face::OMono, c.px(12.0)).0;
            ops.push(text_op(x, y, vw, lh, &v, Face::OMono, c.px(12.0), cl, LEFT));
            x += vw + c.px(10.0);
        }
        w = w.max(x + pad);
        if !rest.is_empty() || real.is_some() {
            y += lh + c.px(2.0);
        }
        rest.clear();
    }
    if !real_done && real.is_some() {
        // the game's own FPS when frame generation is on
        rest.insert(0, usize::MAX);
    }
    // other rows
    let ring_mode = style == 2;
    let mut ring_x = inner_x;
    let ring_d = c.px(48.0);
    let mut ring_row = false;
    for &i in &rest {
        let (lab, v, cl, fr, k2) = if i == usize::MAX {
            ("Real".to_string(), real.clone().unwrap_or_default(), 0x4FC3F7, 0.0, "real")
        } else {
            (label(i), val(i), col(i), frac_of(key(i), num(key(i), s), s), key(i))
        };
        let word = k2 != "real" && settings::is_text(k2);
        if word && ring_row {
            // finish the row of rings before the words
            y += ring_d + c.px(18.0);
            ring_row = false;
            ring_x = inner_x;
        }
        match style {
            2 if ring_mode && !word => {
                // C: rings, three to a row, label under
                if ring_x + ring_d > inner_x + 3 * (ring_d + c.px(10.0)) {
                    ring_x = inner_x;
                    y += ring_d + c.px(18.0);
                }
                let r = ring_d as f32 / 2.0 - 3.0 * k as f32;
                ops.push(Op::Ring { cx: ring_x as f32 + ring_d as f32 / 2.0, cy: y as f32 + ring_d as f32 / 2.0, r,
                                    th: 5.0 * k as f32, frac: fr, rgb: cl });
                let short = ring_text(&v); let _ = v.replace(" GB", "").replace(" MB/s", "").replace(" ms", "").replace(" W", "W");
                ops.push(text_op(ring_x, y, ring_d, ring_d, &short, Face::OMono, c.px(11.0), 0xFFFFFF, CENTRE));
                if names {
                    ops.push(text_op(ring_x - c.px(6.0), y + ring_d, ring_d + c.px(12.0), c.px(16.0), &lab.to_uppercase(),
                                     Face::OSemi, c.px(10.0), DIM, CENTRE));
                }
                ring_x += ring_d + c.px(10.0);
                ring_row = true;
                w = w.max(ring_x + pad);
            }
            8 if !word => {
                // I: name and value, a thin bar under (no panel)
                let lh = c.px(17.0);
                if names {
                    ops.push(text_op(inner_x, y, c.px(120.0), lh, &lab, Face::OSemi, c.px(12.0), 0xE6EDF3, LEFT));
                }
                let vw = draw::measure(&v, Face::OMono, c.px(14.0)).0;
                let row_w = inner_w(w).max(c.px(150.0));
                ops.push(text_op(inner_x + row_w - vw, y, vw, lh, &v, Face::OMono, c.px(14.0), 0xFFFFFF, RIGHT));
                y += lh + c.px(1.0);
                ops.push(Op::Fill { x: inner_x, y, w: row_w, h: c.px(3.0), rgb: 0xFFFFFF, a: 0.25 });
                ops.push(Op::Fill { x: inner_x, y, w: (row_w as f32 * fr) as i32, h: c.px(3.0), rgb: cl, a: 1.0 });
                y += c.px(8.0);
            }
            3 if !word => {
                // D: label and value, a bar under
                let lh = c.px(17.0);
                if names {
                    ops.push(text_op(inner_x, y, c.px(120.0), lh, &lab, Face::OSemi, c.px(12.0), DIM, LEFT));
                }
                let vw = draw::measure(&v, Face::OMono, c.px(13.0)).0;
                let row_w = inner_w(w).max(c.px(170.0));
                ops.push(text_op(inner_x + row_w - vw, y, vw, lh, &v, Face::OMono, c.px(13.0), cl, RIGHT));
                y += lh;
                ops.push(Op::Fill { x: inner_x, y, w: row_w, h: c.px(5.0), rgb: 0xFFFFFF, a: 0.12 });
                ops.push(Op::Fill { x: inner_x, y, w: (row_w as f32 * fr) as i32, h: c.px(5.0), rgb: cl, a: 1.0 });
                y += c.px(9.0);
            }
            4 if !frame && k2 != "real" && !word => {
                // E: value and a history line
                let lh = c.px(17.0);
                if names {
                    ops.push(text_op(inner_x, y, c.px(120.0), lh, &lab, Face::OSemi, c.px(12.0), DIM, LEFT));
                }
                let row_w = inner_w(w).max(c.px(170.0));
                ops.push(text_op(inner_x, y, row_w, lh, &v, Face::OMono, c.px(13.0), cl, RIGHT));
                y += lh;
                spark_ops(c, k2, cl, inner_x, y, row_w, c.px(18.0), &mut ops);
                y += c.px(22.0);
            }
            _ => {
                // B list / F no panel
                let lh = c.px(22.0);
                let vw = if i == usize::MAX { draw::measure("000", Face::OMono, val_px).0 } else { slot_w(i, &v, Face::OMono, val_px, st) };
                let mut lw = 0;
                if names {
                    lw = draw::measure(&lab, Face::OSemi, lab_px).0;
                    ops.push(text_op(inner_x, y, lw + c.px(2.0), lh, &lab, Face::OSemi, lab_px, DIM, LEFT));
                }
                w = w.max(inner_x + lw + c.px(18.0) + vw + pad);
                let row_w = inner_w(w);
                ops.push(text_op(inner_x + row_w - vw, y, vw, lh, &v, Face::OMono, val_px, cl, RIGHT));
                y += lh;
            }
        }
    }
    if ring_row {
        y += ring_d + c.px(18.0);
    }
    if frame && has("session") && fs.is_some() {
        let f = fs.unwrap();
        let mut t = format!("SESSION {}", shown("session", s));
        if let Some(a) = f.session_avg {
            t += &format!(" \u{b7} avg {a:.0}");
        }
        if let Some(l) = f.session_low1 {
            t += &format!(" \u{b7} 1% low {l:.0}");
        }
        let (tw, _) = draw::measure(&t, Face::OSemi, c.px(11.0));
        y += c.px(2.0);
        ops.push(text_op(inner_x, y, tw, c.px(16.0), &t, Face::OSemi, c.px(11.0), HEAD, LEFT));
        w = w.max(inner_x + tw + pad);
        y += c.px(16.0);
    }
    // the frame time bar down the right side, as tall as the section
    if graph_on {
        let bw = bar_w(c);
        let bx = w - pad + c.px(10.0);
        bar_ops(c, bx, pad + c.px(2.0), bw, (y - pad - c.px(4.0)).max(c.px(30.0)), &mut ops);
        w = bx + bw + pad;
        y = y.max(pad + c.px(34.0));
    }
    // right-aligned values move with the final width
    Block { w, h: y + pad, ops, panel: panel_of(style), edge }
}

/// The game's name (and a pop-up for each alert).
fn title_block(c: &Ctx, game: &str) -> Block {
    let pad = c.px(10.0);
    let h = c.px(26.0);
    let mut ops = Vec::new();
    let x = pad + c.px(4.0);
    // a small controller mark: a rounded bar with two dots
    let (gw, _) = draw::measure(game, Face::OBold, c.px(14.0));
    ops.push(Op::Fill { x, y: pad + h / 2 - c.px(4.0), w: c.px(14.0), h: c.px(8.0), rgb: crate::settings::accent_now(), a: 1.0 });
    ops.push(text_op(x + c.px(22.0), pad, gw, h, game, Face::OBold, c.px(14.0), 0xE6EDF3, LEFT));
    Block { w: x + c.px(22.0) + gw + pad, h: h + 2 * pad, ops, panel: 1, edge: crate::settings::accent_now() }
}

fn popup_block(c: &Ctx, p: &Popup) -> Block {
    let pad = c.px(9.0);
    let mut ops = Vec::new();
    let cl = if p.level == 2 { RED } else { AMBER };
    let cap = format!("{}{}", if p.level == 2 { "CRITICAL" } else { "WARNING" },
                      if p.hidden { " \u{b7} NOT ON YOUR OVERLAY" } else { "" });
    let x = pad + c.px(4.0);
    let (cw, _) = draw::measure(&cap, Face::OBold, c.px(10.0));
    ops.push(text_op(x, pad, cw, c.px(14.0), &cap, Face::OBold, c.px(10.0), cl, LEFT));
    let (tw, _) = draw::measure(&p.title, Face::OBold, c.px(14.0));
    let (vw, _) = draw::measure(&p.value, Face::OMono, c.px(14.0));
    ops.push(text_op(x, pad + c.px(14.0), tw, c.px(20.0), &p.title, Face::OBold, c.px(14.0), 0xE6EDF3, LEFT));
    ops.push(text_op(x + tw + c.px(8.0), pad + c.px(14.0), vw, c.px(20.0), &p.value, Face::OMono, c.px(14.0), cl, LEFT));
    Block { w: (x + tw + c.px(8.0) + vw).max(x + cw) + pad, h: c.px(34.0) + 2 * pad, ops,
            panel: if p.level == 2 { 3 } else { 4 }, edge: cl }
}

/// Everything the overlay shows, as one picture.
fn compose(st: &Settings, s: &Snap, graph: Option<&Graph>, hist: &HashMap<&'static str, VecDeque<f32>>) -> Canvas {
    compose_sel(st, s, graph, hist, &|_| true, true, true).unwrap()
}

/// The overlay, or (split) one spot's part of it: the sections `pick` keeps,
/// plus the game name and pop-ups when `extras`. None when there's nothing.
fn compose_sel(st: &Settings, s: &Snap, graph: Option<&Graph>, hist: &HashMap<&'static str, VecDeque<f32>>,
               pick: &dyn Fn(usize) -> bool, extras: bool, fallback: bool) -> Option<Canvas> {
    let k = st.scale as f64 / 100.0 * unsafe { GetDpiForSystem() }.max(96) as f64 / 96.0;
    let c = Ctx { k, st, s, graph, hist };
    let mut blocks: Vec<Block> = Vec::new();
    if extras && st.game_name && s.fs.is_some() && !s.game.is_empty() {
        blocks.push(title_block(&c, &s.game));
    }
    // the frame panel goes first, after a chosen section, or last
    let mut order: Vec<usize> = (1..GROUPS.len()).collect();
    order.insert((st.frame_slot.max(0) as usize).min(order.len()), 0);
    for g in order {
        if !pick(g) {
            continue;
        }
        // sensors you've turned off still show, in amber or red, while they
        // are past a warning or critical limit
        let alerting = |i: usize| s.levels.get(METRICS[i].key).map_or(false, |l| *l > 0);
        let items: Vec<usize> = (0..METRICS.len())
            .filter(|&i| (st.on[i] || alerting(i)) && METRICS[i].group == g).collect();
        if items.is_empty() {
            continue;
        }
        blocks.push(section(&c, g, &items, st.horizontal));
    }
    if blocks.is_empty() && !fallback && !(extras && !s.pops.is_empty()) {
        return None;
    }
    if blocks.is_empty() && fallback {
        blocks.push(Block { w: c.px(160.0), h: c.px(36.0), ops: vec![text_op(c.px(14.0), 0, c.px(140.0), c.px(36.0),
                            "No sensors on", Face::OSemi, c.px(13.0), DIM, LEFT)], panel: 1, edge: crate::settings::accent_now() });
    }
    if extras {
        for p in &s.pops {
            blocks.push(popup_block(&c, p));
        }
    }
    // stack them: down the screen, or across it
    let gap = c.px(6.0);
    let (w, h) = if st.horizontal {
        (blocks.iter().map(|b| b.w).sum::<i32>() + gap * (blocks.len() as i32 - 1),
         blocks.iter().map(|b| b.h).max().unwrap_or(10))
    } else {
        (blocks.iter().map(|b| b.w).max().unwrap_or(10),
         blocks.iter().map(|b| b.h).sum::<i32>() + gap * (blocks.len() as i32 - 1))
    };
    let mut cv = Canvas::new(w.max(8), h.max(8));
    let alpha = if st.background == 2 { 0.94 } else { st.tint as f32 / 100.0 };
    let (mut x, mut y_next) = (0, 0);
    for b in &blocks {
        let y = y_next;
        // stacked: every panel as wide as the widest, so the edges line up;
        // side by side: each panel only as tall as what it holds, centred on the row
        let bw = if st.horizontal { b.w } else { w };
        let bh = b.h;
        let y = if st.horizontal { y + (h - b.h).max(0) / 2 } else { y };
        // what's left after sensors are turned off sits in the middle across
        let cx = if st.horizontal { 0 } else { (bw - b.w).max(0) / 2 };
        let cy = 0;
        let r = (6.0 * k) as f32;
        match b.panel {
            1 => cv.round_rect(x, y, bw, bh, r, PANEL, alpha),
            2 => cv.round_rect(x + cx, y + cy, if st.horizontal { b.w } else { b.w.min(w) }, b.h, b.h.min(c.px(34.0)) as f32 / 2.0,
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
        if b.edge != 0 && b.panel != 0 && b.panel != 2 && b.panel < 6 {
            cv.fill(x, y + c.px(2.0), c.px(3.0).max(2), bh - c.px(4.0), b.edge, 1.0);
        }
        let shadow = b.panel == 0;
        let (ox0, oy0) = (x + cx, y + cy);
        paint_ops(&mut cv, &b.ops, ox0, oy0, b.panel, shadow);
        if st.horizontal {
            x += b.w + gap;
        } else {
            y_next += b.h + gap;
        }
        let _ = y;
    }
    Some(cv)
}


thread_local! {
    /// Where the frame time graph sat in the last picture painted on this
    /// thread: x, y, w, h, panel, shadow.
    static GRAPH_AT: std::cell::Cell<Option<(i32, i32, i32, i32, u8, bool)>> = const { std::cell::Cell::new(None) };
    /// The frame section's picture without its graph lines: when only the
    /// graph moves, it is copied back and just the lines are drawn again.
    static GCACHE: std::cell::RefCell<Option<GCache>> = const { std::cell::RefCell::new(None) };
}

struct GCache {
    spot: i32,
    base: Vec<u32>,
    cv: Canvas,
    at: (i32, i32, i32, i32, u8, bool),
    pos: (i32, i32),
}

fn paint_ops(cv: &mut Canvas, ops: &[Op], ox0: i32, oy0: i32, panel: u8, shadow: bool) {
    for op in ops {
        match op {
            Op::Mark(..) => {}
            Op::GraphArea { x, y, w, h } => {
                GRAPH_AT.with(|g| g.set(Some((ox0 + x, oy0 + y, *w, *h, panel, shadow))));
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
                         if alert { darken(*rgb, 0.55) } else if dim { 0x4A5638 } else { 0x1C2214 })
                    }
                    7 => (*face, *px, if *rgb == DIM || *rgb == HEAD { 0x5C6775 } else { darken(*rgb, 0.55) }),
                    _ => (*face, *px, *rgb),
                };
                cv.text_a(ox0 + ox, oy0 + oy, *ow, *oh, s, f2, px2, rgb2, *align, 1.0, shadow);
            }
            Op::Fill { x: ox, y: oy, w: ow, h: oh, rgb, a } => {
                cv.fill(ox0 + ox, oy0 + oy, *ow, *oh, *rgb, *a);
            }
            Op::Line { pts, width, rgb, a } => {
                let p: Vec<(f32, f32)> = pts.iter().map(|(px, py)| (px + ox0 as f32, py + oy0 as f32)).collect();
                cv.polyline(&p, *width, *rgb, *a);
            }
            Op::Poly { pts, rgb, a } => {
                let p: Vec<(f32, f32)> = pts.iter().map(|(px, py)| (px + ox0 as f32, py + oy0 as f32)).collect();
                cv.fill_poly(&p, *rgb, *a);
            }
            Op::Ring { cx: rx, cy: ry, r, th, frac, rgb } => {
                cv.ring(rx + ox0 as f32, ry + oy0 as f32, *r, *th, *frac, *rgb, 0xFFFFFF, 0.14);
            }
        }
    }
}

/// A reading as the overlay shows it now (for the settings window).
pub fn text_now(key: &str) -> String {
    let g = STATE.lock().unwrap();
    match g.as_ref() {
        Some(state) => shown(key, &state.snap),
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

// ---- the window ---------------------------------------------------------------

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

/// Take a fresh reading of everything (four times a second).
fn take_snap(st: &Settings) -> Snap {
    let (fs, _, status) = crate::frames::current(0.0);
    let r = crate::readings().lock().unwrap().clone();
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let game = fs.as_ref().map(|f| {
        st.game_names.get(&f.exe).cloned().unwrap_or_else(|| crate::game_title(f.pid, &f.exe))
    }).unwrap_or_default();
    let (pops, levels) = crate::alerts::check(st, &r, fs.as_ref(), &hw, &game);
    Snap { r, fs, status, game, pops, levels, hw, at: Some(Instant::now()) }
}

/// The graph lines on a picture, at the area the picture kept for them.
fn draw_graph(cv: &mut Canvas, at: (i32, i32, i32, i32, u8, bool), st: &Settings, snap: &Snap, graph: Option<&Graph>,
              hist: &HashMap<&'static str, VecDeque<f32>>) {
    let k = st.scale as f64 / 100.0 * unsafe { GetDpiForSystem() }.max(96) as f64 / 96.0;
    let c = Ctx { k, st, s: snap, graph, hist };
    let mut ops = Vec::new();
    BAR_LIVE_ONLY.with(|b| b.set(true));
    bar_ops(&c, at.0, at.1, at.2, at.3, &mut ops);
    BAR_LIVE_ONLY.with(|b| b.set(false));
    // the area mark is in the kept picture already
    paint_ops(cv, &ops[1.min(ops.len())..], 0, 0, at.4, at.5);
}

/// Redraw just the graph from the kept picture. False when there's none.
fn graph_redraw(st: &Settings, snap: &Snap, graph: Option<&Graph>, hist: &HashMap<&'static str, VecDeque<f32>>, spot: i32) -> bool {
    GCACHE.with(|c| {
        let mut c = c.borrow_mut();
        let Some(gc) = c.as_mut() else { return false };
        if gc.spot != spot || gc.base.len() != gc.cv.px.len() {
            return false;
        }
        let h = win(spot as usize);
        if h.is_null() {
            return false;
        }
        gc.cv.px.copy_from_slice(&gc.base);
        let at = gc.at;
        draw_graph(&mut gc.cv, at, st, snap, graph, hist);
        unsafe { draw::present_layered(h, &gc.cv, gc.pos.0, gc.pos.1) };
        true
    })
}

/// Where a picture of this size goes for a spot on the screen.
unsafe fn place_xy(st: &Settings, spot: i32, w: i32, h: i32) -> (i32, i32) {
    let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(mon, &mut mi);
    let m = mi.rcMonitor;
    let d = GetDpiForSystem().max(96) as f64 / 96.0;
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
pub fn refresh(force: bool) {
    if hwnd().is_null() {
        return;
    }
    let st = settings::get();
    let mut g = STATE.lock().unwrap();
    let state = g.get_or_insert_with(|| State { snap: Snap::default(), hist: HashMap::new(), last_sig: String::new(), blur: [None; 9] });
    let stale = state.snap.at.map_or(true, |t| t.elapsed().as_millis() >= 250);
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
    let game_on = state.snap.fs.is_some();
    let show = st.overlay && (!st.only_in_game || game_on);
    unsafe {
        if !show {
            for i in 0..9 {
                let h = win(i);
                if !h.is_null() && IsWindowVisible(h) != 0 {
                    ShowWindow(h, SW_HIDE);
                }
            }
            return;
        }
    }
    let graph_on = st.ft_graph && st.on[settings::metric("ft")] && game_on;
    // the bar needs no data of its own here: Some only says "draw it live"
    let graph = if graph_on { Some(Graph::default()) } else { None };
    if graph_on {
        bar_update(&state.snap);
    }
    if !graph_on && !force && !stale {
        return;
    }
    let vals: Vec<String> = METRICS.iter().map(|m| shown_with(m.key, &state.snap, &st)).collect();
    let sig = format!("{}|{}|{}|{}", vals.join("|"), state.snap.pops.len(), state.snap.game, state.snap.status);
    if !graph_on && !force && sig == state.last_sig {
        return;
    }
    // only the graph moved: redraw just the spot that holds it
    let graph_only = graph_on && !force && sig == state.last_sig;
    state.last_sig = sig;
    let frame_spot = if st.split { st.split_at[0] } else { st.place };
    // which spots show what
    let mut used = [false; 9];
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
        if graph_only && spot != frame_spot {
            used[spot as usize] = true;
            continue;
        }
        // only the graph moved: copy back the rest of the picture, draw the lines
        if graph_only && graph_redraw(&st, &state.snap, graph.as_ref(), &state.hist, spot) {
            used[spot as usize] = true;
            continue;
        }
        let graph_here = graph_on && spot == frame_spot;
        if graph_here {
            GRAPH_AT.with(|g| g.set(None));
        }
        // the picture is made without the graph lines, kept, then the lines go on top
        let g_for = if graph_here { None } else { graph.as_ref() };
        let cv = if st.split {
            let pick = |g: usize| st.split_at[g] == spot;
            compose_sel(&st, &state.snap, g_for, &state.hist, &pick, spot == frame_spot, nothing && spot == frame_spot)
        } else {
            Some(compose(&st, &state.snap, g_for, &state.hist))
        };
        let Some(mut cv) = cv else { continue };
        let at = if graph_here { GRAPH_AT.with(|g| g.get()) } else { None };
        let base = at.map(|_| cv.px.clone());
        if let Some(at) = at {
            draw_graph(&mut cv, at, &st, &state.snap, graph.as_ref(), &state.hist);
        }
        used[spot as usize] = true;
        let h = win(spot as usize);
        if h.is_null() {
            continue;
        }
        unsafe {
            let (x, y) = place_xy(&st, spot, cv.w, cv.h);
            draw::present_layered(h, &cv, x, y);
            if spot == frame_spot {
                GCACHE.with(|c| {
                    *c.borrow_mut() = match (at, base) {
                        (Some(at), Some(base)) => Some(GCache { spot, base, cv, at, pos: (x, y) }),
                        _ => None,
                    }
                });
            }
            let blur = st.background == 0;
            if state.blur[spot as usize] != Some(blur) {
                state.blur[spot as usize] = Some(blur);
                set_blur(h, blur);
            }
            if IsWindowVisible(h) == 0 {
                ShowWindow(h, SW_SHOWNOACTIVATE);
            }
        }
    }
    unsafe {
        for i in 0..9 {
            let h = win(i);
            if !used[i] && !h.is_null() && IsWindowVisible(h) != 0 {
                ShowWindow(h, SW_HIDE);
            }
        }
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
    let t = Instant::now();
    refresh(false);
    let took = t.elapsed().as_secs_f64() * 1000.0;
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
        crate::log(&format!("frame time bar: {:.0} redraws a second ({}), longest gap {:.0} ms, gaps over 30 ms {}, slowest redraw {:.1} ms, over 8 ms {}",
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
        WM_TIMER => {
            if !paced() {
                timed_refresh();
            }
            static TICK: AtomicUsize = AtomicUsize::new(0);
            if TICK.fetch_add(1, Ordering::Relaxed) % 30 == 0 {
                // stay above the game
                let _ = h;
                for i in 0..9 {
                    let w = win(i);
                    if !w.is_null() && IsWindowVisible(w) != 0 {
                        SetWindowPos(w, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                }
            }
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

pub fn create() {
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
        let h = hwnd();
        SetTimer(h, TIMER_ID, 15, None);
        let hv = h as usize;
        std::thread::spawn(move || pace_thread(hv)); // the graph moves about 64 times a second; values 4× a second
        refresh(true);
    }
}
