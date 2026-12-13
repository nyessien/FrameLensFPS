// The settings window, in the HUD look of the mockups: five tabs (Sensors,
// Look, Place, Alerts, Sources), drawn by the app itself. Closing it keeps
// the overlay running; the tray icon by the clock opens it again or exits.

use std::cell::RefCell;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::alerts;
use crate::history;
use crate::draw::{self, Canvas, Face, CENTRE, LEFT, RIGHT};
use crate::settings::{self, Settings, ALERTS, GROUPS, METRICS, PLACES, STYLES};
use crate::{wide, APP, VERSION};

const BG: u32 = 0x07090C;
const CARD: u32 = 0x0E1319;
const CARD_OFF: u32 = 0x0A0D11;
const LINE: u32 = 0x1E2630;
const LINE2: u32 = 0x2A3440;
const LINE3: u32 = 0x161C24;
const TEXT: u32 = 0xE6EDF3;
const MUTED: u32 = 0x8B98A5;
const FAINT: u32 = 0x5C6775;
fn lime() -> u32 {
    crate::settings::accent_now()
}
const INK: u32 = 0x07090C;
const AMBER: u32 = 0xFFB74D;
const RED: u32 = 0xFF5252;
const GOLD: u32 = 0xFFD54F;

const WM_TRAY: u32 = WM_APP + 1;
const HOTKEY_ID: i32 = 1;
const TIMER_ID: usize = 3;

#[derive(Clone, Copy, PartialEq)]
enum Slider {
    Size,
    Tint,
    Gap,
    FpsSize,
}

#[derive(Clone, PartialEq)]
enum Act {
    Tab(u8),
    Metric(usize),
    FtNumber,
    FtGraph,
    BarStyle(i32),
    Mix(bool),
    StyleAll(i32),
    StyleSec(usize, i32),
    Bg(i32),
    Hud(bool),
    GameName(bool),
    HwNames(i32),
    Names,
    Horizontal(bool),
    Place(i32),
    Split(bool),
    SplitSel(usize),
    SplitPlace(usize, i32),
    SplitStyle(usize, i32),
    Nudge(i32, i32),
    OnlyInGame,
    Overlay,
    AlertOn(usize),
    EditLimit(usize, bool),
    Notify(u8),
    Slide(Slider, i32, i32), // which, track x0, x1 (window pixels)
    EditName,
    EditHotkey,
    OpenLog,
    ShowAs(u8),     // 2 VRAM GB, 3 VRAM %, 4 RAM GB, 5 RAM %
    Accent(i32),
    Font(i32),
    FpsPos(i32),
    FrameSlot(i32),
    SrcMove(usize, i32),
    Unignore(String),
    IgnoreApp(String),
    EditIgnore,
    AddIgnore,
    HistGame(String),
    HistRange(u8),
    HistOpen(i64), // 0: back to the game
    HistPage(i32),
    HistList(i32),
    HistPreset(String, i64),
    HistExport,
    HistDelete,
    PatchNotes,
    OpenUrl(String),
}

#[derive(Clone, PartialEq)]
enum Editing {
    None,
    Limit(usize, bool, String),
    Name(String, String), // exe, text
    Hotkey,
    Ignore(String),
}

struct Ui {
    hwnd: HWND,
    k: f64,
    tab: u8,
    cv: Option<Canvas>,
    hits: Vec<(RECT, Act)>,
    edit: Editing,
    drag: Option<Act>,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui { hwnd: null_mut(), k: 1.0, tab: 0, cv: None, hits: Vec::new(),
                                               edit: Editing::None, drag: None });
}

/// A view onto the canvas in the mockup's units (1600 × 900).
struct P<'a> {
    cv: &'a mut Canvas,
    k: f64,
    hits: &'a mut Vec<(RECT, Act)>,
}

impl P<'_> {
    fn s(&self, v: f64) -> i32 {
        (v * self.k).round() as i32
    }
    fn fill(&mut self, x: f64, y: f64, w: f64, h: f64, rgb: u32) {
        let (a, b, c, d) = (self.s(x), self.s(y), self.s(x + w) - self.s(x), self.s(y + h) - self.s(y));
        self.cv.fill(a, b, c, d, rgb, 1.0);
    }
    fn fill_a(&mut self, x: f64, y: f64, w: f64, h: f64, rgb: u32, a: f32) {
        let (px, py, pw, ph) = (self.s(x), self.s(y), self.s(x + w) - self.s(x), self.s(y + h) - self.s(y));
        self.cv.fill(px, py, pw, ph, rgb, a);
    }
    fn border(&mut self, x: f64, y: f64, w: f64, h: f64, rgb: u32) {
        let (a, b, c, d) = (self.s(x), self.s(y), self.s(x + w) - self.s(x), self.s(y + h) - self.s(y));
        self.cv.frame(a, b, c, d, rgb, 1.0, 1);
    }
    fn card(&mut self, x: f64, y: f64, w: f64, h: f64, fill: u32, line: u32) {
        let (a, b, c, d) = (self.s(x), self.s(y), self.s(x + w) - self.s(x), self.s(y + h) - self.s(y));
        let cut = self.s(14.0);
        self.cv.cut_rect(a, b, c, d, cut, line, 1.0);
        self.cv.cut_rect(a + 1, b + 1, c - 2, d - 2, cut - 1, fill, 1.0);
    }
    fn text(&mut self, x: f64, y: f64, w: f64, h: f64, s: &str, face: Face, px: f64, rgb: u32, align: u8) {
        let (a, b, c, d) = (self.s(x), self.s(y), self.s(x + w) - self.s(x), self.s(y + h) - self.s(y));
        let p = self.s(px);
        self.cv.text(a, b, c, d, s, face, p, rgb, align);
    }
    fn width(&self, s: &str, face: Face, px: f64) -> f64 {
        draw::measure(s, face, self.s(px)).0 as f64 / self.k
    }
    fn hit(&mut self, x: f64, y: f64, w: f64, h: f64, a: Act) {
        self.hits.push((RECT { left: self.s(x), top: self.s(y), right: self.s(x + w), bottom: self.s(y + h) }, a));
    }
    /// A button: lime when chosen.
    fn button(&mut self, x: f64, y: f64, w: f64, h: f64, label: &str, on: bool, px: f64, a: Act) {
        if on {
            self.fill(x, y, w, h, lime());
            self.text(x, y, w, h, label, Face::Bold, px, INK, CENTRE);
        } else {
            self.border(x, y, w, h, LINE2);
            self.text(x, y, w, h, label, Face::Semi, px, TEXT, CENTRE);
        }
        self.hit(x, y, w, h, a);
    }
    /// A tick box.
    fn tick(&mut self, x: f64, y: f64, size: f64, on: bool) {
        if on {
            self.fill(x, y, size, size, lime());
            let pts = [(x + size * 0.22, y + size * 0.52), (x + size * 0.43, y + size * 0.72), (x + size * 0.8, y + size * 0.28)];
            let p: Vec<(f32, f32)> = pts.iter().map(|(a, b)| ((a * self.k) as f32, (b * self.k) as f32)).collect();
            let w = (size * 0.16 * self.k) as f32;
            self.cv.polyline(&p, w, INK, 1.0);
        } else {
            self.border(x, y, size, size, LINE2);
        }
    }
    fn heading(&mut self, x: f64, y: f64, s: &str) {
        self.text(x, y, 600.0, 16.0, s, Face::Semi, 12.0, MUTED, LEFT);
    }
    /// A slider from lo to hi.
    fn slider(&mut self, x: f64, y: f64, w: f64, v: i32, lo: i32, hi: i32, which: Slider) {
        let f = (v - lo) as f64 / (hi - lo) as f64;
        self.fill(x, y, w, 4.0, 0x1A212B);
        self.fill(x, y, w * f, 4.0, lime());
        self.fill(x + w * f - 6.0, y - 6.0, 12.0, 16.0, lime());
        let (x0, x1) = (self.s(x), self.s(x + w));
        self.hit(x - 8.0, y - 14.0, w + 16.0, 32.0, Act::Slide(which, x0, x1));
    }
    fn scene(&mut self, x: f64, y: f64, w: f64, h: f64) {
        // a plain game-like scene behind the previews: sky, sun, hills
        self.fill(x, y, w, h, 0x3A5873);
        let (sx, sy, r) = (x + w * 0.76, y + h * 0.2, w.min(h) * 0.11);
        let (a, b, c) = (self.s(sx - r), self.s(sy - r), self.s(2.0 * r));
        self.cv.round_rect(a, b, c, c, c as f32 / 2.0, 0xF2C879, 1.0);
        let k = self.k as f32;
        let hill = |pts: &[(f64, f64)]| -> Vec<(f32, f32)> {
            pts.iter().map(|(px, py)| (((x + px * w) as f32) * k, ((y + py * h) as f32) * k)).collect()
        };
        let a1 = hill(&[(0.0, 0.6), (0.24, 0.4), (0.47, 0.56), (0.71, 0.35), (1.0, 0.55), (1.0, 1.0), (0.0, 1.0)]);
        let a2 = hill(&[(0.0, 0.74), (0.34, 0.62), (0.65, 0.75), (1.0, 0.65), (1.0, 1.0), (0.0, 1.0)]);
        self.cv.fill_poly(&a1, 0x22364A, 1.0);
        self.cv.fill_poly(&a2, 0x162534, 1.0);
    }
}

fn names3() -> (String, String, String, String) {
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let gpu = if hw.gpu_full.is_empty() { "GPU".into() } else { hw.gpu_full.clone() };
    let cpu = if hw.cpu_full.is_empty() { "CPU".into() } else { hw.cpu_full.clone() };
    let ssd = if hw.ssd_name.is_empty() { "System drive".into() } else {
        match hw.ssd_size_tb {
            Some(t) if t >= 0.9 => format!("{} {:.0} TB", hw.ssd_name, t),
            Some(t) => format!("{} {:.0} GB", hw.ssd_name, t * 1000.0),
            None => hw.ssd_name.clone(),
        }
    };
    let gpu_detail = match (hw.gpu_vram_gb, hw.gpu_power_limit) {
        (Some(v), Some(p)) => format!("{v:.0} GB \u{b7} {p:.0} W limit"),
        (Some(v), None) => format!("{v:.0} GB"),
        _ => String::new(),
    };
    let _ = gpu_detail;
    (gpu, cpu, ssd, String::new())
}

fn details() -> (String, String, String) {
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let g = match (hw.gpu_vram_gb, hw.gpu_power_limit) {
        (Some(v), Some(p)) => format!("{v:.0} GB \u{b7} {p:.0} W limit"),
        (Some(v), None) => format!("{v:.0} GB"),
        _ => "Details from the NVIDIA driver".into(),
    };
    let c = if hw.cpu_cores > 0 { format!("{} cores \u{b7} {} threads", hw.cpu_cores, hw.cpu_threads) } else { String::new() };
    let s = match (hw.ssd_warn, hw.ssd_crit) {
        (Some(w), Some(c)) => format!("{} \u{b7} limit {w:.0}/{c:.0}\u{b0}C", hw.ssd_drive),
        _ => hw.ssd_drive.clone(),
    };
    (g, c, s)
}

struct Now {
    game: String,
    exe: String,
    fg: Option<(String, String)>, // (multiplier, name)
    fps: Option<f64>,
    rendered: Option<f64>,
    ft: Option<f64>,
}

fn now_playing(st: &Settings) -> Now {
    let (fs, _, _) = crate::frames::current(0.0);
    match fs {
        Some(f) => Now {
            game: st.game_names.get(&f.exe).cloned().unwrap_or_else(|| crate::game_title(f.pid, &f.exe)),
            exe: f.exe.clone(),
            fg: f.fg.clone().map(|m| (m, f.fg_name.clone().unwrap_or_default())),
            fps: Some(f.fps),
            rendered: f.rendered,
            ft: Some(f.ft),
        },
        None => Now { game: String::new(), exe: String::new(), fg: None, fps: None, rendered: None, ft: None },
    }
}

fn value_text(key: &str) -> String {
    crate::overlay::text_now(key)
}

fn source_of(key: &str) -> String {
    let fd = crate::sensors::found().lock().unwrap().clone();
    if ["fps", "ft", "low1", "low01", "gpu_busy", "cpu_busy", "bottleneck", "session"].contains(&key) {
        return "PresentMon".into();
    }
    if key == "lat" {
        return "PresentMon (Reflex when the game has it)".into();
    }
    fd.from.iter().find(|(k, _)| *k == key).map(|(_, s)| s.to_string()).unwrap_or_else(|| match key {
        "gpu_hot" | "gpu_mem" | "cpu_t" => "needs HWiNFO64, GPU-Z or Afterburner".into(),
        "cpu_pwr" | "pin16" | "pin16v" | "cpu_clk" | "pump" | "rad_fans" | "case_fans" => "needs HWiNFO64".into(),
        "sys_pwr" => "estimate: needs GPU and CPU power".into(),
        "gpu_clk" | "mem_clk" | "gpu_fan" => "needs HWiNFO64 or the NVIDIA driver".into(),
        _ => "not available".into(),
    })
}

// ---- the tabs --------------------------------------------------------------------

const TABS: [&str; 6] = ["SENSORS", "LOOK", "PLACE", "ALERTS", "SOURCES", "HISTORY"];
const TITLES: [&str; 6] = ["SENSOR LOADOUT", "OVERLAY LOOK", "OVERLAY PLACEMENT", "ALERTS", "DATA SOURCES", "GAME HISTORY"];

fn header(p: &mut P, tab: u8) {
    p.text(32.0, 28.0, 400.0, 16.0, "FRAMELENS // FPS", Face::Semi, 12.0, lime(), LEFT);
    p.text(32.0, 46.0, 700.0, 42.0, TITLES[tab as usize], Face::Bold, 34.0, TEXT, LEFT);
    let mut x = 1568.0;
    for i in (0..6).rev() {
        let w = p.width(TABS[i], Face::Semi, 13.0) + 30.0;
        x -= w;
        p.button(x, 56.0, w, 34.0, TABS[i], i as u8 == tab, 13.0, Act::Tab(i as u8));
        x -= 4.0;
    }
    p.fill(32.0, 100.0, 1536.0, 1.0, LINE);
}

fn tab_sensors(p: &mut P, st: &Settings, ed: &Editing) {
    let np = now_playing(st);
    // now playing
    p.card(32.0, 116.0, 1536.0, 70.0, lime(), lime());
    p.text(56.0, 126.0, 300.0, 16.0, "NOW PLAYING", Face::Bold, 11.0, INK, LEFT);
    let game = if np.game.is_empty() { "No game running" } else { &np.game };
    p.text(56.0, 142.0, 560.0, 32.0, game, Face::Bold, 22.0, INK, LEFT);
    let mut info = np.exe.clone();
    if let Some((m, n)) = &np.fg {
        info = format!("{info} \u{b7} {n} {m}");
    }
    p.text(620.0, 126.0, 420.0, 50.0, &info, Face::Mono, 12.0, INK, LEFT);
    p.text(1040.0, 126.0, 130.0, 50.0, "DISPLAY NAME", Face::Bold, 12.0, INK, RIGHT);
    let shown = match ed {
        Editing::Name(_, t) => format!("{t}|"),
        _ => if np.exe.is_empty() { String::new() } else { st.game_names.get(&np.exe).cloned().unwrap_or(np.game.clone()) },
    };
    p.fill_a(1184.0, 136.0, 360.0, 32.0, 0xFFFFFF, 0.35);
    p.border(1184.0, 136.0, 360.0, 32.0, INK);
    p.text(1194.0, 136.0, 340.0, 32.0, if np.exe.is_empty() { "starts when a game runs" } else { &shown },
           Face::Semi, 14.0, INK, LEFT);
    if !np.exe.is_empty() {
        p.hit(1184.0, 136.0, 360.0, 32.0, Act::EditName);
    }

    // one column per piece of hardware; CPU with Cooling, System with SSD
    let (gpu, cpu, ssd, _) = names3();
    let (gd, cd, sd) = details();
    let grp = |g: usize| -> Vec<usize> { (0..METRICS.len()).filter(|&i| METRICS[i].group == g).collect() };
    let fans = {
        let hw = crate::sensors::hardware().lock().unwrap().clone();
        let _ = hw;
        "AIO pump, radiator and case fans".to_string()
    };
    let cards: Vec<(usize, &str, String, String, Vec<usize>)> = vec![
        (0, "FRAME", if np.game.is_empty() { "From PresentMon".into() } else { np.game.clone() }, "From PresentMon".into(), grp(0)),
        (1, "GPU", gpu, gd, grp(1)),
        (2, "CPU", cpu, cd, grp(2)),
        (3, "SYSTEM", "This PC".into(), "RAM, whole-PC power, the time".into(), grp(3)),
        (2, "COOLING", "Fans and pump".into(), fans, grp(4)),
        (3, "SSD", ssd, sd, grp(5)),
    ];
    let cw = (1536.0 - 42.0) / 4.0;
    let mut col_y = [204.0f64; 4];
    let row_h = 42.0;
    let mut bottom: f64 = 0.0;
    for (col, kind, name, detail, items) in cards.iter() {
        let ci = *col;
        let x = 32.0 + ci as f64 * (cw + 14.0);
        let y = col_y[ci];
        let subs = items.iter().filter(|&&i| matches!(METRICS[i].key, "ft" | "vram" | "ram" | "cpu_clk")).count()
            + items.iter().filter(|&&i| METRICS[i].key == "ft").count();
        let rows = items.len() as f64 + subs as f64 * 34.0 / row_h;
        let h = 78.0 + rows * row_h + 10.0;
        p.card(x, y, cw, h, CARD, LINE);
        p.fill(x + 16.0, y + 19.0, 40.0, 40.0, 0x161D26);
        p.fill(x + 30.0, y + 33.0, 12.0, 12.0, lime());
        p.text(x + 68.0, y + 12.0, cw - 80.0, 16.0, kind, Face::Semi, 11.0, MUTED, LEFT);
        p.text(x + 68.0, y + 27.0, cw - 80.0, 22.0, name, Face::Bold, 16.0, TEXT, LEFT);
        p.text(x + 68.0, y + 48.0, cw - 80.0, 18.0, detail, Face::Medium, 12.0, MUTED, LEFT);
        p.fill(x, y + 76.0, cw, 1.0, LINE);
        let mut ry = y + 80.0;
        for &i in items {
            let m = &METRICS[i];
            let on = st.on[i];
            p.tick(x + 16.0, ry + 12.0, 18.0, on);
            p.text(x + 44.0, ry + 2.0, cw - 170.0, 22.0, m.full, Face::Semi, 14.0, if on { TEXT } else { MUTED }, LEFT);
            let src = source_of(m.key);
            p.text(x + 44.0, ry + 21.0, cw - 170.0, 16.0, &src, Face::Medium, 11.0, FAINT, LEFT);
            let v = value_text(m.key);
            p.text(x + cw - 140.0, ry, 124.0, row_h, &v, Face::Mono, 14.0, if on && v != "--" { m.colour } else { 0x4A5563 }, RIGHT);
            p.fill(x + 16.0, ry + row_h - 1.0, cw - 32.0, 1.0, LINE3);
            p.hit(x + 10.0, ry, cw - 20.0, row_h, Act::Metric(i));
            ry += row_h;
            // show as: two tick boxes under some readings
            let sub: Option<(&str, &str, bool, bool, Act, Act)> = match m.key {
                "ft" => Some(("NUMBER", "BAR", st.ft_number, st.ft_graph, Act::FtNumber, Act::FtGraph)),
                "cpu_clk" => Some(("FASTEST CORE", "AVERAGE", st.clk_fast, st.clk_avg, Act::ShowAs(6), Act::ShowAs(7))),
                "vram" => Some(("GB", "%", st.vram_gb, st.vram_pct, Act::ShowAs(2), Act::ShowAs(3))),
                "ram" => Some(("GB", "%", st.ram_gb, st.ram_pct, Act::ShowAs(4), Act::ShowAs(5))),
                _ => None,
            };
            if let Some((a, b, on_a, on_b, act_a, act_b)) = sub {
                p.text(x + 44.0, ry, 80.0, 34.0, "SHOW AS", Face::Semi, 12.0, MUTED, LEFT);
                p.tick(x + 120.0, ry + 9.0, 16.0, on_a);
                p.text(x + 142.0, ry, 130.0, 34.0, a, Face::Semi, 12.0, TEXT, LEFT);
                p.hit(x + 116.0, ry, 100.0, 34.0, act_a);
                let bx = (x + 222.0).max(x + 142.0 + p.width(a, Face::Semi, 12.0) + 18.0);
                p.tick(bx, ry + 9.0, 16.0, on_b);
                p.text(bx + 22.0, ry, 90.0, 34.0, b, Face::Semi, 12.0, TEXT, LEFT);
                p.hit(bx - 4.0, ry, 110.0, 34.0, act_b);
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
            }
            if m.key == "ft" {
                // how the overlay's frame time bar looks
                p.text(x + 44.0, ry, 80.0, 34.0, "BAR", Face::Semi, 12.0, MUTED, LEFT);
                // each button as wide as its label needs, sharing the row
                let labels = ["REAL + SHOWN", "MARKS", "LED", "NUMBER"];
                let need: Vec<f64> = labels.iter().map(|l| p.width(l, Face::Semi, 10.0) + 14.0).collect();
                let room = cw - 150.0 - 12.0;
                let extra = (room - need.iter().sum::<f64>()).max(0.0) / 4.0;
                let mut bx = x + 120.0;
                for (j, l) in labels.iter().enumerate() {
                    let bw = need[j] + extra;
                    p.button(bx, ry + 5.0, bw, 24.0, l, st.bar_style == j as i32, 10.0, Act::BarStyle(j as i32));
                    bx += bw + 4.0;
                }
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
            }
        }
        col_y[ci] = y + h + 12.0;
        bottom = bottom.max(y + h);
    }

    let _ = (bottom, &np);
}

fn mini_style(p: &mut P, x: f64, y: f64, w: f64, h: f64, s: usize) {
    p.fill(x, y, w, h, 0x1C2733);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    match s {
        0 => {
            let k = p.k;
            p.cv.round_rect(((cx - 40.0) * k) as i32, ((cy - 8.0) * k) as i32, (80.0 * k) as i32, (16.0 * k) as i32,
                            (8.0 * k) as f32, 0xFFFFFF, 0.22);
            for (i, c) in [lime(), 0x4FC3F7, 0xFF8A80, 0xCE93D8].iter().enumerate() {
                p.fill(cx - 32.0 + i as f64 * 17.0, cy - 3.0, 11.0, 6.0, *c);
            }
        }
        1 => {
            p.fill_a(cx - 26.0, cy - 19.0, 52.0, 38.0, INK, 0.7);
            for (i, c) in [lime(), 0x4FC3F7, 0xFF8A80].iter().enumerate() {
                p.fill(cx - 20.0, cy - 13.0 + i as f64 * 10.0, 14.0, 4.0, MUTED);
                p.fill(cx + 8.0, cy - 13.0 + i as f64 * 10.0, 12.0, 4.0, *c);
            }
        }
        2 => {
            let k = p.k as f32;
            p.cv.ring((cx as f32 - 18.0) * k, cy as f32 * k, 12.0 * k, 4.0 * k, 0.85, 0x4FC3F7, 0xFFFFFF, 0.15);
            p.cv.ring((cx as f32 + 18.0) * k, cy as f32 * k, 12.0 * k, 4.0 * k, 0.6, 0xFF8A80, 0xFFFFFF, 0.15);
        }
        3 => {
            for (i, (c, f)) in [(0x4FC3F7, 0.9), (0xFF8A80, 0.65), (0xCE93D8, 0.4)].iter().enumerate() {
                p.fill(cx - 34.0, cy - 13.0 + i as f64 * 11.0, 68.0, 5.0, LINE2);
                p.fill(cx - 34.0, cy - 13.0 + i as f64 * 11.0, 68.0 * f, 5.0, *c);
            }
        }
        4 => {
            let k = p.k as f32;
            let pts: Vec<(f32, f32)> = [(-42.0, 8.0), (-28.0, 7.0), (-14.0, 9.0), (-4.0, 8.0), (2.0, -12.0), (8.0, 8.0),
                                         (20.0, 7.0), (32.0, 9.0), (42.0, 8.0)]
                .iter().map(|(a, b)| ((cx as f32 + a) * k, (cy as f32 + b) * k)).collect();
            p.cv.polyline(&pts, 2.0 * k, AMBER, 1.0);
        }
        6 => {
            // retro LCD
            p.fill(cx - 34.0, cy - 18.0, 68.0, 36.0, 0x3B4430);
            p.fill(cx - 31.0, cy - 15.0, 62.0, 30.0, 0x9EAE7E);
            p.text(cx - 31.0, cy - 15.0, 62.0, 30.0, "144", Face::Lcd, 20.0, 0x1C2214, CENTRE);
        }
        7 => {
            // light
            p.fill(cx - 34.0, cy - 16.0, 68.0, 32.0, 0xE9EDF1);
            p.fill(cx - 26.0, cy - 8.0, 16.0, 4.0, 0x5C6775);
            p.fill(cx + 4.0, cy - 8.0, 22.0, 4.0, 0x0369A1);
            p.fill(cx - 26.0, cy + 4.0, 16.0, 4.0, 0x5C6775);
            p.fill(cx + 4.0, cy + 4.0, 22.0, 4.0, 0xB91C1C);
        }
        8 => {
            // underline bars
            for (i, (c, f)) in [(0x4FC3F7, 0.9), (0xFF8A80, 0.6), (0xCE93D8, 0.4)].iter().enumerate() {
                let yy = cy - 14.0 + i as f64 * 11.0;
                p.fill(cx - 30.0, yy, 22.0, 4.0, TEXT);
                p.fill(cx - 30.0, yy + 6.0, 60.0, 2.0, LINE2);
                p.fill(cx - 30.0, yy + 6.0, 60.0 * f, 2.0, *c);
            }
        }
        _ => {
            p.fill(cx + 8.0, cy - 15.0, 26.0, 12.0, lime());
            p.fill(cx + 12.0, cy + 1.0, 22.0, 6.0, 0x4FC3F7);
            p.fill(cx + 12.0, cy + 11.0, 22.0, 6.0, 0xCE93D8);
        }
    }
}

fn tab_look(p: &mut P, st: &Settings) {
    let lw = 860.0;
    // the accent colour
    let (an, _) = settings::ACCENTS[(st.accent.max(0) as usize).min(settings::ACCENTS.len() - 1)];
    p.heading(32.0, 110.0, &format!("ACCENT COLOUR \u{b7} {}", an.to_uppercase()));
    for (i, (_, c)) in settings::ACCENTS.iter().enumerate() {
        let x = 32.0 + i as f64 * 34.0;
        if st.accent == i as i32 {
            p.fill(x - 2.0, 134.0, 32.0, 32.0, TEXT);
            p.fill(x, 136.0, 28.0, 28.0, BG);
        }
        p.fill(x + 2.0, 138.0, 24.0, 24.0, *c);
        p.hit(x - 2.0, 134.0, 32.0, 32.0, Act::Accent(i as i32));
    }
    // the overlay's font
    let fx = 456.0;
    let fw = lw + 32.0 - fx;
    p.heading(fx, 110.0, "OVERLAY FONT \u{b7} this window always uses Bahnschrift");
    let n = settings::FONTS.len() as i32;
    let cur = st.font.clamp(0, n - 1);
    let (label, name) = settings::FONTS[cur as usize];
    p.button(fx, 132.0, 34.0, 36.0, "<", false, 14.0, Act::Font((cur + n - 1) % n));
    p.fill(fx + 38.0, 132.0, fw - 76.0, 36.0, CARD);
    p.border(fx + 38.0, 132.0, fw - 76.0, 36.0, LINE2);
    p.text(fx + 48.0, 132.0, fw - 220.0, 36.0, label, Face::Semi, 12.0, TEXT, LEFT);
    if draw::font_installed(name) {
        p.text(fx + fw - 168.0, 132.0, 128.0, 36.0, "144 FPS", Face::OMono, 17.0, lime(), RIGHT);
    } else {
        p.text(fx + fw - 200.0, 132.0, 160.0, 36.0, "not installed", Face::Medium, 12.0, AMBER, RIGHT);
    }
    p.hit(fx + 38.0, 132.0, fw - 76.0, 36.0, Act::Font((cur + 1) % n));
    p.button(fx + fw - 34.0, 132.0, 34.0, 36.0, ">", false, 14.0, Act::Font((cur + 1) % n));

    // styles
    p.heading(32.0, 204.0, "OVERLAY STYLES");
    p.button(lw + 32.0 - 290.0, 198.0, 120.0, 30.0, "ONE STYLE", !st.mix, 12.0, Act::Mix(false));
    p.button(lw + 32.0 - 166.0, 198.0, 166.0, 30.0, "MIX BY SECTION", st.mix, 12.0, Act::Mix(true));
    p.tick(lw + 32.0 - 420.0, 205.0, 16.0, st.names);
    p.text(lw + 32.0 - 398.0, 198.0, 100.0, 30.0, "SHOW NAMES", Face::Semi, 12.0, TEXT, LEFT);
    p.hit(lw + 32.0 - 424.0, 198.0, 120.0, 30.0, Act::Names);
    let n_st = STYLES.len();
    let sw = (lw - 8.0 * (n_st as f64 - 1.0)) / n_st as f64;
    for s in 0..n_st {
        let x = 32.0 + s as f64 * (sw + 8.0);
        let chosen = !st.mix && st.style_all == s as i32;
        p.fill(x, 238.0, sw, 100.0, CARD);
        p.border(x, 238.0, sw, 100.0, if chosen { lime() } else { LINE2 });
        mini_style(p, x + 6.0, 246.0, sw - 12.0, 62.0, s);
        let letter = ((b'A' + s as u8) as char).to_string();
        p.fill(x + 6.0, 246.0, 16.0, 16.0, if chosen { lime() } else { 0x2A3440 });
        p.text(x + 6.0, 246.0, 16.0, 16.0, &letter, Face::Bold, 10.0, if chosen { INK } else { TEXT }, CENTRE);
        p.text(x + 4.0, 312.0, sw - 8.0, 20.0, &STYLES[s].to_uppercase(), Face::Bold, 10.5, if chosen { lime() } else { TEXT }, CENTRE);
        p.hit(x, 238.0, sw, 100.0, Act::StyleAll(s as i32));
    }

    // a style per section
    p.card(32.0, 350.0, lw, 276.0, CARD, LINE);
    let sections = ["FRAME", "GPU", "CPU", "SYSTEM", "COOLING", "SSD"];
    for (g, name) in sections.iter().enumerate() {
        let y = 356.0 + g as f64 * 44.0;
        let title = if matches!(g, 0 | 3 | 4) { name.to_string() } else { crate::overlay::group_title(g, st).to_uppercase() };
        p.text(48.0, y, 360.0, 44.0, &title, Face::Semi, 13.0, if st.mix { TEXT } else { FAINT }, LEFT);
        let n_st = STYLES.len();
        for s in 0..n_st {
            let bx = 32.0 + lw - 16.0 - 110.0 - (n_st - s) as f64 * 36.0;
            let on = st.mix && st.style_sec[g] == s as i32;
            let letter = ((b'A' + s as u8) as char).to_string();
            if on {
                p.fill(bx, y + 7.0, 31.0, 30.0, lime());
                p.text(bx, y + 7.0, 31.0, 30.0, &letter, Face::Mono, 13.0, INK, CENTRE);
            } else {
                p.border(bx, y + 7.0, 31.0, 30.0, LINE2);
                p.text(bx, y + 7.0, 31.0, 30.0, &letter, Face::Mono, 13.0, if st.mix { MUTED } else { FAINT }, CENTRE);
            }
            p.hit(bx, y + 7.0, 31.0, 30.0, Act::StyleSec(g, s as i32));
        }
        let chosen = STYLES[st.style_of(g) as usize].to_uppercase();
        p.text(32.0 + lw - 120.0, y, 104.0, 44.0, &chosen, Face::Semi, 12.0, MUTED, RIGHT);
        if g < 5 {
            p.fill(48.0, y + 43.0, lw - 32.0, 1.0, LINE3);
        }
    }

    // shared settings
    let bw = (lw - 20.0) / 3.0;
    let boxes = |p: &mut P, i: usize, y: f64, title: &str| -> f64 {
        let x = 32.0 + i as f64 * (bw + 10.0);
        p.fill(x, y, bw, 84.0, CARD);
        p.border(x, y, bw, 84.0, LINE);
        p.heading(x + 14.0, y + 12.0, title);
        x
    };
    let y1 = 640.0;
    let x = boxes(p, 0, y1, "BACKGROUND");
    for (i, l) in ["GLASS", "CLEAR", "SOLID"].iter().enumerate() {
        let w = (bw - 28.0 - 8.0) / 3.0;
        p.button(x + 14.0 + i as f64 * (w + 4.0), y1 + 38.0, w, 32.0, l, st.background == i as i32, 12.0, Act::Bg(i as i32));
    }
    let x = boxes(p, 1, y1, "TINT");
    p.text(x + bw - 74.0, y1 + 10.0, 60.0, 20.0, &format!("{}%", st.tint), Face::Mono, 12.0, lime(), RIGHT);
    p.slider(x + 14.0, y1 + 54.0, bw - 28.0, st.tint, 0, 100, Slider::Tint);
    let x = boxes(p, 2, y1, "NUMBER COLOURS");
    let w = (bw - 32.0) / 2.0;
    p.button(x + 14.0, y1 + 38.0, w, 32.0, "ACCENT", st.hud_colours, 12.0, Act::Hud(true));
    p.button(x + 18.0 + w, y1 + 38.0, w, 32.0, "PER SENSOR", !st.hud_colours, 12.0, Act::Hud(false));
    let y2 = y1 + 94.0;
    let y3 = y2 + 94.0;
    let x = boxes(p, 0, y3, "FPS SIZE");
    p.text(x + bw - 74.0, y3 + 10.0, 60.0, 20.0, &format!("{}%", st.fps_size), Face::Mono, 12.0, lime(), RIGHT);
    p.slider(x + 14.0, y3 + 54.0, bw - 28.0, st.fps_size, 75, 300, Slider::FpsSize);
    let x = boxes(p, 1, y3, "FPS BESIDE THE OTHER FIGURES");
    let w3p = (bw - 36.0) / 3.0;
    for (i, l) in ["LEFT", "MIDDLE", "RIGHT"].iter().enumerate() {
        p.button(x + 14.0 + i as f64 * (w3p + 4.0), y3 + 38.0, w3p, 32.0, l, st.fps_pos == i as i32, 12.0, Act::FpsPos(i as i32));
    }
    // where the frame panel sits among the others
    let x = boxes(p, 2, y3, "FRAME PANEL");
    let slots = ["FIRST", "AFTER GPU", "AFTER CPU", "AFTER SYSTEM", "AFTER COOLING", "LAST"];
    let fs_i = st.frame_slot.clamp(0, 5);
    p.button(x + 14.0, y3 + 38.0, 34.0, 32.0, "<", false, 13.0, Act::FrameSlot((fs_i - 1).max(0)));
    p.fill(x + 52.0, y3 + 38.0, bw - 104.0, 32.0, 0x0A0D11);
    p.border(x + 52.0, y3 + 38.0, bw - 104.0, 32.0, LINE2);
    p.text(x + 52.0, y3 + 38.0, bw - 104.0, 32.0, slots[fs_i as usize], Face::Semi, 12.0, lime(), CENTRE);
    p.button(x + bw - 48.0, y3 + 38.0, 34.0, 32.0, ">", false, 13.0, Act::FrameSlot((fs_i + 1).min(5)));
    let x = boxes(p, 0, y2, "SIZE");
    p.text(x + bw - 74.0, y2 + 10.0, 60.0, 20.0, &format!("{}%", st.scale), Face::Mono, 12.0, lime(), RIGHT);
    p.slider(x + 14.0, y2 + 54.0, bw - 28.0, st.scale, 60, 250, Slider::Size);
    let x = boxes(p, 1, y2, "GAME NAME");
    p.button(x + 14.0, y2 + 38.0, w, 32.0, "SHOW", st.game_name, 12.0, Act::GameName(true));
    p.button(x + 18.0 + w, y2 + 38.0, w, 32.0, "HIDE", !st.game_name, 12.0, Act::GameName(false));
    let x = boxes(p, 2, y2, "HARDWARE NAMES");
    let w3 = (bw - 36.0) / 3.0;
    for (i, l) in ["FULL", "SHORT", "GPU/CPU"].iter().enumerate() {
        p.button(x + 14.0 + i as f64 * (w3 + 4.0), y2 + 38.0, w3, 32.0, l, st.hw_names == i as i32, 12.0, Act::HwNames(i as i32));
    }

    // preview
    let px0 = lw + 60.0;
    p.heading(px0, 116.0, "PREVIEW");
    let (pw, ph) = (1568.0 - px0, 928.0 - 140.0);
    p.scene(px0, 140.0, pw, ph);
    let ov = crate::overlay::preview(st);
    let (ox, oy) = (p.s(px0 + 18.0), p.s(158.0));
    let maxw = p.s(pw - 36.0);
    if ov.w <= maxw {
        p.cv.draw_canvas(&ov, ox, oy);
    } else {
        p.cv.draw_canvas(&ov, ox, oy);
        p.fill(px0 + pw, 140.0, 1600.0 - px0 - pw, ph, BG);
    }
}

/// The section the Place tab moves when split.
static SPLIT_SEL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const SPLIT_NAMES: [&str; 6] = ["FRAMES", "GPU", "CPU", "SYSTEM", "COOLING", "SSD"];

fn tab_place(p: &mut P, st: &Settings, ed: &Editing) {
    // the screen, drawn to its real shape
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN).max(1) as f64, GetSystemMetrics(SM_CYSCREEN).max(1) as f64) };
    let mw = 960.0;
    let mh = (mw * sh / sw).min(520.0);
    let mx = 32.0 + (1012.0 - mw) / 2.0;
    let my = 130.0;
    p.fill(mx - 10.0, my - 10.0, mw + 20.0, mh + 20.0, 0x1A2028);
    p.scene(mx, my, mw, mh);
    let pad = 14.0;
    let (cw, ch) = ((mw - 2.0 * pad) / 3.0, (mh - 2.0 * pad) / 3.0);
    for i in 0..9 {
        let (c, r) = ((i % 3) as f64, (i / 3) as f64);
        let (x0, y0) = (mx + pad + c * cw, my + pad + r * ch);
        let (bw, bh) = (90.0, 56.0);
        let ax = match i % 3 { 0 => x0, 1 => x0 + (cw - bw) / 2.0, _ => x0 + cw - bw };
        let ay = match i / 3 { 0 => y0, 1 => y0 + (ch - bh) / 2.0, _ => y0 + ch - bh };
        if st.split {
            let here: Vec<usize> = (0..6).filter(|&g| st.split_at[g] == i).collect();
            let sel = SPLIT_SEL.load(std::sync::atomic::Ordering::Relaxed);
            if here.is_empty() {
                let (dx, dy) = (ax + bw / 2.0 - 11.0, ay + bh / 2.0 - 11.0);
                let k = p.k;
                p.cv.ring(((dx + 11.0) * k) as f32, ((dy + 11.0) * k) as f32, (9.0 * k) as f32, (2.0 * k) as f32, 1.0,
                          0xFFFFFF, 0, 0.0);
                p.fill_a(dx + 5.0, dy + 5.0, 12.0, 12.0, INK, 0.35);
            } else {
                let rows = here.len() as f64;
                let rh = ((bh + 8.0) / rows).min(22.0);
                let top = ay + (bh - rh * rows) / 2.0;
                for (j, g) in here.iter().enumerate() {
                    let ry = top + j as f64 * rh;
                    let on = *g == sel;
                    p.fill_a(ax - 8.0, ry, bw + 16.0, rh - 2.0, if on { lime() } else { 0x0C1016 }, if on { 1.0 } else { 0.8 });
                    p.text(ax - 8.0, ry, bw + 16.0, rh - 2.0, &SPLIT_NAMES[*g], Face::Bold, 10.5, if on { INK } else { TEXT }, CENTRE);
                }
            }
        } else if st.place == i {
            p.fill_a(ax, ay, bw, bh, 0x0C1016, 0.75);
            p.fill(ax, ay, 3.0, bh, lime());
            p.text(ax + 10.0, ay + 4.0, 70.0, 22.0, "144", Face::Mono, 18.0, 0x7EE787, LEFT);
            p.fill(ax + 10.0, ay + 30.0, 66.0, 4.0, 0x4FC3F7);
            p.fill(ax + 10.0, ay + 38.0, 48.0, 4.0, 0xFF8A80);
            p.fill(ax + 10.0, ay + 46.0, 30.0, 4.0, 0xCE93D8);
        } else {
            let (dx, dy) = (ax + bw / 2.0 - 11.0, ay + bh / 2.0 - 11.0);
            let k = p.k;
            p.cv.ring(((dx + 11.0) * k) as f32, ((dy + 11.0) * k) as f32, (9.0 * k) as f32, (2.0 * k) as f32, 1.0,
                      0xFFFFFF, 0, 0.0);
            p.fill_a(dx + 5.0, dy + 5.0, 12.0, 12.0, INK, 0.35);
        }
        p.hit(ax, ay, bw, bh, Act::Place(i));
    }
    let k = p.k as f32;
    let cx = mx + mw / 2.0;
    let stand = [((cx - 36.0) as f32 * k, (my + mh + 10.0) as f32 * k), ((cx + 36.0) as f32 * k, (my + mh + 10.0) as f32 * k),
                 ((cx + 60.0) as f32 * k, (my + mh + 44.0) as f32 * k), ((cx - 60.0) as f32 * k, (my + mh + 44.0) as f32 * k)];
    p.cv.fill_poly(&stand, 0x1A2028, 1.0);
    let label = format!("MAIN SCREEN \u{b7} {:.0} \u{d7} {:.0}", sw * unsafe { GetDpiForSystem() } as f64 / 96.0,
                        sh * unsafe { GetDpiForSystem() } as f64 / 96.0);
    let lw2 = p.width(&label, Face::Bold, 13.0) + 28.0;
    p.text(cx - lw2 / 2.0 - 80.0, my + mh + 58.0, 70.0, 34.0, "SCREEN", Face::Semi, 13.0, MUTED, RIGHT);
    p.fill(cx - lw2 / 2.0, my + mh + 58.0, lw2, 34.0, lime());
    p.text(cx - lw2 / 2.0, my + mh + 58.0, lw2, 34.0, &label, Face::Bold, 13.0, INK, CENTRE);
    let hint = if st.split {
        format!("Split: pick a section on the right, then click a spot on the screen to move {} there.",
                SPLIT_NAMES[SPLIT_SEL.load(std::sync::atomic::Ordering::Relaxed)])
    } else {
        "Click a spot on the screen, or a button on the right, to move the overlay there.".to_string()
    };
    p.text(32.0, my + mh + 100.0, 1012.0, 20.0, &hint, Face::Medium, 13.0, MUTED, CENTRE);

    // controls
    let x = 1068.0;
    let w = 500.0;
    let mut y = 116.0;
    let ch = if st.split { 306.0 } else { 216.0 };
    p.fill(x, y, w, ch, CARD);
    p.border(x, y, w, ch, LINE);
    p.heading(x + 16.0, y + 12.0, "POSITION");
    let hw = (w - 36.0) / 2.0;
    p.button(x + 16.0, y + 38.0, hw, 32.0, "ONE PANEL", !st.split, 12.5, Act::Split(false));
    p.button(x + 20.0 + hw, y + 38.0, hw, 32.0, "SPLIT", st.split, 12.5, Act::Split(true));
    if !st.split {
        let bw = (w - 32.0 - 12.0) / 3.0;
        for i in 0..9 {
            let (c, r) = ((i % 3) as f64, (i / 3) as f64);
            p.button(x + 16.0 + c * (bw + 6.0), y + 80.0 + r * 44.0, bw, 38.0, &PLACES[i as usize].to_uppercase(),
                     st.place == i, 12.0, Act::Place(i));
        }
    } else {
        // each section: where it goes and its style
        let sel = SPLIT_SEL.load(std::sync::atomic::Ordering::Relaxed);
        p.text(x + 16.0, y + 76.0, 120.0, 22.0, "SECTION", Face::Semi, 10.5, FAINT, LEFT);
        p.text(x + 150.0, y + 76.0, 200.0, 22.0, "WHERE", Face::Semi, 10.5, FAINT, LEFT);
        p.text(x + 356.0, y + 76.0, 130.0, 22.0, "STYLE", Face::Semi, 10.5, FAINT, LEFT);
        for g in 0..6usize {
            let ry = y + 98.0 + g as f64 * 34.0;
            let on = g == sel;
            if on {
                p.fill(x + 8.0, ry, w - 16.0, 32.0, 0x121A23);
                p.fill(x + 8.0, ry, 3.0, 32.0, lime());
            }
            p.text(x + 16.0, ry, 130.0, 32.0, SPLIT_NAMES[g], Face::Bold, 13.0, if on { lime() } else { TEXT }, LEFT);
            p.hit(x + 8.0, ry, 136.0, 32.0, Act::SplitSel(g));
            let spot = st.split_at[g];
            p.button(x + 150.0, ry + 4.0, 26.0, 24.0, "<", false, 12.0, Act::SplitPlace(g, (spot + 8) % 9));
            p.text(x + 178.0, ry, 146.0, 32.0, &PLACES[spot as usize].to_uppercase(), Face::Semi, 12.0, TEXT, CENTRE);
            p.button(x + 326.0, ry + 4.0, 26.0, 24.0, ">", false, 12.0, Act::SplitPlace(g, (spot + 1) % 9));
            let sty = st.style_of(g);
            let n = STYLES.len() as i32;
            p.button(x + 360.0, ry + 4.0, 26.0, 24.0, "<", false, 12.0, Act::SplitStyle(g, (sty + n - 1) % n));
            let name = format!("{} {}", (b'A' + sty as u8) as char, STYLES[sty as usize].to_uppercase());
            p.text(x + 388.0, ry, 82.0, 32.0, &name, Face::Semi, 10.5, TEXT, CENTRE);
            p.button(x + w - 34.0, ry + 4.0, 26.0, 24.0, ">", false, 12.0, Act::SplitStyle(g, (sty + 1) % n));
        }
    }
    y += ch + 12.0;
    p.fill(x, y, w, 66.0, CARD);
    p.border(x, y, w, 66.0, LINE);
    p.heading(x + 16.0, y + 12.0, "DISTANCE FROM THE EDGE");
    p.text(x + w - 116.0, y + 10.0, 100.0, 20.0, &format!("{} px", st.gap), Face::Mono, 12.0, lime(), RIGHT);
    p.slider(x + 16.0, y + 44.0, w - 32.0, st.gap.min(300), 0, 300, Slider::Gap);
    y += 78.0;
    p.fill(x, y, w, 58.0, CARD);
    p.border(x, y, w, 58.0, LINE);
    p.heading(x + 16.0, y + 10.0, "FINE NUDGE");
    p.text(x + 16.0, y + 28.0, 200.0, 18.0, "A few pixels at a time", Face::Medium, 12.0, FAINT, LEFT);
    let arrows: [(&str, i32, i32, f64); 4] = [("L", -2, 0, 250.0), ("R", 2, 0, 290.0), ("U", 0, -2, 410.0), ("D", 0, 2, 450.0)];
    p.text(x + 200.0, y, 46.0, 58.0, &format!("X {:+}", st.nudge_x), Face::Mono, 13.0, TEXT, RIGHT);
    p.text(x + 330.0, y, 76.0, 58.0, &format!("Y {:+}", st.nudge_y), Face::Mono, 13.0, TEXT, RIGHT);
    for (d, dx, dy, ax) in arrows {
        p.border(x + ax, y + 12.0, 34.0, 34.0, LINE2);
        let (cx2, cy2) = (x + ax + 17.0, y + 29.0);
        let tri: Vec<(f64, f64)> = match d {
            "L" => vec![(cx2 + 5.0, cy2 - 7.0), (cx2 - 6.0, cy2), (cx2 + 5.0, cy2 + 7.0)],
            "R" => vec![(cx2 - 5.0, cy2 - 7.0), (cx2 + 6.0, cy2), (cx2 - 5.0, cy2 + 7.0)],
            "U" => vec![(cx2 - 7.0, cy2 + 5.0), (cx2, cy2 - 6.0), (cx2 + 7.0, cy2 + 5.0)],
            _ => vec![(cx2 - 7.0, cy2 - 5.0), (cx2, cy2 + 6.0), (cx2 + 7.0, cy2 - 5.0)],
        };
        let k = p.k;
        let t: Vec<(f32, f32)> = tri.iter().map(|(a, b)| ((a * k) as f32, (b * k) as f32)).collect();
        p.cv.fill_poly(&t, TEXT, 1.0);
        p.hit(x + ax, y + 12.0, 34.0, 34.0, Act::Nudge(dx, dy));
    }
    y += 70.0;
    p.fill(x, y, w, 82.0, CARD);
    p.border(x, y, w, 82.0, LINE);
    p.heading(x + 16.0, y + 12.0, "DIRECTION");
    let hw = (w - 36.0) / 2.0;
    p.button(x + 16.0, y + 38.0, hw, 34.0, "VERTICAL", !st.horizontal, 13.0, Act::Horizontal(false));
    p.button(x + 20.0 + hw, y + 38.0, hw, 34.0, "HORIZONTAL", st.horizontal, 13.0, Act::Horizontal(true));
    y += 94.0;
    p.fill(x, y, w, 150.0, CARD);
    p.border(x, y, w, 150.0, LINE);
    p.heading(x + 16.0, y + 12.0, "WHEN TO SHOW IT");
    p.tick(x + 16.0, y + 40.0, 16.0, st.overlay);
    p.text(x + 42.0, y + 32.0, 300.0, 32.0, "Overlay on", Face::Semi, 14.0, TEXT, LEFT);
    p.hit(x + 10.0, y + 32.0, 300.0, 32.0, Act::Overlay);
    p.tick(x + 16.0, y + 74.0, 16.0, st.only_in_game);
    p.text(x + 42.0, y + 66.0, 300.0, 32.0, "Only while a game is running", Face::Semi, 14.0, TEXT, LEFT);
    p.hit(x + 10.0, y + 66.0, 300.0, 32.0, Act::OnlyInGame);
    p.text(x + 16.0, y + 104.0, 200.0, 34.0, "Show / hide key", Face::Semi, 14.0, TEXT, LEFT);
    let hk = if *ed == Editing::Hotkey { "press keys\u{2026}".to_string() } else { hotkey_text(st.hotkey) };
    p.fill(x + w - 216.0, y + 106.0, 200.0, 30.0, BG);
    p.border(x + w - 216.0, y + 106.0, 200.0, 30.0, if *ed == Editing::Hotkey { lime() } else { LINE2 });
    p.text(x + w - 206.0, y + 106.0, 180.0, 30.0, &hk, Face::Mono, 13.0, lime(), LEFT);
    p.hit(x + w - 216.0, y + 106.0, 200.0, 30.0, Act::EditHotkey);
}

fn hotkey_text(h: (u32, u32)) -> String {
    if h.1 == 0 {
        return "none".into();
    }
    let mut parts = Vec::new();
    if h.0 & 0x0002 != 0 {
        parts.push("Ctrl".to_string());
    }
    if h.0 & 0x0004 != 0 {
        parts.push("Shift".to_string());
    }
    if h.0 & 0x0001 != 0 {
        parts.push("Alt".to_string());
    }
    if h.0 & 0x0008 != 0 {
        parts.push("Win".to_string());
    }
    let k = match h.1 {
        0x30..=0x39 | 0x41..=0x5A => ((h.1 as u8) as char).to_string(),
        0x70..=0x87 => format!("F{}", h.1 - 0x6F),
        0x20 => "Space".into(),
        0x2D => "Insert".into(),
        0x24 => "Home".into(),
        0x23 => "End".into(),
        0x21 => "PgUp".into(),
        0x22 => "PgDn".into(),
        v => format!("Key {v}"),
    };
    parts.push(k);
    parts.join(" + ")
}

fn tab_alerts(p: &mut P, st: &Settings, ed: &Editing) {
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let r = crate::readings().lock().unwrap().clone();
    let (fs, _, _) = crate::frames::current(0.0);
    let np = now_playing(st);
    p.text(32.0, 112.0, 1000.0, 20.0, "Every sensor is watched all the time, even when it isn't on the overlay. Click a limit to change it.",
           Face::Medium, 13.0, MUTED, LEFT);
    let (gpu, cpu, ssd, _) = names3();
    let titles = [format!("FRAME{}", if np.game.is_empty() { String::new() } else { format!(" \u{b7} {}", np.game) }),
                  format!("GPU \u{b7} {gpu}"), format!("CPU \u{b7} {cpu}"), "SYSTEM".to_string(), "COOLING".to_string(),
                  format!("SSD \u{b7} {ssd}")];
    let colw = (1012.0 - 16.0) / 2.0;
    let right = 32.0 + colw + 16.0;
    let layout: [(usize, f64, Vec<usize>); 6] = [
        (0, 32.0, vec![0]), (1, 32.0, vec![1]), (2, right, vec![2]), (3, right, vec![3]), (4, right, vec![4]), (5, right, vec![5]),
    ];
    let mut ys = [144.0, 144.0];
    for (ti, x, groups) in layout.iter() {
        let col = if *x > 40.0 { 1 } else { 0 };
        let mut y = ys[col];
        p.text(*x, y, colw, 18.0, &titles[*ti], Face::Bold, 12.0, TEXT, LEFT);
        y += 22.0;
        let rows: Vec<usize> = (0..ALERTS.len()).filter(|&i| groups.contains(&ALERTS[i].group)).collect();
        let th = 30.0 + rows.len() as f64 * 34.0;
        p.fill(*x, y, colw, th, CARD);
        let cols = [0.0, 0.12, 0.52, 0.68, 0.84];
        for (ci, l) in ["ON", "ALERT", "WARN", "CRIT", "NOW"].iter().enumerate() {
            p.text(x + 10.0 + colw * cols[ci], y, 100.0, 30.0, l, Face::Semi, 11.0, FAINT, LEFT);
        }
        p.fill(*x, y + 29.0, colw, 1.0, LINE);
        let mut ry = y + 30.0;
        for &i in &rows {
            let a = &ALERTS[i];
            let l = &st.limits[i];
            let (w, c) = alerts::limits(i, st, &hw);
            // switch
            if l.on {
                p.fill(x + 10.0, ry + 9.0, 30.0, 16.0, lime());
            } else {
                p.border(x + 10.0, ry + 9.0, 30.0, 16.0, LINE2);
            }
            p.hit(x + 4.0, ry, 44.0, 34.0, Act::AlertOn(i));
            let mi = METRICS.iter().position(|m| m.key == match a.key { "spike" => "ft", "pin16" => "pin16v", k => k });
            let hidden = mi.map_or(false, |m| !st.on[m]);
            let nm_col = if l.on { TEXT } else { FAINT };
            p.text(x + 10.0 + colw * 0.12, ry, colw * 0.4, 34.0, a.name, Face::Semi, 13.0, nm_col, LEFT);
            if hidden {
                let nw = p.width(a.name, Face::Semi, 13.0);
                let tx = x + 10.0 + colw * 0.12 + nw + 8.0;
                p.border(tx, ry + 10.0, 52.0, 15.0, LINE2);
                p.text(tx, ry + 10.0, 52.0, 15.0, "HIDDEN", Face::Semi, 10.0, MUTED, CENTRE);
            }
            let fmt = |v: f64, spike_warn: bool| -> String {
                if v <= 0.0 {
                    "--".into()
                } else if spike_warn {
                    format!("{v:.0}\u{d7} avg")
                } else {
                    format!("{v:.0}{}", a.unit.trim())
                }
            };
            for (crit, val, cx) in [(false, w, 0.52), (true, c, 0.68)] {
                let editing = matches!(ed, Editing::Limit(ei, ec, _) if *ei == i && *ec == crit);
                let txt = match ed {
                    Editing::Limit(ei, ec, t) if *ei == i && *ec == crit => format!("{t}|"),
                    _ => fmt(val, a.key == "spike" && !crit),
                };
                let cl = if !l.on { FAINT } else if crit { RED } else { AMBER };
                let bx = x + 6.0 + colw * cx;
                if editing {
                    p.border(bx, ry + 5.0, colw * 0.15, 24.0, lime());
                }
                p.text(bx + 4.0, ry, colw * 0.15, 34.0, &txt, Face::Mono, 13.0, cl, LEFT);
                if !(a.key == "ssd_act" && crit) {
                    p.hit(bx, ry, colw * 0.15, 34.0, Act::EditLimit(i, crit));
                }
            }
            let now = alerts::value(a.key, &r, fs.as_ref()).map(|(_, t)| t).unwrap_or("--".into());
            p.text(x + 10.0 + colw * 0.84, ry, colw * 0.15, 34.0, &now, Face::Mono, 13.0, 0x7EE787, LEFT);
            p.fill(*x, ry + 33.0, colw, 1.0, LINE3);
            ry += 34.0;
        }
        ys[col] = y + th + 12.0;
    }
    p.text(32.0 + colw + 16.0, ys[1], colw, 18.0, "SSD limits come from the drive itself. Every limit can be changed.",
           Face::Medium, 12.0, FAINT, LEFT);

    // how you're warned
    let x = 1068.0;
    let w = 500.0;
    p.fill(x, 112.0, w, 176.0, CARD);
    p.border(x, 112.0, w, 176.0, LINE);
    p.heading(x + 16.0, 124.0, "HOW YOU'RE WARNED");
    let ways = [("Pop-up on the overlay", "even for hidden sensors", st.notify_popup),
                ("Windows notification", "when the overlay is off too", st.notify_windows),
                ("Number turns amber / red", "for sensors on the overlay", st.notify_colour),
                ("Sound", "a short beep", st.notify_sound)];
    for (i, (l, n, on)) in ways.iter().enumerate() {
        let y = 148.0 + i as f64 * 34.0;
        p.tick(x + 16.0, y + 9.0, 16.0, *on);
        p.text(x + 42.0, y, 220.0, 34.0, l, Face::Semi, 14.0, TEXT, LEFT);
        p.text(x + 250.0, y, 236.0, 34.0, n, Face::Medium, 12.0, FAINT, RIGHT);
        p.hit(x + 10.0, y, w - 20.0, 34.0, Act::Notify(i as u8));
    }
    p.heading(x, 304.0, "PREVIEW");
    p.scene(x, 328.0, w, 600.0);
    p.fill_a(x + 14.0, 342.0, 200.0, 52.0, 0x0C1016, 0.62);
    p.fill(x + 14.0, 342.0, 3.0, 52.0, lime());
    p.text(x + 26.0, 342.0, 80.0, 52.0, "144", Face::Mono, 28.0, 0x7EE787, LEFT);
    p.text(x + 96.0, 342.0, 60.0, 52.0, "FPS", Face::Semi, 11.0, 0xB4BCC6, LEFT);
    let pops = [(AMBER, 0x2A2008, "WARNING \u{b7} NOT ON YOUR OVERLAY", "SSD temp", "91\u{b0}C"),
                (RED, 0x300A0A, "CRITICAL", "GPU hotspot", "106\u{b0}C")];
    for (i, (c, bg, cap, t, v)) in pops.iter().enumerate() {
        let y = 400.0 + i as f64 * 62.0;
        p.fill_a(x + 14.0, y, 260.0, 56.0, *bg, 0.92);
        p.fill(x + 14.0, y, 3.0, 56.0, *c);
        p.text(x + 26.0, y + 6.0, 240.0, 16.0, cap, Face::Bold, 10.0, *c, LEFT);
        p.text(x + 26.0, y + 24.0, 160.0, 24.0, t, Face::Bold, 15.0, TEXT, LEFT);
        p.text(x + 176.0, y + 24.0, 90.0, 24.0, v, Face::Mono, 15.0, *c, LEFT);
    }
    let by = 928.0;
    p.fill(x + w - 284.0, by - 104.0, 270.0, 90.0, 0x202020);
    p.border(x + w - 284.0, by - 104.0, 270.0, 90.0, 0x3A3A3A);
    p.text(x + w - 270.0, by - 98.0, 240.0, 18.0, APP, Face::Medium, 11.0, 0xC5C5C5, LEFT);
    p.text(x + w - 270.0, by - 78.0, 250.0, 22.0, "SSD temp is high: 91\u{b0}C", Face::Bold, 14.0, TEXT, LEFT);
    p.text(x + w - 270.0, by - 56.0, 250.0, 18.0, "Warning at 90\u{b0}C.", Face::Medium, 12.0, 0xC5C5C5, LEFT);
}

fn tab_sources(p: &mut P, st: &Settings, ed: &Editing) {
    let fd = crate::sensors::found().lock().unwrap().clone();
    let np = now_playing(st);
    let (pm_status, pm_ok) = {
        let s = crate::frames::shared().lock().unwrap().status.clone();
        let ok = s.starts_with("Waiting") || !np.exe.is_empty();
        (if ok { "RUNNING" } else if s.is_empty() { "STARTING" } else { "NOT RUNNING" }, ok)
    };
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let (gpu, _, ssd, _) = names3();
    let cards: Vec<(String, &str, String, String, u8)> = vec![
        ("PresentMon".into(), pm_status, "FPS, frame time, lows, latency, frame generation".into(),
         if np.exe.is_empty() { crate::frames::shared().lock().unwrap().status.clone() } else { format!("Frames arriving from {}", np.exe) },
         if pm_ok { 0 } else { 1 }),
        ("NVIDIA driver".into(), if fd.nvml { "CONNECTED" } else { "NOT FOUND" },
         format!("{} VRAM size; backup for the rest", gpu), "nvml.dll, part of the driver".into(), if fd.nvml { 0 } else { 1 }),
        ("HWiNFO64".into(), if fd.hwinfo { "RUNNING" } else { "NOT RUNNING" }, "The default: temps, power, clocks, load, fans".into(),
         "Needs Shared Memory Support on".into(), if fd.hwinfo { 0 } else { 1 }),
        ("GPU-Z".into(), if fd.gpuz { "RUNNING" } else { "NOT RUNNING" }, "Backup for GPU readings and CPU temp".into(),
         "Optional: start it to use it".into(), if fd.gpuz { 0 } else { 1 }),
        ("MSI Afterburner".into(), if fd.afterburner { "RUNNING" } else { "NOT RUNNING" }, "Backup for temperatures and CPU power".into(),
         "Optional: start it to use it".into(), if fd.afterburner { 0 } else { 1 }),
        ("Windows".into(), "ALWAYS", "CPU utilisation, RAM, SSD read and write".into(), "Built in".into(), 2),
        (ssd, if fd.drive { "ALWAYS" } else { "NOT READABLE" },
         match (hw.ssd_warn, hw.ssd_crit) {
             (Some(w), Some(c)) => format!("SSD temperature and the drive's limits ({w:.0} / {c:.0}\u{b0}C)"),
             _ => "SSD temperature".into(),
         }, "Asked directly, read only".into(), if fd.drive { 2 } else { 1 }),
        (if np.game.is_empty() { "No game".into() } else { np.game.clone() }, if np.game.is_empty() { "WAITING" } else { "IN FRONT" },
         "Game name from its window title".into(), np.exe.clone(), if np.game.is_empty() { 1 } else { 0 }),
    ];
    let cw = (1536.0 - 30.0) / 4.0;
    for (i, (name, state, gives, note, kind)) in cards.iter().enumerate() {
        let (c, r) = ((i % 4) as f64, (i / 4) as f64);
        let (x, y) = (32.0 + c * (cw + 10.0), 116.0 + r * 118.0);
        p.fill(x, y, cw, 108.0, if *kind == 1 { CARD_OFF } else { CARD });
        p.border(x, y, cw, 108.0, if *kind == 0 { LINE2 } else { LINE3 });
        let tw = p.width(state, Face::Bold, 10.0) + 14.0;
        p.text(x + 16.0, y + 12.0, cw - tw - 40.0, 24.0, name, Face::Bold, 16.0, TEXT, LEFT);
        match kind {
            0 => {
                p.fill(x + cw - 16.0 - tw, y + 16.0, tw, 18.0, lime());
                p.text(x + cw - 16.0 - tw, y + 16.0, tw, 18.0, state, Face::Bold, 10.0, INK, CENTRE);
            }
            1 => {
                p.border(x + cw - 16.0 - tw, y + 16.0, tw, 18.0, LINE2);
                p.text(x + cw - 16.0 - tw, y + 16.0, tw, 18.0, state, Face::Bold, 10.0, MUTED, CENTRE);
            }
            _ => {
                p.fill(x + cw - 16.0 - tw, y + 16.0, tw, 18.0, LINE);
                p.text(x + cw - 16.0 - tw, y + 16.0, tw, 18.0, state, Face::Bold, 10.0, TEXT, CENTRE);
            }
        }
        p.text(x + 16.0, y + 42.0, cw - 32.0, 20.0, gives, Face::Medium, 12.0, MUTED, LEFT);
        p.text(x + 16.0, y + 72.0, cw - 32.0, 20.0, note, Face::Medium, 11.0, FAINT, LEFT);
    }

    // where each reading comes from now
    let y = 360.0;
    let rw = 480.0; // the right hand column
    let tw = 1536.0 - 24.0 - rw;
    p.heading(32.0, y, "WHERE EACH READING COMES FROM RIGHT NOW \u{b7} checked every 10 s");
    p.button(32.0 + tw - 150.0, y - 8.0, 150.0, 30.0, "OPEN DEBUG LOG", false, 12.0, Act::OpenLog);
    let ty = y + 26.0;
    let src_name = |k: &str| match k {
        "hwinfo" => "HWiNFO64",
        "nvidia" => "NVIDIA driver",
        "gpuz" => "GPU-Z",
        _ => "Afterburner",
    };
    let rows: [(&str, &str, &[&str]); 13] = [
        ("FPS, frame time, lows, frame generation", "fps", &[]),
        ("GPU busy, CPU busy, bottleneck, session", "gpu_busy", &[]),
        ("Latency", "lat", &[]),
        ("GPU utilisation, core temp, VRAM, power", "gpu", &["hwinfo", "nvidia", "gpuz"]),
        ("GPU hotspot, memory temp", "gpu_hot", &["hwinfo", "gpuz", "afterburner"]),
        ("CPU temp", "cpu_t", &["hwinfo", "gpuz", "afterburner"]),
        ("CPU power", "cpu_pwr", &["hwinfo", "afterburner"]),
        ("GPU clocks and fan", "gpu_clk", &["hwinfo", "nvidia"]),
        ("16-pin voltage", "pin16v", &["hwinfo"]),
        ("CPU clock; pump and fans", "pump", &["hwinfo"]),
        ("Busiest thread, free space, clock", "cpu_max", &[]),
        ("CPU utilisation, RAM", "cpu", &[]),
        ("SSD temp, read, write, busy", "ssd_r", &[]),
    ];
    p.fill(32.0, ty, tw, 30.0 + rows.len() as f64 * 34.0, CARD);
    for (l, f) in [("READING", 0.0), ("USING NOW", 0.38), ("IF THAT STOPS", 0.64)] {
        p.text(46.0 + tw * f, ty, 200.0, 30.0, l, Face::Semi, 11.0, FAINT, LEFT);
    }
    p.fill(32.0, ty + 29.0, tw, 1.0, LINE);
    for (i, (name, key, can)) in rows.iter().enumerate() {
        let ry = ty + 30.0 + i as f64 * 34.0;
        p.text(46.0, ry, tw * 0.38 - 20.0, 34.0, name, Face::Semi, 14.0, TEXT, LEFT);
        let src = source_of(key);
        let ok = !src.starts_with("needs") && src != "not available";
        p.text(46.0 + tw * 0.38, ry, tw * 0.26 - 10.0, 34.0, &src, Face::Semi, 14.0, if ok { lime() } else { AMBER }, LEFT);
        // what takes over: the other sources that have it, in your order
        let backup = if can.is_empty() {
            if ["fps", "gpu_busy", "lat"].contains(key) { "nothing else can".to_string() } else { "always available".to_string() }
        } else {
            let others: Vec<&str> = st.src_order.iter().filter(|o| can.contains(&o.as_str()))
                .map(|o| src_name(o)).filter(|n| *n != src.as_str()).collect();
            if others.is_empty() { "nothing else".to_string() } else { others.join(", then ") }
        };
        p.text(46.0 + tw * 0.64, ry, tw * 0.36 - 20.0, 34.0, &backup, Face::Medium, 13.0, MUTED, LEFT);
        if i + 1 < rows.len() {
            p.fill(32.0, ry + 33.0, tw, 1.0, LINE3);
        }
    }
    let by = ty + 30.0 + rows.len() as f64 * 34.0 + 14.0;
    p.fill(32.0, by, 3.0, 40.0, lime());
    p.text(46.0, by, tw - 20.0, 20.0, "SAFE WITH ANTI-CHEAT: never opens the game or reads its memory, injects nothing,",
           Face::Semi, 12.0, TEXT, LEFT);
    p.text(46.0, by + 20.0, tw - 20.0, 20.0, "installs no drivers. Ignoring an app only compares the names PresentMon already reports.",
           Face::Medium, 12.0, MUTED, LEFT);

    // the source order
    let sx = 32.0 + tw + 24.0;
    let oy = y - 8.0;
    let oh = 52.0 + 4.0 * 34.0 + 8.0;
    p.card(sx, oy, rw, oh, CARD, LINE);
    p.heading(sx + 16.0, oy + 10.0, "SOURCE ORDER");
    p.text(sx + 16.0, oy + 28.0, rw - 32.0, 18.0, "Each reading comes from the first one that has it",
           Face::Medium, 11.0, MUTED, LEFT);
    for (i, o) in st.src_order.iter().enumerate() {
        let ry = oy + 52.0 + i as f64 * 34.0;
        p.fill(sx + 1.0, ry, rw - 2.0, 1.0, LINE3);
        p.text(sx + 16.0, ry, 20.0, 34.0, &format!("{}", i + 1), Face::Mono, 13.0, FAINT, LEFT);
        p.text(sx + 40.0, ry, 200.0, 34.0, src_name(o), Face::Bold, 14.0, TEXT, LEFT);
        if i == 0 {
            let tx = sx + 40.0 + p.width(src_name(o), Face::Bold, 14.0) + 10.0;
            p.fill(tx, ry + 9.0, 58.0, 16.0, lime());
            p.text(tx, ry + 9.0, 58.0, 16.0, "FIRST", Face::Bold, 10.0, INK, CENTRE);
        }
        let running = match o.as_str() {
            "hwinfo" => fd.hwinfo,
            "nvidia" => fd.nvml,
            "gpuz" => fd.gpuz,
            _ => fd.afterburner,
        };
        p.text(sx + rw - 200.0, ry, 110.0, 34.0, if running { "running" } else { "not running" }, Face::Semi, 11.0,
               if running { 0x7EE787 } else { FAINT }, RIGHT);
        p.button(sx + rw - 80.0, ry + 4.0, 28.0, 26.0, "\u{25B2}", false, 10.0, Act::SrcMove(i, -1));
        p.button(sx + rw - 46.0, ry + 4.0, 28.0, 26.0, "\u{25BC}", false, 10.0, Act::SrcMove(i, 1));
    }

    // apps that never count as the game
    let iy = oy + oh + 12.0;
    let ih = 928.0 - iy;
    p.card(sx, iy, rw, ih, CARD, LINE);
    p.heading(sx + 16.0, iy + 10.0, "APPS THAT NEVER COUNT AS THE GAME");
    p.text(sx + 16.0, iy + 28.0, rw - 32.0, 18.0, "Click one to take it off. Chrome over the game keeps the game.",
           Face::Medium, 11.0, MUTED, LEFT);
    let mut cx = sx + 16.0;
    let mut cy = iy + 54.0;
    for e in &st.ignore {
        let w = p.width(e, Face::Medium, 12.0) + 34.0;
        if cx + w > sx + rw - 16.0 {
            cx = sx + 16.0;
            cy += 30.0;
        }
        p.fill(cx, cy, w, 24.0, 0x161D26);
        p.border(cx, cy, w, 24.0, LINE);
        p.text(cx + 8.0, cy, w - 26.0, 24.0, e, Face::Medium, 12.0, TEXT, LEFT);
        p.text(cx + w - 20.0, cy, 14.0, 24.0, "\u{d7}", Face::Bold, 13.0, MUTED, CENTRE);
        p.hit(cx, cy, w, 24.0, Act::Unignore(e.clone()));
        cx += w + 6.0;
    }
    let ey = cy + 34.0;
    let editing = if let Editing::Ignore(t) = ed { Some(t.clone()) } else { None };
    p.fill(sx + 16.0, ey, rw - 110.0, 30.0, 0x0A0D11);
    p.border(sx + 16.0, ey, rw - 110.0, 30.0, if editing.is_some() { lime() } else { LINE2 });
    match &editing {
        Some(t) => p.text(sx + 26.0, ey, rw - 130.0, 30.0, &format!("{t}_"), Face::Mono, 13.0, TEXT, LEFT),
        None => p.text(sx + 26.0, ey, rw - 130.0, 30.0, "click and type an app, e.g. vlc.exe", Face::Medium, 12.0, FAINT, LEFT),
    }
    p.hit(sx + 16.0, ey, rw - 110.0, 30.0, Act::EditIgnore);
    p.button(sx + rw - 86.0, ey, 70.0, 30.0, "ADD", true, 12.0, Act::AddIgnore);
    let ly = ey + 44.0;
    p.fill(sx + 1.0, ly, rw - 2.0, 1.0, LINE);
    p.heading(sx + 16.0, ly + 8.0, "APPS DRAWING FRAMES RIGHT NOW");
    let game_exe = np.exe.to_ascii_lowercase();
    let apps = crate::frames::active_apps();
    if apps.is_empty() {
        p.text(sx + 16.0, ly + 30.0, rw - 32.0, 30.0, "None yet", Face::Medium, 12.0, FAINT, LEFT);
    }
    for (i, (exe, fps)) in apps.iter().enumerate() {
        let ry = ly + 30.0 + i as f64 * 32.0;
        if ry + 32.0 > iy + ih - 4.0 {
            break;
        }
        p.text(sx + 16.0, ry, rw - 210.0, 32.0, exe, Face::Mono, 13.0, TEXT, LEFT);
        p.text(sx + rw - 200.0, ry, 80.0, 32.0, &format!("{fps:.0} FPS"), Face::Mono, 12.0, MUTED, RIGHT);
        let (bx, bw) = (sx + rw - 104.0, 88.0);
        if st.is_ignored(exe) {
            p.fill(bx, ry + 5.0, bw, 22.0, 0x3A1E1E);
            p.text(bx, ry + 5.0, bw, 22.0, "IGNORED", Face::Bold, 10.0, 0xFF8A80, CENTRE);
            p.hit(bx, ry + 5.0, bw, 22.0, Act::Unignore(exe.to_ascii_lowercase()));
        } else if exe.to_ascii_lowercase() == game_exe {
            p.fill(bx, ry + 5.0, bw, 22.0, lime());
            p.text(bx, ry + 5.0, bw, 22.0, "THE GAME", Face::Bold, 10.0, INK, CENTRE);
        } else {
            p.button(bx, ry + 5.0, bw, 22.0, "IGNORE", false, 10.0, Act::IgnoreApp(exe.clone()));
        }
    }
    let _ = GROUPS;
}

// ---- the window ------------------------------------------------------------------

fn render(ui: &mut Ui) {
    let st = settings::get();
    let (w, h) = ((1600.0 * ui.k).round() as i32, (960.0 * ui.k).round() as i32);
    let mut cv = match ui.cv.take() {
        Some(c) if c.w == w && c.h == h => c,
        _ => Canvas::new(w, h),
    };
    cv.clear(BG);
    ui.hits.clear();
    {
        let mut p = P { cv: &mut cv, k: ui.k, hits: &mut ui.hits };
        header(&mut p, ui.tab);
        match ui.tab {
            0 => tab_sensors(&mut p, &st, &ui.edit),
            1 => tab_look(&mut p, &st),
            2 => tab_place(&mut p, &st, &ui.edit),
            3 => tab_alerts(&mut p, &st, &ui.edit),
            4 => tab_sources(&mut p, &st, &ui.edit),
            _ => tab_history(&mut p),
        }
        p.text(32.0, 936.0, 600.0, 18.0, &format!("{APP} {VERSION} \u{b7} closing this window keeps the overlay running (tray icon by the clock)"),
               Face::Medium, 11.0, FAINT, LEFT);
    }
    ui.cv = Some(cv);
}

fn redraw() {
    let h = UI.with(|u| {
        // busy (called from inside itself): Windows repaints later instead
        let Ok(mut ui) = u.try_borrow_mut() else { return null_mut() };
        if ui.hwnd.is_null() || unsafe { IsWindowVisible(ui.hwnd) } == 0 {
            return null_mut();
        }
        render(&mut ui);
        ui.hwnd
    });
    if !h.is_null() {
        unsafe { InvalidateRect(h, null(), 0) };
    }
}

fn commit_edit(ui: &mut Ui) {
    match std::mem::replace(&mut ui.edit, Editing::None) {
        Editing::Limit(i, crit, t) => {
            if let Ok(v) = t.trim().replace(',', ".").parse::<f64>() {
                settings::update(|s| if crit { s.limits[i].crit = v } else { s.limits[i].warn = v });
            }
        }
        Editing::Ignore(t) => {
            let mut e = t.trim().to_ascii_lowercase();
            if !e.is_empty() {
                if !e.ends_with(".exe") {
                    e += ".exe";
                }
                settings::update(|s| {
                    if !s.ignore.contains(&e) {
                        s.ignore.push(e.clone());
                    }
                });
            }
        }
        Editing::Name(exe, t) => {
            settings::update(|s| {
                if t.trim().is_empty() {
                    s.game_names.remove(&exe);
                } else {
                    s.game_names.insert(exe.clone(), t.trim().to_string());
                }
            });
        }
        _ => {}
    }
}

fn slide(which: Slider, x0: i32, x1: i32, mx: i32) {
    let f = ((mx - x0) as f64 / (x1 - x0).max(1) as f64).clamp(0.0, 1.0);
    let (lo, hi) = match which {
        Slider::Size => (60, 250),
        Slider::Tint => (0, 100),
        Slider::Gap => (0, 300),
        Slider::FpsSize => (75, 300),
    };
    let v = lo + ((hi - lo) as f64 * f).round() as i32;
    let st = settings::get();
    let cur = match which {
        Slider::Size => st.scale,
        Slider::Tint => st.tint,
        Slider::Gap => st.gap,
        Slider::FpsSize => st.fps_size,
    };
    if v != cur {
        settings::update(|s| match which {
            Slider::Size => s.scale = v,
            Slider::Tint => s.tint = v,
            Slider::Gap => s.gap = v,
            Slider::FpsSize => s.fps_size = v,
        });
    }
}

fn click(mx: i32, my: i32) {
    let act = UI.with(|u| {
        let mut ui = u.borrow_mut();
        let hit = ui.hits.iter().rev().find(|(r, _)| mx >= r.left && mx < r.right && my >= r.top && my < r.bottom)
            .map(|(_, a)| a.clone());
        // a click anywhere else finishes typing
        let keep = matches!((&hit, &ui.edit), (Some(Act::EditLimit(..)), Editing::Limit(..)) | (Some(Act::EditName), Editing::Name(..))
                            | (Some(Act::EditIgnore), Editing::Ignore(..)));
        if ui.edit != Editing::None && !keep {
            commit_edit(&mut ui);
        }
        hit
    });
    let Some(act) = act else {
        redraw();
        return;
    };
    let st = settings::get();
    match act {
        Act::Tab(t) => UI.with(|u| u.borrow_mut().tab = t),
        Act::Metric(i) => settings::update(|s| s.on[i] = !s.on[i]),
        Act::FtNumber => settings::update(|s| s.ft_number = !s.ft_number),
        Act::FtGraph => settings::update(|s| s.ft_graph = !s.ft_graph),
        Act::BarStyle(m) => settings::update(|s| s.bar_style = m),
        Act::Mix(b) => settings::update(|s| s.mix = b),
        Act::StyleAll(v) => settings::update(|s| {
            s.style_all = v;
            s.mix = false;
        }),
        Act::StyleSec(g, v) => settings::update(|s| {
            s.style_sec[g] = v;
            s.mix = true;
        }),
        Act::Bg(v) => settings::update(|s| s.background = v),
        Act::Hud(b) => settings::update(|s| s.hud_colours = b),
        Act::GameName(b) => settings::update(|s| s.game_name = b),
        Act::HwNames(v) => settings::update(|s| s.hw_names = v),
        Act::Names => settings::update(|s| s.names = !s.names),
        Act::Horizontal(b) => settings::update(|s| s.horizontal = b),
        Act::Place(v) => {
            if settings::get().split {
                let g = SPLIT_SEL.load(std::sync::atomic::Ordering::Relaxed);
                settings::update(|s| s.split_at[g] = v);
            } else {
                settings::update(|s| s.place = v);
            }
        }
        Act::Split(b) => settings::update(|s| s.split = b),
        Act::SplitSel(g) => SPLIT_SEL.store(g, std::sync::atomic::Ordering::Relaxed),
        Act::SplitPlace(g, v) => {
            SPLIT_SEL.store(g, std::sync::atomic::Ordering::Relaxed);
            settings::update(|s| s.split_at[g] = v);
        }
        Act::SplitStyle(g, v) => settings::update(|s| {
            // from one style to a style per section: every section starts from the one style
            if !s.mix {
                s.style_sec = [s.style_all; 6];
                s.mix = true;
            }
            s.style_sec[g] = v;
        }),
        Act::Nudge(dx, dy) => settings::update(|s| {
            s.nudge_x += dx;
            s.nudge_y += dy;
        }),
        Act::OnlyInGame => settings::update(|s| s.only_in_game = !s.only_in_game),
        Act::Overlay => settings::update(|s| s.overlay = !s.overlay),
        Act::AlertOn(i) => settings::update(|s| s.limits[i].on = !s.limits[i].on),
        Act::EditLimit(i, crit) => {
            let hw = crate::sensors::hardware().lock().unwrap().clone();
            let (w, c) = alerts::limits(i, &st, &hw);
            let v = if crit { c } else { w };
            UI.with(|u| u.borrow_mut().edit = Editing::Limit(i, crit, if v > 0.0 { format!("{v:.0}") } else { String::new() }));
        }
        Act::Notify(n) => settings::update(|s| match n {
            0 => s.notify_popup = !s.notify_popup,
            1 => s.notify_windows = !s.notify_windows,
            2 => s.notify_colour = !s.notify_colour,
            _ => s.notify_sound = !s.notify_sound,
        }),
        Act::Slide(w, x0, x1) => {
            slide(w, x0, x1, mx);
            let h = UI.with(|u| {
                let mut ui = u.borrow_mut();
                ui.drag = Some(Act::Slide(w, x0, x1));
                ui.hwnd
            });
            unsafe { SetCapture(h) };
        }
        Act::EditName => {
            let np = now_playing(&st);
            let cur = st.game_names.get(&np.exe).cloned().unwrap_or(np.game.clone());
            UI.with(|u| u.borrow_mut().edit = Editing::Name(np.exe.clone(), cur));
        }
        Act::EditHotkey => UI.with(|u| u.borrow_mut().edit = Editing::Hotkey),
        Act::ShowAs(n) => settings::update(|s| {
            // one of each pair stays ticked
            match n {
                2 => s.vram_gb = !s.vram_gb || !s.vram_pct,
                3 => s.vram_pct = !s.vram_pct || !s.vram_gb,
                4 => s.ram_gb = !s.ram_gb || !s.ram_pct,
                5 => s.ram_pct = !s.ram_pct || !s.ram_gb,
                6 => s.clk_fast = !s.clk_fast || !s.clk_avg,
                _ => s.clk_avg = !s.clk_avg || !s.clk_fast,
            }
        }),
        Act::Accent(i) => settings::update(|s| s.accent = i),
        Act::Font(i) => settings::update(|s| s.font = i),
        Act::FpsPos(i) => settings::update(|s| s.fps_pos = i),
        Act::FrameSlot(i) => settings::update(|s| s.frame_slot = i.clamp(0, 5)),
        Act::SrcMove(i, d) => settings::update(|s| {
            let j = i as i32 + d;
            if j >= 0 && (j as usize) < s.src_order.len() {
                s.src_order.swap(i, j as usize);
            }
        }),
        Act::Unignore(e) => settings::update(|s| s.ignore.retain(|x| *x != e)),
        Act::IgnoreApp(e) => settings::update(|s| {
            let e = e.to_ascii_lowercase();
            if !s.ignore.contains(&e) {
                s.ignore.push(e);
            }
        }),
        Act::EditIgnore => UI.with(|u| {
            let mut ui = u.borrow_mut();
            if !matches!(ui.edit, Editing::Ignore(..)) {
                ui.edit = Editing::Ignore(String::new());
            }
        }),
        Act::AddIgnore => {}
        Act::HistGame(k) => {
            let mut v = history::view().lock().unwrap();
            v.game = Some(k);
            v.sess = None;
            v.page = 0;
            v.del = false;
            v.note.clear();
        }
        Act::HistRange(r) => history::view().lock().unwrap().range = r,
        Act::HistOpen(t) => {
            let mut v = history::view().lock().unwrap();
            v.sess = if t == 0 { None } else { Some(t) };
            v.del = false;
            v.note.clear();
        }
        Act::HistPage(d) => {
            let mut v = history::view().lock().unwrap();
            v.page = (v.page as i32 + d).max(0) as usize;
        }
        Act::HistList(d) => {
            let mut v = history::view().lock().unwrap();
            v.list = (v.list as i32 + d * 4).max(0) as usize;
        }
        Act::HistPreset(k, start) => {
            let cur = history::load(&k).iter().find(|s| s.start == start).map(|s| s.preset.clone()).unwrap_or_default();
            let i = history::PRESETS.iter().position(|p| *p == cur).unwrap_or(0);
            history::set_preset(&k, start, history::PRESETS[(i + 1) % history::PRESETS.len()]);
        }
        Act::HistExport => {
            let key = current_hist_key();
            if let Some(k) = key {
                let note = match history::export(&k) {
                    Some(p) => {
                        unsafe {
                            let arg = format!("/select,\"{}\"", p.to_string_lossy());
                            ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("explorer.exe").as_ptr(), wide(&arg).as_ptr(), null(), SW_SHOWNORMAL);
                        }
                        format!("Saved {}", p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default())
                    }
                    None => "Couldn't save the file".into(),
                };
                history::view().lock().unwrap().note = note;
            }
        }
        Act::PatchNotes => settings::update(|s| s.patch_notes = !s.patch_notes),
        Act::OpenUrl(u) => {
            if u.starts_with("https://") || u.starts_with("http://") {
                unsafe {
                    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&u).as_ptr(), null(), null(), SW_SHOWNORMAL);
                }
            }
        }
        Act::HistDelete => {
            let key = current_hist_key();
            let mut v = history::view().lock().unwrap();
            if v.del {
                if let Some(k) = key {
                    history::delete(&k);
                }
                v.del = false;
                v.game = None;
                v.sess = None;
            } else {
                v.del = true;
            }
        }
        Act::OpenLog => unsafe {
            if let Ok(a) = std::env::var("APPDATA") {
                let p = std::path::PathBuf::from(a).join("FrameLens FPS").join("debug.txt");
                ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&p.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL);
            }
        },
    }
    redraw();
}

/// The game the History tab is showing.
fn current_hist_key() -> Option<String> {
    let games = history::games();
    let v = history::view().lock().unwrap().game.clone();
    v.filter(|k| games.iter().any(|g| &g.key == k)).or_else(|| games.first().map(|g| g.key.clone()))
}

fn register_hotkey(h: HWND) {
    let st = settings::get();
    unsafe {
        UnregisterHotKey(h, HOTKEY_ID);
        if st.hotkey.1 != 0 {
            RegisterHotKey(h, HOTKEY_ID, st.hotkey.0 | 0x4000, st.hotkey.1);
        }
    }
}

unsafe fn tray(h: HWND, add: bool) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = h;
    nid.uID = 1;
    if add {
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = LoadIconW(GetModuleHandleW(null()), 1 as *const u16);
        if nid.hIcon.is_null() {
            nid.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        let tip = wide(&format!("{APP} {VERSION}: click for settings"));
        for (i, c) in tip.iter().take(127).enumerate() {
            nid.szTip[i] = *c;
        }
        Shell_NotifyIconW(NIM_ADD, &nid);
    } else {
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

/// A Windows notification from the tray icon (alerts).
static HUD_HWND: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const WM_NOTIFY_NOW: u32 = WM_APP + 9;

fn pending() -> &'static std::sync::Mutex<Vec<(String, String, bool)>> {
    static P: std::sync::OnceLock<std::sync::Mutex<Vec<(String, String, bool)>>> = std::sync::OnceLock::new();
    P.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

/// A Windows notification: queued, then shown from the settings window's
/// own message loop, never in the middle of drawing.
pub fn notify(title: &str, body: &str, critical: bool) {
    let h = HUD_HWND.load(std::sync::atomic::Ordering::Relaxed);
    if h == 0 {
        return;
    }
    pending().lock().unwrap().push((title.to_string(), body.to_string(), critical));
    unsafe { PostMessageW(h as HWND, WM_NOTIFY_NOW, 0, 0) };
}

fn notify_now(h: HWND, title: &str, body: &str, critical: bool) {
    {
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = h;
            nid.uID = 1;
            nid.uFlags = NIF_INFO;
            nid.dwInfoFlags = if critical { NIIF_ERROR } else { NIIF_WARNING };
            for (i, c) in wide(title).iter().take(63).enumerate() {
                nid.szInfoTitle[i] = *c;
            }
            for (i, c) in wide(body).iter().take(255).enumerate() {
                nid.szInfo[i] = *c;
            }
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }
}

unsafe fn show(h: HWND) {
    ShowWindow(h, SW_SHOWNORMAL);
    SetForegroundWindow(h);
    redraw();
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NOTIFY_NOW => {
            let list: Vec<(String, String, bool)> = std::mem::take(&mut *pending().lock().unwrap());
            for (t, b, c) in list {
                notify_now(h, &t, &b, c);
            }
            0
        }
        WM_CREATE => {
            HUD_HWND.store(h as usize, std::sync::atomic::Ordering::Relaxed);
            UI.with(|u| u.borrow_mut().hwnd = h);
            tray(h, true);
            register_hotkey(h);
            SetTimer(h, TIMER_ID, 500, None);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            UI.with(|u| {
                let Ok(mut ui) = u.try_borrow_mut() else { return };
                if ui.cv.is_none() {
                    render(&mut ui);
                }
                if let Some(cv) = &ui.cv {
                    let bi = cv.bitmap_info();
                    SetDIBitsToDevice(dc, 0, 0, cv.w as u32, cv.h as u32, 0, 0, 0, cv.h as u32,
                                      cv.px.as_ptr() as *const _, &bi, DIB_RGB_COLORS);
                }
            });
            EndPaint(h, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_TIMER => {
            // live values; skip while the window is hidden or minimised
            if IsWindowVisible(h) != 0 && IsIconic(h) == 0 {
                let dragging = UI.with(|u| u.borrow().drag.is_some());
                if !dragging {
                    redraw();
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            click(x, y);
            0
        }
        WM_MOUSEMOVE => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let drag = UI.with(|u| u.borrow().drag.clone());
            if let Some(Act::Slide(w, x0, x1)) = drag {
                slide(w, x0, x1, x);
                redraw();
            }
            0
        }
        WM_LBUTTONUP => {
            UI.with(|u| u.borrow_mut().drag = None);
            ReleaseCapture();
            redraw();
            0
        }
        WM_SETCURSOR => {
            // a hand over anything clickable
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            ScreenToClient(h, &mut pt);
            let over = UI.with(|u| u.borrow().hits.iter().any(|(r, _)| pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom));
            if (lp & 0xFFFF) as u32 == HTCLIENT && over {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_CHAR => {
            let ch = char::from_u32(wp as u32).unwrap_or('\0');
            let mut done = false;
            UI.with(|u| {
                let mut ui = u.borrow_mut();
                match &mut ui.edit {
                    Editing::Limit(_, _, t) => {
                        if ch.is_ascii_digit() || ch == '.' {
                            if t.len() < 6 {
                                t.push(ch);
                            }
                        } else if ch == '\u{8}' {
                            t.pop();
                        } else if ch == '\r' {
                            done = true;
                        }
                    }
                    Editing::Ignore(t) => {
                        if ch == '\u{8}' {
                            t.pop();
                        } else if ch == '\r' {
                            done = true;
                        } else if (ch.is_ascii_alphanumeric() || ".-_ ".contains(ch)) && t.len() < 40 {
                            t.push(ch);
                        }
                    }
                    Editing::Name(_, t) => {
                        if ch == '\u{8}' {
                            t.pop();
                        } else if ch == '\r' {
                            done = true;
                        } else if !ch.is_control() && t.chars().count() < 60 {
                            t.push(ch);
                        }
                    }
                    _ => {}
                }
                if done {
                    commit_edit(&mut ui);
                }
            });
            redraw();
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wp as u32;
            let editing = UI.with(|u| u.borrow().edit.clone());
            match editing {
                Editing::Hotkey => {
                    if vk == VK_ESCAPE as u32 {
                        UI.with(|u| u.borrow_mut().edit = Editing::None);
                    } else if vk == VK_BACK as u32 {
                        settings::update(|s| s.hotkey = (0, 0));
                        UI.with(|u| u.borrow_mut().edit = Editing::None);
                        register_hotkey(h);
                    } else if ![VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN, VK_LCONTROL, VK_RCONTROL, VK_LSHIFT,
                                VK_RSHIFT, VK_LMENU, VK_RMENU].iter().any(|k| *k as u32 == vk) {
                        let down = |k: u16| GetKeyState(k as i32) < 0;
                        let mut m = 0u32;
                        if down(VK_CONTROL) {
                            m |= 0x0002;
                        }
                        if down(VK_SHIFT) {
                            m |= 0x0004;
                        }
                        if down(VK_MENU) {
                            m |= 0x0001;
                        }
                        if down(VK_LWIN) || down(VK_RWIN) {
                            m |= 0x0008;
                        }
                        settings::update(|s| s.hotkey = (m, vk));
                        UI.with(|u| u.borrow_mut().edit = Editing::None);
                        register_hotkey(h);
                    }
                    redraw();
                    return 0;
                }
                Editing::None => {}
                _ => {
                    if vk == VK_ESCAPE as u32 {
                        UI.with(|u| u.borrow_mut().edit = Editing::None);
                        redraw();
                        return 0;
                    }
                }
            }
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_HOTKEY => {
            if wp as i32 == HOTKEY_ID {
                settings::update(|s| s.overlay = !s.overlay);
                redraw();
            }
            0
        }
        WM_TRAY => {
            let ev = (lp & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                show(h);
            } else if ev == WM_RBUTTONUP {
                let menu = CreatePopupMenu();
                let st = settings::get();
                AppendMenuW(menu, MF_STRING, 1, wide("Settings").as_ptr());
                AppendMenuW(menu, MF_STRING | if st.overlay { MF_CHECKED } else { 0 }, 2, wide("Overlay on").as_ptr());
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                AppendMenuW(menu, MF_STRING, 3, wide(&format!("Exit {APP}")).as_ptr());
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                SetForegroundWindow(h);
                let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, h, null());
                DestroyMenu(menu);
                match cmd {
                    1 => show(h),
                    2 => {
                        settings::update(|s| s.overlay = !s.overlay);
                        redraw();
                    }
                    3 => {
                        DestroyWindow(h);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_CLOSE => {
            UI.with(|u| {
                let mut ui = u.borrow_mut();
                if ui.edit != Editing::None {
                    commit_edit(&mut ui);
                }
            });
            ShowWindow(h, SW_HIDE); // keeps running in the tray
            0
        }
        WM_DESTROY => {
            crate::log("closed from the tray: exiting");
            tray(h, false);
            UnregisterHotKey(h, HOTKEY_ID);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

pub fn run() {
    unsafe {
        let dpi = GetDpiForSystem().max(96) as f64 / 96.0;
        // fit the screen: the mockup's 1600 × 900, a little smaller
        let sw = GetSystemMetrics(SM_CXSCREEN) as f64;
        let sh = GetSystemMetrics(SM_CYSCREEN) as f64;
        let k = (0.85 * 1.25 * dpi).min(sw * 0.9 / 1600.0).min(sh * 0.9 / 960.0);
        UI.with(|u| {
            let mut ui = u.borrow_mut();
            ui.k = k;
            // FLFPS_TAB=0..4 opens on a tab (used for testing)
            if let Ok(t) = std::env::var("FLFPS_TAB") {
                ui.tab = t.parse::<u8>().unwrap_or(0).min(5);
            }
        });
        let inst = GetModuleHandleW(null());
        let cls = wide("FrameLensFPSSettings");
        let mut icon = LoadIconW(inst, 1 as *const u16);
        if icon.is_null() {
            icon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
        };
        RegisterClassW(&wc);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut r = RECT { left: 0, top: 0, right: (1600.0 * k).round() as i32, bottom: (960.0 * k).round() as i32 };
        AdjustWindowRect(&mut r, style, 0);
        let h = CreateWindowExW(0, cls.as_ptr(), wide(&format!("{APP} {VERSION}")).as_ptr(), style,
                                CW_USEDEFAULT, CW_USEDEFAULT, r.right - r.left, r.bottom - r.top,
                                null_mut(), null_mut(), inst, null());
        // a dark title bar to match
        let dark: i32 = 1;
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(h, 20, &dark as *const i32 as *const _, 4);
        show(h);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

// ---- the History tab --------------------------------------------------------------

const C_SHOWN: u32 = 0x4FC3F7;
const C_REAL: u32 = 0xFFB74D;
const C_LOW: u32 = 0xF48FB1;
const C_OK: u32 = 0x7EE787;
const C_CHANGE: u32 = 0xCE93D8;

fn num_or(v: f32, d: usize) -> String {
    if v.is_finite() { format!("{v:.d$}") } else { "\u{2013}".into() }
}

/// A change between two numbers as "+16%" (None when either is missing).
fn pct(a: f32, b: f32) -> Option<f32> {
    (a.is_finite() && b.is_finite() && a > 0.0).then(|| (b / a - 1.0) * 100.0)
}

impl P<'_> {
    fn line(&mut self, pts: &[(f64, f64)], w: f64, rgb: u32, a: f32) {
        if pts.len() < 2 {
            return;
        }
        let k = self.k as f32;
        let v: Vec<(f32, f32)> = pts.iter().map(|(x, y)| (*x as f32 * k, *y as f32 * k)).collect();
        self.cv.polyline(&v, (w * self.k) as f32, rgb, a);
    }
    fn dashed(&mut self, pts: &[(f64, f64)], w: f64, rgb: u32) {
        // short pieces along the line: 4 on, 3 off
        let mut piece: Vec<(f64, f64)> = Vec::new();
        let (mut d, mut on) = (0.0f64, true);
        for win in pts.windows(2) {
            let ((x0, y0), (x1, y1)) = (win[0], win[1]);
            let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt().max(0.001);
            let mut t = 0.0;
            while t < len {
                let left = (if on { 4.0 } else { 3.0 }) - d;
                let step = left.min(len - t);
                let (ax, ay) = (x0 + (x1 - x0) * t / len, y0 + (y1 - y0) * t / len);
                let (bx, by) = (x0 + (x1 - x0) * (t + step) / len, y0 + (y1 - y0) * (t + step) / len);
                if on {
                    if piece.is_empty() {
                        piece.push((ax, ay));
                    }
                    piece.push((bx, by));
                }
                t += step;
                d += step;
                if d >= (if on { 4.0 } else { 3.0 }) - 1e-6 {
                    if on {
                        let pc = std::mem::take(&mut piece);
                        self.line(&pc, w, rgb, 0.95);
                    }
                    on = !on;
                    d = 0.0;
                }
            }
        }
        if piece.len() > 1 {
            self.line(&piece, w, rgb, 0.95);
        }
    }
    fn ring(&mut self, cx: f64, cy: f64, r: f64, w: f64, rgb: u32) {
        let pts: Vec<(f64, f64)> = (0..=16).map(|i| {
            let a = i as f64 / 16.0 * std::f64::consts::TAU;
            (cx + r * a.cos(), cy + r * a.sin())
        }).collect();
        self.line(&pts, w, rgb, 1.0);
    }
    /// A number card: label, big value and unit, a line under it.
    fn stat(&mut self, x: f64, y: f64, w: f64, label: &str, val: &str, unit: &str, sub: &str, sub_rgb: u32, rgb: u32) {
        self.fill(x, y, w, 84.0, 0x0B0F14);
        self.border(x, y, w, 84.0, LINE);
        self.text(x + 14.0, y + 10.0, w - 20.0, 14.0, label, Face::Semi, 10.5, FAINT, LEFT);
        self.text(x + 14.0, y + 26.0, w - 20.0, 32.0, val, Face::Mono, 25.0, rgb, LEFT);
        let vw = self.width(val, Face::Mono, 25.0);
        self.text(x + 18.0 + vw, y + 36.0, w - vw - 20.0, 18.0, unit, Face::Medium, 12.0, MUTED, LEFT);
        self.text(x + 14.0, y + 60.0, w - 20.0, 16.0, sub, Face::Medium, 11.5, sub_rgb, LEFT);
    }
}

/// A steady top for a chart of values (FPS).
fn chart_top(v: f32) -> f32 {
    for t in [40.0, 60.0, 80.0, 100.0, 120.0, 160.0, 200.0, 240.0, 320.0, 400.0, 480.0, 600.0, 800.0, 1000.0, 1200.0, 1600.0, 2000.0] {
        if v * 1.08 <= t {
            return t;
        }
    }
    4000.0
}

fn change_text(v: Option<f32>, better_up: bool) -> (String, u32) {
    match v {
        Some(c) if c.abs() < 0.5 => ("no change".into(), MUTED),
        Some(c) => {
            let good = (c > 0.0) == better_up;
            (format!("{} {:.0}%", if c > 0.0 { "\u{25b2}" } else { "\u{25bc}" }, c.abs()), if good { C_OK } else { AMBER })
        }
        None => (String::new(), MUTED),
    }
}

fn tab_history(p: &mut P) {
    let games = history::games();
    let v = history::view().lock().unwrap().clone();
    if games.is_empty() {
        p.fill(32.0, 116.0, 1536.0, 300.0, 0x0B0F14);
        p.border(32.0, 116.0, 1536.0, 300.0, LINE);
        p.text(64.0, 150.0, 1400.0, 30.0, "No games logged yet", Face::Bold, 24.0, TEXT, LEFT);
        let lines = [
            "Play a game with FrameLens running. After a minute of play its first session appears here.",
            "Every game gets one continuous record: play it today and again in two weeks, and the new session joins the same record.",
            "Each minute keeps shown and real FPS, 1% and 0.1% lows, frame times, stutters, latency, temperatures and power.",
            "Sessions are saved with the game, GPU, CPU, RAM, driver, resolution, frame generation and your preset: the record the",
            "community feature will compare later. Everything stays on this PC until you turn sharing on.",
        ];
        for (i, l) in lines.iter().enumerate() {
            p.text(64.0, 196.0 + i as f64 * 26.0, 1450.0, 22.0, l, Face::Medium, 14.0, MUTED, LEFT);
        }
        return;
    }
    let key = v.game.clone().filter(|k| games.iter().any(|g| &g.key == k)).unwrap_or_else(|| games[0].key.clone());
    let game = games.iter().find(|g| g.key == key).cloned().unwrap();
    let ss = history::load(&key);
    if let Some(start) = v.sess {
        if let Some(s) = ss.iter().find(|s| s.start == start) {
            hist_session(p, &key, &game, s, &ss, &v);
            return;
        }
    }
    hist_list(p, &games, &key, &v);
    hist_game(p, &key, &game, &ss, &v);
}

fn hist_list(p: &mut P, games: &[history::Game], key: &str, v: &history::View) {
    let (x, y, w, h) = (32.0, 116.0, 300.0, 804.0);
    p.fill(x, y, w, h, 0x0B0F14);
    p.border(x, y, w, h, LINE);
    p.text(x + 14.0, y + 10.0, 200.0, 16.0, &format!("YOUR GAMES \u{b7} {}", games.len()), Face::Semi, 10.5, FAINT, LEFT);
    p.fill(x, y + 34.0, w, 1.0, LINE);
    let per = 8usize;
    let first = v.list.min(games.len().saturating_sub(per));
    if games.len() > per {
        p.button(x + w - 70.0, y + 7.0, 28.0, 20.0, "\u{25b2}", false, 10.0, Act::HistList(-1));
        p.button(x + w - 38.0, y + 7.0, 28.0, 20.0, "\u{25bc}", false, 10.0, Act::HistList(1));
    }
    for (i, g) in games.iter().skip(first).take(per).enumerate() {
        let gy = y + 35.0 + i as f64 * 84.0;
        let on = g.key == key;
        if on {
            p.fill(x + 1.0, gy, w - 2.0, 84.0, 0x121A23);
            p.fill(x + 1.0, gy, 3.0, 84.0, lime());
        }
        p.fill(x, gy + 84.0, w, 1.0, LINE3);
        let when = history::ago(g.last);
        let ww = p.width(&when, Face::Medium, 11.0);
        p.text(x + 16.0, gy + 10.0, w - ww - 40.0, 20.0, &g.title, Face::Bold, 14.5, TEXT, LEFT);
        p.text(x + w - ww - 14.0, gy + 12.0, ww + 4.0, 16.0, &when, Face::Medium, 11.0, FAINT, LEFT);
        p.text(x + 16.0, gy + 34.0, 170.0, 16.0,
               &format!("{} \u{b7} {} session{}", history::played(g.secs), g.sessions, if g.sessions == 1 { "" } else { "s" }),
               Face::Medium, 11.5, MUTED, LEFT);
        // real FPS, session by session
        if g.trend.len() >= 2 {
            let (lo, hi) = g.trend.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
            let n = g.trend.len() as f64 - 1.0;
            let pts: Vec<(f64, f64)> = g.trend.iter().enumerate().map(|(j, &t)| {
                (x + 180.0 + j as f64 / n * 104.0, gy + 52.0 - ((t - lo) / (hi - lo).max(0.5)) as f64 * 20.0)
            }).collect();
            p.line(&pts, 1.6, C_REAL, 1.0);
            let (t, c) = match pct(g.trend[0], *g.trend.last().unwrap()) {
                Some(c) if c >= 0.5 => (format!("Real FPS +{c:.0}% since first session"), C_OK),
                Some(c) if c <= -0.5 => (format!("Real FPS {c:.0}% since first session"), AMBER),
                _ => ("Real FPS steady since first session".into(), MUTED),
            };
            p.text(x + 16.0, gy + 58.0, w - 30.0, 16.0, &t, Face::Medium, 11.0, c, LEFT);
        } else {
            p.text(x + 16.0, gy + 58.0, w - 30.0, 16.0, "First session logged", Face::Medium, 11.0, MUTED, LEFT);
        }
        p.hit(x, gy, w, 84.0, Act::HistGame(g.key.clone()));
    }
    let total: f32 = games.iter().map(|g| g.secs).sum();
    let since = games.iter().map(|g| g.first).min().unwrap_or(0);
    p.fill(x, y + h - 96.0, w, 1.0, LINE);
    p.text(x + 14.0, y + h - 86.0, w - 28.0, 16.0, &format!("{} logged since {}.", history::played(total), history::short_day(since)),
           Face::Medium, 11.5, MUTED, LEFT);
    p.text(x + 14.0, y + h - 68.0, w - 28.0, 16.0, "Saved on this PC. Nothing is shared.", Face::Medium, 11.5, MUTED, LEFT);
    p.fill(x + 14.0, y + h - 42.0, 132.0, 20.0, lime());
    p.text(x + 14.0, y + h - 42.0, 132.0, 20.0, "COMMUNITY READY", Face::Bold, 10.0, INK, CENTRE);
    p.text(x + 154.0, y + h - 42.0, 140.0, 20.0, "compare with others: soon", Face::Medium, 10.5, FAINT, LEFT);
}

const C_PATCH: u32 = 0x80CBC4;
const C_WIN: u32 = 0x90CAF9;

/// Something that changed between two sessions: a game patch, a driver, Windows.
struct Change {
    at: usize, // the session it came before (index into the sessions shown)
    kind: u8,  // 0 driver, 1 game patch, 2 Windows update, 3 patch notes only
    label: String,
    text: String,
    url: String,
}

fn before_after(sel: &[&history::Sess], i: usize) -> String {
    let before: Vec<history::Minute> = sel[i.saturating_sub(3)..i].iter().flat_map(|s| s.mins.iter().cloned()).collect();
    let after: Vec<history::Minute> = sel[i..(i + 3).min(sel.len())].iter().flat_map(|s| s.mins.iter().cloned()).collect();
    let (sb, sa) = (history::sum(&before), history::sum(&after));
    format!("Real FPS {} \u{2192} {}{}, 1% low {} \u{2192} {}, stutters {} \u{2192} {} an hour.",
            num_or(sb.real, 0), num_or(sa.real, 0),
            pct(sb.real, sa.real).map(|c| format!(" ({}{c:.0}%)", if c >= 0.0 { "+" } else { "" })).unwrap_or_default(),
            num_or(sb.low1, 0), num_or(sa.low1, 0), num_or(sb.stut_h, 1), num_or(sa.stut_h, 1))
}

fn changes(sel: &[&history::Sess], notes: &[crate::patches::Note]) -> Vec<Change> {
    let mut out = Vec::new();
    let mut used: Vec<&str> = Vec::new();
    for i in 1..sel.len() {
        let (a, b) = (sel[i - 1], sel[i]);
        let (ka, kb) = (a.version_key(), b.version_key());
        // the newest patch note from around the time the version changed,
        // and each note confirms one patch only
        let note = notes.iter().filter(|n| n.patch && n.t > a.start - 86400 && n.t <= b.start + 86400 && !used.contains(&n.url.as_str())).last();
        if !ka.is_empty() && !kb.is_empty() && ka != kb {
            let (label, check) = match note {
                Some(n) => ("PATCH CONFIRMED".to_string(), format!(" Confirmed by Steam patch notes: \u{201c}{}\u{201d}.", n.title)),
                None if !b.appid.is_empty() => ("PATCH".to_string(), " No Steam patch note found to confirm it yet.".to_string()),
                None => ("PATCH".to_string(), String::new()),
            };
            if let Some(n) = note {
                used.push(n.url.as_str());
            }
            out.push(Change {
                at: i,
                kind: 1,
                label,
                text: format!("Game update {} \u{2192} {}.{check} {}", a.version_text(), b.version_text(), before_after(sel, i)),
                url: note.map(|n| n.url.clone()).unwrap_or_default(),
            });
        } else if ka.is_empty() || kb.is_empty() {
            // no version on disk to compare: Steam's note alone says a patch came out
            if let Some(n) = notes.iter().filter(|n| n.patch && n.t > a.end() && n.t <= b.start).last() {
                out.push(Change {
                    at: i,
                    kind: 3,
                    label: "PATCH NOTES".into(),
                    text: format!("Steam patch notes posted between sessions: \u{201c}{}\u{201d}. {}", n.title, before_after(sel, i)),
                    url: n.url.clone(),
                });
            }
        }
        if !a.driver.is_empty() && !b.driver.is_empty() && a.driver != b.driver {
            out.push(Change { at: i, kind: 0, label: format!("DRIVER {}", b.driver),
                              text: format!("Driver {} \u{2192} {}. {}", a.driver, b.driver, before_after(sel, i)), url: String::new() });
        }
        if !a.os.is_empty() && !b.os.is_empty() && a.os != b.os {
            out.push(Change { at: i, kind: 2, label: "WINDOWS".into(),
                              text: format!("Windows update {} \u{2192} {}. {}", a.os, b.os, before_after(sel, i)), url: String::new() });
        }
    }
    out
}

fn change_rgb(kind: u8) -> u32 {
    match kind {
        0 => C_CHANGE,
        1 | 3 => C_PATCH,
        _ => C_WIN,
    }
}

/// The sessions the range picks: the last one, the last 30 days, or all.
fn in_range<'a>(ss: &'a [history::Sess], range: u8) -> Vec<&'a history::Sess> {
    match range {
        0 => ss.last().into_iter().collect(),
        1 => {
            let from = history::unix_now() - 30 * 86400;
            ss.iter().filter(|s| s.end() >= from).collect()
        }
        _ => ss.iter().collect(),
    }
}

fn hist_game(p: &mut P, key: &str, game: &history::Game, ss: &[history::Sess], v: &history::View) {
    let x0 = 348.0;
    let w0 = 1220.0;
    p.text(x0, 112.0, 760.0, 34.0, &game.title, Face::Bold, 25.0, TEXT, LEFT);
    p.text(x0, 146.0, 900.0, 18.0,
           &format!("First played {} \u{b7} last played {} \u{b7} one continuous record, picks up where you left off",
                    history::day_text(game.first), history::ago(game.last).to_lowercase()),
           Face::Medium, 12.5, MUTED, LEFT);
    // range, export, delete
    let mut bx = x0 + w0;
    for (i, l) in ["ALL", "30 DAYS", "LAST SESSION"].iter().enumerate() {
        let r = 2 - i as u8;
        let bw = p.width(l, Face::Semi, 11.5) + 22.0;
        bx -= bw;
        p.button(bx, 116.0, bw, 26.0, l, v.range == r, 11.5, Act::HistRange(r));
        bx -= 4.0;
    }
    bx -= 14.0;
    let del = if v.del { "CLICK AGAIN TO DELETE" } else { "DELETE GAME" };
    let bw = p.width(del, Face::Semi, 11.5) + 22.0;
    bx -= bw;
    p.button(bx, 116.0, bw, 26.0, del, false, 11.5, Act::HistDelete);
    if v.del {
        p.border(bx, 116.0, bw, 26.0, RED);
    }
    let bw = p.width("EXPORT CSV", Face::Semi, 11.5) + 22.0;
    bx -= bw + 4.0;
    p.button(bx, 116.0, bw, 26.0, "EXPORT CSV", false, 11.5, Act::HistExport);
    let pn = settings::get().patch_notes;
    let lab = if pn { "STEAM PATCH NOTES ON" } else { "STEAM PATCH NOTES OFF" };
    let bw = p.width(lab, Face::Semi, 11.5) + 22.0;
    bx -= bw + 4.0;
    p.button(bx, 116.0, bw, 26.0, lab, pn, 11.5, Act::PatchNotes);
    if pn {
        history::refresh_notes(key);
    }
    if !v.note.is_empty() {
        p.text(x0 + w0 - 700.0, 148.0, 700.0, 16.0, &v.note, Face::Medium, 11.0, C_OK, RIGHT);
    }

    let sel = in_range(ss, v.range);
    let mins: Vec<history::Minute> = sel.iter().flat_map(|s| s.mins.iter().cloned()).collect();
    let all = history::sum(&mins);
    let (first, last) = (sel.first().map(|s| s.sum()), sel.last().map(|s| s.sum()));
    let two = sel.len() >= 2;
    let since = sel.first().map(|s| history::short_day(s.start)).unwrap_or_default();
    let cw = (w0 - 50.0) / 6.0;
    let y = 176.0;
    let secs = all.secs as i64;
    let played = format!("{}:{:02}", secs / 3600, (secs % 3600) / 60);
    p.stat(x0, y, cw, "PLAYED", &played, "h", &format!("{} session{} since {}", sel.len(), if sel.len() == 1 { "" } else { "s" }, since),
           MUTED, TEXT);
    let fg = sel.last().map(|s| s.mins.last().map(|m| m.fg.clone()).unwrap_or_default()).unwrap_or_default();
    let fgt = if fg.is_empty() { "no frame generation".to_string() } else { format!("FG {}", fg.split_whitespace().next().unwrap_or("")) };
    p.stat(x0 + (cw + 10.0), y, cw, "FPS SHOWN", &num_or(all.shown, 0), "avg", &fgt, MUTED, C_SHOWN);
    let ch = |f: fn(&history::Sum) -> f32, up: bool| -> (String, u32) {
        if two { change_text(pct(f(first.as_ref().unwrap()), f(last.as_ref().unwrap())), up) } else { (String::new(), MUTED) }
    };
    let (t, c) = ch(|s| s.real, true);
    p.stat(x0 + 2.0 * (cw + 10.0), y, cw, "REAL FPS", &num_or(all.real, 0), "avg",
           &if t.is_empty() { "the game's own frames".into() } else { format!("{t} first to last session") }, c, C_REAL);
    let (t, c) = ch(|s| s.low1, true);
    p.stat(x0 + 3.0 * (cw + 10.0), y, cw, "1% LOW", &num_or(all.low1, 0), "real",
           &if t.is_empty() { format!("0.1% low {}", num_or(all.low01, 0)) } else { format!("{t} first to last session") }, c, C_LOW);
    let (t, c) = ch(|s| s.stut_h, false);
    p.stat(x0 + 4.0 * (cw + 10.0), y, cw, "STUTTERS", &num_or(all.stut_h, 1), "/ hour",
           &if t.is_empty() { format!("{:.0} in all", all.stut) } else { format!("{t} first to last session") }, c, TEXT);
    p.stat(x0 + 5.0 * (cw + 10.0), y, cw, "LATENCY", &num_or(all.lat, 0), "ms avg",
           &if all.lat_max.is_finite() { format!("max {:.0} ms", all.lat_max) } else { "PC latency".into() }, MUTED, TEXT);

    // the chart: every minute of play, side by side, days between left out
    let (cx, cy, cwid, chh) = (x0, 272.0, w0, 318.0);
    p.fill(cx, cy, cwid, chh, 0x0B0F14);
    p.border(cx, cy, cwid, chh, LINE);
    p.text(cx + 14.0, cy + 10.0, 600.0, 14.0, "FPS ACROSS ALL PLAY TIME \u{b7} TIME BETWEEN SESSIONS LEFT OUT", Face::Semi, 10.5, FAINT, LEFT);
    let mut lx = cx + cwid - 14.0;
    for (label, rgb, dash) in [("Windows", C_WIN, 2u8), ("Driver", C_CHANGE, 2), ("Game patch", C_PATCH, 2), ("1% low (real)", C_LOW, 1),
                               ("Real FPS", C_REAL, 0), ("Shown FPS", C_SHOWN, 0)] {
        let tw = p.width(label, Face::Semi, 11.5);
        lx -= tw;
        p.text(lx, cy + 8.0, tw + 4.0, 16.0, label, Face::Semi, 11.5, 0xB4BCC6, LEFT);
        lx -= 20.0;
        match dash {
            0 => p.fill(lx, cy + 15.0, 14.0, 3.0, rgb),
            1 => {
                p.fill(lx, cy + 15.0, 5.0, 2.0, rgb);
                p.fill(lx + 8.0, cy + 15.0, 5.0, 2.0, rgb);
            }
            _ => p.fill(lx + 5.0, cy + 10.0, 3.0, 12.0, rgb),
        }
        lx -= 12.0;
    }
    let (gx, gy, gw, gh) = (cx + 44.0, cy + 34.0, cwid - 64.0, 176.0);
    let notes = history::notes(key);
    let chg = changes(&sel, &notes);
    let top = chart_top(mins.iter().map(|m| m.shown.max(m.real)).filter(|v| v.is_finite()).fold(30.0, f32::max));
    for i in 1..=4 {
        let val = top / 4.0 * i as f32;
        let yy = gy + gh - gh * i as f64 / 4.0;
        p.fill_a(gx, yy, gw, 1.0, 0xFFFFFF, 0.07);
        p.text(cx + 4.0, yy - 7.0, 34.0, 14.0, &format!("{val:.0}"), Face::Mono, 9.5, FAINT, RIGHT);
    }
    let n = mins.len().max(2) as f64 - 1.0;
    let xi = |i: usize| gx + i as f64 / n * gw;
    let yv = |v: f32| gy + gh - (v.min(top) / top) as f64 * gh;
    let mut i0 = 0usize;
    let mut label_end = f64::MIN;
    let mut last_label = String::new();
    for (si, s) in sel.iter().enumerate() {
        let m = s.mins.len();
        let (a, b) = (xi(i0), xi((i0 + m).saturating_sub(1)));
        if si % 2 == 0 {
            p.fill_a(a, gy, (b - a).max(1.0), gh, lime(), 0.04);
        }
        if si > 0 {
            p.fill_a(a, gy, 1.0, gh, 0x2A3440, 1.0);
        }
        // a date under each session, skipped where it would crowd the last one
        let day = history::short_day(s.start);
        let lw = p.width(&day, Face::Semi, 10.5) + 10.0;
        let mid = (a + b) / 2.0;
        if mid - lw / 2.0 > label_end && day != last_label {
            p.text(mid - lw / 2.0, gy + gh + 6.0, lw, 14.0, &day, Face::Semi, 10.5, MUTED, CENTRE);
            label_end = mid + lw / 2.0;
            last_label = day;
        }
        // one line per session, so gaps between days stay open
        let series = |f: fn(&history::Minute) -> f32| -> Vec<(f64, f64)> {
            s.mins.iter().enumerate().filter(|(_, mm)| f(mm).is_finite()).map(|(j, mm)| (xi(i0 + j), yv(f(mm)))).collect()
        };
        let sh = series(|m| m.shown);
        let re = series(|m| m.real);
        let lo = series(|m| m.low1);
        p.line(&sh, 1.5, C_SHOWN, 0.9);
        p.line(&re, 2.0, C_REAL, 1.0);
        p.dashed(&lo, 1.3, C_LOW);
        if m == 1 {
            // a single minute: a dot instead of a line
            for (pts, rgb) in [(&sh, C_SHOWN), (&re, C_REAL)] {
                if let Some(&(px, py)) = pts.first() {
                    p.fill(px - 2.0, py - 2.0, 4.0, 4.0, rgb);
                }
            }
        }
        i0 += m;
    }
    // what changed, marked where it happened (labels stack when several)
    let mut starts = Vec::new();
    let mut acc = 0usize;
    for s2 in sel.iter() {
        starts.push(acc);
        acc += s2.mins.len();
    }
    let mut stacked: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for c in &chg {
        let a = xi(starts[c.at]);
        let rgb = change_rgb(c.kind);
        let k = stacked.entry(c.at).or_insert(0);
        p.fill(a, gy, 1.5, gh, rgb);
        let lw = p.width(&c.label, Face::Bold, 10.0) + 10.0;
        let ly = gy + 2.0 + *k as f64 * 17.0;
        p.fill(a + 3.0, ly, lw, 15.0, 0x10161C);
        p.text(a + 8.0, ly, lw, 15.0, &c.label, Face::Bold, 10.0, rgb, LEFT);
        *k += 1;
    }
    // the latest two changes in view, before and after
    let by = cy + chh - 78.0;
    p.fill(cx + 14.0, by, cwid - 28.0, 66.0, 0x10141A);
    p.border(cx + 14.0, by, cwid - 28.0, 66.0, LINE);
    let mut latest: Vec<&Change> = chg.iter().collect();
    latest.sort_by_key(|c| (std::cmp::Reverse(c.at), c.kind));
    if latest.is_empty() {
        p.text(cx + 28.0, by, cwid - 56.0, 66.0, "Game patches, driver updates and Windows updates are marked here, with a before and after summary.",
               Face::Medium, 12.5, 0xB4BCC6, LEFT);
    }
    for (j, c) in latest.iter().take(2).enumerate() {
        let ly = by + 3.0 + j as f64 * 30.0;
        let rgb = change_rgb(c.kind);
        p.fill(cx + 26.0, ly + 9.0, 3.0, 14.0, rgb);
        let mut tw = cwid - 70.0;
        if !c.url.is_empty() {
            let bw = p.width("PATCH NOTES", Face::Semi, 10.5) + 18.0;
            p.button(cx + cwid - 26.0 - bw, ly + 5.0, bw, 22.0, "PATCH NOTES", false, 10.5, Act::OpenUrl(c.url.clone()));
            tw -= bw + 10.0;
        }
        p.text(cx + 36.0, ly, tw, 32.0, &c.text, Face::Medium, 12.0, 0xB4BCC6, LEFT);
    }

    // the sessions, newest first
    let (tx, ty, tw) = (x0, 604.0, w0);
    p.fill(tx, ty, tw, 316.0, CARD);
    p.border(tx, ty, tw, 316.0, LINE);
    let cols: [(&str, f64, u8); 12] = [("DATE", 12.0, LEFT), ("START", 130.0, LEFT), ("TIME", 250.0, RIGHT), ("SHOWN", 345.0, RIGHT),
        ("REAL", 425.0, RIGHT), ("1% LOW", 515.0, RIGHT), ("REAL MS", 610.0, RIGHT), ("STUTTER/H", 715.0, RIGHT),
        ("GPU MAX", 805.0, RIGHT), ("RESOLUTION", 840.0, LEFT), ("DRIVER", 975.0, LEFT), ("PRESET", 1090.0, LEFT)];
    for (l, cx2, al) in cols {
        let (xx, ww) = if al == RIGHT { (tx + cx2 - 100.0, 100.0) } else { (tx + cx2, 120.0) };
        p.text(xx, ty, ww, 28.0, l, Face::Semi, 10.5, FAINT, al);
    }
    p.fill(tx, ty + 28.0, tw, 1.0, LINE);
    let rows = 8usize;
    let newest: Vec<&history::Sess> = ss.iter().rev().collect();
    let pages = (newest.len() + rows - 1) / rows;
    let page = v.page.min(pages.saturating_sub(1));
    let now = history::unix_now();
    for (i, s) in newest.iter().skip(page * rows).take(rows).enumerate() {
        let ry = ty + 29.0 + i as f64 * 30.0;
        let sm = s.sum();
        p.hit(tx, ry, tw, 30.0, Act::HistOpen(s.start));
        let live = now - s.end() < 150;
        let cells: [(String, u32); 12] = [
            (history::day_text(s.start), TEXT),
            (if live { "now".into() } else { history::clock(s.start) }, if live { C_OK } else { MUTED }),
            (format!("{}:{:02}", sm.secs as i64 / 3600, (sm.secs as i64 % 3600) / 60), TEXT),
            (num_or(sm.shown, 0), C_SHOWN),
            (num_or(sm.real, 0), C_REAL),
            (num_or(sm.low1, 0), C_LOW),
            (num_or(sm.real_ms, 1), TEXT),
            (num_or(sm.stut_h, 1), if sm.stut_h > 4.0 { AMBER } else { TEXT }),
            (if sm.gpu_t_max.is_finite() { format!("{:.0}\u{b0}", sm.gpu_t_max) } else { "\u{2013}".into() }, TEXT),
            (if s.res.is_empty() { "\u{2013}".into() } else { s.res.replace('x', " \u{d7} ") }, TEXT),
            (if s.driver.is_empty() { "\u{2013}".into() } else { s.driver.clone() }, TEXT),
            (String::new(), TEXT),
        ];
        for (j, (t, rgb)) in cells.iter().enumerate() {
            let (_, cx2, al) = cols[j];
            if j == 11 {
                continue;
            }
            let face = if al == RIGHT { Face::Mono } else { Face::Medium };
            let (xx, ww) = if al == RIGHT { (tx + cx2 - 100.0, 100.0) } else { (tx + cx2, 130.0) };
            p.text(xx, ry, ww, 30.0, t, face, 12.5, *rgb, al);
        }
        let pr = if s.preset.is_empty() { "SET \u{25bc}".to_string() } else { format!("{} \u{25bc}", s.preset) };
        let pw = p.width(&pr, Face::Bold, 10.5) + 14.0;
        p.border(tx + 1090.0, ry + 6.0, pw, 18.0, LINE2);
        p.text(tx + 1090.0, ry + 6.0, pw, 18.0, &pr, Face::Bold, 10.5, if s.preset.is_empty() { FAINT } else { 0xB4BCC6 }, CENTRE);
        p.hit(tx + 1086.0, ry + 2.0, pw + 8.0, 26.0, Act::HistPreset(key.to_string(), s.start));
        p.fill(tx, ry + 30.0, tw, 1.0, LINE3);
    }
    if pages > 1 {
        let py = ty + 316.0 - 30.0;
        p.text(tx + 12.0, py, 400.0, 26.0, &format!("{} to {} of {} sessions \u{b7} click a row to open it", page * rows + 1,
                                                    ((page + 1) * rows).min(newest.len()), newest.len()), Face::Medium, 11.5, FAINT, LEFT);
        p.button(tx + tw - 170.0, py + 2.0, 76.0, 22.0, "NEWER", false, 11.0, Act::HistPage(-1));
        p.button(tx + tw - 88.0, py + 2.0, 76.0, 22.0, "OLDER", false, 11.0, Act::HistPage(1));
    } else {
        p.text(tx + 12.0, ty + 316.0 - 30.0, 600.0, 26.0, "Click a row to open the session \u{b7} click PRESET to say which settings you used",
               Face::Medium, 11.5, FAINT, LEFT);
    }
}

fn hist_session(p: &mut P, key: &str, game: &history::Game, s: &history::Sess, ss: &[history::Sess], v: &history::View) {
    let sm = s.sum();
    p.text(32.0, 112.0, 600.0, 18.0, &format!("\u{2190} {}", game.title.to_uppercase()), Face::Semi, 12.0, lime(), LEFT);
    p.hit(28.0, 108.0, 420.0, 24.0, Act::HistOpen(0));
    p.text(32.0, 132.0, 1100.0, 34.0, &format!("Session \u{b7} {}, {} to {}", history::day_text(s.start), history::clock(s.start),
                                                 history::clock(s.end())), Face::Bold, 25.0, TEXT, LEFT);
    p.text(32.0, 166.0, 1100.0, 18.0, &format!("{} of play \u{b7} {} \u{b7} counts every minute with frames, menus included",
                                                 history::played(sm.secs), if s.fg.is_empty() { "no frame generation".to_string() } else { format!("frame generation {}", s.fg) }),
           Face::Medium, 12.5, MUTED, LEFT);
    let bw = p.width("EXPORT CSV", Face::Semi, 11.5) + 22.0;
    p.button(1568.0 - bw, 136.0, bw, 26.0, "EXPORT CSV", false, 11.5, Act::HistExport);
    if !v.note.is_empty() {
        p.text(868.0, 168.0, 700.0, 16.0, &v.note, Face::Medium, 11.0, C_OK, RIGHT);
    }
    let cw = (1536.0 - 50.0) / 6.0;
    let y = 196.0;
    let best = ss.iter().map(|x| x.sum().real).filter(|v| v.is_finite()).fold(f32::MIN, f32::max);
    p.stat(32.0, y, cw, "FPS SHOWN", &num_or(sm.shown, 0), "avg", &format!("frame time {} ms", num_or(sm.shown_ms, 1)), MUTED, C_SHOWN);
    p.stat(32.0 + (cw + 10.0), y, cw, "REAL FPS", &num_or(sm.real, 0), "avg",
           if ss.len() > 1 && sm.real.is_finite() && sm.real >= best - 0.05 { "best session so far" } else { "the game's own frames" }, MUTED, C_REAL);
    p.stat(32.0 + 2.0 * (cw + 10.0), y, cw, "1% LOW", &num_or(sm.low1, 0), "real", &format!("0.1% low {}", num_or(sm.low01, 0)), MUTED, C_LOW);
    p.stat(32.0 + 3.0 * (cw + 10.0), y, cw, "REAL MS", &num_or(sm.real_ms, 1), "avg", &format!("shown {} ms", num_or(sm.shown_ms, 1)), MUTED, TEXT);
    p.stat(32.0 + 4.0 * (cw + 10.0), y, cw, "STUTTERS", &format!("{:.0}", sm.stut), "in session", &format!("{} an hour", num_or(sm.stut_h, 1)), MUTED, TEXT);
    p.stat(32.0 + 5.0 * (cw + 10.0), y, cw, "LATENCY", &num_or(sm.lat, 0), "ms avg",
           &if sm.lat_max.is_finite() { format!("max {:.0} ms", sm.lat_max) } else { "PC latency".into() }, MUTED, TEXT);

    // minute by minute
    let (cx, cy, cwid, chh) = (32.0, 296.0, 1060.0, 330.0);
    p.fill(cx, cy, cwid, chh, 0x0B0F14);
    p.border(cx, cy, cwid, chh, LINE);
    p.text(cx + 14.0, cy + 10.0, 500.0, 14.0, "REAL FPS MINUTE BY MINUTE", Face::Semi, 10.5, FAINT, LEFT);
    p.ring(cx + cwid - 300.0, cy + 17.0, 5.0, 1.5, RED);
    p.text(cx + cwid - 290.0, cy + 9.0, 280.0, 16.0, "minute with a stutter", Face::Semi, 11.5, 0xB4BCC6, LEFT);
    p.fill(cx + cwid - 160.0, cy + 16.0, 5.0, 2.0, C_LOW);
    p.fill(cx + cwid - 152.0, cy + 16.0, 5.0, 2.0, C_LOW);
    p.text(cx + cwid - 140.0, cy + 9.0, 130.0, 16.0, "1% low (real)", Face::Semi, 11.5, 0xB4BCC6, LEFT);
    let (gx, gy, gw, gh) = (cx + 44.0, cy + 36.0, cwid - 64.0, 250.0);
    let top = chart_top(s.mins.iter().map(|m| m.real).filter(|v| v.is_finite()).fold(30.0, f32::max));
    for i in 1..=4 {
        let val = top / 4.0 * i as f32;
        let yy = gy + gh - gh * i as f64 / 4.0;
        p.fill_a(gx, yy, gw, 1.0, 0xFFFFFF, 0.07);
        p.text(cx + 4.0, yy - 7.0, 34.0, 14.0, &format!("{val:.0}"), Face::Mono, 9.5, FAINT, RIGHT);
    }
    let n = s.mins.len().max(2) as f64 - 1.0;
    let xi = |i: usize| gx + i as f64 / n * gw;
    let yv = |v: f32| gy + gh - (v.min(top) / top) as f64 * gh;
    let total_min = s.mins.len();
    let step = if total_min > 150 { 30 } else if total_min > 40 { 10 } else { 5 };
    for k in ((step - 1)..total_min).step_by(step) {
        p.text(xi(k) - 30.0, gy + gh + 8.0, 60.0, 14.0, &format!("{}:{:02}", (k + 1) / 60, (k + 1) % 60), Face::Mono, 9.5, FAINT, CENTRE);
    }
    let lo: Vec<(f64, f64)> = s.mins.iter().enumerate().filter(|(_, m)| m.low1.is_finite()).map(|(i, m)| (xi(i), yv(m.low1))).collect();
    let re: Vec<(f64, f64)> = s.mins.iter().enumerate().filter(|(_, m)| m.real.is_finite()).map(|(i, m)| (xi(i), yv(m.real))).collect();
    p.dashed(&lo, 1.3, C_LOW);
    p.line(&re, 2.0, C_REAL, 1.0);
    if re.len() == 1 {
        p.fill(re[0].0 - 2.0, re[0].1 - 2.0, 4.0, 4.0, C_REAL);
    }
    for (i, m) in s.mins.iter().enumerate() {
        if m.stut.is_finite() && m.stut > 0.0 && m.low1.is_finite() {
            p.ring(xi(i), yv(m.low1), 4.5, 1.6, RED);
        }
    }

    // against the game's average
    let others: Vec<history::Minute> = ss.iter().flat_map(|x| x.mins.iter().cloned()).collect();
    let avg = history::sum(&others);
    let (vx, vy, vw, vh) = (32.0, 642.0, 1060.0, 278.0);
    p.fill(vx, vy, vw, vh, 0x0B0F14);
    p.border(vx, vy, vw, vh, LINE);
    p.text(vx + 14.0, vy + 10.0, 600.0, 14.0, "THIS SESSION AGAINST YOUR AVERAGE FOR THIS GAME", Face::Semi, 10.5, FAINT, LEFT);
    let rows: [(&str, f32, f32, bool, u32, &str); 6] = [
        ("Real FPS", sm.real, avg.real, true, C_REAL, ""),
        ("Shown FPS", sm.shown, avg.shown, true, C_SHOWN, ""),
        ("1% low", sm.low1, avg.low1, true, C_LOW, ""),
        ("Stutters an hour", sm.stut_h, avg.stut_h, false, 0xB4BCC6, ""),
        ("Latency", sm.lat, avg.lat, false, 0xB4BCC6, " ms"),
        ("GPU temperature", sm.gpu_t, avg.gpu_t, false, 0xB4BCC6, "\u{b0}"),
    ];
    for (i, (label, a, b, up, rgb, unit)) in rows.iter().enumerate() {
        let ry = vy + 38.0 + i as f64 * 36.0;
        p.text(vx + 14.0, ry, 170.0, 24.0, label, Face::Medium, 13.0, MUTED, LEFT);
        p.text(vx + 190.0, ry, 140.0, 24.0, &format!("{}{unit}  vs  {}{unit}", num_or(*a, if *up { 0 } else { 1 }), num_or(*b, if *up { 0 } else { 1 })),
               Face::Mono, 12.0, TEXT, LEFT);
        let (bx, bw) = (vx + 400.0, 520.0);
        p.fill(bx, ry + 8.0, bw, 8.0, LINE3);
        let mx = a.max(*b).max(0.001);
        if a.is_finite() && b.is_finite() {
            p.fill(bx, ry + 8.0, bw * (*a / mx) as f64, 8.0, *rgb);
            p.fill(bx + bw * (*b / mx) as f64 - 1.0, ry + 4.0, 2.0, 16.0, TEXT);
        }
        let (t, c) = match pct(*b, *a) {
            Some(c) if c.abs() < 0.5 => ("same".into(), MUTED),
            Some(c) => (format!("{}{c:.0}%", if c > 0.0 { "+" } else { "" }), if (c > 0.0) == *up { C_OK } else { AMBER }),
            None => ("\u{2013}".into(), MUTED),
        };
        p.text(vx + vw - 120.0, ry, 106.0, 24.0, &t, Face::Mono, 13.0, c, RIGHT);
    }
    p.text(vx + 14.0, vy + vh - 26.0, vw - 28.0, 16.0, "The white mark is your average for this game across every session.", Face::Medium, 11.0, FAINT, LEFT);

    // the PC and the game
    let (rx, rw) = (1108.0, 460.0);
    let kv = |p: &mut P, y: f64, k: &str, v: &str| {
        p.text(rx + 14.0, y, 200.0, 30.0, k, Face::Medium, 13.0, MUTED, LEFT);
        p.text(rx + 150.0, y, rw - 164.0, 30.0, v, Face::Semi, 13.0, TEXT, RIGHT);
        p.fill(rx + 14.0, y + 30.0, rw - 28.0, 1.0, LINE3);
    };
    p.fill(rx, 296.0, rw, 362.0, 0x0B0F14);
    p.border(rx, 296.0, rw, 362.0, LINE);
    p.text(rx + 14.0, 306.0, 300.0, 14.0, "PC AND GAME", Face::Semi, 10.5, FAINT, LEFT);
    let dash = |v: &str| if v.is_empty() { "\u{2013}".to_string() } else { v.to_string() };
    kv(p, 326.0, "GPU", &dash(&s.gpu));
    kv(p, 357.0, "CPU", &dash(&s.cpu));
    kv(p, 388.0, "RAM", &if s.ram.is_empty() { "\u{2013}".into() } else { format!("{} GB", s.ram) });
    kv(p, 419.0, "Driver", &dash(&s.driver));
    kv(p, 450.0, "Windows", &dash(&s.os));
    kv(p, 481.0, "Game version", &dash(&s.version_text()));
    kv(p, 512.0, "Resolution", &if s.res.is_empty() { "\u{2013}".into() } else { s.res.replace('x', " \u{d7} ") });
    kv(p, 543.0, "Frame generation", &if s.fg.is_empty() { "off".into() } else { s.fg.clone() });
    p.text(rx + 14.0, 574.0, 200.0, 30.0, "Your preset", Face::Medium, 13.0, MUTED, LEFT);
    let pr = if s.preset.is_empty() { "SET \u{25bc}".to_string() } else { format!("{} \u{25bc}", s.preset) };
    let pw = p.width(&pr, Face::Bold, 11.0) + 16.0;
    p.border(rx + rw - 14.0 - pw, 579.0, pw, 20.0, LINE2);
    p.text(rx + rw - 14.0 - pw, 579.0, pw, 20.0, &pr, Face::Bold, 11.0, if s.preset.is_empty() { FAINT } else { TEXT }, CENTRE);
    p.hit(rx + rw - 18.0 - pw, 575.0, pw + 8.0, 28.0, Act::HistPreset(key.to_string(), s.start));
    p.text(rx + 14.0, 610.0, rw - 28.0, 16.0, "FrameLens can't read in-game settings without touching the game,", Face::Medium, 11.0, FAINT, LEFT);
    p.text(rx + 14.0, 626.0, rw - 28.0, 16.0, "so click to say which preset you used.", Face::Medium, 11.0, FAINT, LEFT);

    p.fill(rx, 672.0, rw, 248.0, 0x0B0F14);
    p.border(rx, 672.0, rw, 248.0, LINE);
    p.text(rx + 14.0, 682.0, 300.0, 14.0, "SENSORS", Face::Semi, 10.5, FAINT, LEFT);
    let am = |a: f32, m: f32, u: &str| -> String {
        if a.is_finite() && m.is_finite() { format!("avg {a:.0}{u} \u{b7} max {m:.0}{u}") } else if m.is_finite() { format!("max {m:.0}{u}") } else { "\u{2013}".into() }
    };
    kv(p, 702.0, "GPU temperature", &am(sm.gpu_t, sm.gpu_t_max, "\u{b0}"));
    kv(p, 731.0, "GPU power", &am(sm.gpu_w, sm.gpu_w_max, " W"));
    kv(p, 760.0, "CPU temperature", &am(sm.cpu_t, sm.cpu_t_max, "\u{b0}"));
    kv(p, 789.0, "VRAM", &if sm.vram.is_finite() { format!("max {:.1} GB", sm.vram) } else { "\u{2013}".into() });
    kv(p, 818.0, "Bottleneck", &if sm.gpu_bound.is_finite() { format!("GPU bound {:.0}% of the time", sm.gpu_bound) } else { "\u{2013}".into() });
    kv(p, 847.0, "Latency", &am(sm.lat, sm.lat_max, " ms"));
}
