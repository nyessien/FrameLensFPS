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
use crate::settings::{self, Settings, ALERTS, METRICS, PLACES, STYLES};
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
    PROFILE_INK.with(|c| c.get()).unwrap_or_else(crate::settings::accent_now)
}

thread_local! {
    /// While the Sensors, Look or Place tab shows a game's profile, its ticks
    /// and highlights take the profile colour instead of the accent.
    static PROFILE_INK: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

/// The colour that marks a profile being edited: violet, unless the accent is
/// close to it (then cyan, or white if that's close too), so it never looks
/// like your normal accent.
fn profile_colour() -> u32 {
    fn hue_sat(c: u32) -> (f64, f64) {
        let (r, g, b) = (((c >> 16) & 255) as f64 / 255.0, ((c >> 8) & 255) as f64 / 255.0, (c & 255) as f64 / 255.0);
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        let d = mx - mn;
        let sat = if mx > 0.0 { d / mx } else { 0.0 };
        let h = if d == 0.0 { 0.0 } else if mx == r { 60.0 * (((g - b) / d) % 6.0) } else if mx == g { 60.0 * ((b - r) / d + 2.0) } else { 60.0 * ((r - g) / d + 4.0) };
        ((h + 360.0) % 360.0, sat)
    }
    let near = |a: u32, b: u32| {
        let ((ha, sa), (hb, _)) = (hue_sat(a), hue_sat(b));
        let dh = (ha - hb).abs().min(360.0 - (ha - hb).abs());
        sa > 0.2 && dh < 40.0
    };
    let acc = crate::settings::accent_now();
    if !near(acc, 0xB388FF) {
        0xB388FF
    } else if !near(acc, 0x4DD0E1) {
        0x4DD0E1
    } else {
        0xFFFFFF
    }
}
const INK: u32 = 0x07090C;

/// Text on the accent colour: dark on light accents, light on dark ones.
fn ink() -> u32 {
    let c = lime();
    let l = ((c >> 16) & 255) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114;
    if l > 140_000 { INK } else { 0xF2F4F7 }
}
const AMBER: u32 = 0xFFB74D;
const RED: u32 = 0xFF5252;

const WM_TRAY: u32 = WM_APP + 1;
const HOTKEY_ID: i32 = 1;
const BENCH_HOTKEY: i32 = 2;
const PEEK_HOTKEY: i32 = 4;
const PEEK_TIMER: usize = 12;
const ANIM_TIMER: usize = 14;
const TIMER_ID: usize = 3;

#[derive(Clone, Copy, PartialEq)]
enum Slider {
    Size,
    Tint,
    Gap,
    FpsSize,
    Summary,
}

#[derive(Clone, PartialEq)]
enum Act {
    /// A greyed control was clicked: say why it doesn't apply.
    Why(String),
    ShowScreen(i32),
    ShowSize(i32),
    VrrTip,
    CreditMark,
    VrrMin(i32),
    ClkWhy,
    PingTo(i32),
    EditIdleW,
    IdleAuto,
    PingOnline,
    Tab(u8),
    Metric(usize),
    FtNumber,
    LatFrom(i32), // latency from AUTO, REFLEX or PRESENTMON
    CbSafe(bool),
    BackupSave,
    BackupLoad,
    UpdateNow,         // look for a newer FrameLens now
    BenchImage,
    AnimAs(bool), // animation error: tick or untick AVERAGE (true) or REAL (false)

    FgTag,
    RealFps,
    EdgeLines(i32),
    Mix(bool),
    StyleAll(i32),
    StyleGroup(usize),
    StyleSec(usize, i32),
    Bg(i32),
    Hud(bool),
    GameName(bool),
    HwNames(i32),
    NamesSet(bool),
    FontFigures,
    LookBig,
    Compact,
    Horizontal(bool),
    Place(i32),
    Split(bool),
    SplitSel(usize),
    SplitPlace(usize, i32),
    SplitStyle(usize, i32),
    Nudge(i32, i32),
    Overlay,
    AppMenu,
    AppPage(u8),
    OpenSources,       // App settings, the Sources page
    HideNa,            // readings with no data leave the overlay
    WinSize(i32),      // this window: small, normal or large
    GameMode(i32),
    DeskMode(i32),
    QuietAlerts(i32),
    QuietDrops,
    QuietHold,
    StripPart(i32),
    DeskSummary,
    SummarySkip,
    EditPeek,
    UnitsSup(bool),
    AlertAll,
    SrcEdit,
    SrcTable,
    AlertOn(usize),
    EditLimit(usize, bool),
    Notify(u8),
    Slide(Slider, i32, i32), // which, track x0, x1 (window pixels)
    EditHotkey,
    OpenLog,
    ShowAs(u8),     // 2 VRAM GB, 3 VRAM %, 4 RAM GB, 5 RAM %
    Accent(i32),
    Font(i32),
    FpsPos(i32),
    FrameSlot(i32),
    FtgOn,

    FtgSlot(i32),
    ThrPanel,
    CardScroll(u8, i32), // a Sensors box scrolled: which box, rows (+ down)
    ThrAcross(bool),
    ThrSpot(i32),
    SrcMove(usize, i32),
    Unignore(String),
    IgnoreApp(String),
    ClearApps,
    AppsScroll(i32),
    AppHistDelete(String),
    EditIgnore,
    AddIgnore,
    HistGame(String),
    HistLevel(u8),     // the strip's scale: 0 years, 1 months, 2 weeks, 3 days
    HistPick(usize),   // a button on the strip's page
    HistCrumb(u8),     // back out along the trail
    HistSPage(i32),    // the strip's page
    HistCal(i32),      // 0 open or close the calendar, -1 / 1 its month
    HistDay(i32, u32, u32), // open a day
    HistHeat(bool),    // heatmap by hours (true) or real FPS
    Noop,
    CopyUse,           // put what FrameLens uses on the clipboard
    Outline(bool),     // No panel: outline (true) or shadow round the text
    DashOpen,          // open the dashboard window
    DashOn,            // the dashboard on or off (App settings)
    DashEdit,
    DashDim,
    DashFull,
    DashTick(usize),   // a reading on or off the dashboard
    DashPick(usize),   // open the colour picker for a reading
    DashCol(usize, u32),
    DashOledOk,
    HistOpen(i64), // 0: back to the game
    HistPage(i32),
    HistList(i32),
    HistSort(u8),      // History's games list: last played, most played, A to Z
    PaceOn,            // the frame pacing panel on or off
    PaceMins(i32),     // how long it covers
    PaceSpot(i32),     // where it sits
    PaceSize(i32),     // its size: small, normal, large, extra large
    EditHistSearch,    // typing in History's games search
    HistKeep(i32),     // how long minute detail is kept
    SetLog,            // the settings log on or off
    SetLogOpen,        // open its folder
    SetLogClear,       // delete it
    SetLogReport,      // a GitHub issue for the game in it, to paste it into
    SetSeen,           // the note about settings files has been read
    SetMore,           // read more about it (App settings, Backup)
    OnlineYes(String), // a close Steam match is this game
    OnlineNo(String),  // a Steam match isn't this game
    OnlineLook,        // online look up of pictures and requirements on or off
    OnlineClear,       // forget looked up matches and pictures
    ReadSettings,      // reading games' settings files on or off (beta)
    NvVsync,           // reading NVIDIA Control Panel's V-Sync on or off
    UpdateCheck,       // looking for a newer FrameLens on or off
    UpdateGet,         // open the download page for the newer version
    UpdateLater,       // not this version
    ReportGame(String), // a GitHub issue for a game's settings recipe
    HistPreset(String, i64),
    HistExport,
    HistDelete,
    PatchNotes,
    ProfDelete(String),
    ApplyOpen(Option<String>), // open the game list (with this game ticked)
    ApplyClose,
    ApplyDraft,
    ApplyPick(String),
    ApplySave,
    // the "apply these settings?" pop-up
    ApplyDraftNow,
    UiTheme(i32),
    Autostart(bool),
    ApplySaveNow(Vec<(String, String)>),
    ProfReplaceNow(String),
    ConfirmNo,
    ApplyScroll(i32),
    ProfUse(String, bool),
    ProfReplace(String),
    ProfRescan,
    BenchGame(String),
    BenchStart(u32),
    BenchStop,
    BenchFolder,
    BenchLen(i32),
    BenchView(i32),
    BenchMetric(i32),
    BenchBig,
    BenchPick(i64),
    BenchDelete(i64),
    EditLabel,
    TabScroll(i32),
    CpuAs(bool),
    StutMode(i32),
    StutSens(i32),
    StutFlash(i32),
    StutWhy,
    StutSound,
    HistStutView(bool),
    HistStutFix,
    HistStutScroll(i32),
    BenchListScroll(i32),
    BenchRunScroll(i32),
    EditBenchSearch,
    Nothing,
    GameOpen(String),
    GameBack,
    GameMake(String),
    GameHistory(String),
    GameBench(String),
    HwSeen,
    SensorList,
    IgnScroll(i32),
    GameArt(i32),
    ArtAgain,
    OpenUrl(String),
}

#[derive(Clone, PartialEq)]
enum Editing {
    None,
    Limit(usize, bool, String),
    Hotkey,
    PeekKey,
    Ignore(String),
    Label(String),
    BenchSearch(String),
    HistSearch(String),
    IdleW(String),
}

/// A held left press in a scrolling area (see PRESS).
struct Press {
    x0: i32,
    y0: i32,
    last_y: i32,
    act: Act,
    step: f64,
    moved: bool,
    acc: f64,
}

struct Ui {
    hwnd: HWND,
    k: f64,
    tab: u8,
    cv: Option<Canvas>,
    /// Each tab's height last time it was drawn, and how far it's scrolled.
    tab_h: [f64; 9],
    scroll: [f64; 9],
    tall: Option<Canvas>,
    hits: Vec<(RECT, Act)>,
    edit: Editing,
    drag: Option<Act>,
    /// The window shows part of the picture when it's shorter: how far down
    /// (pixels), and how tall the part shown is.
    wy: i32,
    view_h: i32,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui { hwnd: null_mut(), k: 1.0, tab: 0, cv: None, tab_h: [0.0; 9], scroll: [0.0; 9], tall: None,
                                               hits: Vec::new(),
                                               edit: Editing::None, drag: None, wy: 0, view_h: 0 });
}

/// A view onto the canvas in the mockup's units (1600 × 900).
struct P<'a> {
    cv: &'a mut Canvas,
    k: f64,
    hits: &'a mut Vec<(RECT, Act)>,
    /// The lowest point drawn so far, so a tab knows when it needs scrolling.
    maxy: f64,
    /// Controls drawn now don't work with the current choice: why. They're
    /// greyed with stripes, and a click says why instead of doing nothing.
    off: Option<String>,
}

/// The last "not available" note and when it was asked for.
static WHY: std::sync::Mutex<Option<(String, std::time::Instant)>> = std::sync::Mutex::new(None);

thread_local! {
    /// The themed styles' samples on the Look tab, drawn once.
    static THEME_SAMPLES: std::cell::RefCell<std::collections::HashMap<(u8, i32, i32), Canvas>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    /// Lists the mouse wheel scrolls: where each is, and what one notch down does.
    static WHEEL: std::cell::RefCell<Vec<(RECT, Act, f64)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// A left press inside a scrolling area: held and moved, it drags the
    /// area; let go without moving, it's an ordinary click.
    static PRESS: std::cell::RefCell<Option<Press>> = const { std::cell::RefCell::new(None) };
}

impl P<'_> {
    fn s(&self, v: f64) -> i32 {
        (v * self.k).round() as i32
    }
    fn fill(&mut self, x: f64, y: f64, w: f64, h: f64, rgb: u32) {
        self.maxy = self.maxy.max(y + h);
        let (a, b, c, d) = (self.s(x), self.s(y), self.s(x + w) - self.s(x), self.s(y + h) - self.s(y));
        self.cv.fill(a, b, c, d, rgb, 1.0);
    }
    fn fill_a(&mut self, x: f64, y: f64, w: f64, h: f64, rgb: u32, a: f32) {
        self.maxy = self.maxy.max(y + h);
        let (px, py, pw, ph) = (self.s(x), self.s(y), self.s(x + w) - self.s(x), self.s(y + h) - self.s(y));
        self.cv.fill(px, py, pw, ph, rgb, a);
    }
    /// A solid outline the same number of pixels thick on every side,
    /// whatever the window's zoom.
    fn outline(&mut self, x: f64, y: f64, w: f64, h: f64, thick: f64, rgb: u32) {
        self.maxy = self.maxy.max(y + h);
        let (a, b, c, d) = (self.s(x), self.s(y), self.s(x + w) - self.s(x), self.s(y + h) - self.s(y));
        let t = self.s(thick).max(1);
        self.cv.fill(a, b, c, t, rgb, 1.0);
        self.cv.fill(a, b + d - t, c, t, rgb, 1.0);
        self.cv.fill(a, b, t, d, rgb, 1.0);
        self.cv.fill(a + c - t, b, t, d, rgb, 1.0);
    }
    fn border(&mut self, x: f64, y: f64, w: f64, h: f64, rgb: u32) {
        self.maxy = self.maxy.max(y + h);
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
        self.maxy = self.maxy.max(y + h);
        let (a, b, c, d) = (self.s(x), self.s(y), self.s(x + w) - self.s(x), self.s(y + h) - self.s(y));
        let p = self.s(px);
        self.cv.text(a, b, c, d, s, face, p, rgb, align);
    }
    fn width(&self, s: &str, face: Face, px: f64) -> f64 {
        draw::measure(s, face, self.s(px)).0 as f64 / self.k
    }
    fn hit(&mut self, x: f64, y: f64, w: f64, h: f64, a: Act) {
        // a control that doesn't apply says why instead
        let a = match &self.off {
            Some(why) => Act::Why(why.clone()),
            None => a,
        };
        self.hits.push((RECT { left: self.s(x), top: self.s(y), right: self.s(x + w), bottom: self.s(y + h) }, a));
    }
    /// Diagonal stripes: the mark of a control that doesn't apply.
    fn stripes(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let mut i = -h;
        while i < w {
            // short steps along each stripe, clipped to the box
            let mut t = 0.0;
            while t < h {
                let px = x + i + t;
                if px >= x && px < x + w - 1.0 {
                    self.fill_a(px, y + h - t - 2.0, 2.0, 2.0, 0xFFFFFF, 0.07);
                }
                t += 2.0;
            }
            i += 7.0;
        }
    }
    /// A list the mouse wheel scrolls; `down` is what one notch down does
    /// (its number is turned round for up), `step` how tall one notch is
    /// (for dragging it with the mouse held down).
    fn wheel(&mut self, x: f64, y: f64, w: f64, h: f64, down: Act, step: f64) {
        let r = RECT { left: self.s(x), top: self.s(y), right: self.s(x + w), bottom: self.s(y + h) };
        let st = step * self.k;
        WHEEL.with(|z| z.borrow_mut().push((r, down, st)));
    }
    /// A thin scroll bar: where the shown rows sit in the whole list.
    fn scrollbar(&mut self, x: f64, y: f64, h: f64, first: usize, shown: usize, total: usize) {
        if total <= shown || total == 0 {
            return;
        }
        self.fill_a(x, y, 4.0, h, 0xFFFFFF, 0.06);
        let th = (h * shown as f64 / total as f64).max(24.0);
        let ty = y + (h - th) * first as f64 / (total - shown).max(1) as f64;
        self.fill(x, ty, 4.0, th, lime());
    }
    /// A button: lime when chosen.
    fn button(&mut self, x: f64, y: f64, w: f64, h: f64, label: &str, on: bool, px: f64, a: Act) {
        if self.off.is_some() {
            // greyed: striped, the chosen one only outlined in a dull lime
            self.fill(x, y, w, h, 0x0E1217);
            self.stripes(x, y, w, h);
            self.border(x, y, w, h, if on { 0x4A5A26 } else { 0x222A33 });
            self.text(x, y, w, h, label, Face::Semi, px, 0x4F5965, CENTRE);
            self.hit(x, y, w, h, a);
            return;
        }
        if on {
            self.fill(x, y, w, h, lime());
            self.text(x, y, w, h, label, Face::Bold, px, ink(), CENTRE);
        } else {
            self.border(x, y, w, h, LINE2);
            self.text(x, y, w, h, label, Face::Semi, px, TEXT, CENTRE);
        }
        self.hit(x, y, w, h, a);
    }
    /// A tick box.
    fn tick(&mut self, x: f64, y: f64, size: f64, on: bool) {
        if self.off.is_some() {
            // greyed: a dull box, a dull tick
            self.fill(x, y, size, size, 0x0E1217);
            self.border(x, y, size, size, 0x2A323C);
            if on {
                let pts = [(x + size * 0.22, y + size * 0.52), (x + size * 0.43, y + size * 0.72), (x + size * 0.8, y + size * 0.28)];
                let p: Vec<(f32, f32)> = pts.iter().map(|(a, b)| ((a * self.k) as f32, (b * self.k) as f32)).collect();
                let w = (size * 0.16 * self.k) as f32;
                self.cv.polyline(&p, w, 0x4F5965, 1.0);
            }
            return;
        }
        if on {
            self.fill(x, y, size, size, lime());
            let pts = [(x + size * 0.22, y + size * 0.52), (x + size * 0.43, y + size * 0.72), (x + size * 0.8, y + size * 0.28)];
            let p: Vec<(f32, f32)> = pts.iter().map(|(a, b)| ((a * self.k) as f32, (b * self.k) as f32)).collect();
            let w = (size * 0.16 * self.k) as f32;
            self.cv.polyline(&p, w, ink(), 1.0);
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
        if let Some(why) = self.off.clone() {
            self.fill(x, y, w, 4.0, 0x1A212B);
            self.fill(x, y, w * f, 4.0, 0x3A4450);
            self.fill(x + w * f - 6.0, y - 6.0, 12.0, 16.0, 0x3A4450);
            self.hit(x - 8.0, y - 12.0, w + 16.0, 28.0, Act::Why(why));
            return;
        }
        self.fill(x, y, w, 4.0, 0x1A212B);
        self.fill(x, y, w * f, 4.0, lime());
        self.fill(x + w * f - 6.0, y - 6.0, 12.0, 16.0, lime());
        let (x0, x1) = (self.s(x), self.s(x + w));
        self.hit(x - 8.0, y - 14.0, w + 16.0, 32.0, Act::Slide(which, x0, x1));
    }
    fn scene(&mut self, x: f64, y: f64, w: f64, h: f64) {
        // a picture of a game: never in the light theme's colours
        let light = std::mem::replace(&mut self.cv.light, false);
        self.scene_at(x, y, w, h);
        self.cv.light = light;
    }
    fn scene_at(&mut self, x: f64, y: f64, w: f64, h: f64) {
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
        _ => "Details from the GPU driver".into(),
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
}

/// The game running now: its name and exe (empty when none).
fn now_playing() -> Now {
    let (fs, _, _) = crate::frames::current(0.0);
    match fs {
        Some(f) => Now { game: crate::game_title(f.pid, &f.exe), exe: f.exe.clone() },
        None => Now { game: String::new(), exe: String::new() },
    }
}

fn value_text(key: &str) -> String {
    crate::overlay::text_now(key)
}

/// Sensors, at the foot: ticked readings that are waiting for HWiNFO64.
fn hwinfo_note(p: &mut P, st: &Settings) {
    let n = METRICS.iter().enumerate()
        .filter(|(i, m)| m.group > 0 && st.on[*i] && settings::fan_slot(*i).is_none()
                && crate::overlay::no_data(m.key) && source_of(m.key).contains("HWiNFO"))
        .count();
    if n == 0 {
        return;
    }
    let running = crate::sensors::found().lock().unwrap().hwinfo;
    let t = if running {
        // HWiNFO is there: these are readings it doesn't have on this PC
        format!("HWiNFO64 doesn't report {n} ticked reading{} on this PC", if n == 1 { "" } else { "s" })
    } else {
        format!("{n} ticked reading{} need{} HWiNFO64 (free): run it with Shared Memory Support on", if n == 1 { "" } else { "s" }, if n == 1 { "s" } else { "" })
    };
    let link = "HOW TO SET IT UP \u{203a}";
    let lw = p.width(link, Face::Bold, 11.0);
    let tw = p.width(&t, Face::Medium, 11.0);
    let x1 = 1568.0;
    p.text(x1 - lw, 936.0, lw, 18.0, link, Face::Bold, 11.0, AMBER, LEFT);
    p.hit(x1 - lw - 6.0, 932.0, lw + 12.0, 26.0, Act::OpenSources);
    p.text(x1 - lw - 14.0 - tw, 936.0, tw, 18.0, &t, Face::Medium, 11.0, MUTED, LEFT);
}

fn source_of(key: &str) -> String {
    let fd = crate::sensors::found().lock().unwrap().clone();
    if ["fps", "ft", "low1", "low01", "gpu_busy", "cpu_busy", "bottleneck", "session", "stutters", "anim"].contains(&key) {
        return "PresentMon".into();
    }
    if key == "threads" {
        return "Windows".into();
    }
    if key == "lat" {
        return "PresentMon or Reflex".into();
    }
    if let Some((_, s)) = fd.from.iter().find(|(k, _)| *k == key) {
        return s.to_string();
    }
    // not something HWiNFO64 would add: the hardware doesn't have it
    let builtin = crate::sensors::gpu_builtin();
    match key {
        "gpu_hot" | "gpu_mem" | "gpu_fan" | "pin16v" if builtin => return "not on built-in graphics".into(),
        "pin16v" => return "16-pin power plug only \u{b7} needs HWiNFO64".into(),
        _ => {}
    }
    match key {
        "gpu_hot" | "gpu_mem" | "cpu_t" => "needs HWiNFO64, GPU-Z or Afterburner".into(),
        "cpu_pwr" | "pin16" | "pin16v" | "cpu_clk" => "needs HWiNFO64".into(),
        "fan1" | "fan2" | "fan3" | "fan4" | "fan5" | "fan6" | "fan7" | "fan8" => "needs HWiNFO64, AIDA64 or LibreHardwareMonitor".into(),
        "ram_t" => "needs HWiNFO64 and DDR5".into(),
        "ram_rd" | "ram_wr" => "needs HWiNFO64 (DRAM bandwidth)".into(),
        "sys_pwr" => "estimate: needs GPU and CPU power".into(),
        "battery" => "laptops and handhelds only".into(),
        "gpu_clk" | "mem_clk" | "gpu_fan" => "needs HWiNFO64 or the GPU driver".into(),
        _ => "not available".into(),
    }
}

// ---- the tabs --------------------------------------------------------------------

/// Sent by a newly started copy: please close.
pub const WM_EXIT_APP: u32 = WM_APP + 77;

const TABS: [&str; 8] = ["SENSORS", "LOOK", "PLACE", "ALERTS", "SOURCES", "HISTORY", "BENCHMARK", "GAMES"];
const TITLES: [&str; 8] = ["SENSOR LOADOUT", "OVERLAY LOOK", "OVERLAY PLACEMENT", "ALERTS", "DATA SOURCES", "GAME HISTORY", "BENCHMARKS", "GAMES"];

/// The logo, 128 x 128 RGBA, for the settings window's header.
static LOGO: &[u8] = include_bytes!("../assets/logo128.rgba");

/// The App settings column is open (it shows as tab 8).
const APP_TAB: u8 = 8;
thread_local! {
    /// Alert rows show their part (GPU, CPU) with the name: the short list mixes parts.
    static ALERT_GROUP_NAMES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// App settings, Alerts: every reading shown, not just the ones that are on.
static ALERT_ALL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// App settings, Sources: changing the order (arrows), and the full table.
static SRC_EDIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SRC_TABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The tab to go back to when the App settings column closes.
static LAST_TAB: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Which App settings page is open: 0 Overlay, 1 While gaming, 2 On the desktop,
/// 3 Hotkeys, 4 Backup and restore, 5 About.
static APP_PAGE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn header(p: &mut P, tab: u8) {
    let k = p.k;
    // the App settings button: three dots, a cross while the column is open
    let open = tab == APP_TAB;
    let (bx, by, bs) = (32.0, 39.0, 40.0);
    if open {
        p.fill(bx, by, bs, bs, lime());
        let c = ink();
        let (cx, cy, r) = ((bx + bs / 2.0) * k, (by + bs / 2.0) * k, 7.0 * k);
        let w = (2.4 * k) as f32;
        p.cv.polyline(&[((cx - r) as f32, (cy - r) as f32), ((cx + r) as f32, (cy + r) as f32)], w, c, 1.0);
        p.cv.polyline(&[((cx - r) as f32, (cy + r) as f32), ((cx + r) as f32, (cy - r) as f32)], w, c, 1.0);
    } else {
        p.border(bx, by, bs, bs, LINE2);
        for i in 0..3 {
            let d = 5.0;
            let (dx, dy) = (bx + bs / 2.0 - d / 2.0 + (i as f64 - 1.0) * 9.0, by + bs / 2.0 - d / 2.0);
            p.cv.round_rect(p.s(dx), p.s(dy), p.s(d), p.s(d), (d * k / 2.0) as f32, TEXT, 1.0);
        }
    }
    p.hit(bx, by, bs, bs, Act::AppMenu);
    p.cv.image((84.0 * k) as i32, (30.0 * k) as i32, (58.0 * k) as i32, LOGO, 128, 128);
    p.text(154.0, 28.0, 400.0, 16.0, "FRAMELENS // FPS", Face::Semi, 12.0, lime(), LEFT);
    let title = if open { "APP SETTINGS" } else { TITLES[tab as usize] };
    p.text(154.0, 46.0, 700.0, 42.0, title, Face::Bold, 34.0, TEXT, LEFT);
    let mut x = 1568.0;
    for i in (0..TABS.len()).rev() {
        // Alerts and Sources live in App settings now
        if i == 3 || i == 4 {
            continue;
        }
        let w = p.width(TABS[i], Face::Semi, 13.0) + 30.0;
        x -= w;
        p.button(x, 56.0, w, 34.0, TABS[i], i as u8 == tab, 13.0, Act::Tab(i as u8));
        x -= 4.0;
    }
    let _ = x;
    if settings::get_normal().dash {
        // beside the page title, well away from the tabs
        let l = "DASHBOARD";
        let w = p.width(l, Face::Semi, 12.0) + 26.0;
        let tx = 154.0 + p.width(title, Face::Bold, 34.0) + 22.0;
        p.button(tx, 53.0, w, 30.0, l, dash_is_open(), 12.0, Act::DashOpen);
    }
    // a newer FrameLens is out: a small lime note under the title
    if let Some((v, _)) = crate::update::newer() {
        let l = format!("FRAMELENS {v} IS OUT \u{b7} DOWNLOAD");
        let w = p.width(&l, Face::Bold, 10.5) + 20.0;
        p.fill(154.0 + 260.0, 24.0, w, 22.0, lime());
        p.text(154.0 + 260.0, 24.0, w, 22.0, &l, Face::Bold, 10.5, 0x07090C, CENTRE);
        p.hit(154.0 + 260.0, 24.0, w, 22.0, Act::UpdateGet);
    }
    p.fill(32.0, 100.0, 1536.0, 1.0, LINE);
    // Sensors, Look and Place show your normal settings: save them to a game
    if tab <= 2 {
        let games = found_games();
        let first = games.first().map(|g| g.1.clone());
        let lab = match &first {
            Some(n) => format!("APPLY TO {}", short_name(n, 30).to_uppercase()),
            None => "APPLY TO A GAME".to_string(),
        };
        let bw = p.width(&lab, Face::Bold, 11.5) + 50.0;
        let open = APPLY.lock().unwrap().is_some();
        let draft = settings::draft_info();
        // a profile being shown: the button saves into it
        let (lab, bw) = match &draft {
            Some((n, _)) => {
                let l = format!("APPLY TO {}", short_name(n, 30).to_uppercase());
                let w = p.width(&l, Face::Bold, 11.5) + 50.0;
                (l, w)
            }
            None => (lab, bw),
        };
        let dirty = draft.as_ref().map_or(false, |d| d.1);
        let main_act = if draft.is_some() { Act::ApplyDraft } else { Act::ApplyOpen(games.first().map(|g| g.0.clone())) };
        p.button(1568.0 - bw, 16.0, bw - 20.0, 30.0, &lab, !open, 11.5, main_act);
        if dirty {
            // unsaved changes: the button glows so it's easy to find
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
            let glow = 0.35 + 0.35 * (t * std::f64::consts::TAU * 0.8).sin().abs();
            let (bx, by, bw2, bh) = (1568.0 - bw - 3.0, 13.0, bw - 14.0, 36.0);
            p.cv.round_frame((bx * p.k) as i32, (by * p.k) as i32, (bw2 * p.k) as i32, (bh * p.k) as i32, (4.0 * p.k) as f32,
                             (2.0 * p.k) as f32, profile_colour(), glow as f32);
        }
        // the arrow that opens the list of games
        p.button(1568.0 - 22.0, 16.0, 22.0, 30.0, "", !open, 11.5, Act::ApplyOpen(games.first().map(|g| g.0.clone())));
        let (ax, ay, k) = (1568.0 - 11.0, 31.0, p.k as f32);
        let col = if open { TEXT } else { ink() };
        p.cv.fill_poly(&[((ax - 5.0) as f32 * k, (ay - 2.5) as f32 * k), ((ax + 5.0) as f32 * k, (ay - 2.5) as f32 * k), (ax as f32 * k, (ay + 3.5) as f32 * k)], col, 1.0);
        let (note, ncol) = if let Some(n) = settings::draft_note() {
            (n, if dirty { AMBER } else { lime() })
        } else {
            match &draft {
                Some((_, true)) => ("Unsaved changes: press Apply to keep them".to_string(), AMBER),
                Some((n, false)) => (format!("Showing the {} profile", short_name(n, 34)), profile_colour()),
                None => ("These are your normal settings".to_string(), MUTED),
            }
        };
        // the running game's profile, ON or OFF, beside APPLY (ON uses it, OFF
        // your normal settings; the profile is kept either way)
        let mut right = 1568.0 - bw - 12.0;
        let np = now_playing();
        if let Some(pf) = (!np.exe.is_empty()).then(|| settings::profile_of(&np.exe)).flatten() {
            p.fill(right, 20.0, 1.0, 22.0, LINE2);
            right -= 12.0 + 104.0;
            p.button(right, 16.0, 52.0, 30.0, "ON", pf.auto, 11.0, Act::ProfUse(pf.key.clone(), true));
            p.button(right + 52.0, 16.0, 52.0, 30.0, "OFF", !pf.auto, 11.0, Act::ProfUse(pf.key.clone(), false));
            let lw = p.width("PROFILE", Face::Semi, 11.0);
            right -= 10.0 + lw;
            p.text(right, 16.0, lw, 30.0, "PROFILE", Face::Semi, 11.0, MUTED, LEFT);
            right -= 12.0;
        }
        p.text(right - 418.0, 16.0, 418.0, 30.0, &note, Face::Semi, 12.0, ncol, RIGHT);
    }
}

/// A game name cut to fit.
fn short_name(n: &str, max: usize) -> String {
    if n.chars().count() <= max { n.to_string() } else { format!("{}\u{2026}", n.chars().take(max - 1).collect::<String>()) }
}

/// The Look tab's open group of styles (None: the group of the style in use).
static LOOK_GROUP: std::sync::Mutex<Option<usize>> = std::sync::Mutex::new(None);

fn tab_sensors(p: &mut P, st: &Settings, ed: &Editing) {
    // your idle watts belong to the PC, not to a game profile
    let idle_w = settings::get_normal().pc_idle_w;
    let np = now_playing();
    // now playing: a dark box like the sensor boxes, the accent on top only
    p.card(32.0, 116.0, 1536.0, 70.0, CARD, LINE);
    p.fill(32.0, 116.0, 1536.0, 2.0, st.accent());
    // the game's banner (or icon) at the left of the card
    let mut tx = 56.0;
    if !np.exe.is_empty() {
        crate::art::note_exe(&np.exe);
        let key = history::key_of(&np.exe);
        use crate::art::Kind;
        if let Some((k, img)) = crate::art::first(&key, &[Kind::Banner, Kind::Hero, Kind::Icon]) {
            let w = if k == Kind::Icon { 54.0 } else { 116.0 };
            p.fill(42.0, 124.0, w, 54.0, INK);
            if k == Kind::Icon {
                p.art(46.0, 128.0, 46.0, 46.0, &img, false, 1.0);
            } else {
                p.art(42.0, 124.0, w, 54.0, &img, true, 1.0);
            }
            tx = 42.0 + w + 16.0;
        }
    }
    p.text(tx, 126.0, 300.0, 16.0, "NOW PLAYING", Face::Semi, 11.0, MUTED, LEFT);
    let game = if np.game.is_empty() { "Waiting for a game" } else { &np.game };
    p.text(tx, 142.0, 900.0 - tx, 32.0, game, Face::Bold, 22.0, if np.game.is_empty() { MUTED } else { TEXT }, LEFT);
    if !np.exe.is_empty() {
        // total play time from History (it saves each minute as it goes), this session under it
        let key = history::key_of(&np.exe);
        let session = crate::frames::current(0.0).0.map_or(0, |f| f.session_s) as f32;
        let total = history::games().iter().find(|g| g.key == key).map_or(0.0, |g| g.secs).max(session);
        p.fill(944.0, 128.0, 1.0, 46.0, LINE);
        p.text(966.0, 126.0, 260.0, 16.0, "TOTAL PLAYTIME", Face::Semi, 11.0, MUTED, LEFT);
        p.text(966.0, 141.0, 260.0, 24.0, &history::played(total), Face::Bold, 18.0, TEXT, LEFT);
        p.text(966.0, 163.0, 260.0, 16.0, &format!("This session {}", history::played(session)), Face::Medium, 11.5, MUTED, LEFT);
    }

    // one column per piece of hardware; CPU with SSD, System with Cooling
    let (gpu, cpu, ssd, _) = names3();
    let (gd, cd, sd) = details();
    let grp = |g: usize| -> Vec<usize> { (0..METRICS.len()).filter(|&i| METRICS[i].group == g).collect() };
    // only fans a tool has reported spinning, each under that tool's name;
    // nothing listed when none can be detected
    let fan_n = (0..crate::sensors::FAN_SLOTS).filter(|&k| crate::sensors::fan_name(k).is_some()).count();
    let tool = crate::sensors::fan_source();
    let fans = match (fan_n, tool) {
        (0, _) => "No fans detected".to_string(),
        (1, t) => format!("1 fan \u{b7} names from {t}"),
        (n, t) => format!("{n} fans \u{b7} names from {t}"),
    };
    let cooling: Vec<usize> = grp(4).into_iter()
        .filter(|&i| settings::fan_slot(i).map_or(false, |k| crate::sensors::fan_name(k).is_some()))
        .collect();
    // a reading's sub-readings sit straight under it, and only while it's on
    let st_on = |k: &str| st.on[settings::metric(k)];
    let with_subs = |g: usize| -> Vec<usize> {
        let base: Vec<usize> = grp(g).into_iter().filter(|&i| settings::parent_of(METRICS[i].key).is_none()).collect();
        let mut out = Vec::new();
        for i in base {
            out.push(i);
            if st_on(METRICS[i].key) {
                out.extend((0..METRICS.len()).filter(|&j| settings::parent_of(METRICS[j].key) == Some(METRICS[i].key)));
            }
        }
        out
    };
    let is_net = |i: &usize| matches!(METRICS[*i].key, "ping" | "jitter" | "loss");
    let cards: Vec<(usize, &str, String, String, Vec<usize>)> = vec![
        (0, "FRAME", "Frame timing".into(), "From PresentMon".into(), with_subs(0)),
        (1, "GPU", gpu, gd, with_subs(1)),
        (1, "NETWORK", "Connection".into(), "Ping, jitter and lost packets".into(), grp(3).into_iter().filter(is_net).collect()),
        (2, "CPU", cpu, cd, with_subs(2)),
        (3, "SYSTEM", "This PC".into(), "RAM, power and the time".into(), grp(3).into_iter().filter(|i| !is_net(i)).collect()),
        (3, "COOLING", "Fans".into(), fans, cooling),
        (2, "SSD", ssd, sd, grp(5)),
    ];
    let cw = (1536.0 - 42.0) / 4.0;
    let row_h = 42.0;
    // each reading with what sits under it (SHOW AS, PANEL...), as one block
    // cleaner: a reading's display options only show while it's ticked
    // (frame time and CPU keep theirs: the graph and the thread panel have
    // their own switches there)
    let on_k = |key: &str| st.on[settings::metric(key)];
    let block_h = |key: &str| -> f64 {
        let mut h = row_h;
        let opts = on_k(key);
        if opts && matches!(key, "ft" | "fps" | "vram" | "ram" | "cpu_clk" | "cpu" | "anim" | "lat" | "gpu_clk" | "self") {
            h += 34.0;
        }
        if key == "ping" && on_k(key) {
            h += 68.0;
        }
        if key == "sys_pwr" && on_k(key) {
            h += 34.0;
        }
        if key == "ft" && opts {
            // the graph's status line, and the frame pacing panel's switch and
            // how long (where the graph and the pacing panel go is on Place)
            h += 22.0 + row_h + if st.pace_on { 34.0 } else { 0.0 };
        }
        if key == "cpu" && opts {
            // the thread panel's switch (how and where it shows is on Place)
            h += row_h;
        }
        h
    };
    // every box ends on one line: the tallest column sets it, up to the
    // bottom of the window; a box with more than fits scrolls
    const TOP_Y: f64 = 204.0;
    const LAST_Y: f64 = 924.0;
    let gap = 12.0;
    let natural = |items: &Vec<usize>| -> f64 { 80.0 + items.iter().map(|&i| block_h(METRICS[i].key)).sum::<f64>() + 10.0 };
    let mut col_need = [0.0f64; 4];
    let mut col_cards = [0usize; 4];
    for (col, _, _, _, items) in cards.iter() {
        col_need[*col] += natural(items) + if col_cards[*col] > 0 { gap } else { 0.0 };
        col_cards[*col] += 1;
    }
    let end_y = (TOP_Y + col_need.iter().cloned().fold(0.0, f64::max)).min(LAST_Y);
    // each box's height: in a column of two, the first keeps what it needs
    // (leaving the second at least 270 or what it needs, so it isn't cramped),
    // the last stretches
    let mut heights = vec![0.0f64; cards.len()];
    for c in 0..4 {
        let idx: Vec<usize> = (0..cards.len()).filter(|&j| cards[j].0 == c).collect();
        let room = end_y - TOP_Y - gap * (idx.len() as f64 - 1.0).max(0.0);
        let mut left = room;
        for (n, &j) in idx.iter().enumerate() {
            let need = natural(&cards[j].4);
            // never smaller than its tallest reading, so a box is never empty
            let least = |q: usize| 90.0 + cards[q].4.iter().map(|&i| block_h(METRICS[i].key)).fold(0.0, f64::max);
            if n + 1 == idx.len() {
                heights[j] = left.max(least(j));
            } else {
                let rest: f64 = idx[n + 1..].iter().map(|&q| natural(&cards[q].4).min(270.0).max(least(q))).sum::<f64>();
                heights[j] = need.min(left - rest).max(least(j));
                left -= heights[j];
            }
        }
    }
    let mut col_y = [TOP_Y; 4];
    let mut firsts = *CARD_FIRST.lock().unwrap();
    for (ci_card, (col, kind, name, detail, items)) in cards.iter().enumerate() {
        let ci = *col;
        let x = 32.0 + ci as f64 * (cw + 14.0);
        let y = col_y[ci];
        let h = heights[ci_card];
        p.card(x, y, cw, h, CARD, LINE);
        p.fill(x, y, cw, 2.0, st.accent());
        // the box beside the name: outlined in the maker's colour for the GPU
        // and CPU (never changes with the accent), else in the accent
        let brand = match *kind { "GPU" => crate::overlay::brand_bar(1), "CPU" => crate::overlay::brand_bar(2), _ => None };
        let bc = brand.unwrap_or(lime());
        p.fill(x + 16.0, y + 19.0, 40.0, 40.0, 0x161D26);
        // solid and even on every side, whatever the window's zoom
        p.outline(x + 16.0, y + 19.0, 40.0, 40.0, 2.0, bc);
        p.fill(x + 30.0, y + 33.0, 12.0, 12.0, bc);
        p.text(x + 68.0, y + 12.0, cw - 80.0, 16.0, kind, Face::Semi, 11.0, MUTED, LEFT);
        p.text(x + 68.0, y + 27.0, cw - 80.0, 22.0, name, Face::Bold, 16.0, TEXT, LEFT);
        p.text(x + 68.0, y + 48.0, cw - 80.0, 18.0, detail, Face::Medium, 12.0, MUTED, LEFT);
        p.fill(x, y + 76.0, cw, 1.0, LINE);
        // no fans detected: say what can report them, and list nothing
        if items.is_empty() && *kind == "COOLING" {
            p.text(x + 20.0, y + 90.0, cw - 40.0, 20.0, "Your fans show once one of these shares them:",
                   Face::Medium, 12.0, MUTED, LEFT);
            p.text(x + 20.0, y + 110.0, cw - 40.0, 20.0, "HWiNFO64 or AIDA64 (shared memory on),",
                   Face::Medium, 12.0, FAINT, LEFT);
            p.text(x + 20.0, y + 128.0, cw - 40.0, 20.0, "or LibreHardwareMonitor (web server on).",
                   Face::Medium, 12.0, FAINT, LEFT);
        }
        // which readings fit, from the scrolled-to one
        let mut body = h - 80.0 - 10.0;
        let hs: Vec<f64> = items.iter().map(|&i| block_h(METRICS[i].key)).collect();
        let fit_from = |body: f64| {
            let mut last_first = items.len();
            let mut acc = 0.0;
            while last_first > 0 && acc + hs[last_first - 1] <= body + 0.5 {
                acc += hs[last_first - 1];
                last_first -= 1;
            }
            last_first
        };
        let mut last_first = fit_from(body);
        if last_first > 0 {
            // a box with more than fits keeps a line at its foot saying so
            body -= 24.0;
            last_first = fit_from(body);
        }
        let mut first = firsts[ci_card.min(6)].min(last_first).min(items.len().saturating_sub(1));
        let fits = |first: usize| {
            let (mut shown, mut used) = (0usize, 0.0);
            for k2 in first..items.len() {
                if shown > 0 && used + hs[k2] > body + 0.5 {
                    break;
                }
                used += hs[k2];
                shown += 1;
            }
            shown
        };
        let mut shown = fits(first);
        if std::mem::take(&mut REVEAL.lock().unwrap()[ci_card.min(6)]) && first + shown < items.len() && first > 0 {
            let k = first + shown;
            let was = first - 1;
            let mut f2 = was;
            while k >= f2 + fits(f2) && f2 < k && f2 < last_first {
                f2 += 1;
            }
            first = f2.max(first).min(last_first);
            shown = fits(first);
        }
        // the reading just ticked: scroll just enough that all of it shows
        let keep = *KEEP_IN_VIEW.lock().unwrap();
        if let Some(k) = keep.and_then(|m| items.iter().position(|&i| i == m)) {
            if k < first {
                first = k;
            }
            while k >= first + shown && first < k {
                first += 1;
                shown = fits(first);
            }
            shown = fits(first);
            *KEEP_IN_VIEW.lock().unwrap() = None;
        }
        firsts[ci_card.min(6)] = first;
        if last_first > 0 {
            // the whole box scrolls with the wheel, heading and foot included
            p.wheel(x, y, cw, h, Act::CardScroll(ci_card as u8, 1), row_h);
            p.scrollbar(x + cw - 7.0, y + 82.0, body - 6.0, first, shown, items.len());
        }
        let mut ry = y + 80.0;
        for &i in items.iter().skip(first).take(shown) {
            let m = &METRICS[i];
            let on = st.on[i];
            // a sub-reading sits indented under the one it belongs to
            let ind = if settings::parent_of(m.key).is_some() { 24.0 } else { 0.0 };
            let x = x + ind;
            let cw = cw - ind;
            p.tick(x + 16.0, ry + 12.0, 18.0, on);
            // cleaner: the source line only when the reading needs something
            // (where each reading comes from is in App settings, Sources)
            let src = source_of(m.key);
            let mut needs = src.starts_with("needs") || src.contains("not") || src.contains("isn't");
            // the network readings say where the pings go
            let src = if matches!(m.key, "ping" | "jitter" | "loss") && on {
                let n = crate::net::now();
                needs = true;
                if n.to.is_empty() { "Windows ping \u{b7} starting".to_string() }
                else if st.ping_online && !n.online { format!("online games only \u{b7} to {}", n.to.split(" (").next().unwrap_or(&n.to)) }
                else { format!("to {}", n.to) }
            } else if m.key == "pin16v" {
                // which cables this card has, found by itself
                needs = true;
                if crate::sensors::no_cables() {
                    "no power cable: this graphics chip is powered by the board".to_string()
                } else if let Some(c) = crate::sensors::cables() {
                    format!("{} \u{b7} voltage and power", c.name)
                } else if crate::sensors::found().lock().unwrap().hwinfo {
                    "your card doesn't report its cables".to_string()
                } else {
                    src
                }
            } else if m.key == "sys_pwr" && on {
                needs = true;
                if idle_w > 0 { format!("your idle {} W + live CPU and GPU", idle_w) }
                else { "estimate \u{b7} add your idle watts below".to_string() }
            } else { src };
            if needs {
                p.text(x + 44.0, ry + 2.0, cw - 170.0, 22.0, &settings::metric_full(i), Face::Semi, 14.0, if on { TEXT } else { MUTED }, LEFT);
                p.text(x + 44.0, ry + 21.0, cw - 170.0, 16.0, &src, Face::Medium, 11.0, FAINT, LEFT);
            } else {
                p.text(x + 44.0, ry, cw - 170.0, row_h, &settings::metric_full(i), Face::Semi, 14.0, if on { TEXT } else { MUTED }, LEFT);
            }
            let v = value_text(m.key);
            p.text(x + cw - 140.0, ry, 124.0, row_h, &v, Face::Mono, 14.0, if on && v != "--" { m.colour } else { 0x4A5563 }, RIGHT);
            p.fill(x + 16.0, ry + row_h - 1.0, cw - 32.0, 1.0, LINE3);
            p.hit(x + 10.0, ry, cw - 20.0, row_h, Act::Metric(i));
            ry += row_h;
            let opts = on;
            if opts && m.key == "gpu_clk" {
                // why the clock is held back, in place of MHz (NVIDIA's own reasons)
                p.tick(x + 44.0, ry + 9.0, 16.0, st.clk_why);
                p.text(x + 66.0, ry, cw - 80.0, 34.0, "SHOW WHY IT DROPS", Face::Semi, 12.0, TEXT, LEFT);
                p.text(x + 66.0, ry, cw - 82.0, 34.0, "HOT \u{b7} PWR \u{b7} LIM", Face::Mono, 11.0, FAINT, RIGHT);
                p.hit(x + 40.0, ry, cw - 56.0, 34.0, Act::ClkWhy);
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
            }
            if on && m.key == "sys_pwr" {
                // the whole PC at idle, from a wall meter: makes PC power this PC's own
                p.text(x + 44.0, ry, 140.0, 34.0, "YOUR PC AT IDLE", Face::Semi, 12.0, MUTED, LEFT);
                let editing = matches!(ed, Editing::IdleW(_));
                let t = match ed {
                    Editing::IdleW(t) => format!("{t}|"),
                    _ if idle_w > 0 => format!("{} W", idle_w),
                    _ => "type watts".to_string(),
                };
                let (bx, bw) = (x + 168.0, 96.0);
                p.fill(bx, ry + 5.0, bw, 24.0, 0x0A0D11);
                p.border(bx, ry + 5.0, bw, 24.0, if editing { lime() } else { LINE2 });
                p.text(bx + 8.0, ry + 5.0, bw - 16.0, 24.0, &t, if idle_w > 0 || editing { Face::Mono } else { Face::Medium }, 11.5,
                       if idle_w > 0 || editing { lime() } else { FAINT }, LEFT);
                p.hit(bx, ry + 5.0, bw, 24.0, Act::EditIdleW);
                p.button(x + cw - 16.0 - 64.0, ry + 5.0, 64.0, 24.0, "AUTO", idle_w == 0, 10.5, Act::IdleAuto);
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
            }
            if on && m.key == "ping" {
                p.text(x + 44.0, ry, 80.0, 34.0, "TO", Face::Semi, 12.0, MUTED, LEFT);
                let mut bx = x + 76.0;
                for (i, name) in ["AUTO", "ROUTER", "1.1.1.1"].iter().enumerate() {
                    p.tick(bx, ry + 9.0, 16.0, st.ping_to == i as i32);
                    p.text(bx + 21.0, ry, 120.0, 34.0, name, Face::Semi, 11.5, TEXT, LEFT);
                    let w = 21.0 + p.width(name, Face::Semi, 11.5) + 12.0;
                    p.hit(bx - 4.0, ry, w, 34.0, Act::PingTo(i as i32));
                    bx += w;
                }
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
                p.tick(x + 44.0, ry + 9.0, 16.0, st.ping_online);
                p.text(x + 66.0, ry, cw - 80.0, 34.0, "ONLY WHILE THE GAME IS ONLINE", Face::Semi, 12.0, TEXT, LEFT);
                p.hit(x + 40.0, ry, cw - 56.0, 34.0, Act::PingOnline);
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
            }
            // show as: two tick boxes under some readings
            let sub: Option<(&str, &str, bool, bool, Act, Act)> = if !opts { None } else { match m.key {
                "ft" => Some(("NUMBER", "GRAPH", st.ft_number, st.ftg_on, Act::FtNumber, Act::FtgOn)),
                "fps" => Some(("TECH TAG", "REAL FPS", st.fg_tag, st.real_fps, Act::FgTag, Act::RealFps)),
                "anim" => Some(("REAL", "AVERAGE", st.anim_real, st.anim_avg, Act::AnimAs(false), Act::AnimAs(true))),
                "cpu_clk" => Some(("FASTEST CORE", "AVERAGE", st.clk_fast, st.clk_avg, Act::ShowAs(6), Act::ShowAs(7))),
                "cpu" => Some(("PERCENT", "EACH THREAD", !st.cpu_threads, st.cpu_threads, Act::CpuAs(false), Act::CpuAs(true))),
                "vram" => Some(("GB", "%", st.vram_gb, st.vram_pct, Act::ShowAs(2), Act::ShowAs(3))),
                "ram" => Some(("GB", "%", st.ram_gb, st.ram_pct, Act::ShowAs(4), Act::ShowAs(5))),
                "self" => Some(("MB", "CPU %", st.self_mb, st.self_cpu, Act::ShowAs(8), Act::ShowAs(9))),
                _ => None,
            } };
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
            if m.key == "lat" && opts {
                // where latency comes from: Reflex (LAT) or PresentMon (LAT*)
                p.text(x + 44.0, ry, 80.0, 34.0, "FROM", Face::Semi, 12.0, MUTED, LEFT);
                let mut bx = x + 96.0;
                for (i, name) in ["AUTO", "REFLEX", "PRESENTMON"].iter().enumerate() {
                    p.tick(bx, ry + 9.0, 16.0, st.lat_from == i as i32);
                    p.text(bx + 21.0, ry, 120.0, 34.0, name, Face::Semi, 11.5, TEXT, LEFT);
                    let w = 21.0 + p.width(name, Face::Semi, 11.5) + 11.0;
                    p.hit(bx - 4.0, ry, w, 34.0, Act::LatFrom(i as i32));
                    bx += w;
                }
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
            }
            if m.key == "cpu" && opts {
                // the thread panel: each thread's clock and use (how and where
                // it shows is on the Place tab)
                let on = st.thr_panel;
                p.tick(x + 16.0, ry + 12.0, 18.0, on);
                p.text(x + 44.0, ry + 2.0, cw - 60.0, 22.0, "Thread panel", Face::Semi, 14.0, if on { TEXT } else { MUTED }, LEFT);
                p.text(x + 44.0, ry + 21.0, cw - 60.0, 16.0, "Each thread's clock and use \u{b7} placed on the Place tab", Face::Medium, 11.0, FAINT, LEFT);
                p.fill(x + 16.0, ry + row_h - 1.0, cw - 32.0, 1.0, LINE3);
                p.hit(x + 10.0, ry, cw - 20.0, row_h, Act::ThrPanel);
                ry += row_h;
            }
            if m.key == "ft" && opts {
                // where the graph's figures come from (RTSS only); its panel is placed on Place
                let status = crate::overlay::ftg_status(st);
                // a problem first; otherwise where its panel is placed
                let line = if status.contains("not") || status.contains("start") { format!("Graph: {status}") } else { format!("Graph: {status} \u{b7} placed on the Place tab") };
                p.text(x + 44.0, ry, cw - 60.0, 22.0, &line, Face::Medium, 11.0, FAINT, LEFT);
                ry += 22.0;
                // the frame pacing panel: FPS, frame time and latency on one timeline
                let on = st.pace_on;
                p.tick(x + 16.0, ry + 12.0, 18.0, on);
                p.text(x + 44.0, ry + 2.0, cw - 60.0, 22.0, "Frame pacing panel", Face::Semi, 14.0, if on { TEXT } else { MUTED }, LEFT);
                p.text(x + 44.0, ry + 21.0, cw - 60.0, 16.0, "FPS, frame time and latency on one timeline", Face::Medium, 11.0, FAINT, LEFT);
                p.fill(x + 16.0, ry + row_h - 1.0, cw - 32.0, 1.0, LINE3);
                p.hit(x + 10.0, ry, cw - 20.0, row_h, Act::PaceOn);
                ry += row_h;
                // how long it shows: only while the panel is on
                if on {
                let tc = TEXT;
                p.text(x + 44.0, ry, 80.0, 34.0, "SHOW", Face::Semi, 12.0, MUTED, LEFT);
                let mut bx = x + 120.0;
                for m in [1, 2, 5] {
                    p.tick(bx, ry + 9.0, 16.0, st.pace_mins == m);
                    let l = format!("{m} MIN");
                    p.text(bx + 22.0, ry, 60.0, 34.0, &l, Face::Semi, 12.0, tc, LEFT);
                    p.hit(bx - 4.0, ry, 80.0, 34.0, Act::PaceMins(m));
                    bx += 84.0;
                }
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
                }
            }
        }
        if last_first > 0 {
            // what's out of sight, so readings below the fold aren't missed
            let below = items.len().saturating_sub(first + shown);
            let fy = y + h - 30.0;
            p.fill(x + 16.0, fy, cw - 32.0, 1.0, LINE3);
            let (t, d) = if below > 0 {
                (format!("{below} MORE BELOW \u{b7} SCROLL OR CLICK"), 1)
            } else {
                (format!("{first} MORE ABOVE \u{b7} SCROLL OR CLICK"), -(first as i32))
            };
            p.text(x + 16.0, fy + 2.0, cw - 32.0, 24.0, &t, Face::Semi, 10.5, if below > 0 { lime() } else { MUTED }, CENTRE);
            p.hit(x + 10.0, fy, cw - 20.0, 26.0, Act::CardScroll(ci_card as u8, d));
        }
        col_y[ci] = y + h + gap;
    }
    *CARD_FIRST.lock().unwrap() = firsts;
    let _ = &np;
}

fn mini_style(p: &mut P, x: f64, y: f64, w: f64, h: f64, s: usize) {
    p.fill(x, y, w, h, 0x1C2733);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    match s {
        21 => {
            // mini cards: a little grid of tiles
            let k = p.k;
            for n in 0..6 {
                let (tx, ty) = (cx - 42.0 + (n % 3) as f64 * 29.0, cy - 15.0 + (n / 3) as f64 * 16.0);
                p.cv.round_rect((tx * k) as i32, (ty * k) as i32, (26.0 * k) as i32, (13.0 * k) as i32, (3.0 * k) as f32, 0x0A0E12, 0.9);
                p.fill(tx + 4.0, ty + 3.0, 9.0, 2.0, 0x6B7680);
                p.fill(tx + 4.0, ty + 7.0, 14.0, 3.0, if n == 0 { lime() } else { 0xDDE3EA });
            }
        }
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

/// Look tab: the preview fills the tab (ENLARGE); CLOSE or Esc goes back.
static LOOK_BIG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn tab_look(p: &mut P, st: &Settings) {
    let hit0 = p.hits.len();
    let lw = 1036.0;
    let (sx, sw_) = (1088.0, 480.0);
    let comb = st.combined_now();
    let mixing = st.mix && !comb;
    // which styles are in use: what applies depends on them
    let used: Vec<i32> = if mixing { st.style_sec.to_vec() } else { vec![st.style_all] };
    let themed: Vec<i32> = used.iter().cloned().filter(|&v| crate::overlay::theme_of_style(v).is_some()).collect();
    let any_plain = used.iter().any(|&v| crate::overlay::theme_of_style(v).is_none());
    let group_head = |p: &mut P, x: f64, y: f64, t: &str| p.text(x, y, 300.0, 16.0, t, Face::Bold, 11.0, lime(), LEFT);

    prof_mark("styles");
    // ---- STYLE ----
    group_head(p, 32.0, 106.0, "STYLE");
    let cur_style = if mixing { st.style_sec[0] } else { st.style_all };
    let in_use: Vec<usize> = used.iter().map(|&v| settings::group_of_style(v)).collect();
    let all_i = settings::STYLE_GROUPS.len();
    let grp = LOOK_GROUP.lock().unwrap().unwrap_or(settings::group_of_style(cur_style));
    let list: Vec<i32> = if grp >= all_i { settings::shown_styles() } else { settings::STYLE_GROUPS[grp].1.to_vec() };
    let per_row = 8;
    let (tile_h, row_h) = (58.0, 64.0);
    let rows = (list.len() + per_row - 1) / per_row;
    let card_y = 126.0;
    let tiles_y = card_y + 50.0;
    let foot_y = tiles_y + rows as f64 * row_h + 2.0;
    let card_h = foot_y + 40.0 - card_y;
    p.fill(32.0, card_y, lw, card_h, CARD);
    p.border(32.0, card_y, lw, card_h, LINE);
    let gw = 100.0;
    for (i, (name, _)) in settings::STYLE_GROUPS.iter().enumerate() {
        let gx = 46.0 + i as f64 * (gw + 6.0);
        p.button(gx, card_y + 12.0, gw, 28.0, name, grp == i, 11.0, Act::StyleGroup(i));
        if in_use.contains(&i) {
            p.fill(gx + gw - 10.0, card_y + 16.0, 6.0, 6.0, if grp == i { ink() } else { lime() });
        }
    }
    p.button(32.0 + lw - 14.0 - gw, card_y + 12.0, gw, 28.0, "ALL", grp == all_i, 11.0, Act::StyleGroup(all_i));
    let tw_ = (lw - 28.0 - 8.0 * (per_row as f64 - 1.0)) / per_row as f64;
    for (n, &sv) in list.iter().enumerate() {
        let sv = sv as usize;
        let (col, row) = (n % per_row, n / per_row);
        let x = 46.0 + col as f64 * (tw_ + 8.0);
        let y = tiles_y + row as f64 * row_h;
        let chosen = !mixing && st.style_all == sv as i32;
        p.fill(x, y, tw_, tile_h, 0x0C1117);
        p.border(x, y, tw_, tile_h, if chosen { lime() } else { LINE2 });
        if crate::overlay::theme_of_style(sv as i32).is_some() {
            p.fill(x + 6.0, y + 6.0, tw_ - 12.0, 32.0, 0x1C2733);
            let k = p.k;
            let (tw, th) = (((tw_ - 58.0) * k) as i32, (26.0 * k) as i32);
            THEME_SAMPLES.with(|m| {
                let mut m = m.borrow_mut();
                let cv = m.entry((sv as u8, tw, th)).or_insert_with(|| crate::overlay::theme_sample(crate::overlay::theme_of_style(sv as i32).unwrap_or(0), tw, th, k));
                p.cv.draw_canvas(cv, ((x + 26.0) * k) as i32, ((y + 9.0) * k) as i32);
            });
        } else {
            mini_style(p, x + 6.0, y + 6.0, tw_ - 12.0, 32.0, sv);
        }
        let letter = settings::style_letter(sv as i32);
        p.fill(x + 6.0, y + 6.0, 16.0, 16.0, if chosen { lime() } else { 0x2A3440 });
        p.text(x + 6.0, y + 6.0, 16.0, 16.0, &letter, Face::Bold, 10.0, if chosen { ink() } else { TEXT }, CENTRE);
        p.text(x + 4.0, y + 39.0, tw_ - 8.0, 16.0, &STYLES[sv].to_uppercase(), Face::Bold, 10.0, if chosen { lime() } else { TEXT }, CENTRE);
        if settings::compactable(sv as i32) && !comb {
            let on = st.compact;
            p.fill(x + tw_ - 22.0, y + 6.0, 16.0, 16.0, if on { lime() } else { 0x2A3440 });
            p.text(x + tw_ - 22.0, y + 6.0, 16.0, 16.0, "C", Face::Bold, 10.0, if on { ink() } else { MUTED }, CENTRE);
        }
        p.hit(x, y, tw_, tile_h, Act::StyleAll(sv as i32));
    }
    // the line under the tiles: one short hint, and (horizontal only) Compact and mixing
    if comb {
        p.text(46.0, foot_y, lw - 28.0, 30.0, "Vertical: everything in one panel, in this style. Horizontal (Place tab) adds Compact and a style per section.",
               Face::Medium, 11.5, FAINT, LEFT);
    } else {
        // Compact only changes styles marked C: with none of those in use it's greyed
        if !used.iter().any(|&u| settings::compactable(u)) {
            p.off = Some("The style in use has no compact form: pick one marked C".into());
        }
        p.button(46.0, foot_y + 1.0, 110.0, 28.0, "COMPACT", st.compact, 11.0, Act::Compact);
        p.off = None;
        p.text(166.0, foot_y, 420.0, 30.0, "Styles marked C squeeze into one slim line.", Face::Medium, 11.5, FAINT, LEFT);
        p.button(32.0 + lw - 14.0 - 286.0, foot_y + 1.0, 116.0, 28.0, "ONE STYLE", !st.mix, 11.0, Act::Mix(false));
        p.button(32.0 + lw - 14.0 - 164.0, foot_y + 1.0, 164.0, 28.0, "MIX BY SECTION", st.mix, 11.0, Act::Mix(true));
    }
    let mut y = card_y + card_h + 10.0;
    // a style per section (mixing only)
    if mixing {
        let ps_y = y;
    let ps_row = 31.0;
    p.card(32.0, ps_y, lw, 6.0 * ps_row + 10.0, 0x0C1117, LINE);
    let sections = ["FRAME", "GPU", "CPU", "SYSTEM", "COOLING", "SSD"];
    let step = 27.0;
    let first_bx = 32.0 + lw - 16.0 - 150.0 - list.len() as f64 * step;
    for (g, name) in sections.iter().enumerate() {
        if comb {
            break;
        }
        let y = ps_y + 5.0 + g as f64 * ps_row;
        let title = if matches!(g, 0 | 3 | 4) { name.to_string() } else { crate::overlay::group_title(g, st).to_uppercase() };
        p.text(48.0, y, first_bx - 60.0, ps_row, &title, Face::Semi, 12.5, if st.mix { TEXT } else { FAINT }, LEFT);
        for (n, &s) in list.iter().enumerate() {
            let bx = first_bx + n as f64 * step;
            let on = st.mix && st.style_sec[g] == s;
            let letter = settings::style_letter(s);
            let by = y + (ps_row - 24.0) / 2.0;
            if on {
                p.fill(bx, by, 24.0, 24.0, lime());
                p.text(bx, by, 24.0, 24.0, &letter, Face::Mono, 11.5, ink(), CENTRE);
            } else {
                p.border(bx, by, 24.0, 24.0, if s >= 9 { 0x3A4656 } else { LINE2 });
                p.text(bx, by, 24.0, 24.0, &letter, Face::Mono, 11.5, if st.mix { MUTED } else { FAINT }, CENTRE);
            }
            p.hit(bx, by, 24.0, 24.0, Act::StyleSec(g, s));
        }
        let chosen = STYLES[st.style_of(g) as usize].to_uppercase();
        p.text(32.0 + lw - 150.0, y, 134.0, ps_row, &chosen, Face::Semi, 11.5, MUTED, RIGHT);
        if g < 5 {
            p.fill(48.0, y + ps_row - 1.0, lw - 32.0, 1.0, LINE3);
        }
    }

        y = ps_y + 6.0 * ps_row + 20.0;
    }

    prof_mark("colour");
    // ---- COLOUR and TEXT AND SIZE, side by side ----
    let hw = (lw - 12.0) / 2.0;
    let (cx, tx) = (32.0, 32.0 + hw + 12.0);
    group_head(p, cx, y, "COLOUR");
    group_head(p, tx, y, "TEXT AND SIZE");
    let cy = y + 20.0;
    let edge_lines = any_plain;
    let ch: f64 = if edge_lines { 204.0 } else { 164.0 };
    let has_note = !themed.is_empty();
    let th_ = if has_note { 232.0 } else { 180.0 };
    let bh = ch.max(th_);
    p.fill(cx, cy, hw, bh, CARD);
    p.border(cx, cy, hw, bh, LINE);
    let (an, _) = settings::ACCENTS[(st.accent.max(0) as usize).min(settings::ACCENTS.len() - 1)];
    p.heading(cx + 14.0, cy + 12.0, &format!("ACCENT \u{b7} {}", an.to_uppercase()));
    for (i, (_, c)) in settings::ACCENTS.iter().enumerate() {
        let x = cx + 14.0 + i as f64 * 26.0;
        if st.accent == i as i32 {
            p.fill(x - 2.0, cy + 32.0, 26.0, 26.0, TEXT);
            p.fill(x, cy + 34.0, 22.0, 22.0, BG);
        }
        p.fill(x + 2.0, cy + 36.0, 18.0, 18.0, *c);
        p.hit(x - 2.0, cy + 32.0, 26.0, 26.0, Act::Accent(i as i32));
    }
    let row = |p: &mut P, x: f64, y: f64, t: &str| p.text(x, y, 140.0, 28.0, t, Face::Semi, 10.5, MUTED, LEFT);
    row(p, cx + 14.0, cy + 72.0, "NUMBERS");
    p.button(cx + 124.0, cy + 72.0, 96.0, 28.0, "ACCENT", st.hud_colours, 11.0, Act::Hud(true));
    p.button(cx + 224.0, cy + 72.0, 116.0, 28.0, "PER SENSOR", !st.hud_colours, 11.0, Act::Hud(false));
    p.tick(cx + 356.0, cy + 79.0, 14.0, st.cb_safe);
    p.text(cx + 376.0, cy + 72.0, hw - 390.0, 28.0, "Colour-blind safe", Face::Semi, 11.5, if st.cb_safe { TEXT } else { MUTED }, LEFT);
    p.hit(cx + 350.0, cy + 72.0, hw - 360.0, 28.0, Act::CbSafe(!st.cb_safe));
    if edge_lines {
        // only styles with accent lines down their sides
        row(p, cx + 14.0, cy + 112.0, "ACCENT LINES");
        for (j, l) in ["LEFT", "BOTH SIDES", "NONE"].iter().enumerate() {
            let bw = [70.0, 104.0, 70.0][j];
            let bx = cx + 124.0 + [0.0, 74.0, 182.0][j];
            p.button(bx, cy + 112.0, bw, 28.0, l, st.edge_lines == j as i32, 10.5, Act::EdgeLines(j as i32));
        }
    }
    // the settings window's own look (the overlay keeps its styles)
    let wy = cy + if edge_lines { 152.0 } else { 112.0 };
    row(p, cx + 14.0, wy, "WINDOW THEME");
    let ui_t = settings::get_normal().ui_theme;
    for (j, l) in ["DARK", "LIGHT", "FOLLOW WINDOWS"].iter().enumerate() {
        let bw = [70.0, 70.0, 140.0][j];
        let bx = cx + 124.0 + [0.0, 74.0, 148.0][j];
        p.button(bx, wy, bw, 28.0, l, ui_t == j as i32, 10.5, Act::UiTheme(j as i32));
    }
    // text and size
    p.fill(tx, cy, hw, bh, CARD);
    p.border(tx, cy, hw, bh, LINE);
    p.heading(tx + 14.0, cy + 12.0, "OVERLAY FONT");
    let n = settings::FONTS.len() as i32;
    let cur = st.font.clamp(0, n - 1);
    let (label, name) = settings::FONTS[cur as usize];
    let fw = hw - 28.0;
    let fxx = tx + 14.0;
    // themed styles use their own fonts: say so, unless Use my font brings it in
    let only_theme = !any_plain && !st.font_figures;
    let fcol = if only_theme { FAINT } else { TEXT };
    if only_theme {
        p.off = Some("This style draws its own fonts: tick Use my font for figures to bring yours in".into());
    }
    p.button(fxx, cy + 32.0, 30.0, 32.0, "<", false, 13.0, Act::Font((cur + n - 1) % n));
    p.fill(fxx + 34.0, cy + 32.0, fw - 68.0, 32.0, 0x0C1117);
    p.border(fxx + 34.0, cy + 32.0, fw - 68.0, 32.0, LINE2);
    p.text(fxx + 44.0, cy + 32.0, fw - 220.0, 32.0, label, Face::Semi, 12.0, fcol, LEFT);
    if draw::font_installed(name) {
        p.text(fxx + fw - 160.0, cy + 32.0, 120.0, 32.0, "144 FPS", Face::OMono, 16.0, if only_theme { FAINT } else { lime() }, RIGHT);
    } else {
        p.text(fxx + fw - 190.0, cy + 32.0, 150.0, 32.0, "not installed", Face::Medium, 12.0, AMBER, RIGHT);
    }
    p.hit(fxx + 34.0, cy + 32.0, fw - 68.0, 32.0, Act::Font((cur + 1) % n));
    p.button(fxx + fw - 30.0, cy + 32.0, 30.0, 32.0, ">", false, 13.0, Act::Font((cur + 1) % n));
    p.off = None;
    let mut ty = cy + 72.0;
    if has_note {
        let who = if themed.len() == 1 && !mixing { format!("{} has its own fonts", STYLES[themed[0] as usize]) }
                  else { "Themed sections have their own fonts".to_string() };
        let tail = if st.font_figures { ": yours is used for the figures." } else { ": tick below to use yours." };
        p.text(fxx, ty, fw, 18.0, &format!("{who}{tail}"), Face::Medium, 11.5, AMBER, LEFT);
        ty += 24.0;
        p.tick(fxx, ty + 2.0, 14.0, st.font_figures);
        p.text(fxx + 22.0, ty - 2.0, fw - 22.0, 22.0, "Use my font for figures", Face::Semi, 12.5, TEXT, LEFT);
        p.text(fxx + 22.0, ty + 16.0, fw - 22.0, 18.0, "Headings and FPS keep the style's font.", Face::Medium, 11.0, FAINT, LEFT);
        p.hit(fxx - 4.0, ty - 4.0, fw, 40.0, Act::FontFigures);
        ty += 44.0;
    }
    // size and FPS size, side by side
    let sl_w = (fw - 16.0) / 2.0;
    for (i, (t, v, lo, hi, sl)) in [("SIZE", st.scale, 60, 250, Slider::Size), ("FPS SIZE", st.fps_size, 75, 300, Slider::FpsSize)].into_iter().enumerate() {
        let x = fxx + i as f64 * (sl_w + 16.0);
        p.text(x, ty, sl_w, 18.0, t, Face::Semi, 10.5, MUTED, LEFT);
        p.text(x, ty, sl_w, 18.0, &format!("{v}%"), Face::Mono, 11.5, lime(), RIGHT);
        p.slider(x, ty + 30.0, sl_w, v, lo, hi, sl);
    }
    // units (was its own page in App settings): the superscript button shows what it does
    let uy = ty + 54.0;
    p.fill(fxx, uy - 8.0, fw, 1.0, 0x161C24);
    p.text(fxx, uy, 100.0, 28.0, "UNITS", Face::Semi, 10.5, MUTED, LEFT);
    let ubw = ((fw - 100.0 - 6.0) / 2.0).min(170.0);
    p.button(fxx + 100.0, uy, ubw, 28.0, "NORMAL \u{b7} 7.0 ms", !st.units_sup, 10.5, Act::UnitsSup(false));
    let bx = fxx + 106.0 + ubw;
    p.button(bx, uy, ubw, 28.0, "", st.units_sup, 10.5, Act::UnitsSup(true));
    let ink_c = if st.units_sup { ink() } else { TEXT };
    let ulw = p.width("SUPERSCRIPT \u{b7} 7.0", Face::Bold, 10.5);
    let uuw = p.width("ms", Face::Bold, 7.0);
    let usx = bx + (ubw - ulw - uuw - 2.0) / 2.0;
    p.text(usx, uy, ulw + 2.0, 28.0, "SUPERSCRIPT \u{b7} 7.0", Face::Bold, 10.5, ink_c, LEFT);
    p.text(usx + ulw + 2.0, uy - 4.0, uuw + 2.0, 28.0, "ms", Face::Bold, 7.0, ink_c, LEFT);

    prof_mark("panel");
    // ---- PANEL, in the side column: only what applies ----
    group_head(p, sx, 106.0, "PANEL");
    let mut py = 126.0;
    let edge_row = st.style_all == 5;
    let rows_n = if st.background == 2 { 4.0 } else { 5.0 } + if edge_row { 1.0 } else { 0.0 };
    let pch = 16.0 + rows_n * 50.0;
    p.fill(sx, py, sw_, pch, CARD);
    p.border(sx, py, sw_, pch, LINE);
    py += 12.0;
    let seg = |p: &mut P, y: f64, title: &str, opts: &[(&str, bool, Act)]| {
        p.text(sx + 14.0, y, 150.0, 34.0, title, Face::Semi, 10.5, MUTED, LEFT);
        let bw = (sw_ - 14.0 - 150.0 - 6.0 * (opts.len() as f64 - 1.0)) / opts.len() as f64;
        for (i, (l, on, act)) in opts.iter().enumerate() {
            p.button(sx + 150.0 + i as f64 * (bw + 6.0), y + 2.0, bw - 2.0, 30.0, l, *on, 10.5, act.clone());
        }
    };
    seg(p, py, "BACKGROUND", &[("GLASS", st.background == 0, Act::Bg(0)), ("CLEAR", st.background == 1, Act::Bg(1)), ("SOLID", st.background == 2, Act::Bg(2))]);
    py += 50.0;
    if st.background != 2 {
        // tint only matters for glass and clear
        p.text(sx + 14.0, py, 150.0, 34.0, "TINT", Face::Semi, 10.5, MUTED, LEFT);
        p.text(sx + sw_ - 70.0, py, 56.0, 34.0, &format!("{}%", st.tint), Face::Mono, 11.5, lime(), RIGHT);
        p.slider(sx + 150.0, py + 17.0, sw_ - 240.0, st.tint, 0, 100, Slider::Tint);
        py += 50.0;
    }
    seg(p, py, "SHOW NAMES", &[("ON", st.names, Act::NamesSet(true)), ("OFF", !st.names, Act::NamesSet(false))]);
    py += 50.0;
    seg(p, py, "GAME NAME", &[("SHOW", st.game_name, Act::GameName(true)), ("HIDE", !st.game_name, Act::GameName(false))]);
    py += 50.0;
    seg(p, py, "HARDWARE NAMES", &[("FULL", st.hw_names == 0, Act::HwNames(0)), ("SHORT", st.hw_names == 1, Act::HwNames(1)), ("GPU/CPU", st.hw_names == 2, Act::HwNames(2))]);
    py += 50.0;
    // No panel: a soft shadow or a thin outline round the text
    if edge_row {
        seg(p, py, "TEXT EDGE", &[("SHADOW", !st.outline, Act::Outline(false)), ("OUTLINE", st.outline, Act::Outline(true))]);
        py += 50.0;
    }
    p.text(sx, py + 8.0, sw_, 36.0, "Frame panel order and FPS beside the other figures are on the Place tab.", Face::Medium, 11.0, FAINT, LEFT);

    prof_mark("preview_start");
    // ---- PREVIEW: a strip along the bottom, a fifth of the tab ----
    let big = LOOK_BIG.load(std::sync::atomic::Ordering::Relaxed);
    let (vx, vy, vw, vh) = if big {
        p.hits.truncate(hit0);
        p.fill(0.0, 101.0, 1600.0, 900.0, BG);
        (32.0, 116.0, 1536.0, 800.0)
    } else {
        // straight under the controls, using the rest of the tab (never less
        // than a fifth of it)
        let top = (cy + bh + 14.0).max(py + 50.0).min(752.0);
        (32.0, top, 1536.0, (916.0 - top).max(164.0))
    };
    p.scene(vx, vy, vw, vh);
    p.text(vx + 12.0, vy + 6.0, 200.0, 18.0, "PREVIEW", Face::Bold, 10.5, 0xFFFFFF, LEFT);
    p.button(vx + vw - 104.0, vy + 8.0, 92.0, 24.0, if big { "CLOSE (ESC)" } else { "ENLARGE" }, big, 10.0, Act::LookBig);
    let k = p.k;
    let (ax, ay, aw, ah) = (p.s(vx), p.s(vy), p.s(vw), p.s(vh));
    let mut strip = draw::Canvas::new(aw, ah);
    let ov = crate::overlay::preview(st);
    prof_mark("preview_built");
    let m = (14.0 * k) as i32;
    if comb {
        // vertical: the panel at true size on the right (its top, when it's taller
        // than the strip) and the compact line on the left
        let px_ = aw - ov.w - m - (110.0 * k) as i32;
        strip.draw_canvas(&ov, px_, (36.0 * k) as i32);
        if !big {
            // the compact line in the room to the left of the panel
            let mut st2 = st.clone();
            st2.horizontal = true;
            st2.compact = true;
            st2.mix = false;
            let line = crate::overlay::preview(&st2);
            let room = (px_ - 2 * m).max(0);
            let mut clip = draw::Canvas::new(room.max(1), line.h.max(1));
            clip.draw_canvas(&line, 0, 0);
            strip.draw_canvas(&clip, m, ah - line.h - m);
        }
    } else {
        strip.draw_canvas(&ov, m, (36.0 * k) as i32);
    }
    p.cv.draw_canvas(&strip, ax, ay);
    if !big && comb {
        // the panel fades out at the strip's bottom edge
        p.cv.fade(ax + aw - ov.w - m - (110.0 * k) as i32, ay + ah - (26.0 * k) as i32, ov.w, (26.0 * k) as i32, 0x20262C, 0.0, 0.85, true);
    }
}

/// The section the Place tab moves when split.
static SPLIT_SEL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const SPLIT_NAMES: [&str; 6] = ["FRAMES", "GPU", "CPU", "SYSTEM", "COOLING", "SSD"];

fn tab_place(p: &mut P, st: &Settings, ed: &Editing) {
    // the screen the overlay goes on (the main one, or a second screen),
    // drawn to its real shape
    let scrs = crate::overlay::screens();
    let cur = if st.show_on == 1 && scrs.len() > 1 { (st.show_mon.max(1) as usize).min(scrs.len() - 1) } else { 0 };
    let (sw, sh) = match scrs.get(cur) {
        Some((_, r)) => (((r.right - r.left).max(1)) as f64, ((r.bottom - r.top).max(1)) as f64),
        None => unsafe { (GetSystemMetrics(SM_CXSCREEN).max(1) as f64, GetSystemMetrics(SM_CYSCREEN).max(1) as f64) },
    };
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
                    p.text(ax - 8.0, ry, bw + 16.0, rh - 2.0, &SPLIT_NAMES[*g], Face::Bold, 10.5, if on { ink() } else { TEXT }, CENTRE);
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
    let d = unsafe { GetDpiForSystem() } as f64 / 96.0;
    let which = if cur == 0 { "MAIN SCREEN".to_string() } else { format!("SCREEN {}", cur + 1) };
    let label = format!("{which} \u{b7} {:.0} \u{d7} {:.0}", sw * d, sh * d);
    let lw2 = p.width(&label, Face::Bold, 13.0) + 28.0;
    let ly = my + mh + 58.0;
    p.text(cx - lw2 / 2.0 - 116.0, ly, 70.0, 34.0, "SCREEN", Face::Semi, 13.0, MUTED, RIGHT);
    p.fill(cx - lw2 / 2.0, ly, lw2, 34.0, lime());
    p.text(cx - lw2 / 2.0, ly, lw2, 34.0, &label, Face::Bold, 13.0, ink(), CENTRE);
    // more than one screen: step through them (a second screen keeps the
    // game screen clear)
    if scrs.len() > 1 {
        let n = scrs.len() as i32;
        p.button(cx - lw2 / 2.0 - 40.0, ly, 34.0, 34.0, "<", false, 13.0, Act::ShowScreen((cur as i32 - 1).rem_euclid(n)));
        p.button(cx + lw2 / 2.0 + 6.0, ly, 34.0, 34.0, ">", false, 13.0, Act::ShowScreen((cur as i32 + 1).rem_euclid(n)));
        if cur > 0 {
            let mut bx = cx + lw2 / 2.0 + 52.0;
            for (i, nm) in ["AS SET", "LARGER", "LARGEST"].iter().enumerate() {
                let bw = p.width(nm, Face::Semi, 10.5) + 18.0;
                p.button(bx, ly + 4.0, bw, 26.0, nm, st.show_size == i as i32, 10.5, Act::ShowSize(i as i32));
                bx += bw + 4.0;
            }
        }
    } else {
        // one screen: the arrows show there's more here with a second one
        p.off = Some("Only one screen is connected: plug in a second to show the overlay there".into());
        p.button(cx - lw2 / 2.0 - 40.0, ly, 34.0, 34.0, "<", false, 13.0, Act::ShowScreen(0));
        p.button(cx + lw2 / 2.0 + 6.0, ly, 34.0, 34.0, ">", false, 13.0, Act::ShowScreen(0));
        p.off = None;
    }
    let hint = if cur > 0 {
        format!("The overlay shows on screen {}, so the game screen stays clear. Click a spot to place it there.", cur + 1)
    } else if st.split {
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
            let order = settings::shown_styles();
            let n = order.len();
            let at = order.iter().position(|&v| v == sty).unwrap_or(0);
            p.button(x + 360.0, ry + 4.0, 26.0, 24.0, "<", false, 12.0, Act::SplitStyle(g, order[(at + n - 1) % n]));
            let name = format!("{} {}", settings::style_letter(sty), STYLES[sty as usize].to_uppercase());
            p.text(x + 388.0, ry, 82.0, 32.0, &name, Face::Semi, 10.5, TEXT, CENTRE);
            p.button(x + w - 34.0, ry + 4.0, 26.0, 24.0, ">", false, 12.0, Act::SplitStyle(g, order[(at + 1) % n]));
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
    // the thread panel: how and where it shows (its switch is in Sensors, CPU)
    y += 82.0 + 12.0;
    p.fill(x, y, w, 128.0, CARD);
    p.border(x, y, w, 128.0, LINE);
    p.heading(x + 16.0, y + 12.0, "THREAD PANEL");
    let thr = st.thr_panel && st.on[settings::metric("cpu")];
    p.text(x + w - 316.0, y + 10.0, 300.0, 20.0, if thr { "on" } else { "off \u{b7} tick it in Sensors, CPU" },
           Face::Medium, 11.0, if thr { MUTED } else { FAINT }, RIGHT);
    if !thr {
        p.off = Some("The thread panel is off: tick it in Sensors, under CPU".into());
    } else if !st.horizontal {
        p.off = Some("In the vertical layout the thread panel sits in the CPU box: SHOW and SPOT are for the horizontal layout".into());
    }
    let hw2 = (w - 96.0 - 16.0 - 6.0) / 2.0;
    p.text(x + 16.0, y + 38.0, 80.0, 34.0, "SHOW", Face::Semi, 11.0, MUTED, LEFT);
    p.button(x + 96.0, y + 38.0, hw2, 34.0, "DOWN", !st.thr_across, 12.0, Act::ThrAcross(false));
    p.button(x + 102.0 + hw2, y + 38.0, hw2, 34.0, "ACROSS", st.thr_across, 12.0, Act::ThrAcross(true));
    p.text(x + 16.0, y + 82.0, 80.0, 34.0, "SPOT", Face::Semi, 11.0, MUTED, LEFT);
    let si = st.thr_spot.clamp(0, 8);
    let sw3 = w - 96.0 - 16.0;
    p.button(x + 96.0, y + 82.0, 34.0, 34.0, "<", false, 13.0, Act::ThrSpot(si - 1));
    p.fill(x + 134.0, y + 82.0, sw3 - 76.0, 34.0, 0x0A0D11);
    p.border(x + 134.0, y + 82.0, sw3 - 76.0, 34.0, LINE2);
    p.text(x + 134.0, y + 82.0, sw3 - 76.0, 34.0, &PLACES[si as usize].to_uppercase(), Face::Semi, 12.0, if thr && p.off.is_none() { lime() } else { MUTED }, CENTRE);
    p.button(x + 96.0 + sw3 - 34.0, y + 82.0, 34.0, 34.0, ">", false, 13.0, Act::ThrSpot(si + 1));
    p.off = None;
    // below the screen, side by side: the arrangement and the frame pacing
    // panel, so the right-hand column only says where the overlay goes
    let _ = y;
    let (x, w) = (32.0, 500.0);
    let y = my + mh + 132.0;
    p.fill(x, y, w, 178.0, CARD);
    p.border(x, y, w, 178.0, LINE);
    p.heading(x + 16.0, y + 12.0, "ARRANGEMENT");
    p.text(x + 16.0, y + 36.0, 170.0, 34.0, "FRAME PANEL", Face::Semi, 11.0, MUTED, LEFT);
    let slots = ["FIRST", "AFTER GPU", "AFTER CPU", "AFTER SYSTEM", "AFTER COOLING", "LAST"];
    let fs_i = st.frame_slot.clamp(0, 5);
    let bx = x + 190.0;
    let bw = w - 190.0 - 16.0;
    p.button(bx, y + 36.0, 34.0, 34.0, "<", false, 13.0, Act::FrameSlot((fs_i - 1).max(0)));
    p.fill(bx + 38.0, y + 36.0, bw - 76.0, 34.0, 0x0A0D11);
    p.border(bx + 38.0, y + 36.0, bw - 76.0, 34.0, LINE2);
    p.text(bx + 38.0, y + 36.0, bw - 76.0, 34.0, slots[fs_i as usize], Face::Semi, 12.0, lime(), CENTRE);
    p.button(bx + bw - 34.0, y + 36.0, 34.0, 34.0, ">", false, 13.0, Act::FrameSlot((fs_i + 1).min(5)));
    p.text(x + 16.0, y + 82.0, 170.0, 34.0, "FPS BESIDE FIGURES", Face::Semi, 11.0, MUTED, LEFT);
    if st.combined_now() {
        p.text(bx, y + 82.0, bw, 34.0, "Set by the overlay's position (vertical)", Face::Medium, 12.0, FAINT, LEFT);
    } else {
        let w3 = (bw - 12.0) / 3.0;
        for (i, l) in ["LEFT", "MIDDLE", "RIGHT"].iter().enumerate() {
            p.button(bx + i as f64 * (w3 + 6.0), y + 82.0, w3, 34.0, l, st.fps_pos == i as i32, 12.0, Act::FpsPos(i as i32));
        }
    }
    // the frame time graph's panel: where it sits among the others (its
    // switch is in Sensors, Frame time)
    p.text(x + 16.0, y + 128.0, 170.0, 34.0, "FRAME TIME GRAPH", Face::Semi, 11.0, MUTED, LEFT);
    let g_on = st.ftg_on && st.on[settings::metric("ft")];
    if !g_on {
        p.off = Some("The frame time graph is off: tick GRAPH in Sensors, under Frame time".into());
    }
    let gslots = ["FIRST", "AFTER FRAME", "AFTER GPU", "AFTER CPU", "AFTER SYSTEM", "AFTER COOLING", "AFTER SSD"];
    let gi = st.ftg_slot.clamp(0, 6);
    p.button(bx, y + 128.0, 34.0, 34.0, "<", false, 13.0, Act::FtgSlot((gi - 1).max(0)));
    p.fill(bx + 38.0, y + 128.0, bw - 76.0, 34.0, 0x0A0D11);
    p.border(bx + 38.0, y + 128.0, bw - 76.0, 34.0, LINE2);
    p.text(bx + 38.0, y + 128.0, bw - 76.0, 34.0, gslots[gi as usize], Face::Semi, 12.0, if g_on { lime() } else { MUTED }, CENTRE);
    p.button(bx + bw - 34.0, y + 128.0, 34.0, 34.0, ">", false, 13.0, Act::FtgSlot((gi + 1).min(6)));
    p.off = None;
    // the frame pacing panel: its own size and spot
    let (x, w) = (32.0 + 512.0, 500.0);
    p.fill(x, y, w, 178.0, CARD);
    p.border(x, y, w, 178.0, LINE);
    p.heading(x + 16.0, y + 12.0, "FRAME PACING PANEL");
    p.text(x + w - 316.0, y + 10.0, 300.0, 20.0, if st.pace_on { "on" } else { "off \u{b7} tick it in Sensors, Frame time" },
           Face::Medium, 11.0, if st.pace_on { MUTED } else { FAINT }, RIGHT);
    if !st.pace_on {
        p.off = Some("The frame pacing panel is off: tick it in Sensors, under Frame time".into());
    }
    p.text(x + 16.0, y + 36.0, 80.0, 34.0, "SIZE", Face::Semi, 11.0, MUTED, LEFT);
    let w4 = (w - 96.0 - 16.0 - 18.0) / 4.0;
    for (i, l) in ["SMALL", "NORMAL", "LARGE", "XL"].iter().enumerate() {
        p.button(x + 96.0 + i as f64 * (w4 + 6.0), y + 36.0, w4, 34.0, l, st.pace_size == i as i32, 12.0, Act::PaceSize(i as i32));
    }
    p.text(x + 16.0, y + 82.0, 80.0, 34.0, "SPOT", Face::Semi, 11.0, MUTED, LEFT);
    let si = st.pace_spot.clamp(0, 8);
    let sw2 = w - 96.0 - 16.0;
    p.button(x + 96.0, y + 82.0, 34.0, 34.0, "<", false, 13.0, Act::PaceSpot((si + 8) % 9));
    p.fill(x + 134.0, y + 82.0, sw2 - 76.0, 34.0, 0x0A0D11);
    p.border(x + 134.0, y + 82.0, sw2 - 76.0, 34.0, LINE2);
    p.text(x + 134.0, y + 82.0, sw2 - 76.0, 34.0, &PLACES[si as usize].to_uppercase(), Face::Semi, 12.0, if st.pace_on { lime() } else { MUTED }, CENTRE);
    p.button(x + 96.0 + sw2 - 34.0, y + 82.0, 34.0, 34.0, ">", false, 13.0, Act::PaceSpot((si + 1) % 9));
    p.off = None;
    let _ = (y, ed);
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

/// A table of alert rows (on, name, warning, critical, now); returns its height.
fn alert_rows(p: &mut P, st: &Settings, ed: &Editing, x: f64, y: f64, colw: f64, rows: &[usize]) -> f64 {
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let r = crate::readings().lock().unwrap().clone();
    let (fs, _, _) = crate::frames::current(0.0);
    let th = 30.0 + rows.len() as f64 * 34.0;
    p.fill(x, y, colw, th, CARD);
    let cols = [0.0, 0.12, 0.52, 0.68, 0.84];
    for (ci, l) in ["ON", "ALERT", "WARN", "CRIT", "NOW"].iter().enumerate() {
        p.text(x + 10.0 + colw * cols[ci], y, 100.0, 30.0, l, Face::Semi, 11.0, FAINT, LEFT);
    }
    p.fill(x, y + 29.0, colw, 1.0, LINE);
    let mut ry = y + 30.0;
    for &i in rows {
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
        let mi = METRICS.iter().position(|m| m.key == alerts::metric_of(a.key));
        let hidden = mi.map_or(false, |m| !st.on[m]);
        let nm_col = if l.on { TEXT } else { FAINT };
        let part = ["", "GPU ", "CPU ", "", "", ""][a.group.min(5)];
        let nm = if ALERT_GROUP_NAMES.with(|c| c.get()) && !part.is_empty() { {
            // "Core temp" -> "GPU core temp", but "VRAM nearly full" keeps its capitals
            let mut ch = a.name.chars();
            let first = ch.next().unwrap_or(' ');
            let rest: String = ch.collect();
            let low = rest.chars().next().map_or(false, |c| c.is_lowercase());
            format!("{part}{}{rest}", if low { first.to_ascii_lowercase() } else { first })
        } } else { a.name.to_string() };
        p.text(x + 10.0 + colw * 0.12, ry, colw * 0.4, 34.0, &nm, Face::Semi, 13.0, nm_col, LEFT);
        if hidden {
            let nw = p.width(&nm, Face::Semi, 13.0);
            let tx = x + 10.0 + colw * 0.12 + nw + 8.0;
            p.border(tx, ry + 10.0, 52.0, 15.0, LINE2);
            p.text(tx, ry + 10.0, 52.0, 15.0, "HIDDEN", Face::Semi, 10.0, MUTED, CENTRE);
        } else if a.key == "spike" && st.stutter_mode > 0 {
            let nw = p.width(&nm, Face::Semi, 13.0);
            let tx = x + 10.0 + colw * 0.12 + nw + 8.0;
            let tw = p.width("WARNING ON", Face::Semi, 9.5) + 12.0;
            p.border(tx, ry + 10.0, tw, 15.0, LINE2);
            p.text(tx, ry + 10.0, tw, 15.0, "WARNING ON", Face::Semi, 9.5, MUTED, CENTRE);
        }
        let fmt = |v: f64, spike_warn: bool| -> String {
            if v <= 0.0 {
                "--".into()
            } else if spike_warn {
                format!("{v:.0}\u{d7} avg")
            } else if a.key == "pin16" {
                // volts need their decimals: 11.6, not 12
                format!("{v:.2}{}", a.unit.trim())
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
            // set from this PC's hardware (not by you)
            if !editing && val > 0.0 && alerts::is_auto(i, crit, st) {
                let tw = p.width(&txt, Face::Mono, 13.0);
                p.text(bx + 8.0 + tw, ry + 1.0, 40.0, 34.0, "auto", Face::Medium, 9.5, FAINT, LEFT);
            }
            if !(a.key == "ssd_act" && crit) {
                p.hit(bx, ry, colw * 0.15, 34.0, Act::EditLimit(i, crit));
            }
        }
        let now = alerts::value(a.key, &r, fs.as_ref()).map(|(_, t)| t).unwrap_or("--".into());
        p.text(x + 10.0 + colw * 0.84, ry, colw * 0.15, 34.0, &now, Face::Mono, 13.0, 0x7EE787, LEFT);
        p.fill(x, ry + 33.0, colw, 1.0, LINE3);
        ry += 34.0;
    }
    th
}

/// Every alert, grouped (frame, GPU, CPU, system, cooling, SSD) in two
/// columns; returns where it ends.
fn alert_groups(p: &mut P, st: &Settings, ed: &Editing, x0: f64, y0: f64, width: f64) -> f64 {
    let np = now_playing();
    let (gpu, cpu, ssd, _) = names3();
    let titles = [format!("FRAME{}", if np.game.is_empty() { String::new() } else { format!(" \u{b7} {}", np.game) }),
                  format!("GPU \u{b7} {gpu}"), format!("CPU \u{b7} {cpu}"), "SYSTEM".to_string(), "COOLING".to_string(),
                  format!("SSD \u{b7} {ssd}")];
    let colw = (width - 16.0) / 2.0;
    let right = x0 + colw + 16.0;
    let layout: [(usize, f64, Vec<usize>); 6] = [
        (0, x0, vec![0]), (1, x0, vec![1]), (2, right, vec![2]), (3, right, vec![3]), (4, right, vec![4]), (5, right, vec![5]),
    ];
    let mut ys = [y0, y0];
    for (ti, x, groups) in layout.iter() {
        let col = if *x > x0 + 1.0 { 1 } else { 0 };
        let mut y = ys[col];
        p.text(*x, y, colw, 18.0, &titles[*ti], Face::Bold, 12.0, TEXT, LEFT);
        y += 22.0;
        let rows: Vec<usize> = (0..ALERTS.len()).filter(|&i| groups.contains(&ALERTS[i].group)).collect();
        let th = alert_rows(p, st, ed, *x, y, colw, &rows);
        ys[col] = y + th + 12.0;
    }
    p.text(right, ys[1], colw, 18.0, "SSD limits come from the drive itself. Every limit can be changed.",
           Face::Medium, 12.0, FAINT, LEFT);
    ys[0].max(ys[1] + 24.0)
}

/// An app whose history is waiting for a second click to be deleted.
static APP_DEL: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The first app shown in the Sources tab's list of apps.
static APPS_FIRST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// History session: show the stutters panel, only fixable causes, first row.
static HIST_STUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static HIST_STUT_FIX: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static HIST_STUT_FIRST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Benchmark tab: the first game shown in the list, and the search text.
static BENCH_LIST_FIRST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static BENCH_SEARCH: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
/// The first row of ignored apps shown.
static IGN_FIRST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// What each source is and whether it's working: (name, state, what it gives,
/// a note, 0 working / 1 not / 2 built in).
fn source_cards() -> Vec<(String, &'static str, String, String, u8)> {
    let fd = crate::sensors::found().lock().unwrap().clone();
    let np = now_playing();
    let (pm_status, pm_ok) = {
        let s = crate::frames::shared().lock().unwrap().status.clone();
        let ok = s.starts_with("Waiting") || !np.exe.is_empty();
        (if ok { "RUNNING" } else if s.is_empty() { "STARTING" } else { "NOT RUNNING" }, ok)
    };
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let (gpu, _, ssd, _) = names3();
    let cards: Vec<(String, &str, String, String, u8)> = vec![
        ("PresentMon".into(), pm_status, "FPS, frame time, lows, latency, FG".into(),
         if np.exe.is_empty() { crate::frames::shared().lock().unwrap().status.clone() } else { format!("Frames arriving from {}", np.exe) },
         if pm_ok { 0 } else { 1 }),
        {
            // the card's own driver library: NVIDIA's NVML or AMD's ADL; an
            // Intel card is read through Windows
            let make = crate::winsens::main_adapter().map(|a| a.make().to_string()).unwrap_or_default();
            let lib = match make.as_str() {
                "AMD" => "atiadlxx.dll (AMD ADL), part of the driver",
                "Intel" => "read through Windows for Intel cards",
                _ => "nvml.dll (NVIDIA NVML), part of the driver",
            };
            (if make.is_empty() { "GPU driver".to_string() } else { format!("GPU driver \u{b7} {make}") },
             if fd.nvml { "CONNECTED" } else if make == "Intel" { "VIA WINDOWS" } else { "NOT FOUND" },
             format!("{} VRAM size; backup for the rest", gpu), lib.into(), if fd.nvml { 0 } else { 1 })
        },
        ("HWiNFO64".into(), if fd.hwinfo { "RUNNING" } else { "NOT RUNNING" }, "The default: temps, power, clocks, fans, RAM".into(),
         "Needs Shared Memory on".into(), if fd.hwinfo { 0 } else { 1 }),
        ("GPU-Z".into(), if fd.gpuz { "RUNNING" } else { "NOT RUNNING" }, "Backup for GPU readings and CPU temp".into(),
         "Optional: start it to use it".into(), if fd.gpuz { 0 } else { 1 }),
        ("MSI Afterburner".into(), if fd.afterburner { "RUNNING" } else { "NOT RUNNING" }, "Backup for temperatures and CPU power".into(),
         "Optional: start it to use it".into(), if fd.afterburner { 0 } else { 1 }),
        {
            // RTSS: only for the frame time graph, and only when chosen as its source
            let on = crate::rtss::running();
            let pid = crate::frames::current(0.0).0.map(|f| f.pid).unwrap_or(0);
            let shows = on && pid != 0 && crate::rtss::frame_times(pid, 2).0 == crate::rtss::Status::Ok;
            ("RTSS".into(), if on { "RUNNING" } else { "NOT RUNNING" },
             "The frame time graph's only source".into(),
             if !on { "Optional: start it to use it".to_string() } else if shows { "Showing the game".to_string() }
             else if pid != 0 { "Not showing this game".to_string() } else { "Read only".to_string() },
             if on { 0 } else { 1 })
        },
        ("Windows".into(), "ALWAYS", "CPU utilisation, RAM, SSD read and write".into(), "Built in".into(), 2),
        (ssd, if fd.drive { "ALWAYS" } else { "NOT READABLE" },
         match (hw.ssd_warn, hw.ssd_crit) {
             (Some(w), Some(c)) => format!("SSD temperature and the drive's limits ({w:.0} / {c:.0}\u{b0}C)"),
             _ => "SSD temperature".into(),
         }, "Asked directly, read only".into(), if fd.drive { 2 } else { 1 }),
        (if np.game.is_empty() { "No game".into() } else { np.game.clone() }, if np.game.is_empty() { "WAITING" } else { "IN FRONT" },
         "Game name from its window title".into(), np.exe.clone(), if np.game.is_empty() { 1 } else { 0 }),
    ];
    cards
}

fn src_label(k: &str) -> &'static str {
    match k {
        "hwinfo" => "HWiNFO64",
        "nvidia" => "GPU driver",
        "gpuz" => "GPU-Z",
        "windows" => "Windows",
        _ => "Afterburner",
    }
}

/// Where each reading comes from now, and what takes over.
fn sources_table(p: &mut P, st: &Settings, x0: f64, ty: f64, tw: f64) {
    let rows: Vec<(&str, &str, &[&str])> = vec![
        ("FPS, frame time, lows, FG, anim error", "fps", &[]),
        ("GPU busy, CPU busy, bottleneck, session", "gpu_busy", &[]),
        ("Latency", "lat", &[]),
        ("Frame time graph", "ftg", &[]),
        ("GPU utilisation, core temp, VRAM, power", "gpu", &["hwinfo", "nvidia", "gpuz", "windows"]),
        ("GPU hotspot, memory temp", "gpu_hot", &["hwinfo", "gpuz", "afterburner"]),
        ("CPU temp", "cpu_t", &["hwinfo", "gpuz", "afterburner"]),
        ("CPU power", "cpu_pwr", &["hwinfo", "afterburner"]),
        ("GPU clocks and fan", "gpu_clk", &["hwinfo", "nvidia"]),
        ("Graphics card power cables", "pin16v", &["hwinfo"]),
        ("CPU clock", "cpu_clk", &["hwinfo"]),
        ("Fans", "fan1", &["hwinfo", "aida64", "lhm"]),
        ("RAM temp, read and write", "ram_t", &["hwinfo"]),
        ("Busiest thread, free space, clock", "cpu_max", &[]),
        ("CPU utilisation, RAM", "cpu", &[]),
        ("SSD temp, read, write, busy", "ssd_r", &[]),
    ];
    let rh = 30.0;
    p.fill(x0, ty, tw, 30.0 + rows.len() as f64 * rh, CARD);
    for (l, f) in [("READING", 0.0), ("USING NOW", 0.38), ("IF THAT STOPS", 0.64)] {
        p.text((x0 + 14.0) + tw * f, ty, 200.0, 30.0, l, Face::Semi, 11.0, FAINT, LEFT);
    }
    p.fill(x0, ty + 29.0, tw, 1.0, LINE);
    for (i, (name, key, can)) in rows.iter().enumerate() {
        let ry = ty + 30.0 + i as f64 * rh;
        p.text(x0 + 14.0, ry, tw * 0.38 - 20.0, rh, name, Face::Semi, 14.0, TEXT, LEFT);
        let src = if *key == "ftg" {
            crate::overlay::ftg_status(st).split(" \u{b7} ").next().unwrap_or("RTSS").to_string()
        } else {
            source_of(key)
        };
        let ok = !src.starts_with("needs") && src != "not available" && !src.contains("not running") && !src.contains("isn't");
        p.text((x0 + 14.0) + tw * 0.38, ry, tw * 0.26 - 10.0, rh, &src, Face::Semi, 14.0, if ok { lime() } else { AMBER }, LEFT);
        // what takes over: the other sources that have it, in your order
        let backup = if *key == "ftg" {
            // RTSS only: nothing takes over
            if src == "RTSS" { "nothing else (RTSS only)".to_string() } else { "start RTSS to see the graph".to_string() }
        } else if *key == "fan1" {
            // the fans: HWiNFO first, then the other two tools, always in that order
            let others: Vec<&str> = ["HWiNFO64", "AIDA64", "LibreHardwareMonitor"].into_iter().filter(|n| *n != src.as_str()).collect();
            others.join(", then ")
        } else if can.is_empty() {
            if *key == "fps" {
                // PresentMon works out animation error from when each frame starts,
                // unless the game marks its own frames
                "nothing else can (anim error estimated)".to_string()
            } else if ["gpu_busy", "lat"].contains(key) { "nothing else can".to_string() } else { "always available".to_string() }
        } else {
            let mut others: Vec<&str> = st.src_order.iter().filter(|o| can.contains(&o.as_str()))
                .map(|o| src_label(o)).filter(|n| *n != src.as_str()).collect();
            // Windows' own readouts are always last
            if can.contains(&"windows") && src.as_str() != "Windows" {
                others.push("Windows");
            }
            if others.is_empty() { "nothing else".to_string() } else { others.join(", then ") }
        };
        p.text((x0 + 14.0) + tw * 0.64, ry, tw * 0.36 - 20.0, rh, &backup, Face::Medium, 13.0, MUTED, LEFT);
        if i + 1 < rows.len() {
            p.fill(x0, ry + rh - 1.0, tw, 1.0, LINE3);
        }
    }
    let by = ty + 30.0 + rows.len() as f64 * rh + 14.0;
    p.fill(x0, by, 3.0, 40.0, lime());
    p.text(x0 + 14.0, by, tw - 20.0, 20.0, "SAFE WITH ANTI-CHEAT: never opens the game or reads its memory, injects nothing, installs no drivers.",
           Face::Semi, 12.0, TEXT, LEFT);
    p.text(x0 + 14.0, by + 20.0, tw - 20.0, 20.0, "RTSS, HWiNFO64, GPU-Z and Afterburner are only read, never changed. (RTSS itself hooks games; PresentMon doesn't.)",
           Face::Medium, 12.0, MUTED, LEFT);

}

/// The source order with up and down arrows; returns its height.
fn source_order_rows(p: &mut P, st: &Settings, sx: f64, oy: f64, rw: f64) -> f64 {
    let fd = crate::sensors::found().lock().unwrap().clone();
    let oh = 52.0 + 4.0 * 34.0 + 8.0;
    p.card(sx, oy, rw, oh, CARD, LINE);
    p.heading(sx + 16.0, oy + 10.0, "SOURCE ORDER");
    p.text(sx + 16.0, oy + 28.0, rw - 32.0, 18.0, "Each reading comes from the first one that has it",
           Face::Medium, 11.0, MUTED, LEFT);
    for (i, o) in st.src_order.iter().enumerate() {
        let ry = oy + 52.0 + i as f64 * 34.0;
        p.fill(sx + 1.0, ry, rw - 2.0, 1.0, LINE3);
        p.text(sx + 16.0, ry, 20.0, 34.0, &format!("{}", i + 1), Face::Mono, 13.0, FAINT, LEFT);
        p.text(sx + 40.0, ry, 200.0, 34.0, src_label(o), Face::Bold, 14.0, TEXT, LEFT);
        if i == 0 {
            let tx = sx + 40.0 + p.width(src_label(o), Face::Bold, 14.0) + 10.0;
            p.fill(tx, ry + 9.0, 58.0, 16.0, lime());
            p.text(tx, ry + 9.0, 58.0, 16.0, "FIRST", Face::Bold, 10.0, ink(), CENTRE);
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

    oh
}

/// Apps that never count as the game, and every app that has drawn frames.
fn game_detection_card(p: &mut P, st: &Settings, ed: &Editing, sx: f64, iy: f64, rw: f64, ih: f64) {
    let np = now_playing();
    // apps that never count as the game
    p.card(sx, iy, rw, ih, CARD, LINE);
    p.heading(sx + 16.0, iy + 10.0, "APPS THAT NEVER COUNT AS THE GAME");
    p.text(sx + 16.0, iy + 28.0, rw - 32.0, 18.0, "Click one to take it off. Chrome over the game keeps the game.",
           Face::Medium, 11.0, MUTED, LEFT);
    // lay the chips out in rows, then show three rows at a time
    let mut rows_of: Vec<Vec<(String, f64)>> = vec![Vec::new()];
    let mut cx = sx + 16.0;
    for e in &st.ignore {
        let w = p.width(e, Face::Medium, 12.0) + 34.0;
        if cx + w > sx + rw - 24.0 && !rows_of.last().unwrap().is_empty() {
            rows_of.push(Vec::new());
            cx = sx + 16.0;
        }
        rows_of.last_mut().unwrap().push((e.clone(), w));
        cx += w + 6.0;
    }
    const IGN_ROWS: usize = 3;
    let first_row = IGN_FIRST.load(std::sync::atomic::Ordering::Relaxed).min(rows_of.len().saturating_sub(IGN_ROWS));
    IGN_FIRST.store(first_row, std::sync::atomic::Ordering::Relaxed);
    if rows_of.len() > IGN_ROWS {
        p.text(sx + rw - 210.0, iy + 8.0, 120.0, 20.0, &format!("{} apps", st.ignore.len()), Face::Medium, 11.0, FAINT, RIGHT);
        p.button(sx + rw - 78.0, iy + 8.0, 28.0, 20.0, "\u{25b2}", false, 10.0, Act::IgnScroll(-1));
        p.button(sx + rw - 46.0, iy + 8.0, 28.0, 20.0, "\u{25bc}", false, 10.0, Act::IgnScroll(1));
    }
    let cy0 = iy + 54.0;
    for (ri, row) in rows_of.iter().skip(first_row).take(IGN_ROWS).enumerate() {
        let cy = cy0 + ri as f64 * 30.0;
        let mut cx = sx + 16.0;
        for (e, w) in row {
            p.fill(cx, cy, *w, 24.0, 0x161D26);
            p.border(cx, cy, *w, 24.0, LINE);
            p.text(cx + 8.0, cy, w - 26.0, 24.0, e, Face::Medium, 12.0, TEXT, LEFT);
            p.text(cx + w - 20.0, cy, 14.0, 24.0, "\u{d7}", Face::Bold, 13.0, MUTED, CENTRE);
            p.hit(cx, cy, *w, 24.0, Act::Unignore(e.clone()));
            cx += w + 6.0;
        }
    }
    let shown_rows = rows_of.len().min(IGN_ROWS).max(1) as f64;
    p.wheel(sx, cy0, rw, shown_rows * 30.0, Act::IgnScroll(1), 30.0);
    p.scrollbar(sx + rw - 8.0, cy0, shown_rows * 30.0 - 6.0, first_row, IGN_ROWS, rows_of.len());
    let ey = cy0 + (shown_rows - 1.0) * 30.0 + 34.0;
    let editing = if let Editing::Ignore(t) = ed { Some(t.clone()) } else { None };
    p.fill(sx + 16.0, ey, rw - 110.0, 30.0, 0x0A0D11);
    p.border(sx + 16.0, ey, rw - 110.0, 30.0, if editing.is_some() { lime() } else { LINE2 });
    match &editing {
        Some(t) => p.text(sx + 26.0, ey, rw - 130.0, 30.0, &format!("{t}_"), Face::Mono, 13.0, TEXT, LEFT),
        None => p.text(sx + 26.0, ey, rw - 130.0, 30.0, "click and type an app, e.g. vlc.exe", Face::Medium, 12.0, FAINT, LEFT),
    }
    p.hit(sx + 16.0, ey, rw - 110.0, 30.0, Act::EditIgnore);
    p.button(sx + rw - 86.0, ey, 70.0, 30.0, "ADD", true, 12.0, Act::AddIgnore);
    // every app that has drawn frames, kept after it stops, each with Ignore
    let ly = ey + 44.0;
    p.fill(sx + 1.0, ly, rw - 2.0, 1.0, LINE);
    p.heading(sx + 16.0, ly + 8.0, "APPS THAT HAVE DRAWN FRAMES");
    let game_exe = np.exe.to_ascii_lowercase();
    let live = crate::frames::active_apps();
    let all = crate::apps::list();
    let hist: Vec<String> = history::games().iter().map(|g| g.key.clone()).collect();
    let row_h = 40.0;
    let top = ly + 32.0;
    let rows = (((iy + ih - 6.0) - top) / row_h).floor().max(1.0) as usize;
    let first = APPS_FIRST.load(std::sync::atomic::Ordering::Relaxed).min(all.len().saturating_sub(rows));
    let mut hx = sx + rw - 16.0;
    if !all.is_empty() {
        let cw2 = p.width("CLEAR OLD", Face::Semi, 10.0) + 18.0;
        hx -= cw2;
        p.button(hx, ly + 5.0, cw2, 22.0, "CLEAR OLD", false, 10.0, Act::ClearApps);
    }
    if all.len() > rows {
        hx -= 30.0;
        p.button(hx, ly + 5.0, 26.0, 22.0, "\u{25bc}", false, 10.0, Act::AppsScroll(1));
        hx -= 30.0;
        p.button(hx, ly + 5.0, 26.0, 22.0, "\u{25b2}", false, 10.0, Act::AppsScroll(-1));
    }
    if all.is_empty() {
        p.text(sx + 16.0, top, rw - 32.0, 30.0, "None yet: apps appear here the first time they draw frames", Face::Medium, 12.0, FAINT, LEFT);
    }
    p.wheel(sx, top, rw, rows as f64 * row_h, Act::AppsScroll(1), row_h);
    p.scrollbar(sx + rw - 6.0, top + 2.0, rows as f64 * row_h - 4.0, first, rows, all.len());
    for (i, (exe, t)) in all.iter().skip(first).take(rows).enumerate() {
        let ry = top + i as f64 * row_h;
        p.fill(sx + 1.0, ry, rw - 2.0, 1.0, LINE3);
        let now_fps = live.iter().find(|(n, _)| n.eq_ignore_ascii_case(exe)).map(|(_, f)| *f);
        let ignored = st.is_ignored(exe);
        let key = history::key_of(exe);
        let has_hist = hist.iter().any(|k| *k == key);
        // buttons from the right
        let mut bx = sx + rw - 16.0;
        let bw = 84.0;
        bx -= bw;
        if ignored {
            p.fill(bx, ry + 9.0, bw, 22.0, 0x3A1E1E);
            p.text(bx, ry + 9.0, bw, 22.0, "IGNORED", Face::Bold, 10.0, 0xFF8A80, CENTRE);
            p.hit(bx, ry + 9.0, bw, 22.0, Act::Unignore(exe.to_ascii_lowercase()));
        } else {
            p.button(bx, ry + 9.0, bw, 22.0, "IGNORE", false, 10.0, Act::IgnoreApp(exe.clone()));
        }
        if ignored && has_hist {
            // a second click deletes
            let asked = APP_DEL.lock().unwrap().as_deref() == Some(key.as_str());
            let lab = if asked { "CLICK AGAIN TO DELETE" } else { "DELETE HISTORY" };
            let dw = p.width(lab, Face::Semi, 10.0) + 16.0;
            bx -= dw + 6.0;
            p.button(bx, ry + 9.0, dw, 22.0, lab, false, 10.0, Act::AppHistDelete(key.clone()));
            if asked {
                p.border(bx, ry + 9.0, dw, 22.0, RED);
            }
        }
        if !ignored && exe.to_ascii_lowercase() == game_exe {
            let tw = p.width("ON OVERLAY", Face::Bold, 10.0) + 14.0;
            bx -= tw + 6.0;
            p.fill(bx, ry + 9.0, tw, 22.0, lime());
            p.text(bx, ry + 9.0, tw, 22.0, "ON OVERLAY", Face::Bold, 10.0, ink(), CENTRE);
        }
        let tw = bx - sx - 24.0;
        p.text(sx + 16.0, ry + 3.0, tw, 20.0, exe, Face::Mono, 13.0, if ignored { MUTED } else { TEXT }, LEFT);
        let (status, rgb) = match now_fps {
            Some(f) => (format!("drawing frames now \u{b7} {f:.0} FPS"), 0x7EE787),
            None => (format!("last seen {}", crate::apps::ago(*t)), FAINT),
        };
        let status = if has_hist { format!("{status} \u{b7} in History") } else { status };
        p.text(sx + 16.0, ry + 21.0, tw, 16.0, &status, Face::Medium, 11.0, rgb, LEFT);
    }
}

/// Every hardware change FrameLens has seen, newest first.
fn hw_log_card(p: &mut P, x: f64, y: f64, w: f64) {
    let log = crate::hwchange::log();
    let rows = log.len().min(12);
    let h = 52.0 + if rows == 0 { 30.0 } else { rows as f64 * 32.0 } + 12.0;
    p.card(x, y, w, h, CARD, LINE);
    p.text(x + 16.0, y + 14.0, 600.0, 18.0, "HARDWARE CHANGES", Face::Bold, 12.0, TEXT, LEFT);
    p.text(x + 300.0, y + 14.0, w - 316.0, 18.0,
           "GPU, CPU, RAM, monitor, drives, GPU driver and Windows version \u{b7} a part counts as changed once it's seen twice",
           Face::Medium, 11.5, FAINT, RIGHT);
    if rows == 0 {
        p.text(x + 16.0, y + 46.0, w - 32.0, 20.0, "No changes yet. FrameLens has written down your current parts and will say when one changes.",
               Face::Medium, 12.5, MUTED, LEFT);
        return;
    }
    for (i, c) in log.iter().take(rows).enumerate() {
        let ry = y + 46.0 + i as f64 * 32.0;
        p.fill(x + 16.0, ry, w - 32.0, 1.0, LINE3);
        p.text(x + 16.0, ry, 150.0, 32.0, &format!("{} {}", history::day_text(c.t), history::clock(c.t)), Face::Mono, 11.5, MUTED, LEFT);
        p.text(x + 170.0, ry, 120.0, 32.0, &c.part, Face::Bold, 12.5, TEXT, LEFT);
        let ow = p.width(&c.old, Face::Medium, 12.0).min(520.0);
        p.text(x + 300.0, ry, 520.0, 32.0, &c.old, Face::Medium, 12.0, FAINT, LEFT);
        arrow(p, x + 310.0 + ow, ry + 16.0, 22.0, MUTED);
        p.text(x + 342.0 + ow, ry, w - 360.0 - ow, 32.0, &c.new, Face::Semi, 12.0, TEXT, LEFT);
    }
}

// ---- the window ------------------------------------------------------------------

const WIN_STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_THICKFRAME;

/// How big this window is drawn (k: the mockup's 1600 × 960 to pixels) and
/// how tall it can be on its screen. Its size choice, the screen's scaling
/// and the screen decide: NORMAL never goes below 85% just to fit a short
/// screen (it scrolls instead), LARGE goes by width alone.
fn win_k(h: HWND) -> (f64, i32) {
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, AdjustWindowRectExForDpi};
    unsafe {
        let mon = if h.is_null() { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) } else { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let wk = mi.rcWork;
        let dpi_raw = if h.is_null() { GetDpiForSystem() } else { GetDpiForWindow(h) }.max(96);
        let dpi = dpi_raw as f64 / 96.0;
        // the frame round the window
        let mut fr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        AdjustWindowRectExForDpi(&mut fr, WIN_STYLE, 0, 0, dpi_raw);
        let (fw, fh) = ((fr.right - fr.left) as f64, (fr.bottom - fr.top) as f64);
        let (sw, sh) = ((wk.right - wk.left) as f64 - fw, (wk.bottom - wk.top) as f64 - fh);
        let by_dpi = 0.85 * 1.25 * dpi;
        let fit_w = sw * 0.97 / 1600.0;
        let fit_h = sh * 0.97 / 960.0;
        let k = match settings::get_normal().win_size {
            0 => by_dpi.min(fit_w).min(fit_h) * 0.85,
            2 => (by_dpi * 1.2).min(fit_w),
            _ => by_dpi.min(fit_w).min(fit_h.max(0.85)),
        }.max(0.5);
        let view_h = ((960.0 * k).round() as i32).min(sh as i32);
        (k, view_h)
    }
}

/// Size the window for its screen and size choice (and draw it again).
fn win_fit(_resize: bool) {
    let h = UI.with(|u| u.borrow().hwnd);
    if h.is_null() {
        return;
    }
    let (k, view_h) = win_k(h);
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        ui.k = k;
        ui.cv = None;
        ui.tall = None;
        ui.view_h = view_h;
        ui.wy = 0;
    });
    unsafe {
        let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h).max(96);
        let mut r = RECT { left: 0, top: 0, right: (1600.0 * k).round() as i32, bottom: view_h };
        windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut r, WIN_STYLE, 0, 0, dpi);
        let (w, wh) = (r.right - r.left, r.bottom - r.top);
        // keep it on its screen
        let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetWindowRect(h, &mut wr);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
        let wk = mi.rcWork;
        let x = wr.left.min(wk.right - w).max(wk.left);
        let y = wr.top.min(wk.bottom - wh).max(wk.top);
        SetWindowPos(h, null_mut(), x, y, w, wh, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    redraw();
}

/// How far down the window is scrolled (pixels).
fn win_y() -> i32 {
    UI.with(|u| u.borrow().wy)
}

/// Scroll the window by `dy` pixels (0: just keep it in range).
fn win_scroll(dy: f64) {
    let h = UI.with(|u| {
        let mut ui = u.borrow_mut();
        let full = (960.0 * ui.k).round() as i32;
        let max = (full - ui.view_h).max(0);
        let ny = ((ui.wy as f64 + dy * ui.k).round() as i32).clamp(0, max);
        let moved = ny != ui.wy;
        ui.wy = ny;
        if moved { ui.hwnd } else { null_mut() }
    });
    if !h.is_null() {
        unsafe { InvalidateRect(h, null(), 0) };
    }
}

/// The tab is scrolled as far as it goes that way (n = 1 down, -1 up).
fn tab_at_end(n: i32) -> bool {
    UI.with(|u| {
        let ui = u.borrow();
        let t = ui.tab as usize;
        if n < 0 {
            ui.scroll[t] <= 0.0
        } else {
            // as in render_tab: the tab's content against the window's foot
            ui.tab_h[t] <= 938.0 || ui.scroll[t] >= (ui.tab_h[t] + 16.0 - 928.0).max(0.0) - 1.0
        }
    })
}

fn render(ui: &mut Ui) {
    render_tab(ui);
    if history::view().lock().unwrap().anim.is_some() && !ui.hwnd.is_null() {
        unsafe { SetTimer(ui.hwnd, ANIM_TIMER, 15, None) };
    }
    draw_apply(ui);
    draw_hw_notice(ui);
    draw_why(ui);
    draw_confirm(ui);
}

/// The "apply these settings?" pop-up: title, what happens, what gets saved, and the action on yes.
struct Confirm {
    title: String,
    body: String,
    chips: Vec<String>,
    ok: String,
    act: Act,
}
static CONFIRM: std::sync::Mutex<Option<Confirm>> = std::sync::Mutex::new(None);

fn ask(title: String, body: String, chips: Vec<String>, ok: String, act: Act) {
    *CONFIRM.lock().unwrap() = Some(Confirm { title, body, chips, ok, act });
}

fn draw_confirm(ui: &mut Ui) {
    let Some((title, body, list, ok, act)) = CONFIRM.lock().unwrap().as_ref()
        .map(|c| (c.title.clone(), c.body.clone(), c.chips.clone(), c.ok.clone(), c.act.clone())) else { return };
    let Some(mut cv) = ui.cv.take() else { return };
    let k = ui.k;
    {
        let mut p = P { cv: &mut cv, k, hits: &mut ui.hits, maxy: 0.0, off: None };
        // a click outside is a no
        p.hit(0.0, 0.0, 1600.0, 960.0, Act::ConfirmNo);
        p.fill_a(0.0, 0.0, 1600.0, 960.0, 0x000000, 0.55);
        let (w, x) = (520.0, (1600.0 - 520.0) / 2.0);
        let lines = wrap_lines(&mut p, &body, Face::Medium, 12.5, w - 48.0);
        // measure the chips off screen first, so the box fits them
        let ch = if list.is_empty() { 0.0 } else {
            let (mut cx, mut rows) = (x + 24.0, 1.0);
            for c in &list {
                let cw = p.width(c, Face::Semi, 11.5) + 18.0;
                if cx + cw > x + w - 24.0 && cx > x + 24.0 { cx = x + 24.0; rows += 1.0; }
                cx += cw + 6.0;
            }
            22.0 + rows * 28.0 - 6.0 + 22.0
        };
        let h = 66.0 + lines.len() as f64 * 19.0 + 14.0 + ch + 70.0;
        let y = ((960.0 - h) / 2.0).max(40.0);
        p.fill(x - 6.0, y + 6.0, w + 12.0, h, 0x000000);
        p.fill(x, y, w, h, 0x0B0F14);
        p.border(x, y, w, h, lime());
        p.hit(x, y, w, h, Act::Nothing);
        p.text(x + 24.0, y + 20.0, w - 48.0, 26.0, &title, Face::Bold, 17.0, TEXT, LEFT);
        let mut ry = y + 58.0;
        for l in &lines {
            p.text(x + 24.0, ry, w - 48.0, 19.0, l, Face::Medium, 12.5, MUTED, LEFT);
            ry += 19.0;
        }
        ry += 14.0;
        if !list.is_empty() {
            p.text(x + 24.0, ry, w - 48.0, 16.0, "WHAT GETS SAVED", Face::Bold, 10.5, MUTED, LEFT);
            chips(&mut p, x + 24.0, ry + 22.0, x + w - 24.0, &list);
            ry += ch;
        }
        p.fill(x, ry, w, 1.0, LINE);
        let ow = p.width(&ok, Face::Bold, 12.0) + 40.0;
        p.button(x + w - 24.0 - ow, ry + 18.0, ow, 34.0, &ok, true, 12.0, act);
        p.button(x + w - 24.0 - ow - 12.0 - 110.0, ry + 18.0, 110.0, 34.0, "DON'T APPLY", false, 12.0, Act::ConfirmNo);
    }
    ui.cv = Some(cv);
}

/// The note for a greyed control, for a few seconds after it's clicked.
fn draw_why(ui: &mut Ui) {
    let why = WHY.lock().unwrap().clone();
    let Some((t, _)) = why.filter(|(_, at)| at.elapsed().as_secs_f64() < 5.0) else { return };
    let Some(mut cv) = ui.cv.take() else { return };
    let k = ui.k;
    {
        let mut p = P { cv: &mut cv, k, hits: &mut ui.hits, maxy: 0.0, off: None };
        let w = p.width(&t, Face::Semi, 13.0) + 64.0;
        let x = (1600.0 - w) / 2.0;
        // just above the bottom of the part of the window in view
        let y = if ui.view_h > 0 { (((ui.wy + ui.view_h) as f64 / k) - 90.0).min(870.0) } else { 870.0 };
        p.fill(x, y, w, 40.0, 0x1E1A10);
        p.border(x, y, w, 40.0, AMBER);
        p.fill(x, y, 4.0, 40.0, AMBER);
        p.text(x + 22.0, y, 20.0, 40.0, "!", Face::Bold, 15.0, AMBER, LEFT);
        p.text(x + 40.0, y, w - 52.0, 40.0, &t, Face::Semi, 13.0, TEXT, LEFT);
    }
    ui.cv = Some(cv);
}

/// The settings window and dashboard in the light theme now.
fn ui_light() -> bool {
    match settings::get_normal().ui_theme {
        1 => true,
        2 => crate::patches::windows_light(),
        _ => false,
    }
}

/// The window's title bar follows the theme (dark or light), set only when it changes.
fn tc_title(h: HWND, light: bool) {
    static LAST: std::sync::Mutex<Option<(usize, bool)>> = std::sync::Mutex::new(None);
    if h.is_null() {
        return;
    }
    let mut l = LAST.lock().unwrap();
    if *l == Some((h as usize, light)) {
        return;
    }
    *l = Some((h as usize, light));
    let dark: i32 = if light { 0 } else { 1 };
    unsafe {
        // DWMWA_USE_IMMERSIVE_DARK_MODE
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(h, 20, &dark as *const i32 as *const _, 4);
    }
}

fn render_tab(ui: &mut Ui) {
    // the Sensors, Look and Place tabs show the running game's profile when it's on
    let st = if ui.tab <= 2 { settings::get_for_tabs() } else { settings::get_normal() };
    let (w, h) = ((1600.0 * ui.k).round() as i32, (960.0 * ui.k).round() as i32);
    let mut cv = match ui.cv.take() {
        Some(c) if c.w == w && c.h == h => c,
        _ => Canvas::new(w, h),
    };
    let light = ui_light();
    cv.light = light;
    cv.cleartype = true;
    tc_title(ui.hwnd, light);
    cv.clear(BG);
    ui.hits.clear();
    WHEEL.with(|z| z.borrow_mut().clear());
    let tab = ui.tab as usize;
    let k = ui.k;
    {
        let mut p = P { cv: &mut cv, k, hits: &mut ui.hits, maxy: 0.0, off: None };
        header(&mut p, ui.tab);
        p.text(32.0, 936.0, 600.0, 18.0, &format!("{APP} {VERSION} \u{b7} closing this window keeps the overlay running (tray icon by the clock)"),
               Face::Medium, 11.0, FAINT, LEFT);
        if ui.tab == 0 {
            hwinfo_note(&mut p, &st);
        }
    }
    // the tab itself: drawn straight onto the window when it fits, or onto a
    // taller picture that the window shows part of, scrolled with the wheel
    const TOP: f64 = 102.0;
    const BOTTOM: f64 = 928.0;
    let tall = ui.tab_h[tab] > BOTTOM + 10.0;
    let wheel_from = WHEEL.with(|z| z.borrow().len());
    let mut tab_hits: Vec<(RECT, Act)> = Vec::new();
    let mut tcv = if tall {
        let th = ((ui.tab_h[tab] + 40.0) * k).round() as i32;
        match ui.tall.take() {
            Some(c) if c.w == w && c.h >= th && c.h < th + (400.0 * k) as i32 => c,
            _ => Canvas::new(w, th + (200.0 * k) as i32),
        }
    } else {
        Canvas::new(1, 1)
    };
    let used = {
        tcv.light = light;
        tcv.cleartype = true;
        let target: &mut Canvas = if tall { tcv.clear(BG); &mut tcv } else { &mut cv };
        let mut p = P { cv: target, k, hits: &mut tab_hits, maxy: 0.0, off: None };
        // a game's profile on show: its highlights in the profile colour
        let showing_profile = ui.tab <= 2 && settings::draft_info().is_some();
        PROFILE_INK.with(|c| c.set(showing_profile.then(profile_colour)));
        let r = match ui.tab {
            0 => tab_sensors(&mut p, &st, &ui.edit),
            1 => tab_look(&mut p, &st),
            2 => tab_place(&mut p, &st, &ui.edit),
            3 | 4 => {}
            5 => tab_history(&mut p, &ui.edit),
            6 => tab_bench(&mut p, &st, &ui.edit),
            APP_TAB => tab_app(&mut p, &st, &ui.edit),
            _ => tab_games(&mut p, &st),
        };
        PROFILE_INK.with(|c| c.set(None));
        let _ = r;
        p.maxy
    };
    let was_tall = tall;
    ui.tab_h[tab] = used;
    if std::env::var("FLFPS_PROFILE").is_ok() {
        crate::log(&format!("tab {tab} content ends at {used:.0}"));
    }
    if !was_tall {
        ui.scroll[tab] = 0.0;
        ui.hits.extend(tab_hits);
        ui.cv = Some(cv);
        // it no longer fits: draw it again, scrollable
        if used > BOTTOM + 10.0 {
            render_tab(ui);
        }
        return;
    }
    // copy the part in view onto the window
    let max_scroll = (used + 16.0 - BOTTOM).max(0.0);
    let sc = ui.scroll[tab].clamp(0.0, max_scroll);
    ui.scroll[tab] = sc;
    let (vt, vb, off) = ((TOP * k).round() as i32, (BOTTOM * k).round() as i32, (sc * k).round() as i32);
    for y in vt..vb {
        let sy = y + off;
        if sy < 0 || sy >= tcv.h || y >= cv.h {
            continue;
        }
        let (a, b) = ((y * cv.w) as usize, (sy * tcv.w) as usize);
        let n = cv.w.min(tcv.w) as usize;
        cv.px[a..a + n].copy_from_slice(&tcv.px[b..b + n]);
    }
    // clicks and wheel spots move with the content, and only count in view
    let shift = |r: &RECT| -> Option<RECT> {
        let (t, b) = ((r.top - off).max(vt), (r.bottom - off).min(vb));
        (b > t).then(|| RECT { left: r.left, top: t, right: r.right, bottom: b })
    };
    // the whole view scrolls with the wheel; lists inside scroll first
    let view = RECT { left: 0, top: vt, right: w, bottom: vb };
    let inner: Vec<(RECT, Act, f64)> = WHEEL.with(|z| z.borrow_mut().drain(wheel_from..).collect());
    WHEEL.with(|z| {
        let mut z = z.borrow_mut();
        z.push((view, Act::TabScroll(1), 1.0));
        for (r, a, st) in inner {
            if let Some(r) = shift(&r) {
                z.push((r, a, st));
            }
        }
    });
    for (r, a) in tab_hits {
        if let Some(r) = shift(&r) {
            ui.hits.push((r, a));
        }
    }
    // a scroll bar down the right edge
    {
        let mut p = P { cv: &mut cv, k, hits: &mut ui.hits, maxy: 0.0, off: None };
        let vh = BOTTOM - TOP;
        let th = (vh * vh / (used + 16.0 - TOP)).max(40.0);
        let ty = TOP + (vh - th) * if max_scroll > 0.0 { sc / max_scroll } else { 0.0 };
        p.fill_a(1590.0, TOP, 5.0, vh, 0xFFFFFF, 0.06);
        p.fill(1590.0, ty, 5.0, th, lime());
    }
    ui.tall = Some(tcv);
    ui.cv = Some(cv);
}

fn redraw() {
    let h = UI.with(|u| {
        // busy (called from inside itself): Windows repaints later instead
        let Ok(mut ui) = u.try_borrow_mut() else { return null_mut() };
        if ui.hwnd.is_null() || unsafe { IsWindowVisible(ui.hwnd) } == 0 {
            return null_mut();
        }
        let t0 = std::time::Instant::now();
        render(&mut ui);
        if std::env::var("FLFPS_PROFILE").is_ok() {
            crate::log(&format!("settings window drawn in {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0));
        }
        ui.hwnd
    });
    if !h.is_null() {
        unsafe { InvalidateRect(h, null(), 0) };
    }
}

fn commit_edit(ui: &mut Ui) {
    match std::mem::replace(&mut ui.edit, Editing::None) {
        Editing::Limit(i, crit, t) => {
            // cleared: back to the automatic limit (where there is one)
            if t.trim().is_empty() && matches!(settings::ALERTS[i].key, "cpu_t" | "cpu_pwr" | "gpu_t" | "gpu_hot" | "gpu_pwr" | "ssd_t" | "pin16w") {
                settings::update(|s| if crit { s.limits[i].crit = 0.0 } else { s.limits[i].warn = 0.0 });
            } else if let Ok(v) = t.trim().replace(',', ".").parse::<f64>() {
                settings::update(|s| if crit { s.limits[i].crit = v } else { s.limits[i].warn = v });
            }
        }
        Editing::BenchSearch(t) => {
            *BENCH_SEARCH.lock().unwrap() = t.trim().to_string();
        }
        Editing::HistSearch(t) => {
            *HIST_SEARCH.lock().unwrap() = t.trim().to_string();
        }
        Editing::IdleW(t) => {
            // typed at the desktop: note the CPU and GPU draw now, so the rest of
            // the PC can be worked out (in a game it's learned at idle instead)
            match t.trim().parse::<i32>() {
                Ok(v) if v >= 10 => {
                    let cg = crate::sensors::idle_cg_now().unwrap_or(0.0);
                    settings::update(|s| {
                        s.pc_idle_w = v.min(2000);
                        s.pc_idle_cg = cg;
                    });
                }
                _ if t.trim().is_empty() => settings::update(|s| {
                    s.pc_idle_w = 0;
                    s.pc_idle_cg = 0.0;
                }),
                _ => {}
            }
        }
        Editing::Label(t) => {
            // only for the game on the Benchmark tab
            let t = t.trim().replace('|', " ");
            if let Some(k) = BENCH_SHOWN_KEY.lock().unwrap().clone() {
                settings::update(|s| {
                    if t.is_empty() { s.bench_labels.remove(&k); } else { s.bench_labels.insert(k.clone(), t.clone()); }
                });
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
        _ => {}
    }
}

const SLIDE_TIMER: usize = 9;
static SLIDE_X: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
thread_local! {
    static SLIDE_AT: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// Move the dragged slider to the newest mouse position, and redraw.
fn slide_now() {
    let drag = UI.with(|u| u.borrow().drag.clone());
    if let Some(Act::Slide(w, x0, x1)) = drag {
        slide(w, x0, x1, SLIDE_X.load(std::sync::atomic::Ordering::Relaxed));
        SLIDE_AT.with(|t| t.set(Some(std::time::Instant::now())));
        redraw();
    }
}

fn slide(which: Slider, x0: i32, x1: i32, mx: i32) {
    let f = ((mx - x0) as f64 / (x1 - x0).max(1) as f64).clamp(0.0, 1.0);
    let (lo, hi) = match which {
        Slider::Size => (60, 250),
        Slider::Tint => (0, 100),
        Slider::Gap => (0, 300),
        Slider::FpsSize => (75, 300),
        Slider::Summary => (15, 180),
    };
    let v = lo + ((hi - lo) as f64 * f).round() as i32;
    // the Sensors, Look and Place tabs: a profile on show gets the change
    let on_tabs = UI.with(|u| u.borrow().tab) <= 2;
    let st = if on_tabs { settings::get_for_tabs() } else { settings::get_normal() };
    settings::TAB_EDITS.store(on_tabs, std::sync::atomic::Ordering::Relaxed);
    let cur = match which {
        Slider::Size => st.scale,
        Slider::Tint => st.tint,
        Slider::Gap => st.gap,
        Slider::FpsSize => st.fps_size,
        Slider::Summary => st.summary_secs,
    };
    if v != cur {
        settings::update(|s| match which {
            Slider::Size => s.scale = v,
            Slider::Tint => s.tint = v,
            Slider::Gap => s.gap = v,
            Slider::FpsSize => s.fps_size = v,
            Slider::Summary => s.summary_secs = v,
        });
    }
    settings::TAB_EDITS.store(false, std::sync::atomic::Ordering::Relaxed);
}

fn click(mx: i32, my: i32) {
    let act = UI.with(|u| {
        let mut ui = u.borrow_mut();
        let hit = ui.hits.iter().rev().find(|(r, _)| mx >= r.left && mx < r.right && my >= r.top && my < r.bottom)
            .map(|(_, a)| a.clone());
        // a click anywhere else finishes typing
        let keep = matches!((&hit, &ui.edit), (Some(Act::EditLimit(..)), Editing::Limit(..))
                            | (Some(Act::EditIgnore), Editing::Ignore(..))
                            | (Some(Act::EditLabel), Editing::Label(..))
                            | (Some(Act::EditBenchSearch), Editing::BenchSearch(..))
                            | (Some(Act::EditHistSearch), Editing::HistSearch(..))
                            | (Some(Act::EditIdleW), Editing::IdleW(..)));
        if ui.edit != Editing::None && !keep {
            commit_edit(&mut ui);
        }
        hit
    });
    let Some(act) = act else {
        redraw();
        return;
    };
    if let Act::Slide(w, x0, x1) = act {
        settings::DEFER_SAVE.store(true, std::sync::atomic::Ordering::Relaxed);
        SLIDE_X.store(mx, std::sync::atomic::Ordering::Relaxed);
        SLIDE_AT.with(|t| t.set(Some(std::time::Instant::now())));
        slide(w, x0, x1, mx);
        let h = UI.with(|u| {
            let mut ui = u.borrow_mut();
            ui.drag = Some(Act::Slide(w, x0, x1));
            ui.hwnd
        });
        unsafe { SetCapture(h) };
        redraw();
        return;
    }
    run_act(act);
}

/// The scrolling area under a point (the innermost), with one notch's height.
fn wheel_at(x: i32, y: i32) -> Option<(Act, f64)> {
    WHEEL.with(|z| z.borrow().iter().rev()
        .find(|(r, _, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a, s)| (a.clone(), *s)))
}

/// One notch of a scrolling area: n = 1 down, -1 up.
fn notch(a: &Act, n: i32) -> Act {
    match a {
        Act::AppsScroll(_) => Act::AppsScroll(n),
        Act::IgnScroll(_) => Act::IgnScroll(n),
        Act::HistList(_) => Act::HistList(n),
        Act::ApplyScroll(_) => Act::ApplyScroll(n),
        Act::HistStutScroll(_) => Act::HistStutScroll(n),
        Act::BenchListScroll(_) => Act::BenchListScroll(n),
        Act::BenchRunScroll(_) => Act::BenchRunScroll(n),
        Act::TabScroll(_) => Act::TabScroll(n),
        Act::CardScroll(c, _) => Act::CardScroll(*c, n),
        other => other.clone(),
    }
}

/// The mouse moved with the left button held in a scrolling area: past a few
/// pixels it becomes a drag, and the content follows the mouse (pulled up,
/// it scrolls down). A whole tab moves pixel by pixel; lists a row at a time.
fn drag_scroll(y: i32) {
    let k = UI.with(|u| u.borrow().k);
    let mut steps = 0i32;
    let mut tab_px = 0.0f64;
    PRESS.with(|p| {
        let mut g = p.borrow_mut();
        let Some(pr) = g.as_mut() else { return };
        if !pr.moved && (y - pr.y0).abs() as f64 > 6.0 * k {
            pr.moved = true;
            pr.last_y = y;
        }
        if !pr.moved {
            return;
        }
        let dy = (y - pr.last_y) as f64;
        pr.last_y = y;
        if matches!(pr.act, Act::TabScroll(_)) {
            tab_px = dy;
            return;
        }
        pr.acc += dy;
        while pr.acc <= -pr.step {
            pr.acc += pr.step;
            steps += 1;
        }
        while pr.acc >= pr.step {
            pr.acc -= pr.step;
            steps -= 1;
        }
    });
    if tab_px != 0.0 {
        UI.with(|u| {
            let mut ui = u.borrow_mut();
            let t = ui.tab as usize;
            ui.scroll[t] = (ui.scroll[t] - tab_px / ui.k).max(0.0);
        });
        redraw();
        return;
    }
    if steps != 0 {
        let a = PRESS.with(|p| p.borrow().as_ref().map(|pr| pr.act.clone()));
        if let Some(a) = a {
            let n = steps.signum();
            for _ in 0..steps.abs() {
                run_act(notch(&a, n));
            }
            redraw();
        }
    }
}

/// Do what a click (or a wheel notch) asks.
fn run_act(act: Act) {
    // a change from the Sensors, Look or Place tab goes to the profile shown there
    let tab = UI.with(|u| u.borrow().tab);
    settings::TAB_EDITS.store(tab <= 2, std::sync::atomic::Ordering::Relaxed);
    run_act_on(act);
    settings::TAB_EDITS.store(false, std::sync::atomic::Ordering::Relaxed);
}

fn run_act_on(act: Act) {
    let st = if UI.with(|u| u.borrow().tab) <= 2 { settings::get_for_tabs() } else { settings::get_normal() };
    match act {
        Act::Nothing => {}
        Act::TabScroll(d) => UI.with(|u| {
            let mut ui = u.borrow_mut();
            let t = ui.tab as usize;
            ui.scroll[t] = (ui.scroll[t] + d as f64 * 60.0).max(0.0);
        }),
        Act::IgnScroll(d) => {
            let v = IGN_FIRST.load(std::sync::atomic::Ordering::Relaxed) as i32 + d;
            IGN_FIRST.store(v.max(0) as usize, std::sync::atomic::Ordering::Relaxed);
        }
        Act::Tab(t) => {
            UI.with(|u| u.borrow_mut().wy = 0);
            *LOOK_GROUP.lock().unwrap() = None;
            BENCH_BIG.store(false, std::sync::atomic::Ordering::Relaxed);
            LOOK_BIG.store(false, std::sync::atomic::Ordering::Relaxed);
            // the old Alerts and Sources tabs are App settings pages now
            let t = old_tab(t);
            UI.with(|u| u.borrow_mut().tab = t)
        }
        Act::GameOpen(k) => {
            *GAME_OPEN.lock().unwrap() = Some(k);
            UI.with(|u| u.borrow_mut().scroll[7] = 0.0);
        }
        Act::HwSeen => crate::hwchange::mark_seen(),
        Act::GameBack => {
            *GAME_OPEN.lock().unwrap() = None;
            UI.with(|u| u.borrow_mut().scroll[7] = 0.0);
        }
        Act::GameMake(k) => {
            // set it up on the Sensors tab, with this game ticked in Apply to game
            UI.with(|u| u.borrow_mut().tab = 0);
            *APPLY.lock().unwrap() = Some(ApplyUi { picked: vec![k], first: 0 });
        }
        Act::GameHistory(k) => {
            let mut v = history::view().lock().unwrap();
            v.game = Some(k);
            v.sess = None;
            v.page = 0;
            v.fitted.clear();
            v.del = false;
            v.note.clear();
            drop(v);
            UI.with(|u| u.borrow_mut().tab = 5);
        }
        Act::GameBench(k) => {
            // the Benchmark tab names games by their exe; a game known only by
            // its launcher number is matched by its name instead
            let runs = crate::bench::games();
            let k = if runs.iter().any(|r| r.0 == k) { k } else {
                let title = crate::games::list().iter().find(|g| g.key == k).map(|g| g.title.clone()).unwrap_or_default();
                runs.iter().find(|r| crate::games::same_title(&r.1, &title)).map(|r| r.0.clone()).unwrap_or(k)
            };
            *BENCH_GAME.lock().unwrap() = Some(k);
            BENCH_PICK.lock().unwrap().clear();
            UI.with(|u| u.borrow_mut().tab = 6);
        }
        Act::Metric(i) => {
            settings::update(|s| s.on[i] = !s.on[i]);
            // a reading that grows its options when ticked stays in view
            *KEEP_IN_VIEW.lock().unwrap() = Some(i);
        }
        Act::FtNumber => settings::update(|s| s.ft_number = !s.ft_number),
        // one of the two always stays ticked
        Act::CbSafe(v) => settings::update(|s| s.cb_safe = v),
        Act::BackupSave => crate::polish::export_backup(),
        Act::BackupLoad => crate::polish::import_backup(),
        Act::UpdateNow => crate::update::check_now(),
        Act::BenchImage => {
            let key = BENCH_SHOWN_KEY.lock().unwrap().clone();
            let picked = BENCH_PICK.lock().unwrap().clone();
            if let Some(k) = key {
                crate::polish::bench_picture(&k, &picked);
            }
        }
        Act::LatFrom(v) => {
            settings::update(|s| s.lat_from = v);
            // REFLEX needs PresentMon tracking it: start it with tracking now if it isn't
            if v == 1 {
                crate::need_pcl_now("REFLEX chosen");
            }
        }
        Act::AnimAs(shown) => settings::update(|s| {
            if shown { s.anim_avg = !s.anim_avg } else { s.anim_real = !s.anim_real }
            if !s.anim_real && !s.anim_avg {
                if shown { s.anim_real = true } else { s.anim_avg = true }
            }
        }),

        Act::FgTag => settings::update(|s| s.fg_tag = !s.fg_tag),
        Act::RealFps => settings::update(|s| s.real_fps = !s.real_fps),
        Act::EdgeLines(m) => settings::update(|s| s.edge_lines = m),
        Act::Mix(b) => settings::update(|s| s.mix = b),
        Act::StyleGroup(i) => *LOOK_GROUP.lock().unwrap() = Some(i),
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
        Act::NamesSet(v) => settings::update(|s| s.names = v),
        Act::FontFigures => settings::update(|s| s.font_figures = !s.font_figures),
        Act::LookBig => {
            LOOK_BIG.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::Compact => settings::update(|s| s.compact = !s.compact),
        Act::Horizontal(b) => settings::update(|s| s.horizontal = b),
        Act::Place(v) => {
            if settings::get_normal().split {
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
        Act::AppMenu => UI.with(|u| {
            let mut u = u.borrow_mut();
            u.wy = 0;
            if u.tab == APP_TAB {
                u.tab = LAST_TAB.load(std::sync::atomic::Ordering::Relaxed);
            } else {
                LAST_TAB.store(u.tab, std::sync::atomic::Ordering::Relaxed);
                u.tab = APP_TAB;
            }
        }),
        Act::OpenSources => {
            UI.with(|u| {
                let mut u = u.borrow_mut();
                u.wy = 0;
                if u.tab != APP_TAB {
                    LAST_TAB.store(u.tab, std::sync::atomic::Ordering::Relaxed);
                    u.tab = APP_TAB;
                }
                u.scroll[APP_TAB as usize] = 0.0;
            });
            APP_PAGE.store(8, std::sync::atomic::Ordering::Relaxed);
        }
        Act::HideNa => settings::update(|s| s.hide_na = !s.hide_na),
        Act::WinSize(n) => {
            settings::update(|s| s.win_size = n.clamp(0, 2));
            win_fit(true);
        }
        Act::AppPage(n) => {
            APP_PAGE.store(n, std::sync::atomic::Ordering::Relaxed);
            UI.with(|u| u.borrow_mut().scroll[APP_TAB as usize] = 0.0);
        }
        Act::GameMode(v) => settings::update(|s| s.game_mode = v),
        Act::DeskMode(v) => settings::update(|s| s.desk_mode = v),
        Act::QuietAlerts(v) => settings::update(|s| s.quiet_alerts = v),
        Act::QuietDrops => settings::update(|s| s.quiet_drops = !s.quiet_drops),
        Act::QuietHold => settings::update(|s| s.quiet_hold = !s.quiet_hold),
        Act::StripPart(b) => settings::update(|s| s.strip_parts ^= b),
        Act::DeskSummary => settings::update(|s| s.desk_summary = !s.desk_summary),
        Act::SummarySkip => settings::update(|s| s.summary_skip = !s.summary_skip),
        Act::EditPeek => {
            HK_NOTE.lock().unwrap().clear();
            UI.with(|u| u.borrow_mut().edit = Editing::PeekKey)
        }
        Act::UnitsSup(v) => settings::update(|s| s.units_sup = v),
        Act::AlertAll => {
            ALERT_ALL.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::SrcEdit => {
            SRC_EDIT.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::SrcTable => {
            SRC_TABLE.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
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
        Act::Slide(..) => {}
        Act::EditHotkey => {
            HK_NOTE.lock().unwrap().clear();
            UI.with(|u| u.borrow_mut().edit = Editing::Hotkey)
        }
        Act::ShowAs(n) => settings::update(|s| {
            // one of each pair stays ticked
            match n {
                2 => s.vram_gb = !s.vram_gb || !s.vram_pct,
                3 => s.vram_pct = !s.vram_pct || !s.vram_gb,
                4 => s.ram_gb = !s.ram_gb || !s.ram_pct,
                5 => s.ram_pct = !s.ram_pct || !s.ram_gb,
                6 => s.clk_fast = !s.clk_fast || !s.clk_avg,
                8 => s.self_mb = !s.self_mb || !s.self_cpu,
                9 => s.self_cpu = !s.self_cpu || !s.self_mb,
                _ => s.clk_avg = !s.clk_avg || !s.clk_fast,
            }
        }),
        Act::Accent(i) => settings::update(|s| s.accent = i),
        Act::Font(i) => settings::update(|s| s.font = i),
        Act::FpsPos(i) => settings::update(|s| s.fps_pos = i),
        Act::FrameSlot(i) => settings::update(|s| s.frame_slot = i.clamp(0, 5)),
        Act::FtgOn => settings::update(|s| s.ftg_on = !s.ftg_on),

        Act::FtgSlot(i) => settings::update(|s| s.ftg_slot = i.clamp(0, 6)),
        Act::ThrPanel => settings::update(|s| s.thr_panel = !s.thr_panel),
        Act::CardScroll(c, n) => {
            let mut f = CARD_FIRST.lock().unwrap();
            let i = (c as usize).min(6);
            f[i] = (f[i] as i32 + n).max(0) as usize;
            if n > 0 {
                REVEAL.lock().unwrap()[i] = true;
            }
        }
        Act::ThrAcross(a) => settings::update(|s| s.thr_across = a),
        Act::ThrSpot(i) => settings::update(|s| s.thr_spot = i.rem_euclid(9)),
        Act::SrcMove(i, d) => settings::update(|s| {
            let j = i as i32 + d;
            if j >= 0 && (j as usize) < s.src_order.len() {
                s.src_order.swap(i, j as usize);
            }
        }),
        Act::Unignore(e) => settings::update(|s| s.ignore.retain(|x| *x != e)),
        Act::ClearApps => crate::apps::clear(&crate::frames::active_apps()),
        Act::AppsScroll(d) => {
            let v = APPS_FIRST.load(std::sync::atomic::Ordering::Relaxed) as i32 + d;
            APPS_FIRST.store(v.max(0) as usize, std::sync::atomic::Ordering::Relaxed);
        }
        Act::AppHistDelete(k) => {
            let mut a = APP_DEL.lock().unwrap();
            if a.as_deref() == Some(k.as_str()) {
                history::delete(&k);
                *a = None;
            } else {
                *a = Some(k);
            }
        }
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
        Act::EditLabel => UI.with(|u| {
            let mut ui = u.borrow_mut();
            if !matches!(ui.edit, Editing::Label(..)) {
                let k = BENCH_SHOWN_KEY.lock().unwrap().clone().unwrap_or_default();
                ui.edit = Editing::Label(settings::get_normal().bench_labels.get(&k).cloned().unwrap_or_default());
            }
        }),
        Act::HistGame(k) => {
            let mut v = history::view().lock().unwrap();
            v.game = Some(k);
            v.sess = None;
            v.page = 0;
            v.fitted.clear();
            v.del = false;
            v.note.clear();
        }
        Act::Noop => {}
        Act::DashOpen => dash_open(),
        Act::Outline(o) => settings::update(|s| s.outline = o),
        Act::DashOn => {
            settings::update(|s| s.dash = !s.dash);
            if !settings::get_normal().dash {
                dash_close();
            }
        }
        Act::DashEdit => DASH.with(|d| {
            let mut d = d.borrow_mut();
            d.edit = !d.edit;
            d.pick = None;
        }),
        Act::DashDim => DASH.with(|d| {
            let mut d = d.borrow_mut();
            d.dim = !d.dim;
        }),
        Act::DashFull => {
            let h = DASH.with(|d| d.borrow().hwnd);
            if !h.is_null() {
                unsafe { dash_full(h) };
            }
        }
        Act::DashTick(i) => settings::update(|s| {
            if let Some(v) = s.dash_on.get_mut(i) {
                *v = !*v;
            }
        }),
        Act::DashPick(i) => DASH.with(|d| {
            let mut d = d.borrow_mut();
            d.pick = if d.pick == Some(i) { None } else { Some(i) };
        }),
        Act::DashCol(i, c) => {
            settings::update(|s| {
                if let Some(v) = s.dash_col.get_mut(i) {
                    *v = c;
                }
            });
            DASH.with(|d| d.borrow_mut().pick = None);
        }
        Act::DashOledOk => settings::update(|s| s.dash_oled_ok = true),
        Act::CopyUse => {
            if let Some(u) = crate::selfuse::now() {
                let gpu = match u.gpu_pct() {
                    Some(g) => format!(" and {g:.1}% GPU (FrameLens {:.1}, PresentMon {:.1})", u.fl_gpu.unwrap_or(0.0), u.pm_gpu.unwrap_or(0.0)),
                    None => String::new(),
                };
                let t = format!("FrameLens FPS {VERSION} uses {:.0} MB of memory (FrameLens {:.0}, PresentMon {:.0}), {:.1}% CPU (FrameLens {:.1}, PresentMon {:.1}){gpu}.",
                                u.mb(), u.fl_mb, u.pm_mb.unwrap_or(0.0), u.cpu_pct(), u.fl_cpu, u.pm_cpu.unwrap_or(0.0));
                crate::selfuse::copy(&t);
            }
        }
        Act::HistLevel(l) => {
            let dd = current_hist_key().map(|k| history::days(&k));
            let mut v = history::view().lock().unwrap();
            if l == 3 && v.level != 3 {
                // the latest month played in the year in view
                if let Some(dd) = &dd {
                    let yr = if v.level == 0 { dd.days.last().map_or(v.year, |d| d.y) } else { v.year };
                    if let Some(d) = dd.days.iter().filter(|d| d.y == yr).last() {
                        v.year = d.y;
                        v.month = d.m;
                    }
                }
            }
            v.level = l;
            v.sel = None;
            v.spage = None;
            v.anim = None;
            v.cal = None;
            v.page = 0;
        }
        Act::HistPick(i) => {
            let Some(k) = current_hist_key() else { return };
            let dd = history::days(&k);
            let mut v = history::view().lock().unwrap();
            let (items, _) = hist_items(&dd, &v);
            let per = strip_per(v.level);
            let pages = ((items.len() + per - 1) / per).max(1);
            let page = v.spage.unwrap_or(pages - 1).min(pages - 1);
            let Some(it) = items.get(page_span(items.len(), per, page).0 + i) else { return };
            v.cal = None;
            v.page = 0;
            if let Some((l, y, m)) = it.open {
                // years and months open on one click
                v.level = l;
                v.year = y;
                if l == 3 {
                    v.month = m;
                }
                v.sel = None;
                v.spage = None;
                v.anim = None;
            } else if v.sel != Some(i) {
                // weeks and days: the graph slides across to it
                let from = v.sel.map_or(-1, |s| s as i32);
                v.anim = Some((std::time::Instant::now(), from, i as i32));
                v.sel = Some(i);
                v.spage = Some(page);
            }
        }
        Act::HistCrumb(c) => {
            let mut v = history::view().lock().unwrap();
            match c {
                0 => { v.level = 0; v.spage = None; }
                1 => { v.level = 1; v.spage = None; }
                9 => return,
                _ => {}
            }
            if v.sel.is_some() && c >= 2 {
                let from = v.sel.map_or(-1, |s| s as i32);
                v.anim = Some((std::time::Instant::now(), from, -1));
            } else {
                v.anim = None;
            }
            v.sel = None;
            v.cal = None;
            v.page = 0;
        }
        Act::HistSPage(d) => {
            let Some(k) = current_hist_key() else { return };
            let dd = history::days(&k);
            let mut v = history::view().lock().unwrap();
            let (items, _) = hist_items(&dd, &v);
            let per = strip_per(v.level);
            let pages = ((items.len() + per - 1) / per).max(1);
            let page = v.spage.unwrap_or(pages - 1).min(pages - 1) as i32;
            v.spage = Some((page + d).clamp(0, pages as i32 - 1) as usize);
            v.sel = None;
            v.anim = None;
            v.page = 0;
        }
        Act::HistCal(d) => {
            let dd = current_hist_key().map(|k| history::days(&k));
            let mut v = history::view().lock().unwrap();
            if d == 0 {
                v.cal = if v.cal.is_some() {
                    None
                } else if v.level == 3 {
                    Some((v.year, v.month))
                } else {
                    dd.as_ref().and_then(|dd| dd.days.last().map(|x| (x.y, x.m))).or(Some((v.year, v.month)))
                };
            } else if let Some((y, m)) = v.cal {
                let t = y * 12 + m as i32 - 1 + d;
                v.cal = Some((t.div_euclid(12), t.rem_euclid(12) as u32 + 1));
            }
        }
        Act::HistDay(y, m, d) => {
            let Some(k) = current_hist_key() else { return };
            let dd = history::days(&k);
            let in_month: Vec<&history::Day> = dd.days.iter().filter(|x| x.y == y && x.m == m).collect();
            let idx = in_month.iter().position(|x| x.d == d);
            let mut v = history::view().lock().unwrap();
            v.level = 3;
            v.year = y;
            v.month = m;
            v.cal = None;
            v.anim = None;
            v.page = 0;
            if let Some(i) = idx {
                let (pg, at) = page_of(in_month.len(), strip_per(3), i);
                v.spage = Some(pg);
                v.sel = Some(at);
            }
        }
        Act::HistHeat(h) => history::view().lock().unwrap().heat_hours = h,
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
            let n = hist_shown(&history::games(), &HIST_SEARCH.lock().unwrap().clone()).len();
            let mut v = history::view().lock().unwrap();
            let cur = v.list.min(n.saturating_sub(HIST_PER)) as i32;
            v.list = (cur + d).clamp(0, n.saturating_sub(HIST_PER) as i32) as usize;
        }
        Act::PaceOn => settings::update(|s| s.pace_on = !s.pace_on),
        Act::PaceMins(m) => settings::update(|s| s.pace_mins = m),
        Act::PaceSpot(v) => settings::update(|s| s.pace_spot = v.clamp(0, 8)),
        Act::PaceSize(v) => settings::update(|s| s.pace_size = v.clamp(0, 3)),
        Act::HistSort(n) => {
            HIST_SORT.store(n, std::sync::atomic::Ordering::Relaxed);
            history::view().lock().unwrap().list = 0;
        }
        Act::EditHistSearch => UI.with(|u| {
            let mut ui = u.borrow_mut();
            if !matches!(ui.edit, Editing::HistSearch(..)) {
                ui.edit = Editing::HistSearch(HIST_SEARCH.lock().unwrap().clone());
            }
        }),
        Act::SetLog => {
            settings::update(|s| s.set_log = !s.set_log);
            if settings::get().set_log {
                crate::upmode::relog();
            }
        }
        Act::SetLogOpen => {
            if let Some(d) = crate::upmode::log_dir() {
                let _ = std::fs::create_dir_all(&d);
                unsafe {
                    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&d.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL);
                }
            }
        }
        Act::SetLogClear => crate::upmode::clear_log(),
        Act::ReadSettings => settings::update(|s| s.read_settings = !s.read_settings),
        Act::NvVsync => settings::update(|s| s.nv_vsync = !s.nv_vsync),
        Act::UpdateCheck => settings::update(|s| s.update_check = !s.update_check),
        Act::UpdateGet => {
            if let Some(n) = crate::update::newer() {
                unsafe {
                    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&n.1).as_ptr(), null(), null(), SW_SHOWNORMAL);
                }
            }
        }
        Act::UpdateLater => {
            if let Some(n) = crate::update::newer() {
                settings::update(|s| s.update_skip = n.0.clone());
            }
        }
        Act::SetLogReport => report_game(&crate::upmode::last_log().map(|g| g.0).unwrap_or_else(|| "a game".into())),
        Act::ReportGame(g) => report_game(&g),
        Act::SetSeen => settings::update(|s| s.set_seen = true),
        Act::OnlineYes(k) => crate::online::answer(&k, true),
        Act::OnlineNo(k) => crate::online::answer(&k, false),
        Act::OnlineLook => settings::update(|s| s.online_look = !s.online_look),
        Act::OnlineClear => crate::online::clear(),
        Act::SetMore => {
            settings::update(|s| s.set_seen = true);
            UI.with(|u| {
                let mut u = u.borrow_mut();
                u.wy = 0;
                if u.tab != APP_TAB {
                    LAST_TAB.store(u.tab, std::sync::atomic::Ordering::Relaxed);
                    u.tab = APP_TAB;
                }
                u.scroll[APP_TAB as usize] = 0.0;
            });
            APP_PAGE.store(10, std::sync::atomic::Ordering::Relaxed);
        }
        Act::HistKeep(n) => {
            settings::update(|s| s.hist_keep = n.clamp(0, 3));
            history::TRIM_NOW.store(true, std::sync::atomic::Ordering::Relaxed);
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
        Act::ApplyOpen(k) => {
            let mut a = APPLY.lock().unwrap();
            *a = match a.take() {
                Some(_) => None,
                None => Some(ApplyUi { picked: k.into_iter().collect(), first: 0 }),
            };
        }
        Act::ApplyClose => *APPLY.lock().unwrap() = None,
        Act::ApplyDraft => {
            let name = settings::draft_info().map(|d| d.0).unwrap_or_default();
            ask(format!("APPLY TO {}?", short_name(&name, 30).to_uppercase()),
                format!("The settings shown now become the {} profile. They're used whenever you play it.", short_name(&name, 34)),
                summary_chips(&settings::get_for_tabs()), "APPLY".into(), Act::ApplyDraftNow);
        }
        Act::ApplyDraftNow => {
            *CONFIRM.lock().unwrap() = None;
            settings::apply_draft();
            crate::overlay::refresh(true);
        }
        Act::ConfirmNo => *CONFIRM.lock().unwrap() = None,
        Act::UiTheme(i) => settings::update(|s| s.ui_theme = i),
        Act::Autostart(on) => {
            let ok = crate::autostart::set(on);
            settings::update(|s| s.autostart = if ok { on } else { crate::autostart::is_on() });
            if !ok {
                *WHY.lock().unwrap() = Some(("Windows didn't let FrameLens change its shortcut in your Startup folder".into(), std::time::Instant::now()));
            }
        }
        Act::ApplyPick(k) => {
            if let Some(a) = APPLY.lock().unwrap().as_mut() {
                if let Some(i) = a.picked.iter().position(|x| *x == k) {
                    a.picked.remove(i);
                } else {
                    a.picked.push(k);
                }
            }
        }
        Act::ApplyScroll(d) => {
            let n = found_games().len();
            if let Some(a) = APPLY.lock().unwrap().as_mut() {
                a.first = (a.first as i32 + d).clamp(0, n.saturating_sub(APPLY_ROWS) as i32) as usize;
            }
        }
        Act::ApplySave => {
            let picked = APPLY.lock().unwrap().take().map(|a| a.picked).unwrap_or_default();
            let games = found_games();
            let list: Vec<(String, String)> = picked.iter()
                .filter_map(|k| games.iter().find(|g| &g.0 == k).map(|g| (g.0.clone(), g.1.clone()))).collect();
            if !list.is_empty() {
                let names: Vec<String> = list.iter().map(|g| short_name(&g.1, 30)).collect();
                let title = if list.len() == 1 { format!("APPLY TO {}?", names[0].to_uppercase()) } else { format!("APPLY TO {} GAMES?", list.len()) };
                let replacing: Vec<String> = list.iter().filter(|g| settings::profile_of(&g.0).is_some()).map(|g| short_name(&g.1, 30)).collect();
                let mut body = format!("Your normal settings are saved to {}.", names.join(", "));
                if list.len() == 1 && replacing.len() == 1 {
                    body.push_str(" This replaces its profile.");
                } else if !replacing.is_empty() {
                    body.push_str(&format!(" This replaces the profile of {}.", replacing.join(", ")));
                }
                ask(title, body, summary_chips(&settings::get_normal()), "APPLY".into(), Act::ApplySaveNow(list));
            }
        }
        Act::ApplySaveNow(list) => {
            *CONFIRM.lock().unwrap() = None;
            settings::save_to_games(&list);
            crate::overlay::refresh(true);
        }
        Act::ProfRescan => {
            // the window redraws twice a second, so the result shows by itself
            std::thread::spawn(settings::rescan);
        }
        Act::ProfUse(k, on) => {
            settings::edit_profile(&k, |p| p.auto = on);
            crate::overlay::refresh(true);
        }
        Act::ProfReplace(k) => {
            let name = settings::profile_of(&k).map(|p| p.name).unwrap_or_default();
            ask(format!("APPLY TO {}?", short_name(&name, 30).to_uppercase()),
                format!("The {} profile is replaced with your normal settings.", short_name(&name, 34)),
                summary_chips(&settings::get_normal()), "APPLY".into(), Act::ProfReplaceNow(k));
        }
        Act::ProfReplaceNow(k) => {
            *CONFIRM.lock().unwrap() = None;
            let name = settings::profile_of(&k).map(|p| p.name).unwrap_or_default();
            settings::save_to_games(&[(k, name)]);
            crate::overlay::refresh(true);
        }
        Act::ProfDelete(k) => {
            let mut a = PROF_DEL.lock().unwrap();
            if a.as_deref() == Some(k.as_str()) {
                settings::delete_profile(&k);
                *a = None;
                crate::overlay::refresh(true);
            } else {
                *a = Some(k);
            }
        }
        Act::BenchGame(k) => {
            *BENCH_GAME.lock().unwrap() = Some(k);
            BENCH_PICK.lock().unwrap().clear();
        }
        Act::BenchStart(n) => crate::bench::start(n),
        Act::BenchStop => crate::bench::stop(),
        Act::BenchFolder => {
            if let Some(d) = crate::bench::dir() {
                let _ = std::fs::create_dir_all(&d);
                unsafe {
                    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&d.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL);
                }
            }
        }
        Act::StutMode(v) => settings::update(|s| s.stutter_mode = v),
        Act::CpuAs(b) => settings::update(|s| s.cpu_threads = b),
        Act::StutSens(v) => settings::update(|s| s.stutter_sens = v),
        Act::StutFlash(v) => settings::update(|s| s.stutter_flash = v),
        Act::ShowScreen(i) => settings::update(|s| { s.show_on = if i > 0 { 1 } else { 0 }; if i > 0 { s.show_mon = i; } }),
        Act::ShowSize(i) => settings::update(|s| s.show_size = i),
        Act::VrrTip => settings::update(|s| s.vrr_tip = !s.vrr_tip),
        Act::CreditMark => settings::update(|s| s.credit_mark = !s.credit_mark),
        Act::VrrMin(v) => settings::update(|s| s.vrr_min = v),
        Act::ClkWhy => settings::update(|s| s.clk_why = !s.clk_why),
        Act::PingTo(v) => settings::update(|s| s.ping_to = v),
        Act::EditIdleW => {
            let v = settings::get_normal().pc_idle_w;
            UI.with(|u| u.borrow_mut().edit = Editing::IdleW(if v > 0 { v.to_string() } else { String::new() }));
        }
        Act::Why(t) => {
            *WHY.lock().unwrap() = Some((t, std::time::Instant::now()));
        }
        Act::IdleAuto => settings::update(|s| {
            s.pc_idle_w = 0;
            s.pc_idle_cg = 0.0;
        }),
        Act::PingOnline => settings::update(|s| s.ping_online = !s.ping_online),
        Act::StutWhy => settings::update(|s| s.stutter_why = !s.stutter_why),
        Act::StutSound => settings::update(|s| s.stutter_sound = !s.stutter_sound),
        Act::HistStutView(on) => HIST_STUT.store(on, std::sync::atomic::Ordering::Relaxed),
        Act::HistStutFix => { HIST_STUT_FIX.fetch_xor(true, std::sync::atomic::Ordering::Relaxed); HIST_STUT_FIRST.store(0, std::sync::atomic::Ordering::Relaxed); }
        Act::HistStutScroll(d) => {
            let v = HIST_STUT_FIRST.load(std::sync::atomic::Ordering::Relaxed) as i32 + d;
            HIST_STUT_FIRST.store(v.max(0) as usize, std::sync::atomic::Ordering::Relaxed);
        }
        Act::BenchRunScroll(d) => {
            let v = BENCH_RUN_FIRST.load(std::sync::atomic::Ordering::Relaxed) as i32 + d;
            BENCH_RUN_FIRST.store(v.max(0) as usize, std::sync::atomic::Ordering::Relaxed);
        }
        Act::BenchListScroll(d) => {
            let v = BENCH_LIST_FIRST.load(std::sync::atomic::Ordering::Relaxed) as i32 + d;
            BENCH_LIST_FIRST.store(v.max(0) as usize, std::sync::atomic::Ordering::Relaxed);
        }
        Act::EditBenchSearch => UI.with(|u| {
            let mut ui = u.borrow_mut();
            if !matches!(ui.edit, Editing::BenchSearch(..)) {
                ui.edit = Editing::BenchSearch(BENCH_SEARCH.lock().unwrap().clone());
            }
        }),
        Act::GameArt(v) => {
            settings::update(|s| s.game_art = v);
            crate::art::reset(false);
        }
        Act::ArtAgain => crate::art::reset(true),
        Act::BenchLen(v) => settings::update(|s| s.bench_len = v),
        Act::BenchView(v) => settings::update(|s| s.bench_view = v),
        Act::BenchMetric(v) => settings::update(|s| s.bench_metric = v),
        Act::BenchBig => {
            BENCH_BIG.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::BenchPick(t) => {
            let mut p = BENCH_PICK.lock().unwrap();
            if let Some(i) = p.iter().position(|x| *x == t) {
                p.remove(i);
            } else if p.len() >= BENCH_MAX {
                // six at most: say so rather than dropping one they picked
                *BENCH_FULL.lock().unwrap() = Some(std::time::Instant::now());
            } else {
                p.push(t);
            }
        }
        Act::BenchDelete(t) => {
            let key = BENCH_GAME.lock().unwrap().clone()
                .or_else(|| { let np = now_playing(); (!np.exe.is_empty()).then(|| history::key_of(&np.exe)) })
                .or_else(|| crate::bench::games().first().map(|g| g.0.clone()));
            if let Some(k) = key {
                if let Some(r) = crate::bench::runs(&k).into_iter().find(|r| r.start == t) {
                    crate::bench::delete(&r);
                }
            }
        }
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
        Act::SensorList => unsafe {
            // every reading FrameLens can see, in a file to send in
            if let Ok(a) = std::env::var("APPDATA") {
                let p = std::path::PathBuf::from(a).join("FrameLens FPS").join("sensor list.txt");
                if std::fs::write(&p, crate::sensors::sensor_list()).is_ok() {
                    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&p.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL);
                }
            }
        },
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

/// Keys another app already holds: show / hide, peek, benchmark.
static HK_TAKEN: [std::sync::atomic::AtomicBool; 3] = [const { std::sync::atomic::AtomicBool::new(false) }; 3];
/// Why the key just pressed wasn't taken (shown beside the key while choosing).
static HK_NOTE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Why a key can't be a hotkey: a lone key (Windows would take it from the
/// game), or one already used by another FrameLens key.
fn hotkey_refused(key: (u32, u32), peek: bool) -> Option<&'static str> {
    let st = settings::get_normal();
    let fkey = (0x70..=0x87).contains(&key.1);
    let other = if peek { st.hotkey } else { st.peek_key };
    if key.0 == 0 && !fkey {
        Some("Add Ctrl, Shift or Alt: a single key would stop working in games")
    } else if other.1 != 0 && key == other {
        Some(if peek { "That's the show / hide key" } else { "That's the peek key" })
    } else if key == (0x0002 | 0x0004, 0x42) {
        Some("Ctrl + Shift + B starts and stops benchmarks")
    } else {
        None
    }
}

/// The old Alerts (3) and Sources (4) tabs: their App settings pages.
fn old_tab(t: u8) -> u8 {
    match t {
        3 | 4 => {
            APP_PAGE.store(if t == 3 { 7 } else { 8 }, std::sync::atomic::Ordering::Relaxed);
            APP_TAB
        }
        t => t,
    }
}

fn register_hotkey(h: HWND) {
    let st = settings::get_normal();
    let taken = |i: usize, t: bool| HK_TAKEN[i].store(t, std::sync::atomic::Ordering::Relaxed);
    // a lone key saved by an older version isn't registered: Windows would
    // take it from the game (F1 to F24 are fine on their own)
    let lone = |k: (u32, u32)| k.0 == 0 && !(0x70..=0x87).contains(&k.1);
    let mut st = st;
    if lone(st.hotkey) {
        st.hotkey = (0, 0);
    }
    if lone(st.peek_key) {
        st.peek_key = (0, 0);
    }
    unsafe {
        UnregisterHotKey(h, HOTKEY_ID);
        taken(0, st.hotkey.1 != 0 && RegisterHotKey(h, HOTKEY_ID, st.hotkey.0 | 0x4000, st.hotkey.1) == 0);
        // the peek key: held, the full overlay shows
        UnregisterHotKey(h, PEEK_HOTKEY);
        taken(1, st.peek_key.1 != 0 && RegisterHotKey(h, PEEK_HOTKEY, st.peek_key.0 | 0x4000, st.peek_key.1) == 0);
        // Ctrl + Shift + B starts and stops a benchmark run
        UnregisterHotKey(h, BENCH_HOTKEY);
        taken(2, RegisterHotKey(h, BENCH_HOTKEY, MOD_CONTROL | MOD_SHIFT | 0x4000, 0x42) == 0);
        for (i, n) in ["show / hide", "peek", "benchmark"].iter().enumerate() {
            if HK_TAKEN[i].load(std::sync::atomic::Ordering::Relaxed) {
                crate::log(&format!("the {n} key is taken by another app"));
            }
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
        // the small (simplified) logo at the tray's own size
        let sz = GetSystemMetrics(SM_CXSMICON);
        nid.hIcon = LoadImageW(GetModuleHandleW(null()), 1 as *const u16, IMAGE_ICON, sz, sz, 0) as HICON;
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

/// The settings window (owner of the save and open boxes).
pub fn window() -> usize {
    HUD_HWND.load(std::sync::atomic::Ordering::Relaxed)
}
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
    // quiet mode: warnings wait until the game closes (critical ones don't)
    if !critical && crate::overlay::QUIET_HOLD.load(std::sync::atomic::Ordering::Relaxed) {
        HELD.lock().unwrap().push((title.to_string(), body.to_string(), critical));
        return;
    }
    pending().lock().unwrap().push((title.to_string(), body.to_string(), critical));
    unsafe { PostMessageW(h as HWND, WM_NOTIFY_NOW, 0, 0) };
}

static HELD: std::sync::Mutex<Vec<(String, String, bool)>> = std::sync::Mutex::new(Vec::new());

/// The game closed: show what quiet mode held back (several as one note).
pub fn release_held() {
    let held: Vec<(String, String, bool)> = std::mem::take(&mut *HELD.lock().unwrap());
    match held.len() {
        0 => {}
        1 => notify(&held[0].0, &held[0].1, false),
        n => {
            let mut body = held.iter().map(|x| x.0.clone()).collect::<Vec<_>>().join("; ");
            if body.chars().count() > 200 {
                body = body.chars().take(197).collect::<String>() + "\u{2026}";
            }
            notify(&format!("{n} alerts while you played"), &body, false);
        }
    }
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
                    SetDIBitsToDevice(dc, 0, -ui.wy, cv.w as u32, cv.h as u32, 0, 0, 0, cv.h as u32,
                                      cv.px.as_ptr() as *const _, &bi, DIB_RGB_COLORS);
                    // more above or below: a thin bar at the right edge
                    if ui.view_h > 0 && cv.h > ui.view_h {
                        let bw = (4.0 * ui.k).round().max(3.0) as i32;
                        let th = (ui.view_h as i64 * ui.view_h as i64 / cv.h as i64).max(30) as i32;
                        let ty = ((ui.view_h - th) as i64 * ui.wy as i64 / (cv.h - ui.view_h).max(1) as i64) as i32;
                        let track = CreateSolidBrush(0x00221A14);
                        let (r, g, b) = ((lime() >> 16) & 255, (lime() >> 8) & 255, lime() & 255);
                        let thumb = CreateSolidBrush(r | (g << 8) | (b << 16));
                        let rc = RECT { left: cv.w - bw - 2, top: 0, right: cv.w - 2, bottom: ui.view_h };
                        FillRect(dc, &rc, track);
                        let rt = RECT { left: cv.w - bw - 2, top: ty, right: cv.w - 2, bottom: ty + th };
                        FillRect(dc, &rt, thumb);
                        DeleteObject(track as _);
                        DeleteObject(thumb as _);
                    }
                }
            });
            EndPaint(h, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_TIMER if wp == PEEK_TIMER => {
            let vk = settings::get_normal().peek_key.1;
            if vk == 0 || GetAsyncKeyState(vk as i32) >= 0 {
                KillTimer(h, PEEK_TIMER);
                crate::overlay::PEEK.store(false, std::sync::atomic::Ordering::Relaxed);
                crate::overlay::refresh(true);
            }
            0
        }
        WM_TIMER if wp == ANIM_TIMER => {
            KillTimer(h, ANIM_TIMER);
            redraw();
            0
        }
        WM_TIMER if wp == SLIDE_TIMER => {
            KillTimer(h, SLIDE_TIMER);
            if UI.with(|u| u.borrow().drag.is_some()) {
                slide_now();
            }
            0
        }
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
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xFFFF) as i16 as i32;
            let mut pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
            ScreenToClient(h, &mut pt);
            let n = if delta < 0 { 1 } else { -1 };
            let inner = wheel_at(pt.x, pt.y + win_y()).filter(|(a, _)| !(matches!(a, Act::TabScroll(_)) && tab_at_end(n)));
            match inner {
                Some((a, _)) => run_act(notch(&a, n)),
                // nothing to scroll there (or the tab is at its end): the window itself
                None => win_scroll(n as f64 * 80.0),
            }
            0
        }
        WM_SIZE => {
            let ch = ((lp >> 16) & 0xFFFF) as i32;
            if ch > 0 {
                UI.with(|u| u.borrow_mut().view_h = ch);
                win_scroll(0.0);
            }
            0
        }
        WM_GETMINMAXINFO => {
            // as wide as the picture; as tall as you like, up to all of it
            let mi = &mut *(lp as *mut MINMAXINFO);
            let k = UI.with(|u| u.borrow().k);
            let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h).max(96);
            let mut r = RECT { left: 0, top: 0, right: (1600.0 * k).round() as i32, bottom: (960.0 * k).round() as i32 };
            windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut r, WIN_STYLE, 0, 0, dpi);
            let mut r0 = RECT { left: 0, top: 0, right: 0, bottom: (300.0 * k).round() as i32 };
            windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut r0, WIN_STYLE, 0, 0, dpi);
            mi.ptMinTrackSize = POINT { x: r.right - r.left, y: r0.bottom - r0.top };
            mi.ptMaxTrackSize = POINT { x: r.right - r.left, y: r.bottom - r.top };
            0
        }
        // moved to a screen with other scaling, or the screens changed
        0x02E0 /* WM_DPICHANGED */ => {
            let sug = &*(lp as *const RECT);
            SetWindowPos(h, null_mut(), sug.left, sug.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            win_fit(true);
            0
        }
        WM_DISPLAYCHANGE => {
            win_fit(true);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32 + win_y());
            // inside a scrolling area (and not on a slider): wait to see whether
            // it's a click or a drag
            let slider = UI.with(|u| u.borrow().hits.iter().rev()
                .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                .map_or(false, |(_, a)| matches!(a, Act::Slide(..))));
            match wheel_at(x, y).filter(|_| !slider) {
                Some((act, step)) => {
                    PRESS.with(|p| *p.borrow_mut() = Some(Press { x0: x, y0: y, last_y: y, act, step: step.max(4.0), moved: false, acc: 0.0 }));
                    SetCapture(h);
                }
                None => click(x, y),
            }
            0
        }
        WM_MOUSEMOVE => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32 + win_y();
            if (wp & 1) != 0 && PRESS.with(|p| p.borrow().is_some()) {
                drag_scroll(y);
                return 0;
            }
            let drag = UI.with(|u| u.borrow().drag.is_some());
            if drag {
                // the mouse reports far more often than the window can be
                // drawn: keep the newest position and draw at most 40 times a second
                SLIDE_X.store(x, std::sync::atomic::Ordering::Relaxed);
                let since = SLIDE_AT.with(|t| t.get().map_or(u128::MAX, |t| t.elapsed().as_millis()));
                if since >= 25 {
                    slide_now();
                } else {
                    SetTimer(h, SLIDE_TIMER, 26, None);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            if let Some(pr) = PRESS.with(|p| p.borrow_mut().take()) {
                ReleaseCapture();
                if !pr.moved {
                    click(pr.x0, pr.y0);
                } else {
                    redraw();
                }
                return 0;
            }
            if UI.with(|u| u.borrow().drag.is_some()) {
                KillTimer(h, SLIDE_TIMER);
                slide_now();
            }
            UI.with(|u| u.borrow_mut().drag = None);
            ReleaseCapture();
            settings::end_defer();
            redraw();
            0
        }
        WM_SETCURSOR => {
            // a hand over anything clickable
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            ScreenToClient(h, &mut pt);
            pt.y += win_y();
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
                    Editing::IdleW(t) => {
                        if ch.is_ascii_digit() {
                            if t.len() < 4 {
                                t.push(ch);
                            }
                        } else if ch == '\u{8}' {
                            t.pop();
                        } else if ch == '\r' {
                            done = true;
                        }
                    }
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
                    Editing::BenchSearch(t) => {
                        if ch == '\u{8}' {
                            t.pop();
                        } else if ch == '\r' || ch == '\u{1b}' {
                            done = true;
                        } else if !ch.is_control() && t.chars().count() < 40 {
                            t.push(ch);
                        }
                        *BENCH_SEARCH.lock().unwrap() = t.clone();
                        BENCH_LIST_FIRST.store(0, std::sync::atomic::Ordering::Relaxed);
                    }
                    Editing::HistSearch(t) => {
                        if ch == '\u{8}' {
                            t.pop();
                        } else if ch == '\r' || ch == '\u{1b}' {
                            done = true;
                        } else if !ch.is_control() && t.chars().count() < 40 {
                            t.push(ch);
                        }
                        *HIST_SEARCH.lock().unwrap() = t.clone();
                        history::view().lock().unwrap().list = 0;
                    }
                    Editing::Label(t) => {
                        if ch == '\u{8}' {
                            t.pop();
                        } else if ch == '\r' {
                            done = true;
                        } else if !ch.is_control() && ch != '|' && t.chars().count() < 40 {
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
            // Esc closes the benchmark's bigger view
            if vk == VK_ESCAPE as u32 && editing == Editing::None
                && (BENCH_BIG.swap(false, std::sync::atomic::Ordering::Relaxed) | LOOK_BIG.swap(false, std::sync::atomic::Ordering::Relaxed)) {
                redraw();
                return 0;
            }
            match editing {
                Editing::Hotkey | Editing::PeekKey => {
                    let peek = editing == Editing::PeekKey;
                    if vk == VK_ESCAPE as u32 {
                        HK_NOTE.lock().unwrap().clear();
                        UI.with(|u| u.borrow_mut().edit = Editing::None);
                    } else if vk == VK_BACK as u32 {
                        HK_NOTE.lock().unwrap().clear();
                        settings::update(|s| if peek { s.peek_key = (0, 0) } else { s.hotkey = (0, 0) });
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
                        if let Some(why) = hotkey_refused((m, vk), peek) {
                            // keep choosing, and say why
                            *HK_NOTE.lock().unwrap() = why.to_string();
                        } else {
                            HK_NOTE.lock().unwrap().clear();
                            settings::update(|s| if peek { s.peek_key = (m, vk) } else { s.hotkey = (m, vk) });
                            UI.with(|u| u.borrow_mut().edit = Editing::None);
                            register_hotkey(h);
                        }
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
            } else if wp as i32 == BENCH_HOTKEY {
                crate::bench::toggle();
                redraw();
            } else if wp as i32 == PEEK_HOTKEY {
                // shown until the key is let go (checked every 60 ms)
                crate::overlay::PEEK.store(true, std::sync::atomic::Ordering::Relaxed);
                crate::overlay::refresh(true);
                SetTimer(h, PEEK_TIMER, 60, None);
            }
            0
        }
        WM_TRAY => {
            let ev = (lp & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                show(h);
            } else if ev == WM_RBUTTONUP {
                let menu = CreatePopupMenu();
                let st = settings::get_normal();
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
        // the PC woke from sleep: start PresentMon afresh (with PC latency)
        0x0218 if wp == 0x12 => {
            crate::restart_presentmon("the PC woke from sleep");
            1
        }
        WM_EXIT_APP => {
            // a newer copy is starting: close properly
            crate::log("a newer copy started: exiting");
            DestroyWindow(h);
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
        let (k, view_h) = win_k(null_mut());
        UI.with(|u| {
            let mut ui = u.borrow_mut();
            ui.k = k;
            // FLFPS_TAB=0..4 opens on a tab (used for testing)
            if let Ok(t) = std::env::var("FLFPS_TAB") {
                ui.tab = old_tab(t.parse::<u8>().unwrap_or(0).min(APP_TAB));
            }
            if let Ok(pg) = std::env::var("FLFPS_PAGE") {
                APP_PAGE.store(pg.parse::<u8>().unwrap_or(0).min(9), std::sync::atomic::Ordering::Relaxed);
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
        let style = WIN_STYLE;
        UI.with(|u| u.borrow_mut().view_h = view_h);
        let mut r = RECT { left: 0, top: 0, right: (1600.0 * k).round() as i32, bottom: view_h };
        AdjustWindowRect(&mut r, style, 0);
        let h = CreateWindowExW(0, cls.as_ptr(), wide(&format!("{APP} {VERSION}")).as_ptr(), style,
                                CW_USEDEFAULT, CW_USEDEFAULT, r.right - r.left, r.bottom - r.top,
                                null_mut(), null_mut(), inst, null());
        // the title bar matches the window's theme
        tc_title(h, ui_light());
        // started with Windows: straight to the tray, the overlay running
        if !std::env::args().any(|a| a == "--tray") {
            show(h);
        }
        // the Start with Windows shortcut points at this copy of FrameLens,
        // wherever it's been moved to
        if settings::get_normal().autostart {
            std::thread::spawn(|| { crate::autostart::set(true); });
        }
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

/// History's games list: the search typed and the order (0 last played,
/// 1 most played, 2 A to Z).
static HIST_SEARCH: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
static HIST_SORT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
const HIST_PER: usize = 7;

/// The games list as shown: searched and in the chosen order.
fn hist_shown(games: &[history::Game], q: &str) -> Vec<history::Game> {
    let ql = q.trim().to_lowercase();
    let mut v: Vec<history::Game> = games.iter().filter(|g| ql.is_empty() || g.title.to_lowercase().contains(&ql)).cloned().collect();
    match HIST_SORT.load(std::sync::atomic::Ordering::Relaxed) {
        1 => v.sort_by(|a, b| b.secs.total_cmp(&a.secs)),
        2 => v.sort_by_key(|g| g.title.to_lowercase()),
        _ => {}
    }
    v
}

fn tab_history(p: &mut P, ed: &Editing) {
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
    hist_list(p, &games, &key, &v, ed);
    hist_game(p, &key, &game, &ss, &v);
}

fn hist_list(p: &mut P, all: &[history::Game], key: &str, v: &history::View, ed: &Editing) {
    let (x, y, w, h) = (32.0, 116.0, 300.0, 804.0);
    p.fill(x, y, w, h, 0x0B0F14);
    p.border(x, y, w, h, LINE);
    // search and order
    let typing = matches!(ed, Editing::HistSearch(_));
    let q = match ed { Editing::HistSearch(t) => t.clone(), _ => HIST_SEARCH.lock().unwrap().clone() };
    let shown_list = hist_shown(all, &q);
    let games = &shown_list[..];
    let head = if q.trim().is_empty() { format!("YOUR GAMES \u{b7} {}", all.len()) } else { format!("YOUR GAMES \u{b7} {} OF {}", games.len(), all.len()) };
    p.text(x + 14.0, y + 10.0, 200.0, 16.0, &head, Face::Semi, 10.5, FAINT, LEFT);
    p.fill(x + 12.0, y + 34.0, w - 24.0, 26.0, if typing { 0x121A23 } else { 0x0E1319 });
    p.border(x + 12.0, y + 34.0, w - 24.0, 26.0, if typing { lime() } else { LINE2 });
    let qs = if typing { format!("{q}|") } else if q.is_empty() { "search your games".into() } else { q.clone() };
    p.text(x + 20.0, y + 34.0, w - 40.0, 26.0, &qs, Face::Medium, 12.0, if q.is_empty() && !typing { FAINT } else { TEXT }, LEFT);
    p.hit(x + 12.0, y + 34.0, w - 24.0, 26.0, Act::EditHistSearch);
    let sort = HIST_SORT.load(std::sync::atomic::Ordering::Relaxed);
    let mut bx = x + 12.0;
    for (i, l) in ["LAST PLAYED", "MOST PLAYED", "A TO Z"].iter().enumerate() {
        let bw = (w - 24.0 - 8.0) / 3.0;
        p.button(bx, y + 66.0, bw, 22.0, l, sort == i as u8, 10.0, Act::HistSort(i as u8));
        bx += bw + 4.0;
    }
    p.fill(x, y + 96.0, w, 1.0, LINE);
    let per = HIST_PER;
    let first = v.list.min(games.len().saturating_sub(per));
    if games.len() > per {
        p.text(x + w - 160.0, y + 7.0, 84.0, 20.0, &format!("{}\u{2013}{} of {}", first + 1, (first + per).min(games.len()), games.len()),
               Face::Medium, 10.5, FAINT, RIGHT);
        p.button(x + w - 70.0, y + 7.0, 28.0, 20.0, "\u{25b2}", false, 10.0, Act::HistList(-3));
        p.button(x + w - 38.0, y + 7.0, 28.0, 20.0, "\u{25bc}", false, 10.0, Act::HistList(3));
        p.scrollbar(x + w - 7.0, y + 100.0, per as f64 * 84.0 - 6.0, first, per, games.len());
    }
    p.wheel(x, y + 97.0, w, per as f64 * 84.0, Act::HistList(1), 84.0);
    if games.is_empty() {
        p.text(x + 14.0, y + 112.0, w - 28.0, 20.0, "No game matches", Face::Medium, 12.5, MUTED, LEFT);
    }
    for (i, g) in games.iter().skip(first).take(per).enumerate() {
        let gy = y + 97.0 + i as f64 * 84.0;
        let on = g.key == key;
        if on {
            p.fill(x + 1.0, gy, w - 2.0, 84.0, 0x121A23);
            p.fill(x + 1.0, gy, 3.0, 84.0, lime());
        }
        p.fill(x, gy + 84.0, w, 1.0, LINE3);
        let when = history::ago(g.last);
        let ww = p.width(&when, Face::Medium, 11.0);
        p.game_thumb(x + 14.0, gy + 12.0, 40.0, 60.0, &g.key, &g.title, &[crate::art::Kind::Cover]);
        let x = x + 50.0;
        let w = w - 50.0;
        p.text(x + 16.0, gy + 10.0, w - ww - 40.0, 20.0, &g.title, Face::Bold, 14.5, TEXT, LEFT);
        p.text(x + w - ww - 14.0, gy + 12.0, ww + 4.0, 16.0, &when, Face::Medium, 11.0, FAINT, LEFT);
        p.text(x + 16.0, gy + 34.0, 126.0, 16.0,
               &format!("{} \u{b7} {} session{}", history::played(g.secs), g.sessions, if g.sessions == 1 { "" } else { "s" }),
               Face::Medium, 11.5, MUTED, LEFT);
        // real FPS, session by session
        if g.trend.len() >= 2 {
            let (lo, hi) = g.trend.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
            let n = g.trend.len() as f64 - 1.0;
            let pts: Vec<(f64, f64)> = g.trend.iter().enumerate().map(|(j, &t)| {
                (x + 150.0 + j as f64 / n * (w - 166.0), gy + 52.0 - ((t - lo) / (hi - lo).max(0.5)) as f64 * 20.0)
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
    // what's logged, and where pictures are set (App settings, Game info)
    p.text(x + 14.0, y + h - 84.0, w - 28.0, 16.0, &format!("{} logged since {}.", history::played(total), history::short_day(since)),
           Face::Medium, 11.5, MUTED, LEFT);
    p.text(x + 14.0, y + h - 66.0, w - 28.0, 16.0, "Saved on this PC. Nothing is shared.", Face::Medium, 11.5, MUTED, LEFT);
    p.text(x + 14.0, y + h - 40.0, w - 28.0, 16.0, "Game pictures: App settings, Game info \u{203a}", Face::Medium, 11.0, FAINT, LEFT);
    p.hit(x + 10.0, y + h - 44.0, w - 20.0, 24.0, Act::SetMore);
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
    // stutters only when both sides were counted the 1.39 way
    let st = if sb.stut_h.is_finite() && sa.stut_h.is_finite() {
        format!(", stutters {} \u{2192} {} an hour", num_or(sb.stut_h, 1), num_or(sa.stut_h, 1))
    } else {
        String::new()
    };
    format!("Real FPS {} \u{2192} {}{}, 1% low {} \u{2192} {}{st}.",
            num_or(sb.real, 0), num_or(sa.real, 0),
            pct(sb.real, sa.real).map(|c| format!(" ({}{c:.0}%)", if c >= 0.0 { "+" } else { "" })).unwrap_or_default(),
            num_or(sb.low1, 0), num_or(sa.low1, 0))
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

/// One button on the History strip: a year, a month, a week or a day.
struct Item {
    top: String,
    big: String,
    name: String,
    title: String,
    days: Vec<usize>, // into history::Days::days
    open: Option<(u8, i32, u32)>, // a level to open on one click (years and months)
    panel: Panel,
}

enum Panel {
    Buckets(Vec<(String, Vec<usize>)>), // one point per bucket of days
    Sessions(usize),                    // one day, its sessions minute by minute
    Heat,                               // every day, as squares
}

const HEAT_FPS: [u32; 5] = [0x3A1712, 0x7A2E14, 0xB7791F, 0x9DB82A, 0xC6F432];
const HEAT_HOURS: [u32; 5] = [0x0F2738, 0x15435F, 0x1F6E96, 0x33A3D6, 0x7DD3FC];

fn hist_items(dd: &history::Days, v: &history::View) -> (Vec<Item>, Item) {
    let days = &dd.days;
    let mon = history::MONTHS;
    let of = |f: &dyn Fn(&history::Day) -> bool| -> Vec<usize> { (0..days.len()).filter(|&i| f(&days[i])).collect() };
    let (y, m) = (v.year, v.month);
    // nothing past today
    let (ty, tm, td, _, _, _) = history::local(history::unix_now());
    let last_month = if y == ty { tm } else { 12 };
    let mut items = Vec::new();
    let overview;
    match v.level {
        0 => {
            let (y0, y1) = (days.first().map_or(y, |d| d.y), days.last().map_or(y, |d| d.y));
            for yy in y0..=y1 {
                let ds = of(&|d| d.y == yy);
                let era = ds.last().map(|&i| dd.eras.get(days[i].era).map(|e| e.gpu.clone()).unwrap_or_default()).unwrap_or_default();
                let b = (1..=12u32).map(|mm| (mon[mm as usize - 1].to_string(), of(&|d| d.y == yy && d.m == mm))).collect();
                items.push(Item { top: if era.is_empty() { "YEAR".into() } else { era.to_uppercase() }, big: yy.to_string(), name: yy.to_string(),
                                  title: format!("{yy} \u{b7} ONE POINT PER MONTH"), days: ds, open: Some((1, yy, 1)), panel: Panel::Buckets(b) });
            }
            overview = Item { top: String::new(), big: String::new(), name: "all time".into(),
                              title: format!("ALL TIME \u{b7} EVERY DAY YOU PLAYED{}", if v.heat_hours { ", BY HOURS" } else { ", REAL FPS AGAINST ITS GPU'S AVERAGE" }),
                              days: (0..days.len()).collect(), open: None, panel: Panel::Heat };
        }
        1 => {
            for mm in 1..=last_month {
                let ds = of(&|d| d.y == y && d.m == mm);
                let b = ds.iter().map(|&i| (days[i].d.to_string(), vec![i])).collect();
                items.push(Item { top: y.to_string(), big: mon[mm as usize - 1].into(), name: format!("{} {y}", mon[mm as usize - 1]),
                                  title: format!("{} {y} \u{b7} ONE POINT PER DAY PLAYED", mon[mm as usize - 1].to_uppercase()), days: ds,
                                  open: Some((3, y, mm)), panel: Panel::Buckets(b) });
            }
            let b = (1..=12u32).map(|mm| (mon[mm as usize - 1].to_string(), of(&|d| d.y == y && d.m == mm))).collect();
            overview = Item { top: String::new(), big: String::new(), name: y.to_string(), title: format!("{y} \u{b7} ONE POINT PER MONTH"),
                              days: of(&|d| d.y == y), open: None, panel: Panel::Buckets(b) };
        }
        2 => {
            let last = if y == ty { history::week_of(ty, tm, td) } else { history::week_of(y, 12, 31) };
            let jan1 = (history::weekday(y, 1, 1) + 6) % 7; // Monday = 0
            let start_of = |w: u32| -> (u32, u32) {
                // the week's first day in this year
                let mut doy = (w * 7).saturating_sub(jan1);
                let mut mm = 1;
                while mm < 12 && doy >= history::month_len(y, mm) {
                    doy -= history::month_len(y, mm);
                    mm += 1;
                }
                (mm, doy + 1)
            };
            let mut wb = Vec::new();
            for w in 0..=last {
                let ds = of(&|d| d.y == y && history::week_of(d.y, d.m, d.d) == w);
                let (mm, d0) = start_of(w);
                let b = (0..7u32).map(|k| {
                    let doy = (w * 7 + k) as i64 - jan1 as i64;
                    let hit: Vec<usize> = ds.iter().copied().filter(|&i| history::day_of_year(y, days[i].m, days[i].d) as i64 == doy).collect();
                    (history::DAYS[((k + 1) % 7) as usize].to_string(), hit)
                }).collect();
                wb.push((if w % 4 == 0 { format!("W{}", w + 1) } else { String::new() }, ds.clone()));
                items.push(Item { top: format!("WEEK {}", w + 1), big: format!("{d0} {}", mon[mm as usize - 1]),
                                  name: format!("Week of {d0} {}", mon[mm as usize - 1]),
                                  title: format!("WEEK OF {d0} {} {y} \u{b7} EACH DAY", mon[mm as usize - 1].to_uppercase()), days: ds, open: None,
                                  panel: Panel::Buckets(b) });
            }
            overview = Item { top: String::new(), big: String::new(), name: y.to_string(), title: format!("{y} \u{b7} ONE POINT PER WEEK"),
                              days: of(&|d| d.y == y), open: None, panel: Panel::Buckets(wb) };
        }
        _ => {
            let ds = of(&|d| d.y == y && d.m == m);
            for &i in &ds {
                let d = &days[i];
                items.push(Item { top: history::DAYS[d.wd as usize % 7].to_uppercase(), big: d.d.to_string(),
                                  name: format!("{} {} {}", history::DAYS[d.wd as usize % 7], d.d, mon[m as usize - 1]),
                                  title: format!("{} {} {} {y} \u{b7} EACH SESSION, MINUTE BY MINUTE", history::DAYS[d.wd as usize % 7].to_uppercase(), d.d,
                                                 mon[m as usize - 1].to_uppercase()),
                                  days: vec![i], open: None, panel: Panel::Sessions(i) });
            }
            let b = ds.iter().map(|&i| (days[i].d.to_string(), vec![i])).collect();
            overview = Item { top: String::new(), big: String::new(), name: format!("{} {y}", mon[m as usize - 1]),
                              title: format!("{} {y} \u{b7} ONE POINT PER DAY PLAYED", mon[m as usize - 1].to_uppercase()), days: ds, open: None,
                              panel: Panel::Buckets(b) };
        }
    }
    (items, overview)
}

/// The strip's pages run back from the newest, so the last page is always
/// full and the first may be short. Which items a page holds:
fn page_span(len: usize, per: usize, page: usize) -> (usize, usize) {
    let pages = ((len + per - 1) / per).max(1);
    let end = len.saturating_sub((pages - 1 - page.min(pages - 1)) * per);
    (end.saturating_sub(per), end)
}
/// The page and place on it of item i.
fn page_of(len: usize, per: usize, i: usize) -> (usize, usize) {
    let pages = ((len + per - 1) / per).max(1);
    let from_end = len - 1 - i.min(len.saturating_sub(1));
    let page = pages - 1 - from_end / per;
    (page, i - page_span(len, per, page).0)
}

/// How many strip buttons fit on a page at this level.
fn strip_per(level: u8) -> usize {
    if level == 2 { 13 } else { 14 }
}

/// The view that suits a game's record: days for a few weeks, months for a
/// year, the heatmap beyond.
fn hist_fit(v: &mut history::View, dd: &history::Days) {
    let (Some(a), Some(b)) = (dd.days.first(), dd.days.last()) else { return };
    let span = (b.y - a.y) * 12 + b.m as i32 - a.m as i32;
    v.year = b.y;
    v.month = b.m;
    v.level = if span == 0 { 3 } else if b.y == a.y || span < 12 { if span <= 1 { 3 } else { 1 } } else { 0 };
    v.sel = None;
    v.spage = None;
    v.anim = None;
    v.cal = None;
    v.page = 0;
}

fn sum_of(dd: &history::Days, ds: &[usize]) -> history::Sum {
    history::merge(ds.iter().map(|&i| &dd.days[i].sum))
}

/// One point per bucket of days, the lines broken where nothing was played.
/// `ox` slides the panel; only what falls between lo and hi is drawn.
fn draw_buckets(p: &mut P, dd: &history::Days, b: &[(String, Vec<usize>)], gx: f64, gy: f64, gw: f64, gh: f64, top: f32, ox: f64, lo: f64, hi: f64) {
    let n = b.len().max(1);
    let step = gw / n as f64;
    let cx = |i: usize| gx + ox + step * (i as f64 + 0.5);
    let yv = |v: f32| gy + gh - (v.min(top) / top) as f64 * gh;
    let inside = |x: f64| x >= lo && x <= hi;
    // graphics-card eras: shade the newer one and mark where it starts
    let mut prev: Option<usize> = None;
    for (i, (_, ds)) in b.iter().enumerate() {
        let (first, e) = (ds.first().map(|&k| dd.days[k].era), ds.last().map(|&k| dd.days[k].era));
        // a new card from here: since the bucket before, or within this one
        let from = match (prev, first, e) {
            (Some(a), Some(f), _) if f != a => Some(a),
            (_, Some(f), Some(l)) if f != l => Some(f),
            _ => None,
        };
        if let (Some(_), Some(e2)) = (from, e) {
            {
                let x = gx + ox + step * i as f64;
                let (x0, x1) = (x.max(lo), (gx + ox + gw).min(hi));
                if x1 > x0 {
                    p.fill_a(x0, gy, x1 - x0, gh, lime(), 0.05);
                }
                if inside(x) {
                    p.fill(x, gy, 1.0, gh, 0x6E8A1E);
                    let t = format!("NEW GPU \u{b7} {}", dd.eras.get(e2).map(|e| e.gpu.to_uppercase()).unwrap_or_default());
                    let tw = p.width(&t, Face::Bold, 9.5) + 10.0;
                    if x + tw < hi {
                        p.text(x + 5.0, gy + 2.0, tw, 14.0, &t, Face::Bold, 9.5, lime(), LEFT);
                    }
                }
            }
        }
        if e.is_some() {
            prev = e;
        }
    }
    // the lines
    let mut seg: Vec<(Vec<(f64, f64)>, Vec<(f64, f64)>, Vec<(f64, f64)>)> = Vec::new();
    let mut open = false;
    for (i, (_, ds)) in b.iter().enumerate() {
        let s = sum_of(dd, ds);
        if ds.is_empty() || !s.real.is_finite() {
            open = false;
            continue;
        }
        if !open {
            seg.push((Vec::new(), Vec::new(), Vec::new()));
            open = true;
        }
        let x = cx(i);
        if !inside(x) {
            continue;
        }
        let l = seg.last_mut().unwrap();
        if s.shown.is_finite() { l.0.push((x, yv(s.shown))); }
        l.1.push((x, yv(s.real)));
        if s.low1.is_finite() { l.2.push((x, yv(s.low1))); }
        if n <= 40 {
            p.fill(x - 2.5, yv(s.real) - 2.5, 5.0, 5.0, C_REAL);
        }
    }
    for (sh, re, lw) in &seg {
        p.line(sh, 1.5, C_SHOWN, 0.9);
        p.line(re, 2.0, C_REAL, 1.0);
        p.dashed(lw, 1.3, C_LOW);
    }
    // dates, thinned so they never meet
    let mut last_end = f64::MIN;
    for (i, (label, _)) in b.iter().enumerate() {
        if label.is_empty() {
            continue;
        }
        let lw = p.width(label, Face::Semi, 10.5) + 8.0;
        let x = cx(i);
        if x - lw / 2.0 < last_end + 6.0 || x - lw / 2.0 < lo || x + lw / 2.0 > hi {
            continue;
        }
        p.text(x - lw / 2.0, gy + gh + 6.0, lw, 14.0, label, Face::Semi, 10.5, MUTED, CENTRE);
        last_end = x + lw / 2.0;
    }
}

/// One day: its sessions side by side, minute by minute, with what changed
/// before each marked.
fn draw_day(p: &mut P, ss: &[history::Sess], dd: &history::Days, di: usize, chg: &[Change], gx: f64, gy: f64, gw: f64, gh: f64, top: f32,
            ox: f64, lo: f64, hi: f64) {
    let day = &dd.days[di];
    let total: usize = day.sess.iter().map(|&i| ss[i].minutes()).sum::<usize>().max(1);
    let gap = 14.0;
    let px = (gw - gap * (day.sess.len() as f64 - 1.0)) / total as f64;
    let yv = |v: f32| gy + gh - (v.min(top) / top) as f64 * gh;
    let mut x0 = gx + ox;
    for (k, &si) in day.sess.iter().enumerate() {
        let s = &ss[si];
        let w = s.minutes() as f64 * px;
        // a whole-session line sits in the middle of its stretch
        let px = if s.whole() { w } else { px };
        let (a, b) = (x0.max(lo), (x0 + w).min(hi));
        if k % 2 == 0 && b > a {
            p.fill_a(a, gy, b - a, gh, lime(), 0.04);
        }
        let series = |f: fn(&history::Minute) -> f32| -> Vec<(f64, f64)> {
            s.mins.iter().enumerate().filter(|(_, m)| f(m).is_finite())
                .map(|(j, m)| (x0 + (j as f64 + 0.5) * px, yv(f(m)))).filter(|(x, _)| *x >= lo && *x <= hi).collect()
        };
        let (sh, re, lw) = (series(|m| m.shown), series(|m| m.real), series(|m| m.low1));
        p.line(&sh, 1.5, C_SHOWN, 0.9);
        p.line(&re, 2.0, C_REAL, 1.0);
        p.dashed(&lw, 1.3, C_LOW);
        if s.mins.len() == 1 {
            for (pts, rgb) in [(&sh, C_SHOWN), (&re, C_REAL)] {
                if let Some(&(x, y)) = pts.first() {
                    p.fill(x - 2.0, y - 2.0, 4.0, 4.0, rgb);
                }
            }
        }
        let label = format!("{} \u{b7} {}", history::clock(s.start), history::played(s.sum().secs));
        let lw2 = p.width(&label, Face::Semi, 10.5) + 8.0;
        let mid = x0 + w / 2.0;
        if mid - lw2 / 2.0 >= lo && mid + lw2 / 2.0 <= hi && lw2 < w + gap {
            p.text(mid - lw2 / 2.0, gy + gh + 6.0, lw2, 14.0, &label, Face::Semi, 10.5, MUTED, CENTRE);
        }
        // what changed just before this session
        let mut row = 0.0;
        for c in chg.iter().filter(|c| c.at == si) {
            if x0 >= lo && x0 <= hi {
                let rgb = change_rgb(c.kind);
                p.fill(x0, gy, 1.5, gh, rgb);
                let tw = p.width(&c.label, Face::Bold, 10.0) + 10.0;
                if x0 + tw < hi {
                    p.fill(x0 + 3.0, gy + 2.0 + row, tw, 15.0, 0x10161C);
                    p.text(x0 + 8.0, gy + 2.0 + row, tw, 15.0, &c.label, Face::Bold, 10.0, rgb, LEFT);
                }
                row += 17.0;
            }
        }
        x0 += w + gap;
    }
}

/// Every day played, one square each: a row of weeks per year, Monday at the top.
fn draw_heat(p: &mut P, dd: &history::Days, heat_hours: bool, x: f64, y: f64, w: f64) {
    let days = &dd.days;
    let (Some(f), Some(l)) = (days.first(), days.last()) else { return };
    let y1 = l.y;
    let y0 = f.y.max(y1 - 5); // the latest six years; older ones from the year buttons
    let ramp = if heat_hours { HEAT_HOURS } else { HEAT_FPS };
    let colw = (w - 20.0) / 2.0;
    for (k, yy) in (y0..=y1).enumerate() {
        let bx = x + (k % 2) as f64 * (colw + 20.0);
        let by = y + (k / 2) as f64 * 80.0;
        let ys: Vec<&history::Day> = days.iter().filter(|d| d.y == yy).collect();
        let hours = ys.iter().map(|d| d.sum.secs).sum::<f32>() / 3600.0;
        p.text(bx, by, 50.0, 18.0, &yy.to_string(), Face::Bold, 14.0, TEXT, LEFT);
        p.text(bx, by + 18.0, 50.0, 14.0, &format!("{hours:.0} h"), Face::Medium, 10.5, FAINT, LEFT);
        let pad = (history::weekday(yy, 1, 1) + 6) % 7;
        let n = if history::month_len(yy, 2) == 29 { 366 } else { 365 };
        let gx = bx + 50.0;
        for doy in 0..n {
            let c = (pad + doy) / 7;
            let r = (pad + doy) % 7;
            p.fill(gx + c as f64 * 10.0, by + r as f64 * 10.0, 9.0, 9.0, 0x10151B);
        }
        for d in ys {
            let doy = history::day_of_year(d.y, d.m, d.d);
            let (c, r) = ((pad + doy) / 7, (pad + doy) % 7);
            let lv = if heat_hours {
                (d.sum.secs / 2700.0).floor().clamp(0.0, 4.0) as usize
            } else {
                let avg = dd.eras.get(d.era).map(|e| e.real).unwrap_or(f32::NAN);
                if d.sum.real.is_finite() && avg.is_finite() && avg > 0.0 {
                    ((d.sum.real / avg - 1.0) / 0.05 + 2.0).round().clamp(0.0, 4.0) as usize
                } else {
                    2
                }
            };
            let (cx, cy) = (gx + c as f64 * 10.0, by + r as f64 * 10.0);
            p.fill(cx, cy, 9.0, 9.0, ramp[lv]);
            p.hit(cx, cy, 10.0, 10.0, Act::HistDay(d.y, d.m, d.d));
        }
    }
}

fn hist_game(p: &mut P, key: &str, game: &history::Game, ss: &[history::Sess], v: &history::View) {
    let dd = history::days(key);
    // fit the view to this game's record the first time it's shown
    let v = {
        let mut g = history::view().lock().unwrap();
        if g.fitted != key {
            g.fitted = key.to_string();
            hist_fit(&mut g, &dd);
        }
        if g.anim.map_or(false, |(t, _, _)| t.elapsed().as_millis() > 450) {
            g.anim = None;
        }
        let _ = v;
        g.clone()
    };
    let x0 = 348.0;
    let w0 = 1220.0;
    p.game_backdrop(x0, 104.0, w0, 68.0, key);
    p.text(x0, 112.0, 700.0, 34.0, &game.title, Face::Bold, 25.0, TEXT, LEFT);
    let eras = if dd.eras.len() > 1 {
        format!(" \u{b7} graphics cards: {}", dd.eras.iter().map(|e| e.gpu.clone()).collect::<Vec<_>>().join(" \u{2192} "))
    } else {
        String::new()
    };
    p.text(x0, 146.0, 900.0, 18.0,
           &format!("First played {} {} \u{b7} {} days played \u{b7} last played {}{eras}",
                    history::day_text(game.first), history::local(game.first).0, dd.days.len(), history::ago(game.last).to_lowercase()),
           Face::Medium, 12.5, MUTED, LEFT);
    // patch notes, export, delete
    let mut bx = x0 + w0;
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
    let pn = settings::get_normal().patch_notes;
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

    let (items, overview) = hist_items(&dd, &v);
    let per = strip_per(v.level);
    let pages = ((items.len() + per - 1) / per).max(1);
    let page = v.spage.unwrap_or(pages - 1).min(pages - 1);
    let (a, b) = page_span(items.len(), per, page);
    let shown: Vec<&Item> = items[a..b].iter().collect();
    let sel = v.sel.filter(|&i| i < shown.len());
    let cur: &Item = sel.map(|i| shown[i]).unwrap_or(&overview);
    let mon = history::MONTHS;

    // the trail, on the left
    let ry = 178.0;
    let mut crumbs: Vec<(String, Act)> = vec![("All time".into(), Act::HistCrumb(0))];
    if v.level >= 1 {
        crumbs.push((v.year.to_string(), Act::HistCrumb(1)));
    }
    if v.level == 2 {
        crumbs.push(("Weeks".into(), Act::HistCrumb(2)));
    }
    if v.level == 3 {
        crumbs.push((mon[v.month as usize - 1].into(), Act::HistCrumb(3)));
    }
    if let Some(i) = sel {
        crumbs.push((shown[i].name.clone(), Act::HistCrumb(9)));
    }
    let mut cx = x0;
    for (i, (t, a)) in crumbs.iter().enumerate() {
        let last = i == crumbs.len() - 1;
        let face = if last { Face::Bold } else { Face::Medium };
        let tw = p.width(t, face, 13.5);
        p.text(cx, ry, tw + 4.0, 22.0, t, face, 13.5, if last { lime() } else { MUTED }, LEFT);
        if !last {
            p.hit(cx, ry, tw, 22.0, a.clone());
            p.text(cx + tw + 6.0, ry, 14.0, 22.0, "\u{203a}", Face::Medium, 13.5, 0x3A444F, LEFT);
        }
        cx += tw + 22.0;
    }
    // the scale, and the calendar, on the right
    let mut bx = x0 + w0;
    let gw_ = p.width("GO TO DATE", Face::Semi, 11.0) + 22.0;
    bx -= gw_;
    p.button(bx, ry - 1.0, gw_, 24.0, "GO TO DATE", v.cal.is_some(), 11.0, Act::HistCal(0));
    let cal_x = bx;
    bx -= 10.0;
    for (i, l) in ["DAYS", "WEEKS", "MONTHS", "YEARS"].iter().enumerate() {
        let lv = 3 - i as u8;
        let bw = p.width(l, Face::Semi, 11.0) + 20.0;
        bx -= bw;
        p.button(bx, ry - 1.0, bw, 24.0, l, v.level == lv, 11.0, Act::HistLevel(lv));
        bx -= 2.0;
    }

    // the strip
    let sy = 210.0;
    let sh = 58.0;
    p.button(x0, sy, 28.0, sh, "\u{2039}", false, 16.0, Act::HistSPage(-1));
    p.button(x0 + w0 - 28.0, sy, 28.0, sh, "\u{203a}", false, 16.0, Act::HistSPage(1));
    if page == 0 {
        p.fill_a(x0 + 1.0, sy + 1.0, 26.0, sh - 2.0, 0x07090C, 0.6);
    }
    if page + 1 >= pages {
        p.fill_a(x0 + w0 - 27.0, sy + 1.0, 26.0, sh - 2.0, 0x07090C, 0.6);
    }
    let n = shown.len().max(1);
    let sw = (w0 - 72.0 - (n as f64 - 1.0) * 6.0) / n as f64;
    let maxs = shown.iter().map(|it| sum_of(&dd, &it.days).secs).fold(1.0f32, f32::max);
    for (i, it) in shown.iter().enumerate() {
        let x = x0 + 36.0 + i as f64 * (sw + 6.0);
        let s = sum_of(&dd, &it.days);
        let played = !it.days.is_empty();
        let on = sel == Some(i);
        let (bg, fg, edge) = if on { (lime(), ink(), lime()) } else if played { (0x0B0F14, TEXT, LINE) } else { (0x07090C, 0x3A444F, LINE3) };
        p.fill(x, sy, sw, sh, bg);
        p.border(x, sy, sw, sh, edge);
        p.text(x, sy + 6.0, sw, 13.0, &it.top, Face::Semi, 9.5, if on { ink() } else if played { FAINT } else { 0x2E3740 }, CENTRE);
        p.text(x, sy + 19.0, sw, 20.0, &it.big, Face::Bold, 15.5, fg, CENTRE);
        let mins = (s.secs / 60.0).round() as i64;
        let sub = if !played { "not played".to_string() } else if mins < 60 { format!("{mins} m") } else if mins < 600 { format!("{} h {:02}", mins / 60, mins % 60) } else { format!("{} h", (mins + 30) / 60) };
        p.text(x, sy + 38.0, sw, 13.0, &sub, Face::Medium, 10.0, if on { ink() } else { MUTED }, CENTRE);
        let bw = sw * 0.6;
        p.fill(x + (sw - bw) / 2.0, sy + sh - 7.0, bw, 3.0, if on { 0x8FB024 } else { LINE });
        p.fill(x + (sw - bw) / 2.0, sy + sh - 7.0, bw * (s.secs / maxs) as f64, 3.0, if on { ink() } else { C_REAL });
        if played {
            p.hit(x, sy, sw, sh, Act::HistPick(i));
        }
    }

    // five figures for what's picked
    let all = sum_of(&dd, &cur.days);
    let era = cur.days.last().map(|&i| dd.days[i].era).unwrap_or(0);
    let era_avg = dd.eras.get(era).map(|e| e.real).unwrap_or(f32::NAN);
    let era_name = dd.eras.get(era).map(|e| e.gpu.clone()).unwrap_or_default();
    let nsess: usize = cur.days.iter().map(|&i| dd.days[i].sess.len()).sum();
    let cw = (w0 - 50.0) / 6.0;
    let y = 278.0;
    let secs = all.secs as i64;
    p.stat(x0, y, cw, "PLAYED", &format!("{}:{:02}", secs / 3600, (secs % 3600) / 60), "h",
           &format!("{} session{} \u{b7} {}", nsess, if nsess == 1 { "" } else { "s" }, cur.name), MUTED, TEXT);
    let fg = cur.days.last().and_then(|&i| dd.days[i].sess.last()).and_then(|&si| ss[si].mins.last()).map(|m| m.fg.clone()).unwrap_or_default();
    let fgt = if fg.is_empty() { "no frame generation".to_string() } else { format!("FG {}", fg.split_whitespace().next().unwrap_or("")) };
    p.stat(x0 + (cw + 10.0), y, cw, "FPS SHOWN", &num_or(all.shown, 0), "avg", &fgt, MUTED, C_SHOWN);
    let (t, c) = change_text(pct(era_avg, all.real), true);
    let vs = if dd.eras.len() > 1 { format!("{era_name} avg") } else { "your avg".into() };
    p.stat(x0 + 2.0 * (cw + 10.0), y, cw, "REAL FPS", &num_or(all.real, 0), "avg",
           &if v.level == 0 && sel.is_none() { "the game's own frames".into() } else if t.is_empty() { format!("same as {vs}") } else { format!("{t} vs {vs}") },
           if v.level == 0 && sel.is_none() { MUTED } else { c }, C_REAL);
    p.stat(x0 + 3.0 * (cw + 10.0), y, cw, "1% LOW", &num_or(all.low1, 0), "real", &format!("0.1% low {}", num_or(all.low01, 0)), MUTED, C_LOW);
    p.stat(x0 + 4.0 * (cw + 10.0), y, cw, "STUTTERS", &num_or(all.stut_h, 1), "/ hour",
           &if all.stut.is_finite() { format!("{:.0} in all", all.stut) } else { "counted from 1.39".into() }, MUTED, TEXT);
    p.stat(x0 + 5.0 * (cw + 10.0), y, cw, "LATENCY", &num_or(all.lat, 0), "ms avg",
           &if all.lat_max.is_finite() { format!("max {:.0} ms", all.lat_max) } else { "PC latency".into() }, MUTED, TEXT);

    // the graph
    let (cx, cy, cwid, chh) = (x0, 372.0, w0, 272.0);
    p.fill(cx, cy, cwid, chh, 0x0B0F14);
    p.border(cx, cy, cwid, chh, LINE);
    p.text(cx + 14.0, cy + 10.0, 760.0, 14.0, &cur.title, Face::Semi, 10.5, FAINT, LEFT);
    let heat = matches!(cur.panel, Panel::Heat);
    let notes = history::notes(key);
    let all_s: Vec<&history::Sess> = ss.iter().collect();
    let chg = changes(&all_s, &notes);
    if heat {
        // colour by, and the scale
        let mut lx = cx + cwid - 14.0;
        for (l, hrs) in [("HOURS PLAYED", true), ("REAL FPS", false)] {
            let bw = p.width(l, Face::Semi, 10.5) + 18.0;
            lx -= bw;
            p.button(lx, cy + 6.0, bw, 20.0, l, v.heat_hours == hrs, 10.5, Act::HistHeat(hrs));
            lx -= 2.0;
        }
        let ramp = if v.heat_hours { HEAT_HOURS } else { HEAT_FPS };
        let (lo, hi) = if v.heat_hours { ("Less", "More") } else { ("Slower", "Faster") };
        lx -= 12.0;
        let tw = p.width(hi, Face::Medium, 11.0);
        lx -= tw;
        p.text(lx, cy + 6.0, tw + 4.0, 20.0, hi, Face::Medium, 11.0, MUTED, LEFT);
        for k in (0..5).rev() {
            lx -= 12.0;
            p.fill(lx, cy + 11.0, 10.0, 10.0, ramp[k]);
        }
        let tw = p.width(lo, Face::Medium, 11.0);
        lx -= tw + 6.0;
        p.text(lx, cy + 6.0, tw + 4.0, 20.0, lo, Face::Medium, 11.0, MUTED, LEFT);
        let t = "Click a day to open it";
        let tw = p.width(t, Face::Medium, 11.0);
        lx -= tw + 18.0;
        p.text(lx, cy + 6.0, tw + 4.0, 20.0, t, Face::Medium, 11.0, MUTED, LEFT);
        draw_heat(p, &dd, v.heat_hours, cx + 16.0, cy + 36.0, cwid - 32.0);
    } else {
        let mut lx = cx + cwid - 14.0;
        for (label, rgb, dash) in [("Patch, driver, Windows", C_PATCH, 2u8), ("1% low", C_LOW, 1), ("Real FPS", C_REAL, 0), ("Shown FPS", C_SHOWN, 0)] {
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
        let (gx, gy, gw, gh) = (cx + 44.0, cy + 34.0, cwid - 64.0, 140.0);
        // the panels in play: the one shown, and while sliding the one it came from
        let panel_of = |i: i32| -> &Item { if i < 0 || i as usize >= shown.len() { &overview } else { shown[i as usize] } };
        let mut draw: Vec<(&Item, f64)> = vec![(cur, 0.0)];
        if let Some((t0, from, to)) = v.anim {
            let k = (t0.elapsed().as_secs_f64() / 0.42).min(1.0);
            let e = 1.0 - (1.0 - k).powi(3);
            let dir = if to > from { 1.0 } else { -1.0 };
            draw = vec![(panel_of(from), -dir * e * gw), (cur, dir * (1.0 - e) * gw)];
        }
        let mut peak = 30.0f32;
        for (it, _) in &draw {
            for &i in &it.days {
                let s = &dd.days[i].sum;
                peak = peak.max(s.shown.max(s.real));
                if matches!(it.panel, Panel::Sessions(_)) {
                    for &si in &dd.days[i].sess {
                        for m in &ss[si].mins {
                            if m.shown.is_finite() { peak = peak.max(m.shown); }
                            if m.real.is_finite() { peak = peak.max(m.real); }
                        }
                    }
                }
            }
        }
        let top = chart_top(peak);
        for i in 1..=4 {
            let val = top / 4.0 * i as f32;
            let yy = gy + gh - gh * i as f64 / 4.0;
            p.fill_a(gx, yy, gw, 1.0, 0xFFFFFF, 0.07);
            p.text(cx + 4.0, yy - 7.0, 34.0, 14.0, &format!("{val:.0}"), Face::Mono, 9.5, FAINT, RIGHT);
        }
        p.fill_a(gx, gy + gh, gw, 1.0, 0xFFFFFF, 0.12);
        for (it, ox) in &draw {
            match &it.panel {
                Panel::Buckets(b) => draw_buckets(p, &dd, b, gx, gy, gw, gh, top, *ox, gx, gx + gw),
                Panel::Sessions(di) => draw_day(p, ss, &dd, *di, &chg, gx, gy, gw, gh, top, *ox, gx, gx + gw),
                Panel::Heat => {}
            }
        }
        if cur.days.is_empty() {
            p.text(gx, gy, gw, gh, "Not played", Face::Medium, 13.0, FAINT, CENTRE);
        }
        // the latest two changes in what's shown, before and after
        let in_view: std::collections::HashSet<usize> = cur.days.iter().flat_map(|&i| dd.days[i].sess.iter().copied()).collect();
        let mut latest: Vec<&Change> = chg.iter().filter(|c| in_view.contains(&c.at)).collect();
        latest.sort_by_key(|c| (std::cmp::Reverse(c.at), c.kind));
        let by = cy + chh - 70.0;
        p.fill(cx + 14.0, by, cwid - 28.0, 60.0, 0x10141A);
        p.border(cx + 14.0, by, cwid - 28.0, 60.0, LINE);
        if latest.is_empty() {
            p.text(cx + 28.0, by, cwid - 56.0, 60.0, "Game patches, driver updates and Windows updates in this stretch are marked here, with a before and after summary.",
                   Face::Medium, 12.5, 0xB4BCC6, LEFT);
        }
        for (j, c) in latest.iter().take(2).enumerate() {
            let ly = by + 1.0 + j as f64 * 29.0;
            let rgb = change_rgb(c.kind);
            p.fill(cx + 26.0, ly + 8.0, 3.0, 14.0, rgb);
            let mut tw = cwid - 70.0;
            if !c.url.is_empty() {
                let bw = p.width("PATCH NOTES", Face::Semi, 10.5) + 18.0;
                p.button(cx + cwid - 26.0 - bw, ly + 4.0, bw, 22.0, "PATCH NOTES", false, 10.5, Act::OpenUrl(c.url.clone()));
                tw -= bw + 10.0;
            }
            let when = history::day_text(ss[c.at].start);
            p.text(cx + 36.0, ly, tw, 30.0, &format!("{when}: {}", c.text), Face::Medium, 12.0, 0xB4BCC6, LEFT);
        }
    }

    // the table: what the graph shows, newest first
    let (tx, ty, tw, th) = (x0, 656.0, w0, 264.0);
    p.fill(tx, ty, tw, th, CARD);
    p.border(tx, ty, tw, th, LINE);
    let rows = 7usize;
    if let Panel::Sessions(di) = cur.panel {
        let cols: [(&str, f64, u8); 10] = [("START", 12.0, LEFT), ("TIME", 190.0, RIGHT), ("SHOWN", 290.0, RIGHT), ("REAL", 380.0, RIGHT),
            ("1% LOW", 480.0, RIGHT), ("STUTTER/H", 590.0, RIGHT), ("GPU MAX", 690.0, RIGHT), ("RESOLUTION", 730.0, LEFT), ("DRIVER", 880.0, LEFT),
            ("PRESET", 1040.0, LEFT)];
        for (l, c2, al) in cols {
            let (xx, ww) = if al == RIGHT { (tx + c2 - 100.0, 100.0) } else { (tx + c2, 140.0) };
            p.text(xx, ty, ww, 28.0, l, Face::Semi, 10.5, FAINT, al);
        }
        p.fill(tx, ty + 28.0, tw, 1.0, LINE);
        let list: Vec<usize> = dd.days[di].sess.iter().rev().copied().collect();
        for (i, &si) in list.iter().take(rows).enumerate() {
            let s = &ss[si];
            let ry = ty + 29.0 + i as f64 * 30.0;
            let sm = s.sum();
            p.hit(tx, ry, tw, 30.0, Act::HistOpen(s.start));
            let cells: [(String, u32); 9] = [
                (history::clock(s.start), TEXT),
                (history::played(sm.secs), TEXT),
                (num_or(sm.shown, 0), C_SHOWN),
                (num_or(sm.real, 0), C_REAL),
                (num_or(sm.low1, 0), C_LOW),
                (num_or(sm.stut_h, 1), if sm.stut_h > 4.0 { AMBER } else { TEXT }),
                (if sm.gpu_t_max.is_finite() { format!("{:.0}\u{b0}", sm.gpu_t_max) } else { "\u{2013}".into() }, TEXT),
                (if s.res.is_empty() { "\u{2013}".into() } else { s.res.replace('x', " \u{d7} ") }, TEXT),
                (if s.driver.is_empty() { "\u{2013}".into() } else { s.driver.clone() }, TEXT),
            ];
            for (j, (t, rgb)) in cells.iter().enumerate() {
                let (_, c2, al) = cols[j];
                let face = if al == RIGHT { Face::Mono } else { Face::Medium };
                let (xx, ww) = if al == RIGHT { (tx + c2 - 100.0, 100.0) } else { (tx + c2, 150.0) };
                p.text(xx, ry, ww, 30.0, t, face, 12.5, *rgb, al);
            }
            let pr = if !s.preset.is_empty() { format!("{} \u{25bc}", s.preset) }
                     else if !s.up.is_empty() { format!("{} \u{25bc}", s.up.to_uppercase()) } else { "SET \u{25bc}".to_string() };
            let pw = p.width(&pr, Face::Bold, 10.5) + 14.0;
            p.border(tx + 1040.0, ry + 6.0, pw, 18.0, LINE2);
            let pc = if !s.preset.is_empty() { 0xB4BCC6 } else if !s.up.is_empty() { 0x76B900 } else { FAINT };
            p.text(tx + 1040.0, ry + 6.0, pw, 18.0, &pr, Face::Bold, 10.5, pc, CENTRE);
            p.hit(tx + 1036.0, ry + 2.0, pw + 8.0, 26.0, Act::HistPreset(key.to_string(), s.start));
            // new hardware since the session before: a lime line and what changed
            let changed = if si > 0 { hw_diff(&ss[si - 1], s) } else { Vec::new() };
            if changed.is_empty() {
                p.fill(tx, ry + 30.0, tw, 1.0, LINE3);
            } else {
                p.fill(tx, ry + 29.0, tw, 2.0, lime());
                let t = changed.join(", ");
                let cw2 = p.width(&t, Face::Bold, 9.5) + 14.0;
                p.fill(tx + tw - 10.0 - cw2, ry + 23.0, cw2, 15.0, lime());
                p.text(tx + tw - 10.0 - cw2, ry + 23.0, cw2, 15.0, &t, Face::Bold, 9.5, ink(), CENTRE);
            }
        }
        p.text(tx + 12.0, ty + th - 30.0, 800.0, 26.0, "Sessions that day \u{b7} click one to open it \u{b7} click PRESET to say which settings you used",
               Face::Medium, 11.5, FAINT, LEFT);
        hist_cal(p, &dd, &v, cal_x + gw_, ry);
        return;
    }
    // a row for each year, month, week or day in the graph
    let first_col = match v.level { 0 => "YEAR", 1 => if sel.is_some() { "DAY" } else { "MONTH" }, 2 => if sel.is_some() { "DAY" } else { "WEEK" }, _ => "DAY" };
    let cols: [(&str, f64, u8); 9] = [(first_col, 12.0, LEFT), ("DAYS", 300.0, RIGHT), ("SESSIONS", 410.0, RIGHT), ("TIME", 530.0, RIGHT),
        ("SHOWN", 630.0, RIGHT), ("REAL", 720.0, RIGHT), ("1% LOW", 820.0, RIGHT), ("STUTTER/H", 940.0, RIGHT), ("GPU MAX", 1040.0, RIGHT)];
    for (l, c2, al) in cols {
        let (xx, ww) = if al == RIGHT { (tx + c2 - 100.0, 100.0) } else { (tx + c2, 200.0) };
        p.text(xx, ty, ww, 28.0, l, Face::Semi, 10.5, FAINT, al);
    }
    p.fill(tx, ty + 28.0, tw, 1.0, LINE);
    // (name, days, what a click does)
    let mut list: Vec<(String, Vec<usize>, Act)> = Vec::new();
    match (&cur.panel, sel) {
        (Panel::Buckets(b), Some(_)) => {
            for (_, ds) in b.iter() {
                if let Some(&i) = ds.first() {
                    let d = &dd.days[i];
                    list.push((format!("{} {} {} {}", history::DAYS[d.wd as usize % 7], d.d, mon[d.m as usize - 1], d.y), ds.clone(), Act::HistDay(d.y, d.m, d.d)));
                }
            }
        }
        _ => {
            for (i, it) in shown.iter().enumerate() {
                if !it.days.is_empty() {
                    list.push((it.name.clone(), it.days.clone(), Act::HistPick(i)));
                }
            }
        }
    }
    list.reverse();
    let tpages = ((list.len() + rows - 1) / rows).max(1);
    let tp = v.page.min(tpages - 1);
    for (i, (name, ds, act)) in list.iter().skip(tp * rows).take(rows).enumerate() {
        let ry = ty + 29.0 + i as f64 * 30.0;
        let s = sum_of(&dd, ds);
        let ns: usize = ds.iter().map(|&k| dd.days[k].sess.len()).sum();
        p.hit(tx, ry, tw, 30.0, act.clone());
        let cells: [(String, u32); 9] = [
            (name.clone(), TEXT),
            (ds.len().to_string(), MUTED),
            (ns.to_string(), MUTED),
            (history::played(s.secs), TEXT),
            (num_or(s.shown, 0), C_SHOWN),
            (num_or(s.real, 0), C_REAL),
            (num_or(s.low1, 0), C_LOW),
            (num_or(s.stut_h, 1), if s.stut_h > 4.0 { AMBER } else { TEXT }),
            (if s.gpu_t_max.is_finite() { format!("{:.0}\u{b0}", s.gpu_t_max) } else { "\u{2013}".into() }, TEXT),
        ];
        for (j, (t, rgb)) in cells.iter().enumerate() {
            let (_, c2, al) = cols[j];
            let face = if al == RIGHT { Face::Mono } else { Face::Semi };
            let (xx, ww) = if al == RIGHT { (tx + c2 - 100.0, 100.0) } else { (tx + c2, 260.0) };
            p.text(xx, ry, ww, 30.0, t, face, 12.5, *rgb, al);
        }
        p.fill(tx, ry + 30.0, tw, 1.0, LINE3);
    }
    let py = ty + th - 30.0;
    p.text(tx + 12.0, py, 600.0, 26.0, "Newest first \u{b7} click a row to open it", Face::Medium, 11.5, FAINT, LEFT);
    if tpages > 1 {
        p.button(tx + tw - 170.0, py + 2.0, 76.0, 22.0, "NEWER", false, 11.0, Act::HistPage(-1));
        p.button(tx + tw - 88.0, py + 2.0, 76.0, 22.0, "OLDER", false, 11.0, Act::HistPage(1));
    }

    hist_cal(p, &dd, &v, cal_x + gw_, ry);
}

/// The calendar under GO TO DATE: days played lit, a click opens one.
fn hist_cal(p: &mut P, dd: &history::Days, v: &history::View, right: f64, ry: f64) {
    let mon = history::MONTHS;
    if let Some((cyr, cmo)) = v.cal {
        let (w, h) = (300.0, 268.0);
        let (px0, py0) = (right - w, ry + 28.0);
        p.fill(px0 - 4.0, py0 - 4.0, w + 8.0, h + 8.0, 0x000000);
        p.fill(px0, py0, w, h, 0x0E1319);
        p.border(px0, py0, w, h, LINE2);
        p.hit(px0, py0, w, h, Act::Noop);
        p.button(px0 + 10.0, py0 + 10.0, 28.0, 24.0, "\u{2039}", false, 14.0, Act::HistCal(-1));
        p.button(px0 + w - 38.0, py0 + 10.0, 28.0, 24.0, "\u{203a}", false, 14.0, Act::HistCal(1));
        p.text(px0, py0 + 10.0, w, 24.0, &format!("{} {cyr}", mon[cmo as usize - 1]), Face::Bold, 14.0, TEXT, CENTRE);
        let cw2 = (w - 20.0) / 7.0;
        for (k, l) in ["M", "T", "W", "T", "F", "S", "S"].iter().enumerate() {
            p.text(px0 + 10.0 + k as f64 * cw2, py0 + 42.0, cw2, 16.0, l, Face::Semi, 10.0, FAINT, CENTRE);
        }
        let pad = (history::weekday(cyr, cmo, 1) + 6) % 7;
        for d in 1..=history::month_len(cyr, cmo) {
            let k = pad + d - 1;
            let (bx2, by2) = (px0 + 10.0 + (k % 7) as f64 * cw2, py0 + 62.0 + (k / 7) as f64 * 28.0);
            let played = dd.days.iter().any(|x| (x.y, x.m, x.d) == (cyr, cmo, d));
            if played {
                p.fill(bx2 + 2.0, by2 + 1.0, cw2 - 4.0, 25.0, 0x121A0A);
                p.border(bx2 + 2.0, by2 + 1.0, cw2 - 4.0, 25.0, lime());
                p.hit(bx2 + 2.0, by2 + 1.0, cw2 - 4.0, 25.0, Act::HistDay(cyr, cmo, d));
            }
            p.text(bx2, by2 + 1.0, cw2, 25.0, &d.to_string(), if played { Face::Bold } else { Face::Medium }, 12.0, if played { TEXT } else { 0x3A444F }, CENTRE);
        }
        p.text(px0 + 12.0, py0 + h - 26.0, w - 24.0, 18.0, "Days you played are lit. Click one to open it.", Face::Medium, 11.0, FAINT, LEFT);
    }
}

fn hist_session(p: &mut P, key: &str, game: &history::Game, s: &history::Sess, ss: &[history::Sess], v: &history::View) {
    let sm = s.sum();
    p.game_backdrop(32.0, 104.0, 1536.0, 88.0, key);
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
    p.stat(32.0 + 4.0 * (cw + 10.0), y, cw, "STUTTERS", &num_or(sm.stut, 0), "in session",
           &if sm.stut.is_finite() { format!("{} an hour", num_or(sm.stut_h, 1)) } else { "counted from 1.39".into() }, MUTED, TEXT);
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
    if s.whole() {
        p.text(gx, gy + gh / 2.0 - 30.0, gw, 22.0, "Minute by minute detail was removed: this session is older than the minute-detail setting",
               Face::Semi, 13.0, MUTED, CENTRE);
        p.text(gx, gy + gh / 2.0 - 6.0, gw, 20.0, "Its totals and averages are kept (App settings, Backup and restore)", Face::Medium, 12.0, FAINT, CENTRE);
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
        ("1% low (real, average of minutes)", sm.low1, avg.low1, true, C_LOW, ""),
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

    stutter_panel(p, s, vx, vy, vw, vh);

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
    let pr = if !s.preset.is_empty() { format!("{} \u{25bc}", s.preset) }
             else if !s.up.is_empty() { format!("{} \u{25bc}", s.up.to_uppercase()) } else { "SET \u{25bc}".to_string() };
    let pw = p.width(&pr, Face::Bold, 11.0) + 16.0;
    p.border(rx + rw - 14.0 - pw, 579.0, pw, 20.0, LINE2);
    let pc = if !s.preset.is_empty() { TEXT } else if !s.up.is_empty() { 0x76B900 } else { FAINT };
    p.text(rx + rw - 14.0 - pw, 579.0, pw, 20.0, &pr, Face::Bold, 11.0, pc, CENTRE);
    p.hit(rx + rw - 18.0 - pw, 575.0, pw + 8.0, 28.0, Act::HistPreset(key.to_string(), s.start));
    let (n1, n2) = if !s.preset.is_empty() {
        ("Set by you. Click to change it.".to_string(),
         if s.up.is_empty() { String::new() } else { format!("The game's settings file said {}.", s.up) })
    } else if !s.up.is_empty() {
        ("Upscaler from the game's settings file, read like Notepad.".to_string(), "Click to set a preset yourself.".to_string())
    } else {
        ("This game doesn't save its upscaler where FrameLens can read it,".to_string(), "so click to say which preset you used.".to_string())
    };
    p.text(rx + 14.0, 610.0, rw - 28.0, 16.0, &n1, Face::Medium, 11.0, FAINT, LEFT);
    p.text(rx + 14.0, 626.0, rw - 28.0, 16.0, &n2, Face::Medium, 11.0, FAINT, LEFT);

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

// ---- the Game profiles tab ---------------------------------------------------------------
//
// Your normal settings are what the Sensors, Look and Place tabs show and
// change. "Apply to game" saves them as a game's profile. While that game runs
// the overlay uses its profile (or, switched, your normal settings); the app
// itself always stays on your normal settings.

/// A profile waiting for a second click to be deleted.
static PROF_DEL: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The Apply to game list, while it's open: the games ticked, the first row shown.
struct ApplyUi {
    picked: Vec<String>,
    first: usize,
}
static APPLY: std::sync::Mutex<Option<ApplyUi>> = std::sync::Mutex::new(None);
const APPLY_ROWS: usize = 7;

/// Games FrameLens has found: the one running now first, then by last played.
/// (key, name, when, running now)
fn found_games() -> Vec<(String, String, String, bool)> {
    let st = settings::get_normal();
    let np = now_playing();
    let mut v = Vec::new();
    if !np.exe.is_empty() && !st.is_ignored(&np.exe) {
        v.push((history::key_of(&np.exe), np.game.clone(), "Playing now".to_string(), true));
    }
    // uninstalled games aren't offered (their History stays)
    for g in history::games().iter() {
        if g.key.is_empty() || v.iter().any(|x| x.0 == g.key) || settings::is_gone(&g.key) {
            continue;
        }
        v.push((g.key.clone(), g.title.clone(), history::ago(g.last), false));
    }
    // installed games not played yet, when FrameLens knows their exe
    for g in crate::games::list().iter() {
        if g.key.is_empty() || crate::games::exe_unknown(&g.key) || v.iter().any(|x| x.0 == g.key) {
            continue;
        }
        v.push((g.key.clone(), g.title.clone(), format!("Installed \u{b7} {}", g.launcher), false));
    }
    v
}

/// Small labelled boxes saying what a set of settings shows.
fn summary_chips(st: &Settings) -> Vec<String> {
    let sensors = st.on.iter().filter(|o| **o).count();
    let style = if st.mix { "A style per section".to_string() } else {
        let n = STYLES[(st.style_all.max(0) as usize).min(STYLES.len() - 1)].to_string();
        if st.compact && settings::compactable(st.style_all) { format!("{n}, compact") } else { n }
    };
    let place = if st.split { "Split".to_string() } else { PLACES[st.place.clamp(0, 8) as usize].to_string() };
    let slots = ["first", "after Frame", "after GPU", "after CPU", "after System", "after Cooling", "after SSD"];
    let graph = if st.ftg_on { format!("Graph {}", slots[st.ftg_slot.clamp(0, 6) as usize]) } else { "No graph".to_string() };
    vec![format!("{sensors} sensors"), format!("Style: {style}"), place, graph]
}

/// Draw chips in a row, wrapping at `right`. Returns the y under them.
fn chips(p: &mut P, x: f64, y: f64, right: f64, list: &[String]) -> f64 {
    let (mut cx, mut cy) = (x, y);
    for c in list {
        let w = p.width(c, Face::Semi, 11.5) + 18.0;
        if cx + w > right && cx > x {
            cx = x;
            cy += 28.0;
        }
        p.border(cx, cy, w, 22.0, LINE2);
        p.text(cx, cy, w, 22.0, c, Face::Semi, 11.5, TEXT, CENTRE);
        cx += w + 6.0;
    }
    cy + 22.0
}

thread_local! {
    /// Overlay previews already drawn: (game, saved, width) -> (when, picture).
    static PREVIEWS: RefCell<std::collections::HashMap<(String, i64, i32), (std::time::Instant, std::rc::Rc<Vec<(i32, Canvas)>>)>> = RefCell::new(std::collections::HashMap::new());
}

/// A little screen showing an overlay drawn with these settings, where they put it.
fn mini_screen(p: &mut P, x: f64, y: f64, w: f64, st: &Settings, id: (&str, i64)) -> f64 {
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN).max(1) as f64, GetSystemMetrics(SM_CYSCREEN).max(1) as f64) };
    let h = (w * sh / sw).clamp(w * 0.3, w * 0.75);
    p.scene(x, y, w, h);
    p.border(x, y, w, h, LINE2);
    let (pw, ph) = (p.s(w), p.s(h));
    let key = (id.0.to_string(), id.1, pw);
    let pics = PREVIEWS.with(|m| {
        let mut m = m.borrow_mut();
        if let Some((t, c)) = m.get(&key) {
            if t.elapsed().as_secs_f64() < 3.0 {
                return Some(c.clone());
            }
        }
        if m.len() > 64 {
            m.clear();
        }
        let parts = crate::overlay::preview_parts(st);
        let parts: Vec<(i32, Canvas)> = parts.into_iter().filter(|(_, c)| c.w >= 4 && c.h >= 4).collect();
        if parts.is_empty() {
            return None;
        }
        // three times true size so the style and sections can be made out,
        // but each part always inside its share of the screen: one part may
        // take most of it, split parts share it
        // parts in one column share its height, parts in one row its width
        // (they're stacked when drawn, so none overlap)
        let one = parts.len() == 1;
        let mut f = pw as f64 / sw * 3.0;
        for i in 0..3 {
            let col_h: i32 = parts.iter().filter(|(s, _)| s % 3 == i).map(|(_, c)| c.h).sum();
            let row_w: i32 = parts.iter().filter(|(s, _)| s / 3 == i).map(|(_, c)| c.w).sum();
            if col_h > 0 {
                f = f.min(ph as f64 * 0.90 / col_h as f64);
            }
            if row_w > 0 {
                f = f.min(pw as f64 * if one { 0.80 } else { 0.90 } / row_w as f64);
            }
        }
        if !one {
            for (_, c) in &parts {
                f = f.min(pw as f64 * 0.46 / c.w as f64);
            }
        }
        let f = f.max(0.03);
        let out: Vec<(i32, Canvas)> = parts.into_iter()
            .map(|(spot, c)| (spot, c.scaled(((c.w as f64 * f) as i32).max(2), ((c.h as f64 * f) as i32).max(2))))
            .collect();
        let c = std::rc::Rc::new(out);
        m.insert(key.clone(), (std::time::Instant::now(), c.clone()));
        Some(c)
    });
    if let Some(list) = pics {
        let m = p.s(6.0);
        let gap = p.s(3.0);
        let at = |s: i32| list.iter().find(|(sp, _)| *sp == s).map(|(_, c)| (c.w, c.h));
        for (spot, c) in list.iter() {
            let spot = *spot.clamp(&0, &8);
            let (col, row) = (spot % 3, spot / 3);
            let mut ox = match col { 0 => m, 1 => (pw - c.w) / 2, _ => pw - c.w - m };
            let mut oy = match row { 0 => m, 1 => (ph - c.h) / 2, _ => ph - c.h - m };
            // a middle part moves clear of its neighbours above and below
            if row == 1 {
                if let Some((_, th)) = at(col) {
                    oy = oy.max(m + th + gap);
                }
                if let Some((_, bh)) = at(col + 6) {
                    oy = oy.min(ph - m - bh - gap - c.h);
                }
            }
            // and of its neighbours left and right
            if col == 1 {
                if let Some((lw, _)) = at(row * 3) {
                    ox = ox.max(m + lw + gap);
                }
                if let Some((rw, _)) = at(row * 3 + 2) {
                    ox = ox.min(pw - m - rw - gap - c.w);
                }
            }
            p.cv.draw_canvas(c, p.s(x) + ox, p.s(y) + oy);
        }
    }
    h
}

/// The game open in the Games tab (None: the list).
static GAME_OPEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Text broken into lines no wider than `w`.
fn wrap_lines(p: &mut P, s: &str, face: Face, px: f64, w: f64) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let next = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if !cur.is_empty() && p.width(&next, face, px) > w {
            out.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = next;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A drawn tick or cross (the fonts have neither).
fn mark(p: &mut P, x: f64, y: f64, ok: bool) {
    if ok {
        p.line(&[(x, y + 6.0), (x + 4.0, y + 10.0), (x + 12.0, y + 1.0)], 2.2, C_OK, 1.0);
    } else {
        p.line(&[(x + 1.0, y + 1.0), (x + 11.0, y + 11.0)], 2.2, RED, 1.0);
        p.line(&[(x + 11.0, y + 1.0), (x + 1.0, y + 11.0)], 2.2, RED, 1.0);
    }
}

fn size_text(gb: Option<f64>) -> String {
    match gb {
        Some(g) if g >= 1.0 => format!("{g:.0} GB"),
        Some(g) => format!("{:.0} MB", g * 1000.0),
        None => "\u{2013}".into(),
    }
}

fn tab_games(p: &mut P, st: &Settings) {
    let open = GAME_OPEN.lock().unwrap().clone();
    let games = crate::games::list();
    if let Some(k) = open {
        if let Some(g) = games.iter().find(|g| g.key == k).cloned() {
            game_page(p, st, &g);
            return;
        }
        if !games.is_empty() {
            *GAME_OPEN.lock().unwrap() = None;
        }
    }
    games_list(p, st, &games);
}

fn games_list(p: &mut P, st: &Settings, games: &[crate::games::Game]) {
    let (list, active, playing) = {
        let pr = settings::profiles().lock().unwrap();
        (pr.list.clone(), pr.active.clone(), pr.game.clone())
    };
    p.text(32.0, 106.0, 760.0, 28.0,
           "Games on this PC and games you've played. Click one for details, requirements and its profile.",
           Face::Medium, 13.0, MUTED, LEFT);
    // uninstalled games: checked by itself every half hour, or now
    let busy = settings::scanning();
    let lab = if busy { "CHECKING\u{2026}" } else { "CHECK FOR UNINSTALLED GAMES" };
    let bw = p.width(lab, Face::Semi, 11.0) + 26.0;
    p.button(1568.0 - bw, 106.0, bw, 28.0, lab, false, 11.0, if busy { Act::Nothing } else { Act::ProfRescan });
    let back = settings::restored();
    let note = match settings::last_scan() {
        Some((t, _)) if !back.is_empty() => format!("Checked {} \u{b7} profile put back, still installed: {}", history::clock(t), back.join(", ")),
        Some((t, r)) if r.is_empty() => format!("Checked {}: nothing uninstalled", history::clock(t)),
        Some((t, r)) => format!("Checked {} \u{b7} uninstalled, profile taken off: {}", history::clock(t), r.join(", ")),
        None => "Checked by itself every half hour".to_string(),
    };
    p.text(800.0, 106.0, 1568.0 - bw - 812.0, 28.0, &note, Face::Medium, 11.5, FAINT, RIGHT);
    // your normal settings
    let (x, y, w) = (32.0, 142.0, 1536.0);
    p.card(x, y, w, 150.0, CARD, lime());
    mini_screen(p, x + 16.0, y + 16.0, 280.0, st, ("", 0));
    let tx = x + 320.0;
    p.text(tx, y + 16.0, 600.0, 16.0, "YOUR NORMAL SETTINGS", Face::Bold, 11.0, lime(), LEFT);
    p.text(tx, y + 34.0, 900.0, 24.0, "Every game without a profile, and any game switched to normal settings", Face::Bold, 16.0, TEXT, LEFT);
    p.text(tx, y + 60.0, 1180.0, 18.0, "What the Sensors, Look and Place tabs show. Saving a game profile never changes them.",
           Face::Medium, 12.5, MUTED, LEFT);
    chips(p, tx, y + 92.0, x + w - 16.0, &summary_chips(st));

    // the games
    let mut yy = y + 150.0 + 24.0;
    let head = if games.is_empty() && crate::games::scanning() { "LOOKING FOR GAMES\u{2026}".to_string() }
        else { format!("GAMES \u{b7} {} \u{b7} {} WITH A PROFILE", games.len(), list.len()) };
    p.text(32.0, yy, 800.0, 20.0, &head, Face::Bold, 12.0, TEXT, LEFT);
    if !st.set_seen {
        // once: what FrameLens reads to show a game's settings
        let (bx, by, bw) = (1568.0 - 560.0, yy - 6.0, 560.0);
        p.fill(bx, by, bw, 32.0, 0x101A10);
        p.border(bx, by, bw, 32.0, 0x3A5A1A);
        p.text(bx + 12.0, by, 30.0, 32.0, "NEW", Face::Bold, 10.5, lime(), LEFT);
        p.text(bx + 46.0, by, bw - 210.0, 32.0, "Beta: FrameLens reads games' settings files: read only, never sent", Face::Medium, 11.5, TEXT, LEFT);
        p.button(bx + bw - 150.0, by + 4.0, 70.0, 24.0, "MORE", false, 10.0, Act::SetMore);
        p.button(bx + bw - 74.0, by + 4.0, 66.0, 24.0, "GOT IT", false, 10.0, Act::SetSeen);
    }
    yy += 30.0;
    let cols: [(&str, f64); 6] = [("GAME", 92.0), ("RELEASED", 640.0), ("SIZE", 800.0), ("PLAYED", 910.0), ("LAST PLAYED", 1040.0), ("PROFILE", 1200.0)];
    for (l, cx) in cols {
        p.text(cx, yy, 200.0, 16.0, l, Face::Semi, 10.0, FAINT, LEFT);
    }
    yy += 22.0;
    let rh = 62.0;
    for g in games {
        p.fill(32.0, yy, 1536.0, rh - 6.0, CARD_OFF);
        p.border(32.0, yy, 1536.0, rh - 6.0, LINE2);
        p.hit(32.0, yy, 1536.0, rh - 6.0, Act::GameOpen(g.key.clone()));
        p.game_thumb(44.0, yy + 6.0, 32.0, 44.0, &g.key, &g.title, &[crate::art::Kind::Cover]);
        p.text(92.0, yy + 7.0, 530.0, 22.0, &g.title, Face::Bold, 15.0, TEXT, LEFT);
        let sub = [g.launcher.as_str(), g.version.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" \u{b7} ");
        let sub = if sub.is_empty() { "Found from your play".to_string() } else { sub };
        p.text(92.0, yy + 29.0, 530.0, 18.0, &sub, Face::Medium, 11.5, FAINT, LEFT);
        // what it ships: DLSS, FSR, XeSS (read from its folder)
        let mut tx = 92.0 + p.width(&sub, Face::Medium, 11.5) + 12.0;
        for (n, _) in game_tech(g) {
            let w = p.width(&n, Face::Bold, 9.0) + 12.0;
            if tx + w > 628.0 {
                break;
            }
            p.border(tx, yy + 30.0, w, 16.0, crate::tech::colour(&n));
            p.text(tx, yy + 30.0, w, 16.0, &n.to_uppercase(), Face::Bold, 9.0, crate::tech::colour(&n), CENTRE);
            tx += w + 5.0;
        }
        let rel = crate::games::peek(&g.appid).map(|d| d.release.clone()).filter(|r| !r.is_empty())
            .unwrap_or_else(|| "\u{2013}".into());
        p.text(640.0, yy, 150.0, rh - 6.0, &rel, Face::Medium, 12.5, TEXT, LEFT);
        p.text(800.0, yy, 100.0, rh - 6.0, &size_text(g.size_gb), Face::Mono, 12.0, TEXT, LEFT);
        p.text(910.0, yy, 120.0, rh - 6.0, &if g.played > 0.0 { history::played(g.played) } else { "\u{2013}".into() }, Face::Mono, 12.0, TEXT, LEFT);
        p.text(1040.0, yy, 150.0, rh - 6.0, &if g.last > 0 { history::ago(g.last) } else { "Not yet".into() }, Face::Medium, 12.5,
               if g.last > 0 { TEXT } else { FAINT }, LEFT);
        let pf = list.iter().find(|pf| pf.key == g.key);
        let now = playing.as_deref() == Some(g.key.as_str());
        let (t, c, ink) = match pf {
            Some(pf) if pf.auto => (if now && active.as_deref() == Some(g.key.as_str()) { "GAME PROFILE \u{b7} ON" } else { "GAME PROFILE" }, 0x7EE787, INK),
            Some(_) => ("NORMAL SETTINGS", 0x2A3441, TEXT),
            None => ("NO PROFILE", 0x161D26, FAINT),
        };
        let tw = p.width(t, Face::Bold, 10.0) + 18.0;
        p.fill(1200.0, yy + 17.0, tw, 22.0, c);
        p.text(1200.0, yy + 17.0, tw, 22.0, t, Face::Bold, 10.0, ink, CENTRE);
        if now {
            p.text(1200.0 + tw + 10.0, yy + 17.0, 120.0, 22.0, "PLAYING NOW", Face::Bold, 10.0, C_OK, LEFT);
        }
        p.text(1500.0, yy, 56.0, rh - 6.0, "OPEN \u{203a}", Face::Semi, 11.0, lime(), RIGHT);
        yy += rh;
    }
    p.maxy = p.maxy.max(yy + 10.0);
}

fn game_page(p: &mut P, st: &Settings, g: &crate::games::Game) {
    // Steam games: their own store page. Others: the store's own list (GOG),
    // else the Steam page matched by name
    let look = crate::online::lookup(g);
    let own = crate::online::own_details(g);
    let appid = if g.appid.is_empty() { look.appid().unwrap_or_default() } else { g.appid.clone() };
    let d = match &own {
        Some(o) => Some(Some(o.clone())),
        None => crate::games::details(&appid),
    };
    let det = d.clone().flatten();
    // back, and the game's picture behind its name
    p.button(32.0, 106.0, 130.0, 28.0, "\u{2039}  ALL GAMES", false, 11.0, Act::GameBack);
    let (bx, by, bw, bh) = (32.0, 142.0, 1536.0, 130.0);
    p.fill(bx, by, bw, bh, 0x0B0F14);
    p.game_backdrop(bx, by, bw, bh, &g.key);
    p.border(bx, by, bw, bh, LINE);
    p.text(bx + 24.0, by + 26.0, 1100.0, 40.0, &g.title, Face::Bold, 30.0, TEXT, LEFT);
    let mut bits: Vec<String> = Vec::new();
    if !g.launcher.is_empty() {
        bits.push(g.launcher.clone());
    }
    if let Some(d) = &det {
        if !d.release.is_empty() {
            bits.push(format!("Released {}", d.release));
        }
        if !d.developer.is_empty() {
            bits.push(d.developer.clone());
        }
    }
    if g.played > 0.0 {
        bits.push(format!("{} played", history::played(g.played)));
    }
    p.text(bx + 24.0, by + 72.0, 1100.0, 20.0, &bits.join("  \u{b7}  "), Face::Medium, 13.5, MUTED, LEFT);

    // system requirements, with the game's cover beside them
    let (rx, ry, rw) = (32.0, by + bh + 16.0, 1010.0);
    let rows = det.as_ref().map(|d| crate::games::rows(d)).unwrap_or_default();
    let img_w = 190.0;
    let tx = rx + 16.0 + img_w + 20.0;
    let tw = rx + rw - 16.0 - tx;
    let (c0, c1, c2, c3) = (tx, tx + 96.0, tx + 96.0 + (tw - 96.0 - 200.0) / 2.0, tx + tw - 200.0);
    let colw = (tw - 96.0 - 200.0) / 2.0 - 12.0;
    // measure first, so the card fits its rows
    let mut lay: Vec<(String, Vec<String>, Vec<String>, String, Option<bool>, f64)> = Vec::new();
    let mut th = 0.0;
    for (l, a, b) in &rows {
        let la = wrap_lines(p, a, Face::Medium, 12.0, colw);
        let lb = wrap_lines(p, b, Face::Medium, 12.0, colw);
        let need = if b.is_empty() { a } else { b };
        let (mine, ok) = crate::games::yours(l, need);
        let n = la.len().max(lb.len()).clamp(1, 6) as f64;
        let h = n * 17.0 + 14.0;
        th += h;
        lay.push((l.clone(), la, lb, mine, ok, h));
    }
    // a match found by name gets a button row: open its page, or say it's wrong
    let matched = g.appid.is_empty() && own.is_none() && appid.len() > 0;
    let extra = if matched { 44.0 } else { 0.0 };
    let ch = (58.0 + th.max(60.0) + 44.0 + extra).max(img_w * 1.5 + 80.0);
    p.card(rx, ry, rw, ch, CARD, LINE);
    p.text(rx + 16.0, ry + 14.0, 500.0, 18.0, "SYSTEM REQUIREMENTS", Face::Bold, 12.0, TEXT, LEFT);
    let found = if own.is_some() { "From GOG's store page \u{b7} compared with your PC" }
        else if matched { "From Steam's store page \u{b7} matched by name" }
        else { "From Steam's store page \u{b7} compared with your PC" };
    let src = match (&d, appid.is_empty() && own.is_none()) {
        (_, true) => match &look {
            crate::online::Look::Waiting => "Looking for it on Steam's store by name\u{2026}".to_string(),
            crate::online::Look::Close(..) => "Close match on Steam: check it".to_string(),
            crate::online::Look::Nothing => "Not found on Steam's store".to_string(),
            crate::online::Look::Rejected => "Not this game: none shown".to_string(),
            _ => "Not available for this launcher: only Steam publishes them".to_string(),
        },
        (None, _) => "Getting them from Steam\u{2026}".to_string(),
        (Some(None), _) => "Steam didn't send any (offline, or none listed)".to_string(),
        (Some(Some(_)), _) if rows.is_empty() => "Steam lists none for this game".to_string(),
        _ => found.to_string(),
    };
    let src_col = if matched || own.is_some() { 0x4FC3F7 } else if matches!(look, crate::online::Look::Close(..)) { AMBER } else { FAINT };
    p.text(rx + 220.0, ry + 14.0, rw - 246.0, 18.0, &src, Face::Medium, 11.5, src_col, RIGHT);
    // the cover (or the logo or icon when there's no cover)
    let ih = img_w * 1.5;
    p.game_thumb(rx + 16.0, ry + 46.0, img_w, ih, &g.key, &g.title, &[crate::art::Kind::Cover, crate::art::Kind::Logo]);
    p.border(rx + 16.0, ry + 46.0, img_w, ih, LINE2);
    if !lay.is_empty() {
        let hy = ry + 46.0;
        for (l, cx) in [("", c0), ("MINIMUM", c1), ("RECOMMENDED", c2), ("YOUR PC", c3)] {
            p.text(cx, hy, 200.0, 16.0, l, Face::Semi, 10.0, FAINT, LEFT);
        }
        let mut yy = hy + 22.0;
        for (l, la, lb, mine, ok, h) in &lay {
            p.fill(tx, yy, tw, 1.0, LINE3);
            p.text(c0, yy + 7.0, 94.0, 17.0, l, Face::Semi, 12.0, MUTED, LEFT);
            for (i, line) in la.iter().take(6).enumerate() {
                p.text(c1, yy + 7.0 + i as f64 * 17.0, colw, 17.0, line, Face::Medium, 12.0, TEXT, LEFT);
            }
            for (i, line) in lb.iter().take(6).enumerate() {
                p.text(c2, yy + 7.0 + i as f64 * 17.0, colw, 17.0, line, Face::Medium, 12.0, TEXT, LEFT);
            }
            if let Some(ok) = ok {
                mark(p, c3, yy + 9.0, *ok);
            }
            if !mine.is_empty() {
                p.text(c3 + 20.0, yy + 7.0, 180.0, 17.0, mine, Face::Semi, 12.0, if *ok == Some(false) { RED } else { TEXT }, LEFT);
            }
            yy += h;
        }
        p.text(tx, ry + ch - 30.0 - extra, tw, 16.0,
               "The tick compares the recommended spec (or the minimum when there is none). No mark: a different make of chip, so judge it yourself.",
               Face::Medium, 11.0, FAINT, LEFT);
    } else if let crate::online::Look::Close(cid, cname) = &look {
        // a near match: the user says whether it's the game
        p.text(tx, ry + 46.0, tw, 20.0, "Is this the game?", Face::Medium, 12.5, MUTED, LEFT);
        p.text(tx, ry + 68.0, tw, 24.0, &format!("\u{201c}{cname}\u{201d} on Steam"), Face::Bold, 15.0, TEXT, LEFT);
        p.text(tx, ry + 96.0, tw, 20.0, &format!("Your launcher calls it \u{201c}{}\u{201d}", g.title), Face::Medium, 12.0, FAINT, LEFT);
        p.button(tx, ry + 128.0, 150.0, 32.0, "YES, USE IT", true, 11.0, Act::OnlineYes(g.key.clone()));
        p.button(tx + 162.0, ry + 128.0, 90.0, 32.0, "NO", false, 11.0, Act::OnlineNo(g.key.clone()));
        p.button(tx + 264.0, ry + 128.0, 170.0, 32.0, "OPEN STORE PAGE", false, 11.0, Act::OpenUrl(format!("https://store.steampowered.com/app/{cid}")));
        p.text(tx, ry + 176.0, tw, 18.0, "Only the game's name was sent to Steam. Nothing about you or your PC.", Face::Medium, 11.0, FAINT, LEFT);
    } else {
        let msg = if !g.appid.is_empty() || matched { "" } else {
            match &look {
                crate::online::Look::Waiting => "Looking for this game on Steam's store by its name. Only the name is sent.",
                crate::online::Look::Nothing => "Not found on Steam's store (or it couldn't be reached), and Epic, Xbox and GOG don't publish requirements FrameLens can read. Looked for again later.",
                crate::online::Look::Rejected => "You said the Steam match wasn't this game, so none are shown. CLEAR in App settings, Backup, looks again.",
                _ if !st.online_look => "Epic, Xbox and GOG don't publish requirements FrameLens can read. Online look up is off in App settings, Backup.",
                _ => "Epic, Xbox and GOG don't publish requirements FrameLens can read.",
            }
        };
        let lines = wrap_lines(p, msg, Face::Medium, 12.5, tw);
        for (i, l) in lines.iter().take(4).enumerate() {
            p.text(tx, ry + 46.0 + i as f64 * 20.0, tw, 20.0, l, Face::Medium, 12.5, MUTED, LEFT);
        }
    }
    if matched {
        let by = ry + ch - 50.0;
        p.fill(tx, by - 8.0, tw, 1.0, LINE3);
        let name = match &look { crate::online::Look::Found(_, n, _) => n.clone(), _ => String::new() };
        p.text(tx, by + 6.0, tw - 340.0, 18.0, &format!("Steam page \u{201c}{name}\u{201d}"), Face::Medium, 11.5, FAINT, LEFT);
        p.button(tx + tw - 330.0, by, 170.0, 30.0, "OPEN STORE PAGE", false, 10.5, Act::OpenUrl(format!("https://store.steampowered.com/app/{appid}")));
        p.button(tx + tw - 150.0, by, 150.0, 30.0, "NOT THIS GAME", false, 10.5, Act::OnlineNo(g.key.clone()));
    }

    // details
    let (dx, dy, dw) = (rx + rw + 16.0, ry, 1568.0 - (rx + rw + 16.0));
    let mut info: Vec<(&str, String)> = vec![
        ("Launcher", if g.launcher.is_empty() { "\u{2013}".into() } else { g.launcher.clone() }),
        ("Version", if g.version.is_empty() { "\u{2013}".into() } else { g.version.clone() }),
    ];
    if let Some(d) = &det {
        if !d.release.is_empty() { info.push(("Released", d.release.clone())); }
        if !d.developer.is_empty() { info.push(("Developer", d.developer.clone())); }
        if !d.publisher.is_empty() && d.publisher != d.developer { info.push(("Publisher", d.publisher.clone())); }
    }
    info.push(("Size on disk", size_text(g.size_gb)));
    info.push(("Played", if g.played > 0.0 { history::played(g.played) } else { "Not yet with FrameLens".into() }));
    if g.last > 0 {
        info.push(("Last played", format!("{} \u{b7} {}", history::day_text(g.last), history::clock(g.last))));
    }
    if !g.folder.is_empty() {
        info.push(("Folder", g.folder.clone()));
    }
    let dh = 46.0 + info.len() as f64 * 26.0 + 8.0;
    p.card(dx, dy, dw, dh, CARD, LINE);
    p.text(dx + 16.0, dy + 14.0, 300.0, 18.0, "DETAILS", Face::Bold, 12.0, TEXT, LEFT);
    for (i, (l, v)) in info.iter().enumerate() {
        let yy = dy + 44.0 + i as f64 * 26.0;
        p.text(dx + 16.0, yy, 120.0, 20.0, l, Face::Medium, 12.0, MUTED, LEFT);
        p.text(dx + 136.0, yy, dw - 152.0, 20.0, v, Face::Semi, 12.0, TEXT, LEFT);
    }
    // links to its record
    let ly = dy + dh + 12.0;
    let has_hist = g.played > 0.0;
    let half = (dw - 10.0) / 2.0;
    if has_hist {
        p.button(dx, ly, half, 32.0, "OPEN HISTORY", false, 11.0, Act::GameHistory(g.key.clone()));
    } else {
        // nothing recorded yet: shown greyed, not clickable
        p.border(dx, ly, half, 32.0, LINE);
        p.text(dx, ly, half, 32.0, "NO HISTORY YET", Face::Semi, 11.0, FAINT, CENTRE);
    }
    p.button(dx + half + 10.0, ly, half, 32.0, "OPEN BENCHMARKS", false, 11.0, Act::GameBench(g.key.clone()));
    let ly = tech_card(p, g, dx, ly + 48.0, dw);

    // its profile, under the requirements, wide enough for a clear preview
    let (px, py, pw) = (rx, ry + ch + 16.0, rw);
    let pf = settings::profile_of(&g.key);
    let prev_w = 600.0;
    let ph = match &pf {
        Some(_) => {
            let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN).max(1) as f64, GetSystemMetrics(SM_CYSCREEN).max(1) as f64) };
            (prev_w * sh / sw).clamp(prev_w * 0.3, prev_w * 0.75) + 80.0
        }
        None => 120.0,
    };
    p.card(px, py, pw, ph, CARD, if pf.as_ref().map_or(false, |p| p.auto) { lime() } else { LINE });
    p.text(px + 16.0, py + 14.0, 300.0, 18.0, "PROFILE", Face::Bold, 12.0, TEXT, LEFT);
    match pf {
        None if crate::games::exe_unknown(&g.key) => {
            p.text(px + 16.0, py + 40.0, pw - 32.0, 18.0, "No profile: this game uses your normal settings.", Face::Medium, 12.5, MUTED, LEFT);
            p.text(px + 16.0, py + 64.0, pw - 32.0, 36.0, "Play it once with FrameLens open, then you can make it a profile.", Face::Medium, 12.0, FAINT, LEFT);
        }
        None => {
            p.text(px + 16.0, py + 40.0, pw - 32.0, 18.0, "No profile: this game uses your normal settings.", Face::Medium, 12.5, MUTED, LEFT);
            p.button(px + 16.0, py + 70.0, 150.0, 32.0, "MAKE PROFILE", false, 11.0, Act::GameMake(g.key.clone()));
        }
        Some(pf) => {
            let when = if pf.saved > 0 { format!("Saved {} at {}", history::day_text(pf.saved), history::clock(pf.saved)) } else { "Saved earlier".into() };
            p.text(px + 90.0, py + 14.0, pw - 106.0, 18.0, &when, Face::Medium, 11.5, FAINT, RIGHT);
            // the preview shows whichever the switch picks
            let (eff, id, what) = if pf.auto {
                let mut e = settings::get_normal();
                settings::apply(&mut e, &pf.s, pf.controls);
                (e, (pf.key.as_str(), pf.saved), "PREVIEW \u{b7} GAME PROFILE")
            } else {
                (settings::get_normal(), ("", 0), "PREVIEW \u{b7} NORMAL SETTINGS")
            };
            p.text(px + 16.0, py + 40.0, prev_w, 16.0, what, Face::Bold, 10.5, if pf.auto { lime() } else { MUTED }, LEFT);
            mini_screen(p, px + 16.0, py + 60.0, prev_w, &eff, id);
            // the controls beside it
            let cx = px + 16.0 + prev_w + 20.0;
            let cw = px + pw - 16.0 - cx;
            p.text(cx, py + 40.0, cw, 16.0, "WHEN THIS GAME RUNS, USE", Face::Bold, 10.5, MUTED, LEFT);
            let bw = cw / 2.0;
            p.button(cx, py + 60.0, bw, 32.0, "GAME PROFILE", pf.auto, 11.0, Act::ProfUse(pf.key.clone(), true));
            p.button(cx + bw, py + 60.0, bw, 32.0, "NORMAL SETTINGS", !pf.auto, 11.0, Act::ProfUse(pf.key.clone(), false));
            let cy = chips(p, cx, py + 108.0, cx + cw, &summary_chips(&eff));
            let by = cy.max(py + 140.0) + 8.0;
            let asked = PROF_DEL.lock().unwrap().as_deref() == Some(pf.key.as_str());
            let l1 = "REPLACE WITH NORMAL";
            let l2 = if asked { "CLICK AGAIN TO DELETE" } else { "DELETE PROFILE" };
            p.button(cx, by, cw, 30.0, l1, false, 10.5, Act::ProfReplace(pf.key.clone()));
            p.button(cx, by + 38.0, cw, 30.0, l2, false, 10.5, Act::ProfDelete(pf.key.clone()));
            if asked {
                p.border(cx, by + 38.0, cw, 30.0, RED);
            }
        }
    }
    let _ = st;
    p.maxy = p.maxy.max((py + ph).max(ly) + 16.0);
}

/// What a game ships (upscalers, frame generation) and whether it's been seen
/// with Reflex on. Read from its folder in the background; empty until then.
fn game_tech(g: &crate::games::Game) -> crate::tech::Tech {
    let mut t = if g.folder.is_empty() { crate::tech::of_key(&g.key) } else { crate::tech::of_dir(&g.folder, &g.version) }
        .unwrap_or_default();
    if crate::tech::had_reflex(&g.key, &g.exes) {
        t.push(("Reflex".into(), String::new()));
    }
    t
}

/// TECH IN THIS GAME: what it ships with versions, and what's on right now.
/// Returns where the card ends.
fn tech_card(p: &mut P, g: &crate::games::Game, x: f64, y: f64, w: f64) -> f64 {
    let t = game_tech(g);
    let (fs, _, _) = crate::frames::current(0.0);
    let live = fs.filter(|f| { let k = history::key_of(&f.exe); k == g.key || g.exes.contains(&k) });
    // the upscaler mode, from the game's settings file
    let exe = g.exes.first().cloned().unwrap_or_else(|| g.key.clone()) + ".exe";
    let exe = live.as_ref().map(|f| f.exe.clone()).unwrap_or(exe);
    let um = crate::upmode::of(&exe, (!g.folder.is_empty()).then_some(g.folder.as_str()), live.is_some());
    let rows = t.len().max(1) as f64;
    let set = settings_rows(um.as_ref());
    // the mode can't be read yet: a line asking for a report
    let no_mode = um.as_ref().map_or(false, |u| !u.up.is_empty() && u.up != "OFF" && u.mode.is_none());
    // playing now: whether V-Sync is really on, from the frames
    let sv = live.as_ref().map(crate::overlay::sync_view).filter(|v| v.on.is_some() || v.cap.is_some());
    let extra = if no_mode { 34.0 } else { 0.0 } + if sv.is_some() { 26.0 } else { 0.0 } + if sv.as_ref().map_or(false, |v| v.gsync) { 22.0 } else { 0.0 };
    let set_h = if um.is_some() { ((set.len() + 1) / 2) as f64 * 22.0 + 50.0 } else { 52.0 } + extra;
    let h = 46.0 + rows * 26.0 + 14.0 + set_h + 34.0;
    p.card(x, y, w, h, CARD, LINE);
    p.text(x + 16.0, y + 14.0, 300.0, 18.0, "TECH IN THIS GAME", Face::Bold, 12.0, TEXT, LEFT);
    if t.is_empty() {
        let why = if g.folder.is_empty() { "Play it once with FrameLens open and its folder is looked through." }
                  else { "None found in its folder (or still looking)." };
        p.text(x + 16.0, y + 44.0, w - 32.0, 20.0, why, Face::Medium, 12.0, MUTED, LEFT);
    }
    for (i, (n, v)) in t.iter().enumerate() {
        let yy = y + 44.0 + i as f64 * 26.0;
        let c = crate::tech::colour(n);
        p.fill(x + 16.0, yy + 6.0, 8.0, 8.0, c);
        let full = match n.as_str() {
            "DLSS" => "DLSS Super Resolution", "DLSS FG" => "DLSS Frame Generation", "DLSS RR" => "DLSS Ray Reconstruction",
            "FSR" => "AMD FSR", "XeSS" => "Intel XeSS", "XeSS FG" => "XeSS Frame Generation", "Reflex" => "NVIDIA Reflex", o => o,
        };
        p.text(x + 32.0, yy, 220.0, 20.0, full, Face::Semi, 12.0, TEXT, LEFT);
        // the mode badge on the upscaler in use
        // (none when the mode can't be read: the row stays clean)
        if let Some(lab) = um.as_ref().filter(|u| u.up == n.as_str() || (n == "FSR" && u.up == "FSR")).and_then(|u| u.mode_name()).map(|m| m.to_uppercase()) {
            let bw = p.width(&lab, Face::Bold, 9.5) + 14.0;
            p.fill(x + 236.0, yy + 1.0, bw, 18.0, c);
            p.text(x + 236.0, yy + 1.0, bw, 18.0, &lab, Face::Bold, 9.5, 0x07090C, CENTRE);
        }
        // on now: frame generation and Reflex can be seen in the frames
        let on = live.as_ref().map_or(false, |f| match n.as_str() {
            "Reflex" => f.lat_src == 1,
            "DLSS FG" => f.fg.is_some() && f.fg_name.as_deref().map_or(false, |m| m.contains("DLSS")),
            "XeSS FG" => f.fg.is_some() && f.fg_name.as_deref().map_or(false, |m| m.contains("XeSS")),
            "FSR" => f.fg.is_some() && f.fg_name.as_deref().map_or(false, |m| m.contains("FSR")),
            _ => false,
        });
        let right = if on { "ON NOW".to_string() } else if n == "Reflex" { "seen in use".into() } else if v.is_empty() { "found".into() } else { format!("v{v}") };
        p.text(x + 252.0, yy, w - 268.0, 20.0, &right, if on { Face::Bold } else { Face::Mono }, if on { 10.5 } else { 11.5 },
               if on { C_OK } else { MUTED }, RIGHT);
    }
    // FROM THE GAME'S SETTINGS FILE
    let sy = y + 44.0 + rows * 26.0 + 8.0;
    p.fill(x + 16.0, sy, w - 32.0, 1.0, LINE3);
    let head = if um.as_ref().map_or(false, |u| u.file == crate::upmode::REG_NAME) { "FROM THE GAME'S SETTINGS (WINDOWS REGISTRY)" } else { "FROM THE GAME'S SETTINGS FILE" };
    let hw = p.width(head, Face::Bold, 10.5);
    p.text(x + 16.0, sy + 10.0, 400.0, 18.0, head, Face::Bold, 10.5, MUTED, LEFT);
    beta(p, x + 24.0 + hw, sy + 11.0);
    let mut ly;
    match &um {
        Some(u) => {
            let colw = (w - 32.0) / 2.0;
            for (i, (k, v)) in set.iter().enumerate() {
                let (cx, cy) = (x + 16.0 + (i % 2) as f64 * colw, sy + 32.0 + (i / 2) as f64 * 22.0);
                p.text(cx, cy, 110.0, 20.0, k, Face::Medium, 11.5, MUTED, LEFT);
                p.text(cx + 108.0, cy, colw - 116.0, 20.0, v, Face::Semi, 11.5, TEXT, LEFT);
            }
            ly = sy + 32.0 + ((set.len() + 1) / 2) as f64 * 22.0;
            let ago = if u.saved > 0 { format!(", saved {}", history::ago(u.saved as i64)) } else { String::new() };
            p.text(x + 16.0, ly + 2.0, w - 32.0, 18.0,
                   &format!("{}{ago}", if u.file.is_empty() { "?" } else { &u.file }), Face::Medium, 10.5, FAINT, LEFT);
            ly += 26.0;
        }
        None if !crate::upmode::READ_ON.load(std::sync::atomic::Ordering::Relaxed) => {
            p.text(x + 16.0, sy + 30.0, w - 32.0, 18.0, "Reading games' settings files is off (App settings, Backup).", Face::Medium, 11.5, MUTED, LEFT);
            ly = sy + 56.0;
        }
        None => {
            p.text(x + 16.0, sy + 30.0, w - 32.0, 18.0, "Not found: this game doesn't save its settings where FrameLens can read them.", Face::Medium, 11.5, MUTED, LEFT);
            ly = sy + 56.0;
        }
    }
    if no_mode {
        p.fill(x + 16.0, ly, w - 32.0, 28.0, 0x15121F);
        p.text(x + 26.0, ly + 4.0, w - 200.0, 20.0, "Mode not readable for this game yet.", Face::Medium, 11.5, TEXT, LEFT);
        p.button(x + w - 160.0, ly + 3.0, 138.0, 22.0, "REPORT A GAME", false, 9.5, Act::ReportGame(g.title.clone()));
        ly += 34.0;
    }
    if let Some(v) = &sv {
        let val = match v.on {
            Some(true) => format!("On \u{b7} {}", v.why),
            Some(false) => format!("Off \u{b7} {}", v.why.trim_start_matches("Off: ")),
            None => "Not known".into(),
        };
        p.text(x + 16.0, ly, 150.0, 20.0, "V-SYNC NOW", Face::Bold, 10.5, 0x4FC3F7, LEFT);
        p.text(x + 124.0, ly, w - 140.0, 20.0, &val, Face::Semi, 11.5, TEXT, LEFT);
        ly += 26.0;
        if v.gsync {
            p.text(x + 16.0, ly - 4.0, 150.0, 20.0, "G-SYNC", Face::Bold, 10.5, 0x4FC3F7, LEFT);
            p.text(x + 124.0, ly - 4.0, w - 140.0, 20.0, "Likely on \u{b7} held at Reflex's point under your refresh rate", Face::Semi, 11.5, TEXT, LEFT);
        }
    }
    p.text(x + 16.0, y + h - 28.0, w - 32.0, 16.0, "Read from the game's files, like Explorer's Properties and Notepad. The game isn't touched.",
           Face::Medium, 10.5, FAINT, LEFT);
    y + h
}

/// A new GitHub issue for a game's settings recipe; the user pastes the log
/// into it themselves, so nothing is sent without them seeing it.
fn report_game(game: &str) {
    let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b == b'-' { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let title = format!("Settings recipe: {game}");
    let body = format!("Game: {game}\n\nUpscaler and mode set in the game's menu:\n\nPaste the contents of \"{game}.txt\" from FrameLens's settings log folder below (App settings, Backup, OPEN FOLDER):\n\n");
    let url = format!("https://github.com/nyessien/FrameLensFPS/issues/new?title={}&body={}", enc(&title), enc(&body));
    unsafe {
        ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&url).as_ptr(), null(), null(), SW_SHOWNORMAL);
    }
}

/// A small purple BETA tag.
fn beta(p: &mut P, x: f64, y: f64) -> f64 {
    let w = p.width("BETA", Face::Bold, 9.0) + 12.0;
    p.border(x, y, w, 16.0, 0x6A5A8C);
    p.text(x, y, w, 16.0, "BETA", Face::Bold, 9.0, 0xB48CFF, CENTRE);
    w
}

/// The game page's FROM THE GAME'S SETTINGS FILE rows: only what the file said.
fn settings_rows(um: Option<&crate::upmode::UpMode>) -> Vec<(&'static str, String)> {
    let Some(u) = um else { return Vec::new() };
    let mut v: Vec<(&'static str, String)> = Vec::new();
    let onoff = |b: bool| if b { "On".to_string() } else { "Off".to_string() };
    match u.up.as_str() {
        "" => v.push(("Upscaler", "Not found".into())),
        "OFF" => v.push(("Upscaler", "None (native)".into())),
        up => v.push(("Upscaler", match u.mode_name() { Some(m) => format!("{up} {m}"), None => up.to_string() })),
    }
    if let (Some(s), true) = (u.share(), !u.up.is_empty() && u.up != "OFF") {
        let (ow, oh) = u.out.unwrap_or_else(|| unsafe { (GetSystemMetrics(SM_CXSCREEN).max(1) as u32, GetSystemMetrics(SM_CYSCREEN).max(1) as u32) });
        v.push(("Renders at", format!("{} \u{d7} {} ({:.0}%){}", (ow as f64 * s).round(), (oh as f64 * s).round(), s * 100.0,
                                       if u.dynamic { ", dynamic" } else { "" })));
    }
    if let Some(q) = &u.quality { v.push(("Quality", q.clone())); }
    match u.limit { Some(Some(l)) => v.push(("Frame limit", format!("{l:.0}"))), Some(None) => v.push(("Frame limit", "None".into())), None => {} }
    if let Some(b) = u.vsync { v.push(("V-Sync", onoff(b))); }
    if let Some(w) = u.window { v.push(("Window mode", w.to_string())); }
    if let Some((w, h)) = u.out {
        let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN) as u32, GetSystemMetrics(SM_CYSCREEN) as u32) };
        let note = if sw > 0 && (w < sw || h < sh) { ", below your screen" } else { "" };
        v.push(("Resolution", format!("{w} \u{d7} {h}{note}")));
    }
    if let Some(b) = u.hdr { v.push(("HDR", onoff(b))); }
    if let Some(l) = u.latency() { v.push(("Low latency", l)); }
    if let Some(b) = u.rt { v.push(("Ray tracing", onoff(b))); }
    if let Some(b) = u.pt { if b { v.push(("Path tracing", "On".into())); } }
    if let Some(b) = u.rr { v.push(("Ray Recon.", onoff(b))); }
    if let Some(m) = &u.model { v.push(("DLSS model", m.clone())); }
    v
}

/// What changed between two sessions' hardware: "NEW GPU", "NEW DRIVER"...
fn hw_diff(older: &history::Sess, newer: &history::Sess) -> Vec<String> {
    let mut v = Vec::new();
    let differs = |a: &str, b: &str| !a.is_empty() && !b.is_empty() && a != b;
    if differs(&older.gpu, &newer.gpu) { v.push("NEW GPU".to_string()); }
    if differs(&older.cpu, &newer.cpu) { v.push("NEW CPU".to_string()); }
    if differs(&older.ram, &newer.ram) { v.push("RAM CHANGED".to_string()); }
    if differs(&older.driver, &newer.driver) { v.push("NEW DRIVER".to_string()); }
    let os = |s: &str| s.split(['.', ' ']).next().unwrap_or("").to_string();
    if differs(&os(&older.os), &os(&newer.os)) { v.push("WINDOWS UPDATE".to_string()); }
    v
}

/// A drawn arrow pointing right (fonts may not have one).
fn arrow(p: &mut P, x: f64, y: f64, w: f64, rgb: u32) {
    p.line(&[(x, y), (x + w, y)], 1.8, rgb, 1.0);
    p.line(&[(x + w - 5.0, y - 4.0), (x + w, y), (x + w - 5.0, y + 4.0)], 1.8, rgb, 1.0);
}

/// New hardware or an update, said once when the window opens, until Got it.
fn draw_hw_notice(ui: &mut Ui) {
    let mut list = crate::hwchange::unseen();
    if list.is_empty() {
        return;
    }
    // new parts first, then updates
    list.sort_by_key(|c| crate::hwchange::is_update(&c.part));
    let Some(mut cv) = ui.cv.take() else { return };
    let k = ui.k;
    {
        let mut p = P { cv: &mut cv, k, hits: &mut ui.hits, maxy: 0.0, off: None };
        p.hit(0.0, 0.0, 1600.0, 960.0, Act::Nothing);
        p.fill_a(0.0, 0.0, 1600.0, 960.0, 0x000000, 0.55);
        let parts = list.iter().filter(|c| !crate::hwchange::is_update(&c.part)).count();
        let (w, x) = (720.0, (1600.0 - 720.0) / 2.0);
        let rows = list.len().min(8) as f64;
        let h = 120.0 + rows * 58.0 + 110.0;
        let y = ((960.0 - h) / 2.0).max(40.0);
        p.fill(x - 6.0, y + 6.0, w + 12.0, h, 0x000000);
        p.fill(x, y, w, h, 0x0B0F14);
        p.border(x, y, w, h, lime());
        let title = if parts > 0 { "NEW HARDWARE DETECTED" } else { "UPDATES DETECTED" };
        p.text(x + 24.0, y + 20.0, w - 48.0, 26.0, title, Face::Bold, 20.0, TEXT, LEFT);
        let sub = if parts > 0 { "FrameLens noticed a change to your PC. Results from before and after it are kept apart, so old numbers don't blur the new ones." }
            else { "FrameLens noticed an update. It's marked in History so you can see whether it changed anything." };
        let mut yy = y + 54.0;
        for l in wrap_lines(&mut p, sub, Face::Medium, 12.5, w - 48.0) {
            p.text(x + 24.0, yy, w - 48.0, 18.0, &l, Face::Medium, 12.5, MUTED, LEFT);
            yy += 18.0;
        }
        yy = y + 120.0;
        for c in list.iter().take(8) {
            p.fill(x + 24.0, yy, w - 48.0, 1.0, LINE);
            let upd = crate::hwchange::is_update(&c.part);
            let tag = if upd { "UPDATE" } else { "NEW PART" };
            let tw = p.width(tag, Face::Bold, 9.5) + 14.0;
            p.fill(x + 24.0, yy + 12.0, tw, 18.0, if upd { 0x2A3441 } else { lime() });
            p.text(x + 24.0, yy + 12.0, tw, 18.0, tag, Face::Bold, 9.5, if upd { TEXT } else { ink() }, CENTRE);
            p.text(x + 34.0 + tw, yy + 10.0, 200.0, 22.0, &c.part, Face::Bold, 14.0, TEXT, LEFT);
            let ow = p.width(&c.old, Face::Medium, 12.5).min(280.0);
            p.text(x + 24.0, yy + 34.0, 280.0, 18.0, &c.old, Face::Medium, 12.5, FAINT, LEFT);
            arrow(&mut p, x + 34.0 + ow, yy + 43.0, 22.0, MUTED);
            p.text(x + 66.0 + ow, yy + 34.0, w - 110.0 - ow, 18.0, &c.new, Face::Semi, 12.5, TEXT, LEFT);
            p.text(x + w - 224.0, yy + 10.0, 200.0, 22.0, &format!("{} {}", history::day_text(c.t), history::clock(c.t)), Face::Medium, 11.0, FAINT, RIGHT);
            yy += 58.0;
        }
        p.fill(x + 24.0, yy, w - 48.0, 1.0, LINE);
        let note = if parts > 0 { "History marks the change between sessions, and the Sources tab keeps a list of every change." }
            else { "History marks the update between sessions, and the Sources tab keeps a list of every change." };
        p.text(x + 24.0, yy + 14.0, w - 48.0, 18.0, note, Face::Medium, 11.5, FAINT, LEFT);
        p.button(x + w - 24.0 - 120.0, y + h - 52.0, 120.0, 34.0, "GOT IT", true, 12.0, Act::HwSeen);
    }
    ui.cv = Some(cv);
}

/// The Apply to game list, drawn over the window when open.
fn draw_apply(ui: &mut Ui) {
    let Some((picked, first)) = APPLY.lock().unwrap().as_ref().map(|a| (a.picked.clone(), a.first)) else { return };
    if ui.tab > 2 {
        return;
    }
    let Some(mut cv) = ui.cv.take() else { return };
    let k = ui.k;
    let games = found_games();
    let normal = settings::get_normal();
    {
        let mut p = P { cv: &mut cv, k, hits: &mut ui.hits, maxy: 0.0, off: None };
        // a click anywhere else closes it
        p.hit(0.0, 0.0, 1600.0, 960.0, Act::ApplyClose);
        let (x, w) = (1568.0 - 500.0, 500.0);
        let y = 52.0;
        let rows = games.len().min(APPLY_ROWS);
        let list_h = if games.is_empty() { 70.0 } else { rows as f64 * 46.0 };
        let replacing: Vec<String> = picked.iter().filter_map(|kk| settings::profile_of(kk).map(|pf| pf.name)).collect();
        let h = 64.0 + list_h + 96.0 + if replacing.is_empty() { 0.0 } else { 22.0 } + 54.0;
        p.fill(x - 6.0, y + 6.0, w + 12.0, h, 0x000000);
        p.fill(x, y, w, h, 0x0B0F14);
        p.border(x, y, w, h, lime());
        p.hit(x, y, w, h, Act::Nothing);
        p.text(x + 16.0, y + 12.0, w - 32.0, 22.0, "APPLY TO WHICH GAMES?", Face::Bold, 14.0, TEXT, LEFT);
        p.text(x + 16.0, y + 34.0, w - 32.0, 18.0, "Games FrameLens has found. Tick one or more.", Face::Medium, 12.0, MUTED, LEFT);
        let mut ry = y + 64.0;
        p.fill(x, ry - 1.0, w, 1.0, LINE);
        if games.is_empty() {
            p.text(x + 16.0, ry, w - 32.0, 70.0, "No games found yet: play a game with FrameLens running.", Face::Medium, 12.5, FAINT, LEFT);
        }
        for g in games.iter().skip(first).take(APPLY_ROWS) {
            let on = picked.contains(&g.0);
            if on {
                p.fill(x + 1.0, ry, w - 2.0, 46.0, 0x141B12);
            }
            p.tick(x + 16.0, ry + 14.0, 18.0, on);
            p.game_thumb(x + 46.0, ry + 6.0, 25.0, 34.0, &g.0, &g.1, &[crate::art::Kind::Cover]);
            p.text(x + 82.0, ry + 5.0, w - 220.0, 20.0, &g.1, Face::Bold, 13.5, TEXT, LEFT);
            p.text(x + 82.0, ry + 25.0, w - 220.0, 16.0, &g.2, Face::Medium, 11.0, FAINT, LEFT);
            if settings::profile_of(&g.0).is_some() {
                let t = "HAS A PROFILE";
                let tw = p.width(t, Face::Bold, 9.5) + 14.0;
                p.border(x + w - 16.0 - tw, ry + 13.0, tw, 20.0, 0x5A4220);
                p.text(x + w - 16.0 - tw, ry + 13.0, tw, 20.0, t, Face::Bold, 9.5, AMBER, CENTRE);
            }
            p.hit(x, ry, w, 46.0, Act::ApplyPick(g.0.clone()));
            p.fill(x, ry + 45.0, w, 1.0, LINE3);
            ry += 46.0;
        }
        if games.is_empty() {
            ry += 70.0;
        } else if games.len() > APPLY_ROWS {
            p.wheel(x, y + 64.0, w, list_h, Act::ApplyScroll(1), 46.0);
            p.text(x + w - 150.0, y + 34.0, 134.0, 18.0, &format!("{}-{} of {}", first + 1, (first + APPLY_ROWS).min(games.len()), games.len()),
                   Face::Medium, 11.0, FAINT, RIGHT);
        }
        // what gets saved
        p.fill(x, ry, w, 1.0, LINE);
        p.text(x + 16.0, ry + 10.0, w - 32.0, 16.0, "WHAT GETS SAVED: YOUR NORMAL SETTINGS NOW", Face::Bold, 10.5, MUTED, LEFT);
        let cy = chips(&mut p, x + 16.0, ry + 32.0, x + w - 16.0, &summary_chips(&normal));
        ry = cy.max(ry + 86.0) + 10.0;
        if !replacing.is_empty() {
            p.text(x + 16.0, ry - 6.0, w - 32.0, 18.0, &format!("Saving replaces the profile of: {}", replacing.join(", ")), Face::Medium, 11.5, AMBER, LEFT);
            ry += 22.0;
        }
        p.fill(x, ry, w, 1.0, LINE);
        let n = picked.len();
        let save = if n == 1 { "SAVE TO 1 GAME".to_string() } else { format!("SAVE TO {n} GAMES") };
        let sw = p.width(&save, Face::Bold, 12.0) + 30.0;
        if n > 0 {
            p.button(x + w - 16.0 - sw, ry + 12.0, sw, 32.0, &save, true, 12.0, Act::ApplySave);
        } else {
            p.border(x + w - 16.0 - sw, ry + 12.0, sw, 32.0, LINE2);
            p.text(x + w - 16.0 - sw, ry + 12.0, sw, 32.0, &save, Face::Bold, 12.0, FAINT, CENTRE);
        }
        p.button(x + w - 24.0 - sw - 100.0, ry + 12.0, 100.0, 32.0, "CANCEL", false, 12.0, Act::ApplyClose);
    }
    ui.cv = Some(cv);
}



// ---- the Benchmark tab -----------------------------------------------------------------

/// The game shown on the Benchmark tab, and the runs ticked to compare.
static BENCH_GAME: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// The game the Benchmark tab shows right now: its label is the one typed.
static BENCH_SHOWN_KEY: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static BENCH_PICK: std::sync::Mutex<Vec<i64>> = std::sync::Mutex::new(Vec::new());
/// Frames of the runs drawn on the chart, kept so they're read once.
static BENCH_FRAMES: std::sync::Mutex<Vec<(i64, Vec<f32>)>> = std::sync::Mutex::new(Vec::new());
const C_RUN_A: u32 = 0x7DD3FC;
const C_RUN_B: u32 = 0xCE93D8;
/// Up to six runs compared, each in its own colour (the first is the base).
const BENCH_MAX: usize = 6;
const RUN_COLS: [u32; BENCH_MAX] = [C_RUN_A, C_RUN_B, 0xFFB74D, 0x9BE15D, 0xF48FB1, 0xE6EDF3];
/// When a seventh run was ticked (shows "6 runs at most" for a few seconds).
static BENCH_FULL: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// How far each Sensors box is scrolled (in readings), when it has more
/// readings than fit.
static CARD_FIRST: std::sync::Mutex<[usize; 7]> = std::sync::Mutex::new([0; 7]);
/// A card just scrolled down: it goes on until the next reading shows whole,
/// rather than leaving a gap where a tall one doesn't fit.
static REVEAL: std::sync::Mutex<[bool; 7]> = std::sync::Mutex::new([false; 7]);
/// The reading just ticked: its card scrolls so all of it shows.
static KEEP_IN_VIEW: std::sync::Mutex<Option<usize>> = std::sync::Mutex::new(None);

/// One measure in the comparison: name, short name for the bar buttons,
/// its value for a run, decimals, whether higher is better, unit.
struct BMeasure {
    name: &'static str,
    short: &'static str,
    get: fn(&crate::bench::Run) -> f32,
    d: usize,
    up: bool,
    unit: &'static str,
}

const MEASURES: [BMeasure; 14] = [
    BMeasure { name: "Average FPS", short: "AVG FPS", get: |r| r.avg, d: 0, up: true, unit: "" },
    BMeasure { name: "Real FPS", short: "REAL FPS", get: |r| r.real, d: 0, up: true, unit: "" },
    BMeasure { name: "1% low", short: "1% LOW", get: |r| r.low1, d: 0, up: true, unit: "" },
    BMeasure { name: "0.1% low", short: "0.1% LOW", get: |r| r.low01, d: 0, up: true, unit: "" },
    BMeasure { name: "99th pct", short: "99TH PCT", get: |r| r.p99, d: 1, up: false, unit: " ms" },
    BMeasure { name: "Stutters", short: "STUTTERS", get: |r| r.stut, d: 0, up: false, unit: "" },
    BMeasure { name: "Latency", short: "LATENCY", get: |r| r.lat, d: 0, up: false, unit: " ms" },
    BMeasure { name: "GPU bound", short: "GPU BOUND", get: |r| r.bound, d: 0, up: true, unit: "%" },
    BMeasure { name: "GPU power", short: "POWER", get: |r| r.power, d: 0, up: false, unit: " W" },
    BMeasure { name: "GPU temp max", short: "TEMP", get: |r| r.gpu_t, d: 0, up: false, unit: "\u{b0}" },
    BMeasure { name: "FPS per watt", short: "FPS/W", get: |r| r.avg / r.power, d: 2, up: true, unit: "" },
    BMeasure { name: "GPU held back", short: "HELD BACK", get: |r| r.held, d: 0, up: false, unit: "%" },
    BMeasure { name: "Above refresh", short: "ABOVE HZ", get: |r| r.above, d: 0, up: false, unit: "%" },
    BMeasure { name: "Ping", short: "PING", get: |r| r.ping, d: 0, up: false, unit: " ms" },
];

/// Cleaner: a measure shows only if one of the ticked runs has it (older
/// runs, single player games, a card that doesn't say why it slows).
fn has_data(m: &BMeasure, sel: &[&crate::bench::Run]) -> bool {
    sel.iter().any(|r| (m.get)(r).is_finite())
}

impl BMeasure {
    fn fmt(&self, v: f32) -> String {
        if v.is_finite() { format!("{v:.d$}{u}", d = self.d, u = self.unit) } else { "\u{2013}".into() }
    }
    /// GPU bound is neither good nor bad: no "best" for it.
    fn judged(&self) -> bool {
        self.name != "GPU bound"
    }
    /// The best of the values (by index), if there are two or more to judge.
    fn best(&self, vals: &[f32]) -> Option<usize> {
        if !self.judged() || vals.iter().filter(|v| v.is_finite()).count() < 2 {
            return None;
        }
        let mut b: Option<usize> = None;
        for (i, v) in vals.iter().enumerate().filter(|(_, v)| v.is_finite()) {
            b = match b {
                Some(j) if (self.up && *v <= vals[j]) || (!self.up && *v >= vals[j]) => Some(j),
                _ => Some(i),
            };
        }
        // a tie for best is no best
        let bv = vals[b?];
        (vals.iter().filter(|v| (**v - bv).abs() < 1e-4).count() == 1).then_some(b?)
    }
}

/// A run's name in the comparison: its label, else its date.
fn run_name(r: &crate::bench::Run) -> String {
    let when = format!("{} {}", history::short_day(r.start), history::clock(r.start));
    if r.label.is_empty() { when } else { format!("{} \u{b7} {}", r.label, when) }
}

/// Benchmark layout: the compare chart's width (the averages column, 20%
/// narrower than before, takes the rest) and where the runs list starts (it's
/// a fifth of the tab).
const BENCH_CW: f64 = 887.0;
const BENCH_RUNS_Y: f64 = 923.0 - 29.0 - 4.0 * 32.0;
/// The first run shown in the runs list (it scrolls).
static BENCH_RUN_FIRST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// The benchmark chart is open over the whole settings window.
static BENCH_BIG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn tab_bench(p: &mut P, st: &Settings, ed: &Editing) {
    let hit0 = p.hits.len();
    let games = crate::bench::games();
    let np = now_playing();
    let phase = crate::bench::phase();
    let key = BENCH_GAME.lock().unwrap().clone()
        .or_else(|| (!np.exe.is_empty()).then(|| history::key_of(&np.exe)))
        .or_else(|| games.first().map(|g| g.0.clone()));
    let runs = key.as_ref().map(|k| crate::bench::runs(k)).unwrap_or_default();
    let title = runs.last().map(|r| r.title.clone())
        .or_else(|| key.as_ref().and_then(|k| games.iter().find(|g| &g.0 == k).map(|g| g.1.clone())))
        .unwrap_or_else(|| if np.game.is_empty() { "No runs yet".into() } else { np.game.clone() });
    // the games you've benchmarked, on the left
    bench_list(p, &games, key.as_deref(), &np, ed);
    // title
    if let Some(k) = &key {
        p.game_backdrop(348.0, 104.0, 1220.0, 68.0, k);
    }
    p.text(348.0, 112.0, 560.0, 34.0, &title, Face::Bold, 25.0, TEXT, LEFT);
    let sub = format!("{} run{} saved \u{b7} every frame kept \u{b7} Ctrl + Shift + B starts and stops a run", runs.len(), if runs.len() == 1 { "" } else { "s" });
    p.text(348.0, 146.0, 560.0, 18.0, &sub, Face::Medium, 12.5, MUTED, LEFT);
    // start, stop, three runs, the folder
    let mut bx = 1568.0;
    let running = phase != crate::bench::Phase::Idle;
    for (lab, act, on) in [("SAVE PICTURE", Act::BenchImage, false),
                           ("OPEN FOLDER", Act::BenchFolder, false),
                           ("RUN 3 TIMES", Act::BenchStart(3), false),
                           (if running { "STOP" } else { "START RUN" }, if running { Act::BenchStop } else { Act::BenchStart(1) }, true)] {
        let bw = p.width(lab, Face::Semi, 11.5) + 24.0;
        bx -= bw;
        // what can't be done right now is greyed, with the reason on a click
        let no_game = crate::frames::current(0.0).0.is_none();
        p.off = match lab {
            "START RUN" | "RUN 3 TIMES" if !running && no_game => Some("Start a game first: a run records the game drawing frames now".into()),
            "SAVE PICTURE" if runs.is_empty() => Some("No runs for this game yet, so there's nothing to save".into()),
            _ => None,
        };
        p.button(bx, 116.0, bw, 30.0, lab, on, 11.5, act);
        p.off = None;
        if running && lab == "STOP" {
            p.fill(bx, 116.0, bw, 30.0, RED);
            p.text(bx, 116.0, bw, 30.0, "STOP", Face::Bold, 11.5, INK, CENTRE);
        }
        bx -= 6.0;
    }
    let note = crate::bench::note();
    if !note.is_empty() {
        p.text(900.0, 150.0, 668.0, 16.0, &note, Face::Medium, 11.5, 0x7EE787, RIGHT);
    }
    // the run's settings, on one row: how long, and this game's label
    let (sx, sy, sw) = (348.0, 176.0, 1220.0);
    p.fill(sx, sy, sw, 40.0, 0x0B0F14);
    p.border(sx, sy, sw, 40.0, LINE);
    p.text(sx + 14.0, sy + 7.0, 70.0, 26.0, "LENGTH", Face::Semi, 10.5, FAINT, LEFT);
    let mut bx = sx + 80.0;
    for v in crate::bench::LENGTHS {
        let l = if v == 0 { "STOP IT MYSELF".to_string() } else { format!("{v} S") };
        let bw = p.width(&l, Face::Semi, 10.5) + 16.0;
        p.button(bx, sy + 9.0, bw, 22.0, &l, st.bench_len == v, 10.5, Act::BenchLen(v));
        bx += bw + 4.0;
    }
    bx += 24.0;
    p.text(bx, sy + 7.0, 54.0, 26.0, "LABEL", Face::Semi, 10.5, FAINT, LEFT);
    bx += 54.0;
    *BENCH_SHOWN_KEY.lock().unwrap() = key.clone();
    let mine = key.as_ref().and_then(|k| st.bench_labels.get(k)).cloned().unwrap_or_default();
    let typing = matches!(ed, Editing::Label(_));
    let shown = match ed {
        Editing::Label(t) => format!("{t}|"),
        _ => if mine.is_empty() { format!("name this game's settings, e.g. Ultra, DLSS Quality") } else { mine.clone() },
    };
    let note = settings::profile_of(&np.exe).filter(|p| p.bench_len > 0).map(|pf| format!("{}'s profile sets {} s", pf.name, pf.bench_len));
    let note_w = note.as_ref().map_or(0.0, |n| p.width(n, Face::Medium, 11.0) + 20.0);
    let lw = (sx + sw - 12.0 - bx - note_w).max(160.0);
    p.fill(bx, sy + 7.0, lw, 26.0, if typing { 0x121A23 } else { 0x0E1319 });
    p.border(bx, sy + 7.0, lw, 26.0, if typing { lime() } else { LINE2 });
    p.text(bx + 8.0, sy + 7.0, lw - 16.0, 26.0, &shown, Face::Medium, 12.0, if mine.is_empty() && !typing { FAINT } else { TEXT }, LEFT);
    if key.is_some() {
        p.hit(bx, sy + 7.0, lw, 26.0, Act::EditLabel);
    }
    if let Some(n) = note {
        p.text(bx + lw + 10.0, sy + 7.0, note_w, 26.0, &n, Face::Medium, 11.0, FAINT, LEFT);
    }

    // runs: newest first, tick up to six to compare (the first ticked is the base)
    let mut picks = BENCH_PICK.lock().unwrap().clone();
    picks.retain(|t| runs.iter().any(|r| r.start == *t));
    if picks.is_empty() {
        if let Some(r) = runs.last() {
            picks.push(r.start);
        }
    }
    *BENCH_PICK.lock().unwrap() = picks.clone();
    let sel: Vec<&crate::bench::Run> = picks.iter().filter_map(|t| runs.iter().find(|r| r.start == *t)).collect();
    let col = |i: usize| RUN_COLS[i.min(BENCH_MAX - 1)];
    // chart area: frame times, bars or numbers
    let big = BENCH_BIG.load(std::sync::atomic::Ordering::Relaxed);
    let (cx, cy, cw, ch) = if big {
        // the bigger view: over everything below the header, nothing under it clickable
        p.hits.truncate(hit0);
        p.fill(0.0, 101.0, 1600.0, 900.0, BG);
        (32.0, 116.0, 1536.0, 800.0)
    } else {
        // the compare chart: taller (the runs list is a fifth of the tab) and
        // wider (the averages column is 20% narrower)
        (348.0, 232.0, BENCH_CW, BENCH_RUNS_Y - 12.0 - 232.0)
    };
    p.fill(cx, cy, cw, ch, 0x0B0F14);
    p.border(cx, cy, cw, ch, LINE);
    let view = st.bench_view.clamp(0, 2);
    let title = ["FRAME TIMES, MS", "COMPARE AS BARS", "COMPARE AS NUMBERS"][view as usize];
    p.text(cx + 14.0, cy + 8.0, 300.0, 22.0, title, Face::Semi, 10.5, FAINT, LEFT);
    {
        let mut vx = cx + cw - 12.0;
        for (i, l) in ["NUMBERS", "BARS", "FRAME TIMES"].iter().enumerate() {
            let v = 2 - i as i32;
            let bw = p.width(l, Face::Semi, 10.0) + 14.0;
            vx -= bw;
            p.button(vx, cy + 8.0, bw, 22.0, l, view == v, 10.0, Act::BenchView(v));
            vx -= 4.0;
        }
        p.text(vx - 50.0, cy + 8.0, 46.0, 22.0, "VIEW", Face::Semi, 10.0, FAINT, RIGHT);
        let (l, bw) = if big { ("CLOSE (ESC)", 96.0) } else { ("EXPAND", 70.0) };
        p.button(vx - 60.0 - bw, cy + 8.0, bw, 22.0, l, big, 10.0, Act::BenchBig);
    }
    if sel.is_empty() {
        p.text(cx + 20.0, cy + ch / 2.0 - 20.0, cw - 40.0, 40.0, "No runs for this game yet: start one with START RUN or Ctrl + Shift + B while playing.",
               Face::Medium, 13.0, FAINT, CENTRE);
    } else if view == 0 {
        // one line per run; a row of colour keys under the title
        let (gx, gy, gw, gh) = (cx + 44.0, cy + 62.0, cw - 64.0, ch - 96.0);
        let mut lx = cx + 14.0;
        for (i, r) in sel.iter().enumerate() {
            let n = run_name(r);
            let tw = p.width(&n, Face::Semi, 10.5).min(200.0);
            if lx + tw + 22.0 > cx + cw - 10.0 {
                break;
            }
            p.fill(lx, cy + 42.0, 12.0, 3.0, col(i));
            p.text(lx + 16.0, cy + 34.0, tw + 4.0, 18.0, &n, Face::Semi, 10.5, 0xB4BCC6, LEFT);
            lx += tw + 30.0;
        }
        let series: Vec<(u32, Vec<f32>)> = sel.iter().enumerate().map(|(i, r)| {
            let mut cache = BENCH_FRAMES.lock().unwrap();
            let fr = match cache.iter().find(|(t, _)| *t == r.start) {
                Some((_, f)) => f.clone(),
                None => {
                    let f = crate::bench::frames_of(r);
                    cache.push((r.start, f.clone()));
                    if cache.len() > BENCH_MAX + 2 {
                        cache.remove(0);
                    }
                    f
                }
            };
            (col(i), fr)
        }).collect();
        let peak = sel.iter().map(|r| r.p99).filter(|v| v.is_finite()).fold(1.0f32, f32::max);
        let top = chart_top(peak * 1.6);
        for i in 1..=4 {
            let v = top / 4.0 * i as f32;
            let yy = gy + gh - gh * i as f64 / 4.0;
            p.fill_a(gx, yy, gw, 1.0, 0xFFFFFF, 0.07);
            p.text(cx + 4.0, yy - 7.0, 34.0, 14.0, &format!("{v:.0}"), Face::Mono, 9.5, FAINT, RIGHT);
        }
        let longest = sel.iter().map(|r| r.secs).fold(1.0f32, f32::max) as f64;
        // the base drawn last, on top
        for (rgb, fr) in series.iter().rev() {
            if fr.is_empty() {
                continue;
            }
            let px = gw.max(1.0) as usize;
            let mut pts = Vec::with_capacity(px);
            let mut t = 0.0f64;
            let mut bucket = usize::MAX;
            let mut worst = 0.0f32;
            for v in fr {
                t += *v as f64 / 1000.0;
                let b = ((t / longest) * px as f64) as usize;
                if b != bucket && bucket != usize::MAX {
                    pts.push((gx + bucket as f64, gy + gh - (worst.min(top) / top) as f64 * gh));
                    worst = 0.0;
                }
                bucket = b;
                worst = worst.max(*v);
            }
            p.line(&pts, if sel.len() > 3 { 1.1 } else { 1.4 }, *rgb, 0.9);
        }
        for k in 0..=4 {
            let s = longest * k as f64 / 4.0;
            p.text(gx + gw * k as f64 / 4.0 - 30.0, gy + gh + 8.0, 60.0, 14.0, &format!("{s:.0} s"), Face::Mono, 9.5, FAINT, CENTRE);
        }
    } else if view == 1 {
        // bars: the FPS group (each run's average, 1% low and 0.1% low side by
        // side), or one measure at a time
        let group = st.bench_metric < 0;
        let mi = (st.bench_metric.clamp(0, MEASURES.len() as i32 - 1)) as usize;
        let m = &MEASURES[mi];
        let mut bx = cx + 14.0;
        let gw = p.width("FPS GROUP", Face::Semi, 9.5) + 12.0;
        p.button(bx, cy + 38.0, gw, 20.0, "FPS GROUP", group, 9.5, Act::BenchMetric(-1));
        bx += gw + 9.0;
        for (i, mm) in MEASURES.iter().enumerate() {
            if i != mi && !has_data(mm, &sel) {
                continue;
            }
            let bw = p.width(mm.short, Face::Semi, 9.5) + 12.0;
            p.button(bx, cy + 38.0, bw, 20.0, mm.short, !group && i == mi, 9.5, Act::BenchMetric(i as i32));
            bx += bw + 3.0;
        }
        if group {
            bench_group_bars(p, &sel, cx, cy, cw, ch, &col);
        } else {
        let vals: Vec<f32> = sel.iter().map(|r| (m.get)(r)).collect();
        let best = m.best(&vals);
        let top = vals.iter().filter(|v| v.is_finite()).fold(0.0f32, |a, b| a.max(*b)).max(1e-3) * 1.08;
        let (nx, nw) = (cx + 14.0, 180.0);
        let (bx0, bmax) = (nx + nw + 8.0, cw - nw - 150.0);
        let area_y = cy + 70.0;
        let slot = ((ch - 100.0) / BENCH_MAX as f64).min(40.0);
        for (i, r) in sel.iter().enumerate() {
            let y = area_y + i as f64 * slot;
            let v = vals[i];
            p.text(nx, y, nw, slot, &run_name(r), Face::Medium, 11.5, if i == 0 { TEXT } else { 0xB4BCC6 }, LEFT);
            p.fill_a(bx0, y + slot / 2.0 - 9.0, bmax, 18.0, 0xFFFFFF, 0.04);
            let w = if v.is_finite() { (v / top).clamp(0.0, 1.0) as f64 * bmax } else { 0.0 };
            p.fill(bx0, y + slot / 2.0 - 9.0, w.max(2.0), 18.0, col(i));
            let mut lab = m.fmt(v);
            if i > 0 {
                // this run against the base: + means higher
                if let Some(c) = pct(vals[0], v) {
                    lab = format!("{lab}  {}{c:.0}%", if c > 0.0 { "+" } else { "" });
                }
            }
            p.text(bx0 + w + 8.0, y, 150.0, slot, &lab, Face::Mono, 12.0, col(i), LEFT);
            if best == Some(i) {
                p.text(cx + cw - 60.0, y, 48.0, slot, "BEST", Face::Bold, 9.5, lime(), RIGHT);
            }
            if i == 0 && sel.len() > 1 {
                p.text(nx - 2.0, y + slot - 12.0, 60.0, 12.0, "BASE", Face::Bold, 8.5, FAINT, LEFT);
            }
        }
        let note = format!("{} \u{b7} {} is better{}", m.name, if !m.judged() { "neither" } else if m.up { "higher" } else { "lower" },
                           if sel.len() > 1 { " \u{b7} % against the base run" } else { "" });
        p.text(cx + 14.0, cy + ch - 22.0, cw - 28.0, 16.0, &note, Face::Medium, 10.5, FAINT, LEFT);
        }
    } else {
        // numbers: a column per run, a row per measure, the best marked
        let (lx, lw) = (cx + 14.0, 120.0);
        let colw = ((cw - lw - 28.0) / BENCH_MAX as f64).floor();
        let hy = cy + 36.0;
        for (i, r) in sel.iter().enumerate() {
            let x = lx + lw + i as f64 * colw;
            let n = if i == 0 && sel.len() > 1 { format!("BASE {}", if r.label.is_empty() { history::clock(r.start) } else { r.label.clone() }) }
                    else if r.label.is_empty() { history::clock(r.start) } else { r.label.clone() };
            p.fill(x + 4.0, hy + 20.0, colw - 8.0, 2.0, col(i));
            p.text(x + 4.0, hy, colw - 8.0, 20.0, &n, Face::Semi, 10.5, col(i), LEFT);
        }
        let shown: Vec<&BMeasure> = MEASURES.iter().filter(|m| has_data(m, &sel)).collect();
        let rh = ((ch - 66.0) / shown.len().max(1) as f64).floor().min(40.0);
        for (k, m) in shown.iter().enumerate() {
            let y = hy + 26.0 + k as f64 * rh;
            p.fill(lx, y + rh - 1.0, cw - 28.0, 1.0, LINE3);
            p.text(lx, y, lw, rh, m.name, Face::Medium, 11.0, MUTED, LEFT);
            let vals: Vec<f32> = sel.iter().map(|r| (m.get)(r)).collect();
            let best = m.best(&vals);
            for (i, v) in vals.iter().enumerate() {
                let x = lx + lw + i as f64 * colw;
                if best == Some(i) {
                    p.fill_a(x + 2.0, y + 1.0, colw - 4.0, rh - 3.0, 0x7EE787, 0.10);
                }
                p.text(x + 6.0, y, colw - 10.0, rh, &m.fmt(*v), Face::Mono, 11.5, col(i), LEFT);
                if i > 0 {
                    // this run against the base: + means higher
                    if let Some(c) = pct(vals[0], *v) {
                        let good = (c >= 0.0) == m.up;
                        p.text(x + 4.0, y, colw - 10.0, rh, &format!("{}{c:.0}%", if c > 0.0 { "+" } else { "" }), Face::Mono, 9.0,
                               if c.abs() < 0.5 || !m.judged() { MUTED } else if good { 0x7EE787 } else { AMBER }, RIGHT);
                    }
                }
            }
        }
    }
    if big {
        return;
    }
    // table of runs
    const RUN_ROWS: usize = 4;
    let (tx, ty, tw) = (348.0, BENCH_RUNS_Y, BENCH_CW);
    let th = 29.0 + RUN_ROWS as f64 * 32.0;
    p.fill(tx, ty, tw, th, 0x0B0F14);
    p.border(tx, ty, tw, th, LINE);
    let cols: [(&str, f64, u8); 8] = [("RUN", 40.0, LEFT), ("LABEL", 166.0, LEFT), ("AVG", 400.0, RIGHT), ("1% LOW", 466.0, RIGHT),
        ("0.1%", 524.0, RIGHT), ("MS", 576.0, RIGHT), ("STUTTERS", 680.0, RIGHT), ("", 760.0, RIGHT)];
    for (l, x, al) in cols {
        let (xx, ww) = if al == RIGHT { (tx + x - 100.0, 100.0) } else { (tx + x, 150.0) };
        p.text(xx, ty, ww, 28.0, l, Face::Semi, 10.5, FAINT, al);
    }
    let full = BENCH_FULL.lock().unwrap().map_or(false, |t| t.elapsed().as_secs_f64() < 4.0);
    let hint = if full { "6 runs at most: untick one first".to_string() } else { format!("{} of {} ticked", picks.len(), BENCH_MAX) };
    p.text(tx + 230.0, ty, 150.0, 28.0, &hint, Face::Medium, 10.5, if full { AMBER } else { FAINT }, LEFT);
    p.fill(tx, ty + 28.0, tw, 1.0, LINE);
    // four at a time; the wheel scrolls (ticked runs stay ticked out of view)
    let total = runs.len();
    let first = BENCH_RUN_FIRST.load(std::sync::atomic::Ordering::Relaxed).min(total.saturating_sub(RUN_ROWS));
    BENCH_RUN_FIRST.store(first, std::sync::atomic::Ordering::Relaxed);
    p.wheel(tx, ty + 29.0, tw, RUN_ROWS as f64 * 32.0, Act::BenchRunScroll(1), 32.0);
    p.scrollbar(tx + tw - 6.0, ty + 31.0, RUN_ROWS as f64 * 32.0 - 4.0, first, RUN_ROWS, total);
    for (i, r) in runs.iter().rev().skip(first).take(RUN_ROWS).enumerate() {
        let ry = ty + 29.0 + i as f64 * 32.0;
        let pi = picks.iter().position(|t| *t == r.start);
        let on = pi.is_some();
        if let Some(pi) = pi {
            p.fill(tx + 1.0, ry, tw - 2.0, 32.0, 0x121A23);
            p.fill(tx + 1.0, ry, 3.0, 32.0, col(pi));
        }
        p.hit(tx, ry, tw - 70.0, 32.0, Act::BenchPick(r.start));
        p.tick(tx + 14.0, ry + 8.0, 16.0, on);
        let cells = [
            (format!("{} {}", history::short_day(r.start), history::clock(r.start)), TEXT),
            (r.label.clone(), TEXT),
            (num_or(r.avg, 0), 0x7EE787),
            (num_or(r.low1, 0), AMBER),
            (num_or(r.low01, 0), RED),
            (num_or(r.ms, 1), TEXT),
            (num_or(r.stut, 0), TEXT),
        ];
        for (j, (t, c)) in cells.iter().enumerate() {
            let (_, x, al) = cols[j];
            let (xx, ww) = if al == RIGHT { (tx + x - 100.0, 100.0) } else { (tx + x, if j == 0 { 120.0 } else { 160.0 }) };
            p.text(xx, ry, ww, 32.0, t, if al == RIGHT { Face::Mono } else { Face::Medium }, 12.5, *c, al);
        }
        p.button(tx + tw - 72.0, ry + 6.0, 54.0, 20.0, "DELETE", false, 9.5, Act::BenchDelete(r.start));
        p.fill(tx, ry + 32.0, tw, 1.0, LINE3);
    }
    // right: one run's numbers, or the averages of the ticked runs
    let (vx, vy, vw) = (348.0 + BENCH_CW + 16.0, 232.0, 1568.0 - (348.0 + BENCH_CW + 16.0));
    let vh = BENCH_RUNS_Y + 29.0 + RUN_ROWS as f64 * 32.0 - vy;
    p.fill(vx, vy, vw, vh, 0x0B0F14);
    p.border(vx, vy, vw, vh, LINE);
    let head = match sel.len() {
        0 => "NO RUN PICKED".to_string(),
        1 => if sel[0].label.is_empty() { run_name(sel[0]).to_uppercase() } else { sel[0].label.to_uppercase() },
        n => format!("AVERAGE OF {n} RUNS"),
    };
    p.text(vx + 16.0, vy + 12.0, vw - 32.0, 16.0, &head, Face::Semi, 10.5, FAINT, LEFT);
    if !sel.is_empty() {
        let many = sel.len() > 1;
        let shown: Vec<&BMeasure> = MEASURES.iter().filter(|m| has_data(m, &sel)).collect();
        // rows shrink a little if there are many, so the foot always fits
        let rh = ((vh - 40.0 - 96.0) / shown.len().max(1) as f64).min(40.0).floor();
        for (i, m) in shown.iter().enumerate() {
            let ry = vy + 40.0 + i as f64 * rh;
            p.fill(vx + 16.0, ry + rh - 1.0, vw - 32.0, 1.0, LINE3);
            p.text(vx + 16.0, ry, 130.0, rh, m.name, Face::Medium, 12.5, MUTED, LEFT);
            let vals: Vec<f32> = sel.iter().map(|r| (m.get)(r)).filter(|v| v.is_finite()).collect();
            // each run counts the same
            let avg = if vals.is_empty() { f32::NAN } else { vals.iter().sum::<f32>() / vals.len() as f32 };
            p.text(vx + 140.0, ry, 100.0, rh, &m.fmt(avg), Face::Mono, 14.0, if many { TEXT } else { C_RUN_A }, LEFT);
            let lo = vals.iter().cloned().fold(f32::INFINITY, f32::min);
            let hi = vals.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
            if many && vals.len() > 1 && m.fmt(lo) != m.fmt(hi) {
                p.text(vx + 214.0, ry, vw - 230.0, rh, &format!("low {} \u{b7} high {}", m.fmt(lo), m.fmt(hi)), Face::Mono, 10.0, FAINT, RIGHT);
            }
        }
        // stutters by likely cause, when any were named
        let mut causes = [0u32; 6];
        for r in sel.iter() {
            for (i, c) in r.causes.iter().enumerate() {
                causes[i] += c;
            }
        }
        if causes.iter().any(|c| *c > 0) {
            let short = ["loading", "another app", "VRAM full", "GPU slowing", "CPU limited", "other"];
            let txt = causes.iter().enumerate().filter(|(_, c)| **c > 0).map(|(i, c)| format!("{} {c}", short[i]))
                .collect::<Vec<_>>().join(" \u{b7} ");
            p.text(vx + 16.0, vy + vh - 84.0, vw - 32.0, 20.0, &format!("Stutter causes: {txt}"), Face::Medium, 11.5, 0xB4BCC6, LEFT);
        }
        let foot = if many { "Each run counts the same in these averages." }
                   else { "Tick up to 6 runs to compare them and see their averages." };
        p.text(vx + 16.0, vy + vh - 58.0, vw - 32.0, 30.0, foot, Face::Medium, 11.5, FAINT, LEFT);
        let mut drivers: Vec<&str> = sel.iter().map(|r| r.driver.as_str()).filter(|d| !d.is_empty()).collect();
        drivers.dedup();
        drivers.sort();
        drivers.dedup();
        let dl = match drivers.len() {
            0 => "Driver \u{2013}".to_string(),
            1 => format!("Driver {}", drivers[0]),
            _ => format!("Drivers differ: {}", drivers.join(", ")),
        };
        p.text(vx + 16.0, vy + vh - 26.0, vw - 32.0, 18.0, &dl, Face::Medium, 11.5, if drivers.len() > 1 { AMBER } else { FAINT }, LEFT);
    }
}

// ---- game pictures ---------------------------------------------------------------------

/// The letters for a game with no picture: "Gears of War" -> "GW".
fn initials(title: &str) -> String {
    let words: Vec<&str> = title.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
        .filter(|w| !["of", "the", "and", "a"].contains(&w.to_lowercase().as_str())).collect();
    match words.len() {
        0 => "?".into(),
        1 => words[0].chars().take(2).collect::<String>().to_uppercase(),
        _ => words.iter().take(2).filter_map(|w| w.chars().next()).collect::<String>().to_uppercase(),
    }
}

impl P<'_> {
    /// A picture in a box, in the mockup's units.
    fn art(&mut self, x: f64, y: f64, w: f64, h: f64, img: &crate::art::Img, cover: bool, alpha: f32) {
        let (a, b, c, d) = (self.s(x), self.s(y), self.s(x + w) - self.s(x), self.s(y + h) - self.s(y));
        self.cv.picture(a, b, c, d, &img.rgba, img.w, img.h, cover, alpha);
    }

    /// A game's small picture: the kinds asked for in order, else its icon on
    /// a tile, else its initials. Returns whether a picture was drawn.
    fn game_thumb(&mut self, x: f64, y: f64, w: f64, h: f64, key: &str, title: &str, kinds: &[crate::art::Kind]) -> bool {
        use crate::art::Kind;
        let mut want = kinds.to_vec();
        if !want.contains(&Kind::Icon) {
            want.push(Kind::Icon);
        }
        match crate::art::first(key, &want) {
            Some((Kind::Icon, img)) => {
                self.fill(x, y, w, h, 0x161D26);
                let pad = (w.min(h) * 0.16).round();
                self.art(x + pad, y + pad, w - pad * 2.0, h - pad * 2.0, &img, false, 1.0);
                true
            }
            Some((k, img)) => {
                self.fill(x, y, w, h, 0x161D26);
                self.art(x, y, w, h, &img, k != Kind::Logo, 1.0);
                true
            }
            None => {
                self.fill(x, y, w, h, 0x161D26);
                self.border(x, y, w, h, LINE2);
                let t = initials(title);
                self.text(x, y, w, h, &t, Face::Bold, (w.min(h) * 0.36).max(10.0), lime(), CENTRE);
                false
            }
        }
    }

    /// The game's wide picture behind a page's title, fading into the
    /// background on the left so the title stays easy to read.
    fn game_backdrop(&mut self, x: f64, y: f64, w: f64, h: f64, key: &str) {
        use crate::art::Kind;
        let Some((_, img)) = crate::art::first(key, &[Kind::Hero, Kind::Banner]) else { return };
        let (a, b, c, d) = (self.s(x), self.s(y), self.s(x + w) - self.s(x), self.s(y + h) - self.s(y));
        self.cv.picture(a, b, c, d, &img.rgba, img.w, img.h, true, 0.8);
        let solid = self.s(w * 0.22);
        self.cv.fill(a, b, solid, d, BG, 0.92);
        self.cv.fade(a + solid, b, c - solid, d, BG, 0.92, 0.2, false);
        self.cv.fade(a, b + d - self.s(14.0), c, self.s(14.0), BG, 0.0, 0.8, true);
    }
}


/// While a game's profile is on, the tabs whose parts it controls are locked:
/// say so over the tab, with the ways out.
// ---- stutters ----------------------------------------------------------------------------

/// The Alerts tab's stutter warning settings.
fn stutter_card(p: &mut P, st: &Settings, x: f64, y: f64, w: f64) {
    p.fill(x, y, w, 296.0, CARD);
    p.border(x, y, w, 296.0, LINE);
    p.heading(x + 16.0, y + 12.0, "STUTTER WARNING");
    let row = |p: &mut P, i: usize, label: &str, opts: &[(&str, bool, Act)]| {
        let ry = y + 40.0 + i as f64 * 44.0;
        p.text(x + 16.0, ry, 110.0, 30.0, label, Face::Semi, 11.0, FAINT, LEFT);
        let mut bx = x + 126.0;
        for (l, on, a) in opts {
            let bw = p.width(l, Face::Semi, 10.5) + 16.0;
            p.button(bx, ry + 2.0, bw, 26.0, l, *on, 10.5, a.clone());
            bx += bw + 4.0;
        }
    };
    let m = st.stutter_mode;
    row(p, 0, "ON THE OVERLAY", &[("OFF", m == 0, Act::StutMode(0)), ("COUNT ONLY", m == 1, Act::StutMode(1)),
                                   ("COUNT AND FLASH", m == 2, Act::StutMode(2))]);
    let v = st.stutter_sens;
    row(p, 1, "HOW SENSITIVE", &[("GENTLE 3\u{d7}", v == 0, Act::StutSens(0)), ("NORMAL 2\u{d7}", v == 1, Act::StutSens(1)),
                                  ("STRICT 1.5\u{d7}", v == 2, Act::StutSens(2))]);
    let f = st.stutter_flash;
    row(p, 2, "THE FLASH", &[("FRAME SECTION", f == 0, Act::StutFlash(0)), ("WHOLE OVERLAY", f == 1, Act::StutFlash(1)),
                              ("RED DOT", f == 2, Act::StutFlash(2))]);
    row(p, 3, "LIKELY CAUSE", &[("ON", st.stutter_why, Act::StutWhy), ("OFF", !st.stutter_why, Act::StutWhy)]);
    row(p, 4, "SOUND", &[("OFF", !st.stutter_sound, Act::StutSound), ("SOFT CLICK", st.stutter_sound, Act::StutSound)]);
    p.text(x + 16.0, y + 252.0, w - 32.0, 18.0,
           "A stutter: a frame (with FG, a gap) over the chosen \u{d7} average + 10 ms.",
           Face::Medium, 11.0, FAINT, LEFT);
    p.text(x + 16.0, y + 270.0, w - 32.0, 18.0,
           "Likely cause: a note beside the overlay for 4 s, and in History.", Face::Medium, 11.0, FAINT, LEFT);
}

/// History, one session: the card under the chart shows either the session
/// against your average or its stutters with their likely causes.
fn stutter_panel(p: &mut P, s: &history::Sess, x: f64, y: f64, w: f64, h: f64) {
    use crate::clues::{CAUSES, CAUSE_RGB};
    let open = HIST_STUT.load(std::sync::atomic::Ordering::Relaxed);
    let n = s.stutters.len();
    // the switch between the two, top right of the card
    let lab = format!("STUTTERS \u{b7} {n}");
    let bw2 = p.width(&lab, Face::Semi, 10.0) + 18.0;
    let bw1 = p.width("AGAINST YOUR AVERAGE", Face::Semi, 10.0) + 18.0;
    if open {
        p.fill(x, y, w, h, 0x0B0F14);
        p.border(x, y, w, h, LINE);
    }
    p.button(x + w - 12.0 - bw2, y + 6.0, bw2, 22.0, &lab, open, 10.0, Act::HistStutView(true));
    p.button(x + w - 16.0 - bw2 - bw1, y + 6.0, bw1, 22.0, "AGAINST YOUR AVERAGE", !open, 10.0, Act::HistStutView(false));
    if !open {
        return;
    }
    let mut counts = [0usize; 6];
    for z in &s.stutters {
        counts[z.cause as usize % 6] += 1;
    }
    let top = (0..6).max_by_key(|&i| (counts[i], 6 - i)).unwrap_or(5);
    let head = if n == 0 {
        "No stutters with a cause in this session".to_string()
    } else {
        format!("{n} stutter{} \u{b7} most were {}", if n == 1 { "" } else { "s" }, CAUSES[top].to_lowercase())
    };
    p.text(x + 14.0, y + 8.0, w - bw1 - bw2 - 60.0, 20.0, &head, Face::Bold, 14.0, TEXT, LEFT);
    if n == 0 {
        p.text(x + 14.0, y + 40.0, w - 28.0, 20.0, "Causes are recorded from FrameLens 1.26 on, while Stutter warning and Likely cause are on (Alerts tab).",
               Face::Medium, 12.0, MUTED, LEFT);
        return;
    }
    // when they happened
    let start_ms = s.start * 1000;
    let len_ms = ((s.end() - s.start).max(60) * 1000) as f64;
    let (tx, ty, tw) = (x + 14.0, y + 36.0, w - 28.0);
    p.fill(tx, ty + 30.0, tw, 2.0, LINE);
    for z in &s.stutters {
        let f = ((z.t_ms - start_ms) as f64 / len_ms).clamp(0.0, 1.0);
        let bh = (z.ms.min(100.0) as f64 / 100.0 * 26.0).max(4.0);
        p.fill(tx + f * (tw - 3.0), ty + 30.0 - bh, 3.0, bh, CAUSE_RGB[z.cause as usize % 6]);
    }
    // how many of each
    let by = y + 92.0;
    let mx = *counts.iter().max().unwrap_or(&1) as f64;
    for i in 0..6 {
        let ry = by + i as f64 * 22.0;
        p.fill(x + 14.0, ry + 7.0, 8.0, 8.0, CAUSE_RGB[i]);
        p.text(x + 28.0, ry, 190.0, 22.0, CAUSES[i], Face::Medium, 12.0, if counts[i] > 0 { TEXT } else { FAINT }, LEFT);
        p.fill(x + 220.0, ry + 7.0, 120.0, 8.0, LINE3);
        p.fill(x + 220.0, ry + 7.0, 120.0 * counts[i] as f64 / mx.max(1.0), 8.0, CAUSE_RGB[i]);
        p.text(x + 344.0, ry, 30.0, 22.0, &counts[i].to_string(), Face::Mono, 12.0, TEXT, RIGHT);
    }
    // each one, newest first, with a tip
    let fix = HIST_STUT_FIX.load(std::sync::atomic::Ordering::Relaxed);
    let list: Vec<&history::StutterRec> = s.stutters.iter().rev().filter(|z| !fix || (z.cause != 0 && z.cause != 5)).collect();
    let lx = x + 396.0;
    let lw = w - 396.0 - 14.0;
    let fl = "ONLY CAUSES I CAN FIX";
    let fw = p.width(fl, Face::Semi, 10.0) + 18.0;
    p.button(lx + lw - fw, y + 62.0, fw, 22.0, fl, fix, 10.0, Act::HistStutFix);
    p.text(lx, y + 62.0, lw - fw - 10.0, 22.0, &format!("{} shown \u{b7} newest first", list.len()), Face::Semi, 10.5, FAINT, LEFT);
    let rows = 5usize;
    let first = HIST_STUT_FIRST.load(std::sync::atomic::Ordering::Relaxed).min(list.len().saturating_sub(rows));
    HIST_STUT_FIRST.store(first, std::sync::atomic::Ordering::Relaxed);
    for (i, z) in list.iter().skip(first).take(rows).enumerate() {
        let ry = y + 90.0 + i as f64 * 36.0;
        p.fill(lx, ry, lw, 1.0, LINE3);
        let off = ((z.t_ms - start_ms).max(0) / 1000) as i64;
        let when = format!("{}:{:02}:{:02}", off / 3600, off / 60 % 60, off % 60);
        p.text(lx, ry + 2.0, 64.0, 18.0, &when, Face::Mono, 11.5, TEXT, LEFT);
        p.text(lx + 64.0, ry + 2.0, 54.0, 18.0, &format!("{:.0} ms", z.ms), Face::Mono, 11.5, RED, LEFT);
        let c = z.cause as usize % 6;
        let cw = p.width(CAUSES[c], Face::Bold, 12.0);
        p.text(lx + 122.0, ry + 1.0, cw + 4.0, 20.0, CAUSES[c], Face::Bold, 12.0, CAUSE_RGB[c], LEFT);
        p.text(lx + 130.0 + cw, ry + 2.0, lw - 136.0 - cw, 18.0, &z.evidence, Face::Medium, 11.5, MUTED, LEFT);
        let t = crate::clues::tip(z.cause, &z.evidence);
        if !t.is_empty() {
            p.text(lx + 122.0, ry + 18.0, lw - 126.0, 16.0, &format!("Tip: {t}"), Face::Medium, 11.0, FAINT, LEFT);
        }
    }
    p.wheel(lx, y + 90.0, lw, rows as f64 * 36.0, Act::HistStutScroll(1), 36.0);
    p.scrollbar(lx + lw - 4.0, y + 92.0, rows as f64 * 36.0 - 4.0, first, rows, list.len());
}

// ---- the Benchmark tab's game list -------------------------------------------------------

/// Games with runs and their best average, read again every few seconds.
fn bench_games_cached(games: &[(String, String, usize, i64)]) -> Vec<(String, String, usize, i64, f32)> {
    static C: std::sync::Mutex<Option<(std::time::Instant, Vec<(String, String, usize, i64, f32)>)>> = std::sync::Mutex::new(None);
    let mut c = C.lock().unwrap();
    if let Some((at, v)) = c.as_ref() {
        if at.elapsed() < std::time::Duration::from_secs(3) && v.len() == games.len() {
            return v.clone();
        }
    }
    let v: Vec<_> = games.iter().map(|(k, t, n, l)| {
        let best = crate::bench::runs(k).iter().map(|r| r.avg).filter(|a| a.is_finite()).fold(f32::NAN, f32::max);
        (k.clone(), t.clone(), *n, *l, best)
    }).collect();
    *c = Some((std::time::Instant::now(), v.clone()));
    v
}

fn bench_list(p: &mut P, games: &[(String, String, usize, i64)], key: Option<&str>, np: &Now, ed: &Editing) {
    let (x, y, w, h) = (32.0, 116.0, 300.0, 804.0);
    p.fill(x, y, w, h, 0x0B0F14);
    p.border(x, y, w, h, LINE);
    p.text(x + 14.0, y + 10.0, 260.0, 16.0, &format!("BENCHMARKED GAMES \u{b7} {}", games.len()), Face::Semi, 10.5, FAINT, LEFT);
    // search
    let typing = matches!(ed, Editing::BenchSearch(_));
    let q = match ed { Editing::BenchSearch(t) => t.clone(), _ => BENCH_SEARCH.lock().unwrap().clone() };
    p.fill(x + 12.0, y + 34.0, w - 24.0, 26.0, if typing { 0x121A23 } else { 0x0E1319 });
    p.border(x + 12.0, y + 34.0, w - 24.0, 26.0, if typing { lime() } else { LINE2 });
    let shown = if typing { format!("{q}|") } else if q.is_empty() { "search games".into() } else { q.clone() };
    p.text(x + 20.0, y + 34.0, w - 40.0, 26.0, &shown, Face::Medium, 12.0, if q.is_empty() && !typing { FAINT } else { TEXT }, LEFT);
    p.hit(x + 12.0, y + 34.0, w - 24.0, 26.0, Act::EditBenchSearch);
    let ql = q.to_lowercase();
    let all = bench_games_cached(games);
    let list: Vec<&(String, String, usize, i64, f32)> = all.iter().filter(|g| ql.is_empty() || g.1.to_lowercase().contains(&ql)).collect();
    let row_h = 70.0;
    let top = y + 70.0;
    let rows = ((h - 70.0 - 62.0) / row_h).floor() as usize;
    let first = BENCH_LIST_FIRST.load(std::sync::atomic::Ordering::Relaxed).min(list.len().saturating_sub(rows));
    BENCH_LIST_FIRST.store(first, std::sync::atomic::Ordering::Relaxed);
    for (i, (k, t, n, last, best)) in list.iter().skip(first).take(rows).map(|g| (&g.0, &g.1, g.2, g.3, g.4)).enumerate() {
        let ry = top + i as f64 * row_h;
        let on = Some(k.as_str()) == key;
        p.fill(x + 1.0, ry, w - 2.0, 1.0, LINE3);
        if on {
            p.fill(x + 1.0, ry + 1.0, w - 2.0, row_h - 1.0, 0x121A23);
            p.fill(x + 1.0, ry + 1.0, 3.0, row_h - 1.0, lime());
        }
        p.game_thumb(x + 14.0, ry + 8.0, 36.0, 54.0, k, t, &[crate::art::Kind::Cover]);
        p.text(x + 62.0, ry + 8.0, w - 84.0, 20.0, t, Face::Bold, 14.0, TEXT, LEFT);
        p.text(x + 62.0, ry + 28.0, w - 84.0, 16.0, &format!("{n} run{} \u{b7} last {}", if n == 1 { "" } else { "s" }, {
                   let a = history::ago(last);
                   if a == "Today" || a == "Yesterday" { a.to_lowercase() } else { a }
               }),
               Face::Medium, 11.5, MUTED, LEFT);
        if best.is_finite() {
            let lw = p.width("best avg", Face::Medium, 11.5);
            p.text(x + 62.0, ry + 44.0, lw + 4.0, 16.0, "best avg", Face::Medium, 11.5, FAINT, LEFT);
            p.text(x + 68.0 + lw, ry + 44.0, 60.0, 16.0, &format!("{best:.0}"), Face::Mono, 11.5, 0x7EE787, LEFT);
        }
        p.hit(x, ry, w - 10.0, row_h, Act::BenchGame(k.clone()));
    }
    if list.is_empty() {
        p.text(x + 14.0, top + 10.0, w - 28.0, 40.0, if games.is_empty() { "No runs yet" } else { "No game matches" },
               Face::Medium, 12.5, FAINT, LEFT);
    }
    p.wheel(x, top, w, rows as f64 * row_h, Act::BenchListScroll(1), row_h);
    p.scrollbar(x + w - 7.0, top + 2.0, rows as f64 * row_h - 4.0, first, rows, list.len());
    // the game being played
    p.fill(x, y + h - 62.0, w, 1.0, LINE);
    if np.game.is_empty() {
        p.text(x + 14.0, y + h - 54.0, w - 28.0, 44.0, "Start a game to benchmark it.", Face::Medium, 11.5, FAINT, LEFT);
    } else {
        p.text(x + 14.0, y + h - 54.0, w - 28.0, 18.0, &format!("Playing now: {}", np.game), Face::Semi, 12.0, TEXT, LEFT);
        p.text(x + 14.0, y + h - 34.0, w - 28.0, 18.0, "Its runs open when you come to this tab.", Face::Medium, 11.0, FAINT, LEFT);
        let nk = history::key_of(&np.exe);
        if Some(nk.as_str()) != key {
            p.hit(x, y + h - 62.0, w, 62.0, Act::BenchGame(nk));
        }
    }
}

fn prof_mark(name: &str) {
    thread_local! { static T: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) }; }
    if std::env::var("FLFPS_PROFILE").is_err() { return; }
    T.with(|t| {
        if let Some(p) = t.get() { crate::log(&format!("  {name}: {:.1} ms since last mark", p.elapsed().as_secs_f64() * 1000.0)); }
        t.set(Some(std::time::Instant::now()));
    });
}

// ---- App settings (1.74) ------------------------------------------------------------
//
// The column the ⋯ button opens: the overlay's master switch, what it does
// while you play (quiet mode) and on the desktop (desktop mode), and the
// app-wide bits that used to sit on the Place and Sources tabs.

// by the setting's number (3 came later, so it's shown third: see GAME_ORDER)
const GAME_MODES: [&str; 4] = ["FULL OVERLAY", "SMALL FPS ONLY", "NOTHING UNTIL A PROBLEM", "SMALL FPS AND UTIL"];
const GAME_TAGS: [&str; 4] = ["FULL", "SMALL FPS", "QUIET", "FPS + UTIL"];
const GAME_ORDER: [i32; 4] = [0, 1, 3, 2];
const DESK_MODES: [&str; 3] = ["FULL OVERLAY", "SENSORS STRIP", "HIDDEN"];
const DESK_TAGS: [&str; 3] = ["FULL", "STRIP", "HIDDEN"];

fn tab_app(p: &mut P, st: &Settings, ed: &Editing) {
    // page 6 (Numbers) moved to the Look tab
    let page = match APP_PAGE.load(std::sync::atomic::Ordering::Relaxed) { 6 => 0, n => n };
    // the column
    let (cx, cy, cw) = (32.0, 116.0, 250.0);
    p.fill(cx, cy, cw, 800.0, CARD);
    p.border(cx, cy, cw, 800.0, LINE);
    let gm = st.game_mode.clamp(0, 3) as usize;
    let dm = st.desk_mode.clamp(0, 2) as usize;
    // the tags: 0 grey, 1 lit, 2 amber (something needs a look)
    let alerts_on = st.limits.iter().filter(|l| l.on).count();
    let srcs = source_cards();
    let src_list: Vec<_> = srcs.iter().take(8).collect();
    let running = src_list.iter().filter(|c| c.4 != 1).count();
    let pm_down = srcs.first().map_or(false, |c| c.4 == 1);
    let items: [(u8, &str, bool, Option<(String, u8)>); 10] = [
        (0, "Overlay", false, Some(((if st.overlay { "ON" } else { "OFF" }).into(), st.overlay as u8))),
        (1, "While gaming", true, Some((GAME_TAGS[gm].into(), (st.overlay && gm != 0) as u8))),
        (2, "On the desktop", true, Some((DESK_TAGS[dm].into(), (st.overlay && dm != 0) as u8))),
        (7, "Alerts", true, Some((format!("{alerts_on} ON"), (alerts_on > 0) as u8))),
        (8, "Sources", false, Some((format!("{running} OF {}", src_list.len()), if pm_down { 2 } else { 1 }))),
        (9, "Game detection", false, None),
        (10, "Game info", false, Some(((if st.read_settings { "BETA" } else { "OFF" }).into(), st.read_settings as u8))),
        (3, "Hotkeys", false, None),
        (4, "Backup and restore", false, None),
        (5, "About FrameLens", false, None),
    ];
    let mut y = cy + 16.0;
    p.heading(cx + 16.0, y, "OVERLAY");
    y += 24.0;
    for (n, (id, name, sub, tag)) in items.iter().enumerate() {
        if n == 4 {
            y += 8.0;
            p.fill(cx + 12.0, y, cw - 24.0, 1.0, LINE);
            y += 14.0;
            p.heading(cx + 16.0, y, "APP");
            y += 24.0;
        }
        let on = *id == page;
        let dim = !st.overlay && (*id == 1 || *id == 2 || *id == 7);
        if on {
            p.fill(cx + 8.0, y, cw - 16.0, 40.0, 0x16202B);
            p.fill(cx + 8.0, y, 3.0, 40.0, lime());
        }
        let ix = cx + 22.0 + if *sub { 16.0 } else { 0.0 };
        // the name runs up to its tag, or the column's edge when it has none
        let right = match tag { Some((t, _)) => cx + cw - 20.0 - (p.width(t, Face::Bold, 10.0) + 12.0) - 8.0, None => cx + cw - 16.0 };
        p.text(ix, y, right - ix, 40.0, name, Face::Semi, 14.0, if dim { FAINT } else if on { TEXT } else { 0xC9D1D9 }, LEFT);
        if let Some((t, lit)) = tag {
            let tw = p.width(t, Face::Bold, 10.0) + 12.0;
            let tx = cx + cw - 20.0 - tw;
            if *lit == 2 {
                p.fill(tx, y + 11.0, tw, 18.0, AMBER);
                p.text(tx, y + 11.0, tw, 18.0, t, Face::Bold, 10.0, ink(), CENTRE);
            } else if *lit == 1 {
                p.fill(tx, y + 11.0, tw, 18.0, lime());
                p.text(tx, y + 11.0, tw, 18.0, t, Face::Bold, 10.0, ink(), CENTRE);
            } else {
                p.fill(tx, y + 11.0, tw, 18.0, LINE2);
                p.text(tx, y + 11.0, tw, 18.0, t, Face::Bold, 10.0, MUTED, CENTRE);
            }
        }
        p.hit(cx + 8.0, y, cw - 16.0, 40.0, Act::AppPage(*id));
        y += 42.0;
    }
    // the page beside it
    let (x, w) = (cx + cw + 24.0, 1568.0 - (cx + cw + 24.0));
    let (title, desc) = match page {
        0 => ("Overlay", "The master switch. When it's off, nothing shows in games or on the desktop."),
        1 => ("While gaming", "Quiet mode: keep the overlay out of the way while you play, and only speak up when something goes wrong."),
        2 => ("On the desktop", "Desktop mode: what shows when no game is running, before your first game and after one closes."),
        7 => ("Alerts", "Warnings when a reading passes a limit, even for readings that aren't on your overlay. Click a limit to change it. \"auto\" limits suit this PC's CPU and graphics card; clear one to go back to auto."),
        8 => ("Sources", "Where FrameLens gets its readings. It sorts this out by itself; change things here only if a reading is missing or wrong."),
        9 => ("Game detection", "Which apps count as the game. A browser or Discord in front of the game keeps the game."),
        3 => ("Hotkeys", "Every key in one place. Click a key, then press the new one (Backspace clears it, Esc keeps it)."),
        4 => ("Backup and restore", "Your settings and game profiles in one file."),
        10 => ("Game info", "What FrameLens reads to tell you about your games. All read only: nothing is changed, and nothing is sent except where a card says so."),
        _ => ("About FrameLens", ""),
    };
    p.text(x, 116.0, w, 32.0, title, Face::Bold, 24.0, TEXT, LEFT);
    p.text(x, 150.0, w, 20.0, desc, Face::Medium, 13.0, MUTED, LEFT);
    let mut y = 186.0;
    if !st.overlay && (page == 1 || page == 2) {
        p.fill(x, y, w, 40.0, 0x2A2210);
        p.border(x, y, w, 40.0, 0x5A4614);
        p.text(x + 14.0, y, w - 28.0, 40.0, "The overlay is switched off, so this has no effect until you switch it back on (Overlay, or the show / hide key).",
               Face::Medium, 12.5, 0xFFD27A, LEFT);
        y += 52.0;
    }
    let card = |p: &mut P, y: f64, h: f64| {
        p.fill(x, y, w, h, CARD);
        p.border(x, y, w, h, LINE);
    };
    let tick_row = |p: &mut P, y: f64, on: bool, label: &str, sub: &str, act: Act, dim: bool| {
        p.tick(x + 16.0, y + 3.0, 16.0, on);
        p.text(x + 44.0, y - 4.0, w - 60.0, 24.0, label, Face::Semi, 14.0, if dim { FAINT } else { TEXT }, LEFT);
        if !sub.is_empty() {
            p.text(x + 44.0, y + 18.0, w - 60.0, 18.0, sub, Face::Medium, 11.5, FAINT, LEFT);
        }
        p.hit(x + 10.0, y - 6.0, 520.0, if sub.is_empty() { 30.0 } else { 46.0 }, act);
    };
    let key_box = |p: &mut P, y: f64, label: &str, key: (u32, u32), editing: bool, act: Act, sub: &str| {
        card(p, y, if sub.is_empty() { 58.0 } else { 78.0 });
        p.text(x + 16.0, y + 12.0, 500.0, 34.0, label, Face::Semi, 14.0, TEXT, LEFT);
        if !sub.is_empty() {
            p.text(x + 16.0, y + 44.0, w - 280.0, 20.0, sub, Face::Medium, 11.5, FAINT, LEFT);
        }
        let hk = if editing { "press keys\u{2026}".to_string() } else { hotkey_text(key) };
        // beside the box: why a key was refused, or that another app holds it
        let which = if matches!(act, Act::EditPeek) { 1 } else { 0 };
        let note = HK_NOTE.lock().unwrap().clone();
        if editing && !note.is_empty() {
            p.text(x + w - 736.0, y + 14.0, 488.0, 30.0, &note, Face::Semi, 12.0, 0xFFB74D, RIGHT);
        } else if !editing && key.1 != 0 && key.0 == 0 && !(0x70..=0x87).contains(&key.1) {
            p.text(x + w - 736.0, y + 14.0, 488.0, 30.0, "Off: needs Ctrl, Shift or Alt. Click to pick a new key", Face::Semi, 12.0, 0xFFB74D, RIGHT);
        } else if !editing && HK_TAKEN[which].load(std::sync::atomic::Ordering::Relaxed) {
            p.text(x + w - 736.0, y + 14.0, 488.0, 30.0, "Taken by another app: pick another key", Face::Semi, 12.0, 0xFF6B6B, RIGHT);
        }
        p.fill(x + w - 236.0, y + 14.0, 220.0, 30.0, BG);
        p.border(x + w - 236.0, y + 14.0, 220.0, 30.0, if editing { lime() } else { LINE2 });
        p.text(x + w - 226.0, y + 14.0, 200.0, 30.0, &hk, Face::Mono, 13.0, lime(), LEFT);
        p.hit(x + w - 236.0, y + 14.0, 220.0, 30.0, act);
    };
    let choices = |p: &mut P, y: f64, names: &[&str], cur: usize, act: fn(i32) -> Act| {
        let n = names.len() as f64;
        let bw = (w - 32.0 - 8.0 * (n - 1.0)) / n;
        for (i, nm) in names.iter().enumerate() {
            p.button(x + 16.0 + i as f64 * (bw + 8.0), y, bw, 36.0, nm, i == cur, 12.5, act(i as i32));
        }
    };
    match page {
        0 => {
            card(p, y, 64.0);
            // a switch
            let (sx, sy) = (x + 16.0, y + 20.0);
            let k = p.k;
            p.cv.round_rect(p.s(sx), p.s(sy), p.s(46.0), p.s(24.0), (12.0 * k) as f32, if st.overlay { lime() } else { LINE2 }, 1.0);
            let kx = if st.overlay { sx + 25.0 } else { sx + 3.0 };
            p.cv.round_rect(p.s(kx), p.s(sy + 3.0), p.s(18.0), p.s(18.0), (9.0 * k) as f32, if st.overlay { ink() } else { TEXT }, 1.0);
            p.text(x + 76.0, y, 400.0, 64.0, "Overlay on", Face::Bold, 16.0, TEXT, LEFT);
            p.hit(x + 10.0, y + 10.0, 300.0, 44.0, Act::Overlay);
            // the key lives on the Hotkeys page; here it's just named, with a way there
            let link = "CHANGE IN HOTKEYS \u{203a}";
            let lkw = p.width(link, Face::Bold, 11.5) + 8.0;
            p.text(x + w - 16.0 - lkw, y, lkw, 64.0, link, Face::Bold, 11.5, lime(), RIGHT);
            p.hit(x + w - 20.0 - lkw, y + 16.0, lkw + 8.0, 32.0, Act::AppPage(3));
            let kt = format!("Show / hide with {}", hotkey_text(st.hotkey));
            p.text(x + 330.0, y, w - 360.0 - lkw, 64.0, &kt, Face::Semi, 12.5, MUTED, RIGHT);
            y += 76.0;
            card(p, y, 96.0);
            p.heading(x + 16.0, y + 12.0, "RIGHT NOW");
            if st.overlay {
                let summ = if st.desk_summary { ", with a summary after each game" } else { "" };
                p.text(x + 16.0, y + 36.0, w - 32.0, 22.0, &format!("In a game: {}", GAME_MODES[gm].to_lowercase()), Face::Semi, 13.5, TEXT, LEFT);
                p.text(x + 16.0, y + 60.0, w - 32.0, 22.0, &format!("On the desktop: {}{summ}", DESK_MODES[dm].to_lowercase()), Face::Semi, 13.5, TEXT, LEFT);
            } else {
                p.text(x + 16.0, y + 36.0, w - 32.0, 22.0, "Nothing shows anywhere.", Face::Semi, 13.5, TEXT, LEFT);
            }
            y += 108.0;
            // your screen: refresh rate, VRR range and the frame cap tip
            let sc = crate::screen::screen();
            card(p, y, 150.0);
            p.heading(x + 16.0, y + 12.0, "YOUR SCREEN");
            let hz_txt = if sc.hz > 0 { format!("{} Hz", sc.hz) } else { "not found".into() };
            p.text(x + 16.0, y + 34.0, 200.0, 28.0, "Refresh rate", Face::Semi, 14.0, TEXT, LEFT);
            p.text(x + 200.0, y + 34.0, 400.0, 28.0, &format!("{hz_txt} \u{b7} from Windows"), Face::Medium, 13.0, MUTED, LEFT);
            p.text(x + 16.0, y + 64.0, 200.0, 28.0, "VRR range", Face::Semi, 14.0, TEXT, LEFT);
            let (lo, hi) = crate::screen::range(st).unwrap_or((48, sc.hz.max(60)));
            let from = if st.vrr_min > 0 { "lowest set by you" } else if sc.vrr.is_some() { "from the monitor" } else { "not reported: assumed" };
            let rng = if sc.hz == 0 && st.vrr_min == 0 { "not found".to_string() } else { format!("{lo} to {hi} Hz \u{b7} {from}") };
            p.text(x + 200.0, y + 64.0, 420.0, 28.0, &rng, Face::Medium, 13.0, MUTED, LEFT);
            // the lowest rate, if the monitor doesn't say (or says wrong)
            let bx = x + w - 266.0;
            p.text(bx - 70.0, y + 64.0, 64.0, 28.0, "LOWEST", Face::Semi, 11.0, FAINT, RIGHT);
            if sc.hz == 0 {
                p.off = Some("Windows didn't give this screen's refresh rate, so there's no range to set".into());
            }
            p.button(bx, y + 64.0, 28.0, 28.0, "<", false, 12.0, Act::VrrMin((lo as i32 - 1).max(1)));
            p.fill(bx + 32.0, y + 64.0, 64.0, 28.0, BG);
            p.border(bx + 32.0, y + 64.0, 64.0, 28.0, LINE2);
            p.text(bx + 32.0, y + 64.0, 64.0, 28.0, &lo.to_string(), Face::Mono, 13.0, lime(), CENTRE);
            p.button(bx + 100.0, y + 64.0, 28.0, 28.0, ">", false, 12.0, Act::VrrMin((lo as i32 + 1).min(hi as i32 - 1)));
            p.button(bx + 136.0, y + 64.0, 114.0, 28.0, "AUTO", st.vrr_min == 0, 11.0, Act::VrrMin(0));
            p.off = None;
            let sub = if sc.hz > 0 { format!("When FPS stays above {} Hz: cap at {} (beside the overlay once a game, and in the summary)", sc.hz, crate::screen::cap(sc.hz)) }
                      else { "When FPS goes above the refresh rate".into() };
            tick_row(p, y + 104.0, st.vrr_tip, "Frame cap tip", &sub, Act::VrrTip, false);
            y += 162.0;
            card(p, y, 70.0);
            let auto_on = st.autostart && crate::autostart::is_on();
            tick_row(p, y + 18.0, auto_on, "Start with Windows",
                     "opens FrameLens in the tray when you sign in, with the overlay on; a shortcut in your Startup folder, nothing in the registry", Act::Autostart(!auto_on), false);
            y += 82.0;
            card(p, y, 70.0);
            tick_row(p, y + 18.0, st.credit_mark, "Show the FrameLens mark on result cards",
                     "benchmark results, the summary after a game and saved benchmark pictures; never on the overlay while you play", Act::CreditMark, false);
            y += 82.0;
            card(p, y, 70.0);
            tick_row(p, y + 18.0, st.dash, "Dashboard",
                     "a big view of your sensors for a second screen, opened from the DASHBOARD button; the overlay keeps running", Act::DashOn, false);
            y += 82.0;
            card(p, y, 70.0);
            tick_row(p, y + 18.0, st.hide_na, "Hide readings with no data",
                     "a reading with nothing to show (no sensor for it, or HWiNFO64 not running) leaves the overlay and dashboard, and comes back as soon as it has data", Act::HideNa, false);
            y += 82.0;
            card(p, y, 84.0);
            p.heading(x + 16.0, y + 12.0, "THIS WINDOW'S SIZE \u{b7} it scrolls when taller than the screen");
            choices(p, y + 36.0, &["SMALL", "NORMAL", "LARGE"], st.win_size.clamp(0, 2) as usize, Act::WinSize);
        }
        1 => {
            card(p, y, 84.0);
            p.heading(x + 16.0, y + 12.0, "WHILE A GAME IS RUNNING");
            {
                // in the order they read: full, small, small with util, nothing
                let names: Vec<&str> = GAME_ORDER.iter().map(|&v| GAME_MODES[v as usize]).collect();
                let n = names.len() as f64;
                let bw = (w - 32.0 - 8.0 * (n - 1.0)) / n;
                for (i, (nm, &v)) in names.iter().zip(GAME_ORDER.iter()).enumerate() {
                    p.button(x + 16.0 + i as f64 * (bw + 8.0), y + 36.0, bw, 36.0, nm, gm as i32 == v, 12.0, Act::GameMode(v));
                }
            }
            y += 96.0;
            let dim = gm == 0;
            card(p, y, 200.0);
            p.heading(x + 16.0, y + 12.0, if dim { "SPEAK UP FOR \u{b7} used with the small FPS views or NOTHING UNTIL A PROBLEM" } else { "SPEAK UP FOR" });
            p.text(x + 16.0, y + 34.0, 120.0, 36.0, "Alerts", Face::Semi, 14.0, if dim { FAINT } else { TEXT }, LEFT);
            if dim {
                p.off = Some("Speak up for only works with the small FPS views or NOTHING UNTIL A PROBLEM: the full overlay shows everything".into());
            }
            let names = ["OFF", "CRITICAL ONLY", "CRITICAL AND LASTING WARNINGS"];
            let mut bx = x + 120.0;
            for (i, nm) in names.iter().enumerate() {
                let bw = p.width(nm, Face::Semi, 12.0) + 34.0;
                p.button(bx, y + 36.0, bw, 32.0, nm, st.quiet_alerts == i as i32, 12.0, Act::QuietAlerts(i as i32));
                bx += bw + 8.0;
            }
            let sub = match st.quiet_alerts {
                0 => "Still checked in the background: peek shows them, and the summary lists them after the game",
                1 => "Only critical alerts show; warnings are still counted for the summary",
                _ => "Critical alerts show straight away; a warning counts once it has lasted 10 seconds (an amber dot with SMALL FPS ONLY)",
            };
            p.text(bx + 8.0, y + 36.0, (x + w - bx - 24.0).max(0.0), 32.0, sub, Face::Medium, 11.0, FAINT, LEFT);
            tick_row(p, y + 92.0, st.quiet_drops, "Big FPS drops and stutters", "when FPS falls well below its usual for a couple of seconds, or a stutter", Act::QuietDrops, dim);
            tick_row(p, y + 142.0, st.quiet_hold, "Hold Windows notifications until the game closes", "warnings wait and come together afterwards; critical ones still show straight away", Act::QuietHold, dim);
            p.off = None;
            y += 212.0;
            key_box(p, y, "Peek at the full overlay (hold)", st.peek_key, *ed == Editing::PeekKey, Act::EditPeek,
                    "Hold it to see everything, let go and it's quiet again. Works on the desktop too.");
            y += 90.0;
            p.text(x, y, w, 20.0, "Benchmarks keep their own rules, so quiet mode never hides figures you're measuring.", Face::Medium, 12.0, FAINT, LEFT);
        }
        2 => {
            card(p, y, 84.0);
            p.heading(x + 16.0, y + 12.0, "WHEN NO GAME IS RUNNING");
            choices(p, y + 36.0, &DESK_MODES, dm, Act::DeskMode);
            y += 96.0;
            let dim = dm != 1;
            card(p, y, 118.0);
            p.heading(x + 16.0, y + 12.0, if dim { "SENSORS STRIP SHOWS \u{b7} used with SENSORS STRIP" } else { "SENSORS STRIP SHOWS" });
            let parts = [(1, "GPU load and temperature"), (2, "CPU load and temperature"), (4, "RAM in use"), (8, "SSD temperature")];
            if dim {
                p.off = Some("These only show with SENSORS STRIP chosen above".into());
            }
            for (i, (b, nm)) in parts.iter().enumerate() {
                let (tx, ty) = (x + 16.0 + (i % 2) as f64 * (w / 2.0), y + 44.0 + (i / 2) as f64 * 34.0);
                p.tick(tx, ty, 16.0, st.strip_parts & b != 0);
                p.text(tx + 28.0, ty - 4.0, w / 2.0 - 60.0, 24.0, nm, Face::Semi, 14.0, if dim { FAINT } else { TEXT }, LEFT);
                p.hit(tx - 6.0, ty - 8.0, 340.0, 32.0, Act::StripPart(*b));
            }
            p.off = None;
            y += 130.0;
            card(p, y, 168.0);
            tick_row(p, y + 20.0, st.desk_summary, "Show a summary when a game closes", "average FPS, 1% low, peak temperatures, stutters and latency of the game that just closed", Act::DeskSummary, false);
            let sd = !st.desk_summary;
            p.text(x + 44.0, y + 70.0, 200.0, 24.0, "Summary shows for", Face::Semi, 13.5, if sd { FAINT } else { TEXT }, LEFT);
            if sd {
                p.off = Some("Tick Show a summary when a game closes first".into());
            }
            p.slider(x + 230.0, y + 80.0, 360.0, st.summary_secs, 15, 180, Slider::Summary);
            p.text(x + 606.0, y + 70.0, 80.0, 24.0, &format!("{} s", st.summary_secs), Face::Mono, 13.0, if sd { FAINT } else { lime() }, LEFT);
            tick_row(p, y + 116.0, st.summary_skip, "Skip it for sessions under 2 minutes", "launchers opening and closing", Act::SummarySkip, sd);
            p.off = None;
            y += 180.0;
            p.text(x, y, w, 20.0, "A game counts as closed once it has quit, not when you just switch away from it.", Face::Medium, 12.0, FAINT, LEFT);
        }
        7 => {
            // how you're warned: four ticks in a row
            card(p, y, 74.0);
            p.heading(x + 16.0, y + 12.0, "HOW YOU'RE WARNED");
            let ways = [("Pop-up on the overlay", st.notify_popup), ("Windows notification", st.notify_windows),
                        ("Number turns amber / red", st.notify_colour), ("Sound", st.notify_sound)];
            let mut wx = x + 16.0;
            for (i, (l, on)) in ways.iter().enumerate() {
                let ww = p.width(l, Face::Semi, 13.0) + 46.0;
                p.border(wx, y + 34.0, ww, 30.0, LINE2);
                p.tick(wx + 10.0, y + 41.0, 16.0, *on);
                p.text(wx + 34.0, y + 34.0, ww - 38.0, 30.0, l, Face::Semi, 13.0, TEXT, LEFT);
                p.hit(wx, y + 34.0, ww, 30.0, Act::Notify(i as u8));
                wx += ww + 8.0;
            }
            y += 86.0;
            // the alerts that are on
            // the 8 that matter most (temperatures first); the rest with SHOW ALL
            const PRIORITY: [&str; 20] = ["gpu_t", "gpu_hot", "cpu_t", "gpu_mem", "ssd_t", "ram_t", "fps", "vram", "pin16", "pin16w",
                                          "fan_slow", "cpu_pwr", "gpu_pwr", "ram", "spike", "lat", "low1", "ssd_free", "anim", "ssd_act"];
            let mut on: Vec<usize> = (0..ALERTS.len()).filter(|&i| st.limits.get(i).map_or(false, |l| l.on)).collect();
            on.sort_by_key(|&i| PRIORITY.iter().position(|k| *k == ALERTS[i].key).unwrap_or(99));
            let total_on = on.len();
            on.truncate(8);
            let all = ALERT_ALL.load(std::sync::atomic::Ordering::Relaxed);
            let th = if on.is_empty() { 40.0 } else { 30.0 + on.len() as f64 * 34.0 };
            card(p, y, th + 40.0);
            p.heading(x + 16.0, y + 12.0, &if total_on > on.len() { format!("ALERTS THAT ARE ON \u{b7} the {} that matter most, of {total_on}", on.len()) }
                                        else { "ALERTS THAT ARE ON".to_string() });
            p.button(x + w - 166.0, y + 8.0, 150.0, 24.0, if all { "HIDE THE REST" } else { "SHOW ALL" }, false, 11.0, Act::AlertAll);
            if on.is_empty() {
                p.text(x + 16.0, y + 38.0, w - 32.0, 30.0, "None yet: + ADD AN ALERT shows every reading you can watch.", Face::Medium, 12.5, FAINT, LEFT);
            } else {
                ALERT_GROUP_NAMES.with(|c| c.set(true));
                alert_rows(p, st, ed, x + 1.0, y + 36.0, w - 2.0, &on);
                ALERT_GROUP_NAMES.with(|c| c.set(false));
            }
            y += th + 52.0;
            // every reading, folded away
            if all {
                y = alert_groups(p, st, ed, x, y, w) + 4.0;
            } else {
                card(p, y, 44.0);
                p.text(x + 16.0, y, 400.0, 44.0, "Every reading and its limits", Face::Semi, 14.0, TEXT, LEFT);
                p.text(x + w - 216.0, y, 200.0, 44.0, &format!("show all {} \u{203a}", ALERTS.len()), Face::Medium, 12.5, MUTED, RIGHT);
                p.hit(x, y, w, 44.0, Act::AlertAll);
                y += 56.0;
            }
            stutter_card(p, st, x, y, w);
        }
        8 => {
            // running now: a dot each, green when working
            let list = source_cards();
            let n = list.len().min(8);
            let rows = (n + 1) / 2;
            let rh = 30.0;
            card(p, y, 44.0 + rows as f64 * rh);
            p.heading(x + 16.0, y + 12.0, "RUNNING NOW");
            let colw = (w - 48.0) / 2.0;
            for (i, (name, state, gives, note, kind)) in list.iter().take(8).enumerate() {
                let (sx, sy) = (x + 16.0 + (i % 2) as f64 * (colw + 16.0), y + 36.0 + (i / 2) as f64 * rh);
                let ok = *kind != 1;
                let d = 9.0;
                p.cv.round_rect(p.s(sx), p.s(sy + rh / 2.0 - d / 2.0), p.s(d), p.s(d), (d * p.k / 2.0) as f32, if ok { 0x7EE787 } else { 0x3A424D }, 1.0);
                p.text(sx + 18.0, sy, colw * 0.32, rh, name, Face::Semi, 13.5, if ok { TEXT } else { MUTED }, LEFT);
                let short = if note.starts_with("Optional") { "optional".to_string() }
                            else if note.contains(".dll") || note.is_empty() { String::new() } else { note.to_lowercase() };
                let right = if ok { gives.clone() }
                            else if short.is_empty() { state.to_lowercase() } else { format!("{} \u{b7} {short}", state.to_lowercase()) };
                // the note gets all the room after the name
                let nw = p.width(name, Face::Semi, 13.5) + 30.0;
                // (a space at the end: the last letter isn't shaved at the edge)
                p.text(sx + nw, sy, colw - nw, rh, &format!("{right} "), Face::Medium, 11.5, FAINT, RIGHT);
            }
            y += 56.0 + rows as f64 * rh;
            // the order: one line of chips, or the arrows while changing it
            if SRC_EDIT.load(std::sync::atomic::Ordering::Relaxed) {
                let oh = source_order_rows(p, st, x, y, w);
                p.button(x + w - 96.0, y + 8.0, 80.0, 24.0, "DONE", true, 11.0, Act::SrcEdit);
                y += oh + 12.0;
            } else {
                card(p, y, 82.0);
                p.heading(x + 16.0, y + 12.0, "SOURCE ORDER \u{b7} each reading comes from the first one that has it");
                p.button(x + w - 96.0, y + 8.0, 80.0, 24.0, "CHANGE", false, 11.0, Act::SrcEdit);
                let mut chx = x + 16.0;
                for (i, o) in st.src_order.iter().enumerate() {
                    let l = src_label(o);
                    let cwid = p.width(l, Face::Semi, 12.5) + 22.0;
                    if i == 0 {
                        p.fill(chx, y + 40.0, cwid, 28.0, lime());
                        p.text(chx, y + 40.0, cwid, 28.0, l, Face::Semi, 12.5, ink(), CENTRE);
                    } else {
                        p.border(chx, y + 40.0, cwid, 28.0, LINE2);
                        p.text(chx, y + 40.0, cwid, 28.0, l, Face::Semi, 12.5, TEXT, CENTRE);
                    }
                    chx += cwid;
                    if i + 1 < st.src_order.len() {
                        p.text(chx, y + 40.0, 22.0, 28.0, "\u{203a}", Face::Semi, 14.0, FAINT, CENTRE);
                        chx += 22.0;
                    }
                }
                y += 94.0;
            }
            // where each reading comes from, folded away
            if SRC_TABLE.load(std::sync::atomic::Ordering::Relaxed) {
                p.text(x, y, 600.0, 24.0, "WHERE EACH READING COMES FROM \u{b7} checked every 10 s", Face::Semi, 11.0, FAINT, LEFT);
                p.button(x + w - 96.0, y, 80.0, 24.0, "HIDE", false, 11.0, Act::SrcTable);
                y += 30.0;
                sources_table(p, st, x, y, w);
                y = p.maxy + 16.0;
            } else {
                card(p, y, 44.0);
                p.text(x + 16.0, y, 400.0, 44.0, "Where each reading comes from", Face::Semi, 14.0, TEXT, LEFT);
                p.text(x + w - 216.0, y, 200.0, 44.0, "show the table \u{203a}", Face::Medium, 12.5, MUTED, RIGHT);
                p.hit(x, y, w, 44.0, Act::SrcTable);
                y += 56.0;
            }
            // safe, and the troubleshooting tools
            card(p, y, 52.0);
            p.cv.round_rect(p.s(x + 16.0), p.s(y + 22.0), p.s(9.0), p.s(9.0), (4.5 * p.k) as f32, 0x7EE787, 1.0);
            p.text(x + 34.0, y, w - 500.0, 52.0, "Safe with anti-cheat: never opens the game or reads its memory, injects nothing, installs no drivers.",
                   Face::Medium, 12.0, 0x7EE787, LEFT);
            p.button(x + w - 386.0, y + 12.0, 200.0, 28.0, "SAVE MY SENSOR LIST", false, 11.0, Act::SensorList);
            p.button(x + w - 176.0, y + 12.0, 160.0, 28.0, "OPEN DEBUG LOG", false, 11.0, Act::OpenLog);
            hw_log_card(p, x, y + 66.0, w);
        }
        9 => {
            let np = now_playing();
            let now = if np.game.is_empty() { "No game in front right now".to_string() } else { format!("In front now: {} \u{b7} {}", np.game, np.exe) };
            p.text(x, y, w, 22.0, &now, Face::Semi, 13.0, if np.game.is_empty() { FAINT } else { 0x7EE787 }, LEFT);
            game_detection_card(p, st, ed, x, y + 32.0, w, 916.0 - (y + 32.0));
        }
        3 => {
            key_box(p, y, "Show / hide overlay", st.hotkey, *ed == Editing::Hotkey, Act::EditHotkey, "");
            y += 70.0;
            key_box(p, y, "Peek at the full overlay (hold)", st.peek_key, *ed == Editing::PeekKey, Act::EditPeek, "");
            y += 70.0;
            card(p, y, 58.0);
            p.text(x + 16.0, y + 12.0, 500.0, 34.0, "Start / stop a benchmark", Face::Semi, 14.0, TEXT, LEFT);
            p.text(x + w - 236.0, y + 14.0, 220.0, 30.0, "Ctrl + Shift + B (fixed)", Face::Mono, 13.0, MUTED, LEFT);
            if HK_TAKEN[2].load(std::sync::atomic::Ordering::Relaxed) {
                p.text(x + w - 736.0, y + 14.0, 488.0, 30.0, "Taken by another app: use START RUN instead", Face::Semi, 12.0, 0xFF6B6B, RIGHT);
            }
        }
        4 => {
            card(p, y, 112.0);
            match crate::polish::note_text() {
                Some(n) => p.text(x + 16.0, y + 14.0, w - 32.0, 20.0, &n, Face::Medium, 12.5, lime(), LEFT),
                None => p.text(x + 16.0, y + 14.0, w - 32.0, 20.0, "Save everything to one file, or restore it on this or another PC.", Face::Medium, 12.5, MUTED, LEFT),
            }
            let acts = vec![("SAVE BACKUP", Act::BackupSave), ("RESTORE", Act::BackupLoad)];
            for (n, (lab, act)) in acts.into_iter().enumerate() {
                p.button(x + 16.0 + n as f64 * 216.0, y + 54.0, 200.0, 36.0, lab, false, 12.5, act);
            }
            let y = y + 124.0;
            card(p, y, 130.0);
            p.heading(x + 16.0, y + 12.0, "GAME HISTORY \u{b7} KEEP MINUTE BY MINUTE DETAIL");
            choices(p, y + 36.0, &["FOREVER", "2 YEARS", "1 YEAR", "6 MONTHS"], st.hist_keep.clamp(0, 3) as usize, Act::HistKeep);
            p.text(x + 16.0, y + 82.0, w - 32.0, 18.0,
                   "Older sessions keep their totals and averages as one line each, so years, months, days and the heatmap stay the same.",
                   Face::Medium, 11.5, MUTED, LEFT);
            p.text(x + 16.0, y + 102.0, w - 32.0, 18.0, "Only a single session's minute graph goes, and it can't be brought back: copy the history folder in %APPDATA%\\FrameLens FPS first if you want it.",
                   Face::Medium, 11.5, FAINT, LEFT);
        }
        10 => {
            let x = x;
            // games' settings files: what's read, and the settings log
            card(p, y, 296.0);
            let head = "GAMES' SETTINGS FILES \u{b7} WHAT FRAMELENS READS";
            p.heading(x + 16.0, y + 12.0, head);
            let hw = p.width(head, Face::Semi, 12.0);
            beta(p, x + 26.0 + hw, y + 12.0);
            p.tick(x + 16.0, y + 42.0, 18.0, st.read_settings);
            p.text(x + 44.0, y + 40.0, 400.0, 22.0, "Read games' settings files", Face::Semi, 13.5, TEXT, LEFT);
            p.hit(x + 12.0, y + 36.0, 300.0, 30.0, Act::ReadSettings);
            // how many games it can read the mode for, so far
            let (rd, fd) = crate::upmode::coverage();
            if fd > 0 && st.read_settings {
                let t = format!("Mode read for {rd} of {fd} game{} found so far", if fd == 1 { "" } else { "s" });
                p.text(x + w - 416.0, y + 38.0, 400.0, 18.0, &t, Face::Medium, 11.5, MUTED, RIGHT);
                p.fill(x + w - 216.0, y + 60.0, 200.0, 5.0, LINE3);
                p.fill(x + w - 216.0, y + 60.0, 200.0 * rd as f64 / fd as f64, 5.0, lime());
            }
            let info = [
                "To show your upscaler mode, frame limit, V-Sync, window mode and quality, FrameLens reads each game's own settings file:",
                "in AppData, Documents\\My Games, Documents or Saved Games, and Unity games' own registry key. Read like Notepad and Registry Editor:",
                "never changed, never sent anywhere. Files kept only in OneDrive's cloud are skipped. Off: no game files are read; the tech chips still show.",
                "A beta: each game saves its settings its own way, so more games are read with each report.",
            ];
            for (i, l) in info.iter().enumerate() {
                p.text(x + 16.0, y + 72.0 + i as f64 * 18.0, w - 32.0, 18.0, l, Face::Medium, 11.5, MUTED, LEFT);
            }
            p.fill(x + 16.0, y + 150.0, w - 32.0, 1.0, LINE3);
            p.tick(x + 16.0, y + 164.0, 18.0, st.set_log);
            p.text(x + 44.0, y + 162.0, 400.0, 22.0, "Keep a settings log", Face::Semi, 13.5, TEXT, LEFT);
            p.hit(x + 12.0, y + 158.0, 260.0, 30.0, Act::SetLog);
            p.text(x + 16.0, y + 190.0, w - 32.0, 18.0,
                   "Notes the upscaler, frame generation and display lines found, beside what the frames showed, in FrameLens's own folder.",
                   Face::Medium, 11.5, MUTED, LEFT);
            p.text(x + 16.0, y + 208.0, w - 32.0, 18.0,
                   "For a game whose mode isn't read: switch its mode once or twice in the game, then REPORT and paste that game's file. Account and install IDs are never written.",
                   Face::Medium, 11.5, MUTED, LEFT);
            let (n, kb) = crate::upmode::log_size();
            let acts = [("OPEN FOLDER", Act::SetLogOpen), ("REPORT A GAME", Act::SetLogReport), ("CLEAR", Act::SetLogClear)];
            for (i, (lab, act)) in acts.into_iter().enumerate() {
                p.button(x + 16.0 + i as f64 * 176.0, y + 244.0, 164.0, 34.0, lab, false, 11.5, act);
            }
            let sz = if n == 0 { "Empty".to_string() } else { format!("{n} game{} \u{b7} {kb} KB", if n == 1 { "" } else { "s" }) };
            p.text(x + w - 236.0, y + 250.0, 220.0, 22.0, &sz, Face::Medium, 11.5, FAINT, RIGHT);
            // NVIDIA Control Panel's V-Sync choice
            let y = y + 308.0;
            card(p, y, 104.0);
            p.heading(x + 16.0, y + 12.0, "V-SYNC \u{b7} NVIDIA CONTROL PANEL");
            p.tick(x + 16.0, y + 42.0, 18.0, st.nv_vsync);
            p.text(x + 44.0, y + 40.0, 600.0, 22.0, "Read NVIDIA Control Panel's V-Sync setting", Face::Semi, 13.5, TEXT, LEFT);
            p.hit(x + 12.0, y + 36.0, 420.0, 30.0, Act::NvVsync);
            p.text(x + 16.0, y + 70.0, w - 32.0, 18.0,
                   "Read only, through NVIDIA's own driver interface, so FrameLens can say when the Control Panel forces V-Sync on or off for a game. Nothing is changed.",
                   Face::Medium, 11.5, MUTED, LEFT);
            // game pictures, and what's looked up online for Epic, Xbox and GOG games
            let y = y + 116.0;
            card(p, y, 236.0);
            p.heading(x + 16.0, y + 12.0, "GAME PICTURES AND REQUIREMENTS");
            p.text(x + 16.0, y + 36.0, 140.0, 30.0, "Game pictures", Face::Semi, 13.5, TEXT, LEFT);
            let mut bx = x + 160.0;
            for (i, l) in ["OFF", "THIS PC", "PC + STEAM ONLINE"].iter().enumerate() {
                let bw = p.width(l, Face::Semi, 10.5) + 22.0;
                p.button(bx, y + 38.0, bw, 26.0, l, st.game_art == i as i32, 10.5, Act::GameArt(i as i32));
                bx += bw + 4.0;
            }
            p.button(x + w - 186.0, y + 38.0, 170.0, 26.0, "FIND PICTURES AGAIN", false, 10.5, Act::ArtAgain);
            p.text(x + 16.0, y + 66.0, w - 32.0, 18.0, "Covers and banners on History, Sensors, Benchmark and Games: from Steam, Xbox games or the game's own icon.",
                   Face::Medium, 11.5, MUTED, LEFT);
            let y = y + 60.0;
            p.tick(x + 16.0, y + 42.0, 18.0, st.online_look);
            p.text(x + 44.0, y + 40.0, 600.0, 22.0, "Look up missing pictures and requirements online", Face::Semi, 13.5, TEXT, LEFT);
            p.hit(x + 12.0, y + 36.0, 420.0, 30.0, Act::OnlineLook);
            p.text(x + 16.0, y + 70.0, w - 32.0, 18.0,
                   "First from the store the game came from (Epic's own catalog copy, GOG, the Microsoft Store), then Steam's store by the game's name.",
                   Face::Medium, 11.5, MUTED, LEFT);
            p.text(x + 16.0, y + 88.0, w - 32.0, 18.0,
                   "Only the game's name or store number is sent. Nothing about you or your PC. Pictures need Game pictures set to PC + STEAM ONLINE above.",
                   Face::Medium, 11.5, MUTED, LEFT);
            p.button(x + 16.0, y + 122.0, 300.0, 34.0, "CLEAR LOOKED UP MATCHES", false, 11.5, Act::OnlineClear);
            let nm = crate::online::count();
            let t = if nm == 0 { "None matched yet".to_string() } else { format!("{nm} game{} matched", if nm == 1 { "" } else { "s" }) };
            p.text(x + w - 236.0, y + 128.0, 220.0, 22.0, &t, Face::Medium, 11.5, FAINT, RIGHT);
        }
        _ => {
            card(p, y, 262.0);
            p.text(x + 16.0, y + 14.0, w - 32.0, 26.0, &format!("{APP} {VERSION}"), Face::Bold, 18.0, TEXT, LEFT);
            // updates: looked for once a day on GitHub, never downloaded by themselves
            p.tick(x + 16.0, y + 216.0, 18.0, st.update_check);
            p.text(x + 44.0, y + 214.0, 420.0, 22.0, "Look for a newer version once a day", Face::Semi, 13.0, TEXT, LEFT);
            p.hit(x + 12.0, y + 210.0, 330.0, 30.0, Act::UpdateCheck);
            match crate::update::newer() {
                Some((v, _)) => {
                    p.text(x + 420.0, y + 214.0, 200.0, 22.0, &format!("{v} is out"), Face::Bold, 13.0, lime(), LEFT);
                    p.button(x + w - 316.0, y + 210.0, 170.0, 30.0, "DOWNLOAD PAGE", true, 11.0, Act::UpdateGet);
                    p.button(x + w - 136.0, y + 210.0, 120.0, 30.0, "LATER", false, 11.0, Act::UpdateLater);
                }
                None => {
                    let t = crate::update::status();
                    p.text(x + 400.0, y + 214.0, w - 580.0, 22.0, &t, Face::Medium, 11.5, FAINT, LEFT);
                    p.button(x + w - 156.0, y + 210.0, 140.0, 30.0, "CHECK NOW", false, 11.0, Act::UpdateNow);
                }
            }
            // a game drawing frames now says so; otherwise PresentMon's own state
            let (fs, _, status) = crate::frames::current(0.0);
            let status = match fs {
                Some(f) => format!("running \u{b7} timing {}", f.exe),
                None if status.is_empty() => "running".to_string(),
                None => status,
            };
            p.text(x + 16.0, y + 48.0, w - 32.0, 20.0, &format!("PresentMon: {status}"), Face::Medium, 12.5, MUTED, LEFT);
            p.text(x + 16.0, y + 76.0, w - 32.0, 20.0, "Frame timing comes from PresentMon (Windows event tracing); sensors from the drivers and Windows.",
                   Face::Medium, 12.5, MUTED, LEFT);
            p.text(x + 16.0, y + 98.0, w - 32.0, 20.0, "FrameLens never opens, injects into or reads the memory of a game. Its settings are read like Notepad, never changed.", Face::Medium, 12.5, MUTED, LEFT);
            p.text(x + 16.0, y + 132.0, w - 32.0, 20.0, "Fonts are under the SIL Open Font License; their licences are in the fonts folder of the source.",
                   Face::Medium, 11.5, FAINT, LEFT);
            p.text(x + 16.0, y + 152.0, w - 32.0, 20.0, "PresentMon is made by Intel and shared under the MIT License; its licence comes with FrameLens.",
                   Face::Medium, 11.5, FAINT, LEFT);
            p.text(x + 16.0, y + 172.0, w - 32.0, 20.0, "FrameLens is open source under the MIT License: github.com/nyessien/FrameLensFPS",
                   Face::Medium, 11.5, FAINT, LEFT);
            // what FrameLens itself uses, live
            let y = y + 276.0;
            card(p, y, 318.0);
            p.text(x + 16.0, y + 12.0, 400.0, 24.0, "What FrameLens uses", Face::Bold, 15.5, TEXT, LEFT);
            p.text(x + w - 316.0, y + 12.0, 300.0, 24.0, "live \u{b7} the last 60 seconds", Face::Medium, 12.0, MUTED, RIGHT);
            let u = crate::selfuse::now().unwrap_or_default();
            let ram = crate::sensors::hardware().lock().unwrap().ram_gb.unwrap_or(0.0);
            let gmax = u.gpu.iter().cloned().fold(0.0f32, f32::max);
            let rows: [(&str, String, &str, String, String, &Vec<f32>, f32, u32); 3] = [
                ("MEMORY", format!("{:.0}", u.mb()), "MB",
                 match u.pm_mb { Some(pm) => format!("FrameLens {:.0} \u{b7} PresentMon {pm:.0}", u.fl_mb), None => format!("FrameLens {:.0} \u{b7} PresentMon off", u.fl_mb) },
                 if ram > 0.0 { format!("Most this session {:.0} MB \u{b7} your PC has {ram:.0} GB, so this is {:.1}%", u.peak_mb, u.mb() / (ram * 1024.0) * 100.0) }
                 else { format!("Most this session {:.0} MB", u.peak_mb) },
                 &u.mem, (u.peak_mb as f32 * 1.25).max(50.0), 0x7DD3FC),
                ("CPU", format!("{:.1}", u.cpu_pct()), "%",
                 match u.pm_cpu { Some(pm) => format!("FrameLens {:.1} \u{b7} PresentMon {pm:.1}", u.fl_cpu), None => format!("FrameLens {:.1}", u.fl_cpu) },
                 format!("Of the whole processor, all {} threads \u{b7} the line's top is {}%",
                         std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
                         if u.cpu.iter().cloned().fold(0.0f32, f32::max) > 2.0 { 10 } else { 2 }),
                 &u.cpu, if u.cpu.iter().cloned().fold(0.0f32, f32::max) > 2.0 { 10.0 } else { 2.0 }, lime()),
                ("GPU", u.gpu_pct().map_or("--".into(), |g| format!("{g:.1}")), "%",
                 match (u.fl_gpu, u.pm_gpu) {
                     (Some(f), Some(pm)) => format!("FrameLens {f:.1} \u{b7} PresentMon {pm:.1}"),
                     (Some(f), None) => format!("FrameLens {f:.1}"),
                     _ => "Windows doesn't say on this PC".into(),
                 },
                 format!("Its busiest GPU engine, as Task Manager shows per app \u{b7} the line's top is {}%", if gmax > 2.0 { 10 } else { 2 }),
                 &u.gpu, if gmax > 2.0 { 10.0 } else { 2.0 }, 0xCE93D8),
            ];
            for (k, (lab, val, unit, split, note, hist, top, rgb)) in rows.iter().enumerate() {
                let ry = y + 44.0 + k as f64 * 82.0;
                p.fill(x + 16.0, ry, w - 32.0, 1.0, LINE3);
                p.text(x + 16.0, ry + 10.0, 160.0, 14.0, lab, Face::Semi, 10.5, FAINT, LEFT);
                let vw = p.width(val, Face::Mono, 26.0);
                p.text(x + 16.0, ry + 24.0, vw + 4.0, 34.0, val, Face::Mono, 26.0, TEXT, LEFT);
                p.text(x + 22.0 + vw, ry + 34.0, 40.0, 20.0, unit, Face::Medium, 12.5, MUTED, LEFT);
                p.text(x + 16.0, ry + 58.0, 260.0, 18.0, split, Face::Medium, 11.5, MUTED, LEFT);
                // the last 60 seconds
                let (gx, gy, gw, gh) = (x + 290.0, ry + 12.0, w - 306.0, 44.0);
                p.fill_a(gx, gy + gh / 2.0, gw, 1.0, 0xFFFFFF, 0.05);
                p.fill_a(gx, gy + gh, gw, 1.0, 0xFFFFFF, 0.1);
                let pts: Vec<(f64, f64)> = hist.iter().enumerate()
                    .map(|(i, v)| (gx + gw - (hist.len() - 1 - i) as f64 * gw / 59.0, gy + gh - (v / top).min(1.0) as f64 * gh)).collect();
                p.line(&pts, 1.8, *rgb, 1.0);
                p.text(gx, ry + 58.0, gw, 18.0, note, Face::Medium, 11.5, FAINT, LEFT);
            }
            let fy = y + 44.0 + 3.0 * 82.0;
            p.fill(x + 16.0, fy, w - 32.0, 1.0, LINE3);
            p.text(x + 16.0, fy + 2.0, w - 200.0, 26.0, "Measured by Windows for FrameLens and PresentMon only. FrameLens never opens the game.",
                   Face::Medium, 11.5, FAINT, LEFT);
            p.button(x + w - 146.0, fy + 4.0, 130.0, 22.0, "COPY FIGURES", false, 10.5, Act::CopyUse);
        }
    }
}

/// The benchmark's FPS group: for each ticked run, its average FPS, 1% low
/// and 0.1% low as three bars side by side in shades of the run's colour.
fn bench_group_bars(p: &mut P, sel: &[&crate::bench::Run], cx: f64, cy: f64, cw: f64, ch: f64, col: &dyn Fn(usize) -> u32) {
    let parts: [(&str, fn(&crate::bench::Run) -> f32, f32); 3] =
        [("AVG", |r| r.avg, 1.0), ("1% LOW", |r| r.low1, 0.68), ("0.1% LOW", |r| r.low01, 0.42)];
    // the key, bottom right: three shades, as each run's bars use them
    let mut kx = cx + cw - 14.0;
    let ky = cy + ch - 24.0;
    for (name, _, a) in parts.iter().rev() {
        let w = p.width(name, Face::Semi, 9.5);
        kx -= w;
        p.text(kx, ky, w + 2.0, 20.0, name, Face::Semi, 9.5, MUTED, LEFT);
        kx -= 16.0;
        p.fill_a(kx, ky + 6.0, 12.0, 8.0, 0xFFFFFF, *a * 0.85);
        kx -= 14.0;
    }
    let top = sel.iter().flat_map(|r| parts.iter().map(move |(_, g, _)| g(r))).filter(|v| v.is_finite())
        .fold(0.0f32, f32::max).max(1e-3) * 1.08;
    let (nx, nw) = (cx + 14.0, 180.0);
    let tagw = 56.0;
    let bx0 = nx + nw + tagw + 8.0;
    let bmax = cx + cw - 150.0 - bx0;
    let area = ch - 100.0;
    let n = sel.len().max(1) as f64;
    // each run: three bars and a gap; bars as thick as the room allows
    // (4 to 18 px, up to 36 px in the bigger view)
    let roomy = ch > 500.0;
    let run_h = (area / n).min(if roomy { 160.0 } else { 76.0 });
    let bar = ((run_h - 16.0) / 3.0).clamp(4.0, if roomy { 36.0 } else { 18.0 });
    let step = bar + 2.0;
    for (i, r) in sel.iter().enumerate() {
        let y0 = cy + 70.0 + i as f64 * run_h;
        p.text(nx, y0, nw, step, &run_name(r), Face::Medium, 11.5, if i == 0 { TEXT } else { 0xB4BCC6 }, LEFT);
        if i == 0 && sel.len() > 1 {
            p.text(nx, y0 + step, 60.0, step.max(12.0), "BASE", Face::Bold, 8.5, FAINT, LEFT);
        }
        for (j, (name, get, a)) in parts.iter().enumerate() {
            let y = y0 + j as f64 * step;
            let v = get(r);
            p.text(bx0 - tagw - 4.0, y, tagw, bar, name, Face::Semi, if roomy { 10.5 } else { 9.0 }, FAINT, RIGHT);
            p.fill_a(bx0, y, bmax, bar, 0xFFFFFF, 0.04);
            let w = if v.is_finite() { (v / top).clamp(0.0, 1.0) as f64 * bmax } else { 0.0 };
            p.fill_a(bx0, y, w.max(2.0), bar, col(i), *a);
            let mut lab = if v.is_finite() { format!("{v:.0}") } else { "--".into() };
            if i > 0 {
                if let Some(c) = pct(get(sel[0]), v) {
                    lab = format!("{lab}  {}{c:.0}%", if c > 0.0 { "+" } else { "" });
                }
            }
            let fpx = if bar >= 26.0 { 15.0 } else if bar >= 12.0 { 12.0 } else { 10.0 };
            p.text(bx0 + w + 8.0, y - 2.0, 150.0, bar + 4.0, &lab, Face::Mono, fpx, col(i), LEFT);
        }
    }
    let note = format!("Each run: average FPS, 1% low and 0.1% low \u{b7} higher is better{}",
                       if sel.len() > 1 { " \u{b7} % against the base run" } else { "" });
    p.text(cx + 14.0, cy + ch - 22.0, (kx - cx - 28.0).max(0.0), 16.0, &note, Face::Medium, 10.5, FAINT, LEFT);
}


// ---- the dashboard: a big view of the sensors for a second screen ----------------
//
// A window of its own, any size and any shape: wide, ultra-wide, 1920 x 720
// or portrait. FPS and the frame time graph lead; every other reading the
// dashboard shows is a big tile. EDIT ticks readings on and off and picks
// their colours. The overlay keeps running alongside.

struct Dash {
    hwnd: HWND,
    cv: Option<Canvas>,
    hits: Vec<(RECT, Act)>,
    k: f64,
    full: Option<(i32, RECT)>, // full screen: the style and place to go back to
    edit: bool,
    dim: bool,
    pick: Option<usize>, // the reading whose colour is being picked
}

thread_local! {
    static DASH: RefCell<Dash> = RefCell::new(Dash { hwnd: null_mut(), cv: None, hits: Vec::new(), k: 1.0, full: None, edit: false, dim: false, pick: None });
}

const DASH_TIMER: usize = 21;
/// Colours a reading can have on the dashboard (0: its own).
const DASH_COLOURS: [u32; 12] = [0xC6F432, 0x7EE787, 0x4FC3F7, 0x81D4FA, 0xB39DDB, 0xCE93D8, 0xF48FB1, 0xFF8A80, 0xFFB74D, 0xFFD54F, 0xFFF59D, 0xE6EDF3];

fn dash_colour(i: usize, st: &settings::Settings) -> u32 {
    match st.dash_col.get(i) {
        Some(&c) if c != 0 => c,
        _ => METRICS[i].colour,
    }
}

/// What's on the dashboard, besides FPS and the frame time graph at its head.
fn dash_items(st: &settings::Settings, edit: bool) -> Vec<usize> {
    (0..METRICS.len()).filter(|&i| {
        let k = METRICS[i].key;
        // while editing every box shows, so one with no data can still be ticked
        !matches!(k, "fps" | "ft" | "limit") && (edit || (st.dash_on.get(i).copied().unwrap_or(false)
            && !(st.hide_na && crate::overlay::no_data(k))))
    }).collect()
}

pub fn dash_open() {
    if !settings::get_normal().dash {
        return;
    }
    let existing = DASH.with(|d| d.borrow().hwnd);
    unsafe {
        if !existing.is_null() {
            ShowWindow(existing, SW_RESTORE);
            SetForegroundWindow(existing);
            return;
        }
        let inst = GetModuleHandleW(null());
        let cls = wide("FrameLensFPSDashboard");
        static REG: std::sync::Once = std::sync::Once::new();
        REG.call_once(|| {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(dash_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: inst,
                hIcon: LoadIconW(inst, 1 as *const u16),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: cls.as_ptr(),
            };
            RegisterClassW(&wc);
        });
        let h = CreateWindowExW(0, cls.as_ptr(), wide(&format!("{APP} dashboard")).as_ptr(), WS_OVERLAPPEDWINDOW,
                                CW_USEDEFAULT, CW_USEDEFAULT, 1280, 760, null_mut(), null_mut(), inst, null());
        let dark: i32 = 1;
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(h, 20, &dark as *const i32 as *const _, 4);
        DASH.with(|d| d.borrow_mut().hwnd = h);
        ShowWindow(h, SW_SHOW);
        SetTimer(h, DASH_TIMER, 100, None);
    }
}

pub fn dash_close() {
    let h = DASH.with(|d| d.borrow().hwnd);
    if !h.is_null() {
        unsafe { DestroyWindow(h) };
    }
}

fn dash_is_open() -> bool {
    DASH.with(|d| !d.borrow().hwnd.is_null())
}

unsafe fn dash_full(h: HWND) {
    DASH.with(|d| {
        let mut d = d.borrow_mut();
        match d.full.take() {
            Some((style, r)) => {
                SetWindowLongW(h, GWL_STYLE, style);
                SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_FRAMECHANGED);
            }
            None => {
                let style = GetWindowLongW(h, GWL_STYLE);
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(h, &mut r);
                d.full = Some((style, r));
                let mon = windows_sys::Win32::Graphics::Gdi::MonitorFromWindow(h, 2);
                let mut mi: windows_sys::Win32::Graphics::Gdi::MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<windows_sys::Win32::Graphics::Gdi::MONITORINFO>() as u32;
                windows_sys::Win32::Graphics::Gdi::GetMonitorInfoW(mon, &mut mi);
                let m = mi.rcMonitor;
                SetWindowLongW(h, GWL_STYLE, (WS_POPUP | WS_VISIBLE) as i32);
                SetWindowPos(h, null_mut(), m.left, m.top, m.right - m.left, m.bottom - m.top, SWP_NOZORDER | SWP_FRAMECHANGED);
            }
        }
    });
}

unsafe extern "system" fn dash_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp == DASH_TIMER => {
            if IsIconic(h) == 0 {
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(h, &mut rc);
            let (w, hh) = (rc.right.max(1), rc.bottom.max(1));
            DASH.with(|d| {
                let Ok(mut d) = d.try_borrow_mut() else { return };
                d.k = (windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h).max(96) as f64 / 96.0).max(0.5);
                let mut cv = match d.cv.take() {
                    Some(c) if c.w == w && c.h == hh => c,
                    _ => Canvas::new(w, hh),
                };
                dash_render(&mut d, &mut cv);
                let bi = cv.bitmap_info();
                SetDIBitsToDevice(dc, 0, 0, cv.w as u32, cv.h as u32, 0, 0, 0, cv.h as u32, cv.px.as_ptr() as *const _, &bi, DIB_RGB_COLORS);
                d.cv = Some(cv);
            });
            EndPaint(h, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_LBUTTONDOWN => {
            let (mx, my) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let act = DASH.with(|d| d.borrow().hits.iter().rev()
                .find(|(r, _)| mx >= r.left && mx < r.right && my >= r.top && my < r.bottom).map(|(_, a)| a.clone()));
            match act {
                Some(Act::DashFull) => dash_full(h),
                Some(a) => {
                    run_act_on(a);
                    redraw();
                }
                None => DASH.with(|d| d.borrow_mut().pick = None),
            }
            InvalidateRect(h, null(), 0);
            0
        }
        WM_KEYDOWN => {
            let vk = wp as u32;
            if vk == VK_F11 as u32 || (vk == VK_ESCAPE as u32 && DASH.with(|d| d.borrow().full.is_some())) {
                dash_full(h);
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_GETMINMAXINFO => {
            let mm = lp as *mut MINMAXINFO;
            (*mm).ptMinTrackSize.x = 480;
            (*mm).ptMinTrackSize.y = 360;
            0
        }
        WM_DESTROY => {
            KillTimer(h, DASH_TIMER);
            DASH.with(|d| {
                let mut d = d.borrow_mut();
                d.hwnd = null_mut();
                d.cv = None;
                d.full = None;
                d.edit = false;
                d.pick = None;
            });
            redraw();
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

/// The figure that fits: the largest size up to `max` at which `t` fits in `w`.
fn fit_px(p: &mut P, t: &str, face: Face, max: f64, w: f64) -> f64 {
    let tw = p.width(t, face, max);
    if tw <= w { max } else { (max * w / tw).max(8.0) }
}

fn dash_render(d: &mut Dash, cv: &mut Canvas) {
    cv.light = ui_light();
    cv.cleartype = true;
    let st = settings::get_normal();
    let k = d.k;
    let (cw, ch) = (cv.w as f64 / k, cv.h as f64 / k);
    cv.clear(0x000000);
    d.hits.clear();
    let edit = d.edit;
    let mut p = P { cv, k, hits: &mut d.hits, maxy: 0.0, off: None };

    // the top line: the game, then the buttons
    let (fs, graph, _) = crate::frames::current(8.0);
    let game = fs.as_ref().map(|f| crate::game_title(f.pid, &f.exe)).unwrap_or_else(|| "Waiting for a game".into());
    p.text(18.0, 10.0, 260.0, 16.0, "FRAMELENS // DASHBOARD", Face::Semi, 11.0, lime(), LEFT);
    let mut bx = cw - 16.0;
    let mut buttons: Vec<(String, bool, Act)> = vec![
        (if d.full.is_some() { "EXIT FULL SCREEN \u{b7} F11".into() } else { "FULL SCREEN \u{b7} F11".into() }, false, Act::DashFull),
        ("DIM".into(), d.dim, Act::DashDim),
        (if edit { "DONE".into() } else { "EDIT".into() }, edit, Act::DashEdit),
    ];
    if cw < 620.0 {
        buttons[0].0 = "F11".into();
    }
    for (l, on, a) in &buttons {
        let bw = p.width(l, Face::Semi, 11.0) + 20.0;
        bx -= bw;
        p.button(bx, 10.0, bw, 26.0, l, *on, 11.0, a.clone());
        bx -= 6.0;
    }
    let gw = (bx - 18.0 - 10.0).max(60.0);
    let gpx = fit_px(&mut p, &game, Face::Bold, 18.0, gw);
    p.text(18.0, 24.0, gw, 22.0, &game, Face::Bold, gpx, TEXT, LEFT);

    // FPS and the frame time graph at the head; the tiles fill the rest
    // a line at the foot while editing, or the OLED note: the boxes stop above it
    let foot = if edit { 30.0 } else if !st.dash_oled_ok { 34.0 } else { 0.0 };
    let (x0, y0, aw, ah) = (16.0, 54.0, cw - 32.0, ch - 70.0 - foot);
    let show_fps = edit || st.dash_on[settings::metric("fps")];
    let show_ft = edit || st.dash_on[settings::metric("ft")];
    let items = dash_items(&st, edit);
    let head = show_fps || show_ft;
    let side = aw / ah >= 1.25; // wide: the head on the left; tall: on top
    let (hx, hy, hw, hh, tx, ty, tw, th) = if !head {
        (0.0, 0.0, 0.0, 0.0, x0, y0, aw, ah)
    } else if items.is_empty() {
        (x0, y0, aw, ah, 0.0, 0.0, 0.0, 0.0)
    } else if side {
        let w = (aw * 0.38).clamp(300.0, 720.0).min(aw * 0.6);
        (x0, y0, w, ah, x0 + w + 12.0, y0, aw - w - 12.0, ah)
    } else {
        let h = (ah * 0.36).clamp(200.0, 460.0).min(ah * 0.6);
        (x0, y0, aw, h, x0, y0 + h + 12.0, aw, ah - h - 12.0)
    };
    if head {
        p.fill(hx, hy, hw, hh, 0x07090C);
        p.border(hx, hy, hw, hh, LINE);
        let fps_i = settings::metric("fps");
        let ft_i = settings::metric("ft");
        // FPS: shown, real and 1% low, as tall as the number needs
        let (shown_fps, real, low) = match &fs {
            Some(f) => (format!("{:.0}", f.fps), f.rendered.map(|r| format!("{r:.0}")), f.low1.map(|l| format!("{l:.0}"))),
            None => ("--".into(), None, None),
        };
        let cap = if show_ft { hh * 0.36 } else { hh * 0.7 };
        let big = fit_px(&mut p, "0000", Face::Mono, cap.min(170.0), hw * 0.55)
            .min(fit_px(&mut p, &shown_fps, Face::Mono, cap.min(170.0), hw * 0.55));
        let fh = if show_fps && show_ft { (big * 1.2 + 44.0).min(hh * 0.55) } else if show_fps { hh } else { 0.0 };
        if show_fps {
            let col = dash_colour(fps_i, &st);
            p.fill(hx, hy, hw, 2.0, col);
            p.text(hx + 16.0, hy + 10.0, hw - 32.0, 16.0, "FPS", Face::Semi, 11.0, FAINT, LEFT);
            p.text(hx + 14.0, hy + 26.0, hw * 0.6, big * 1.15, &shown_fps, Face::Mono, big, col, LEFT);
            let side_px = (big * 0.3).clamp(14.0, 34.0);
            let mut sy = hy + 30.0;
            let low_l = if real.is_some() { "1% low shown" } else { "1% low" };
            for (v, l, c) in [(real, "real", C_REAL), (low, low_l, C_LOW)] {
                if let Some(v) = v {
                    p.text(hx + hw * 0.6, sy, hw * 0.4 - 16.0, side_px * 1.3, &format!("{v} {l}"), Face::Mono, side_px, c, RIGHT);
                    sy += side_px * 1.4;
                }
            }
            if edit {
                dash_tick(&mut p, hx + hw - 34.0, hy + 8.0, st.dash_on[fps_i], fps_i, col);
            }
        }
        // the frame time graph: RTSS when it shows the game, else PresentMon
        if show_ft {
            let (gx, gy, gw2, gh) = (hx + 16.0, hy + fh + 26.0, hw - 32.0, hh - fh - 44.0);
            let col = dash_colour(ft_i, &st);
            let pid = fs.as_ref().map(|f| f.pid).unwrap_or(0);
            let (status, v) = crate::rtss::frame_times(pid, 600);
            let mut pts: Vec<f32> = if matches!(status, crate::rtss::Status::Ok) { v } else {
                graph.as_ref().map(|g| g.shown.iter().map(|x| x.1).collect()).unwrap_or_default()
            };
            if pts.len() > 600 {
                pts.drain(..pts.len() - 600);
            }
            let avg = if pts.is_empty() { f32::NAN } else { pts.iter().sum::<f32>() / pts.len() as f32 };
            p.text(hx + 16.0, gy - 22.0, 200.0, 16.0, "FRAME TIME", Face::Semi, 11.0, FAINT, LEFT);
            if avg.is_finite() {
                let right = if edit { 64.0 } else { 16.0 };
                p.text(hx + hw - 200.0 - right, gy - 26.0, 200.0, 22.0, &format!("{avg:.1} ms"), Face::Mono, 17.0, col, RIGHT);
            }
            let top = (pts.iter().cloned().fold(avg * 2.0, f32::max) * 1.1).max(10.0).min(100.0);
            p.fill_a(gx, gy + gh / 2.0, gw2, 1.0, 0xFFFFFF, 0.06);
            p.fill_a(gx, gy + gh, gw2, 1.0, 0xFFFFFF, 0.12);
            p.text(gx, gy, 60.0, 14.0, &format!("{top:.0} ms"), Face::Medium, 10.0, FAINT, LEFT);
            if pts.len() >= 2 {
                let n = pts.len();
                let line: Vec<(f64, f64)> = pts.iter().enumerate()
                    .map(|(i, v)| (gx + gw2 * i as f64 / (n - 1) as f64, gy + gh - (v.min(top) / top) as f64 * gh)).collect();
                p.line(&line, 1.6, col, 1.0);
            } else {
                p.text(gx, gy, gw2, gh, "No frames yet", Face::Medium, 12.0, FAINT, CENTRE);
            }
            if edit {
                dash_tick(&mut p, hx + hw - 34.0, gy - 26.0 - if show_fps { 0.0 } else { 0.0 }, st.dash_on[ft_i], ft_i, col);
            }
        }
    }

    // the tiles: as many columns as keep them wider than tall
    if !items.is_empty() && tw > 0.0 {
        let n = items.len();
        let gap = 8.0;
        let mut best = (1usize, 0.0f64);
        for cols in 1..=n {
            let rows = (n + cols - 1) / cols;
            let w = (tw - gap * (cols as f64 - 1.0)) / cols as f64;
            let h = (th - gap * (rows as f64 - 1.0)) / rows as f64;
            let score = (w / 1.7).min(h);
            if score > best.1 {
                best = (cols, score);
            }
        }
        let cols = best.0;
        let rows = (n + cols - 1) / cols;
        let w = (tw - gap * (cols as f64 - 1.0)) / cols as f64;
        let h = ((th - gap * (rows as f64 - 1.0)) / rows as f64).min(w * 0.8);
        for (j, &i) in items.iter().enumerate() {
            let (c, r) = (j % cols, j / cols);
            let (x, y) = (tx + c as f64 * (w + gap), ty + r as f64 * (h + gap));
            let m = &METRICS[i];
            let on = st.dash_on[i];
            let col = dash_colour(i, &st);
            let lv = crate::overlay::level_now(m.key);
            let edge = match lv { 2 => RED, 1 => AMBER, _ => LINE };
            p.fill(x, y, w, h, 0x07090C);
            p.border(x, y, w, h, edge);
            if lv > 0 {
                p.border(x + 1.0, y + 1.0, w - 2.0, h - 2.0, edge);
            }
            let lab_px = (h * 0.13).clamp(11.0, 20.0);
            let shown = matches!(m.key, "low1" | "low01") && crate::overlay::FG_NOW.load(std::sync::atomic::Ordering::Relaxed);
            let label = format!("{} \u{b7} {}{}", settings::GROUPS[m.group as usize % 6].to_uppercase(), settings::metric_full(i), if shown { " (shown)" } else { "" });
            let lab_px = fit_px(&mut p, &label, Face::Semi, lab_px, w - if edit { 78.0 } else { 24.0 });
            p.text(x + 12.0, y + 8.0, w - 24.0, lab_px * 1.4, &label, Face::Semi, lab_px, if on || !edit { MUTED } else { 0x3A444F }, LEFT);
            let val = crate::overlay::text_now(m.key);
            let vmax = (h * 0.5).min(120.0);
            let vpx = fit_px(&mut p, &val, Face::Mono, vmax, w - 34.0);
            let vy = y + 8.0 + lab_px * 1.4 + ((h - 8.0 - lab_px * 1.4) - vpx * 1.2) / 2.0;
            p.text(x + 12.0, vy, w - 24.0, vpx * 1.25, &val, Face::Mono, vpx, if on || !edit { col } else { 0x3A444F }, LEFT);
            if lv > 0 {
                let t = if lv == 2 { "CRITICAL" } else { "WARNING" };
                let tw2 = p.width(t, Face::Bold, 10.0) + 12.0;
                p.fill(x + w - tw2 - 8.0, y + h - 22.0, tw2, 16.0, edge);
                p.text(x + w - tw2 - 8.0, y + h - 22.0, tw2, 16.0, t, Face::Bold, 10.0, ink(), CENTRE);
            }
            if edit {
                dash_tick(&mut p, x + w - 34.0, y + 6.0, on, i, col);
            }
        }
    } else if !head {
        p.text(x0, y0, aw, ah, "Nothing ticked: press EDIT to choose what the dashboard shows", Face::Medium, 14.0, MUTED, CENTRE);
    }

    // editing: a line saying how, and the colour picker
    if edit {
        let t = "Tick what the dashboard shows \u{b7} click a colour dot to change a reading's colour";
        p.fill(0.0, ch - 30.0, cw, 30.0, 0x121A0A);
        p.text(16.0, ch - 30.0, cw - 32.0, 30.0, t, Face::Semi, 12.0, lime(), LEFT);
        if let Some(i) = d.pick {
            let (pw, ph) = (12.0 * 30.0 + 110.0, 52.0);
            let (px0, py0) = ((cw - pw) / 2.0, ch - 30.0 - ph - 10.0);
            p.fill(px0 - 3.0, py0 - 3.0, pw + 6.0, ph + 6.0, 0x000000);
            p.fill(px0, py0, pw, ph, 0x0E1319);
            p.border(px0, py0, pw, ph, LINE2);
            p.hit(px0, py0, pw, ph, Act::Nothing);
            p.text(px0 + 12.0, py0, 100.0, 16.0, &settings::metric_full(i), Face::Semi, 10.5, FAINT, LEFT);
            for (k2, &c) in DASH_COLOURS.iter().enumerate() {
                let (sx, sy) = (px0 + 12.0 + k2 as f64 * 30.0, py0 + 20.0);
                p.fill(sx, sy, 24.0, 24.0, c);
                if dash_colour(i, &st) == c {
                    p.border(sx - 3.0, sy - 3.0, 30.0, 30.0, TEXT);
                }
                p.hit(sx, sy, 24.0, 24.0, Act::DashCol(i, c));
            }
            let rx = px0 + 12.0 + 12.0 * 30.0 + 6.0;
            p.button(rx, py0 + 20.0, 80.0, 24.0, "ITS OWN", st.dash_col.get(i).map_or(true, |c| *c == 0), 10.5, Act::DashCol(i, 0));
        }
    } else if !st.dash_oled_ok {
        // once: a word about OLED screens
        let t = "OLED screen? Figures that stay in one place for many hours can burn in. Use DIM, and close the dashboard when you're done.";
        p.fill(0.0, ch - 34.0, cw, 34.0, 0x2A1E05);
        p.text(16.0, ch - 34.0, cw - 140.0, 34.0, t, Face::Semi, 12.0, AMBER, LEFT);
        p.button(cw - 112.0, ch - 30.0, 96.0, 26.0, "GOT IT", false, 11.0, Act::DashOledOk);
    }
    if d.dim {
        // everything but the buttons dimmed
        let (cw2, ch2) = (p.cv.w, p.cv.h);
        p.cv.fill(0, (46.0 * k) as i32, cw2, ch2, 0x000000, 0.5);
    }
}

/// The tick and the colour dot on a dashboard box, while editing.
fn dash_tick(p: &mut P, x: f64, y: f64, on: bool, i: usize, col: u32) {
    p.tick(x + 6.0, y + 4.0, 18.0, on);
    p.hit(x, y, 30.0, 26.0, Act::DashTick(i));
    let (cx, cy) = (x - 22.0, y + 6.0);
    p.fill(cx, cy, 14.0, 14.0, col);
    p.border(cx - 2.0, cy - 2.0, 18.0, 18.0, LINE2);
    p.hit(cx - 6.0, y, 26.0, 26.0, Act::DashPick(i));
}
