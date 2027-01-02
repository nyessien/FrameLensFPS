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
/// The lows' PCTL / AVG switch for a list header (Benchmark, History), its
/// right edge at `right`: the same setting as the LOWS box's buttons.
fn low_switch(p: &mut P, right: f64, y: f64, h: f64) {
    let avg = crate::frames::low_avg();
    let parts = [("PCTL", !avg, Act::LowAvg(false)), ("AVG", avg, Act::LowAvg(true))];
    let ws: Vec<f64> = parts.iter().map(|(l, _, _)| p.width(l, Face::Semi, 9.5) + 12.0).collect();
    let mut x = right - ws.iter().sum::<f64>();
    let (yy, hh) = (y + (h - 16.0) / 2.0, 16.0);
    for ((l, on, a), w) in parts.into_iter().zip(ws) {
        p.fill(x, yy, w, hh, if on { lime() } else { 0x1B222A });
        p.text(x, yy, w, hh, l, Face::Semi, 9.5, if on { ink() } else { FAINT }, CENTRE);
        p.hit(x, yy, w, hh, a);
        x += w;
    }
}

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
const RESET_HOTKEY: i32 = 6;
/// The Game settings keys: next mode, previous mode, next preset, show / hide (7 to 10).
const GS_HOTKEY0: i32 = 7;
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
    EditStock(u8),     // type a stock figure (App settings, Hardware)
    OpenHardware,      // App settings, Hardware
    TuneTag,           // the overlay's OC / UV tag on or off
    LearnStart,        // learn the stock figures while playing
    LearnCancel,
    LearnClear,
    IdleAuto,
    PingOnline,
    Tab(u8),
    Metric(usize),
    FtNumber,
    LatFrom(i32), // latency from AUTO, REFLEX or PRESENTMON
    CbSafe(bool),
    BackupSave,
    BackupLoad,
    TipsShow,                // Reset: bring back the one-time tips
    LookupsClear,            // Reset: forget saved lookups (tags, art, apps)
    SettingsReset,           // Reset: settings to defaults (two clicks)
    SettingsUndo,            // Reset: put the old settings back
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
    CNames(i32),
    FgAdded,
    LatTag,                  // the tag after the latency (REFLEX, XELL, AL2)
    FontFigures,
    LookBig,
    Horizontal(bool),
    Place(i32),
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
    SrcAll,
    HwShow,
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
    FtgOn,
    FtView,
    FtCap(i32),              // the graph's top: 0 fits the frames, else ms
    LowAvg(bool),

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
    HistLevel(u8),     // the chart's span: 0 all time, 1 a year, 2 a week, 3 a month
    HistPick(usize),   // a point on the chart (usize::MAX: close the day's card)
    HistSPage(i32),    // the span before (-1) or after (1)
    Popup(u8),         // open or close a small menu (see POPUP)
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
    HistPage(i32),     // the day card's page of sessions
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
    SetMore,           // read more about it (App settings, Games)
    OnlineYes(String), // a close Steam match is this game
    OnlineNo(String),  // a Steam match isn't this game
    OnlineLook,        // online look up of pictures and requirements on or off
    OnlineClear,       // forget looked up matches and pictures
    ReadSettings,      // reading games' settings files on or off (beta)
    NvVsync,           // reading NVIDIA Control Panel's V-Sync on or off
    UpdateCheck,       // looking for a newer FrameLens on or off
    UpdateGet,         // open the download page for the newer version
    UpdateLater,       // not this version
    ReportGame(String),
    ReportBug,
    OpenFaq,
    GsTick(u8),              // a Game settings box on (or off) the overlay
    GsRes(i32),              // its resolution: output, render or both
    GsMaker(u8),
    GsRt(i32),
    GsAlways,                // tick or untick "Always on in this game"               // a Game settings ray tracing pick (-1 not set)             // the upscaler picked for this game
    GsMode(i32),             // its mode
    GsPreset(i32),           // the preset (-1: not set)
    EditGsCustom,
    EditGsName,
    Layout(u8),              // Place: 0 vertical, 1 horizontal, 2 split
    FineTune,                // Place: show or hide fine tuning
    ResetSecOrder,           // Place: the sections back in their usual order
    PlaceDrag(u8, u8),       // Place: something to drag (see tab_place::PDrag)
    GsShow,
    EditGsKey(u8), // a GitHub issue for a game's settings recipe
    HistPreset(String, i64),
    HistExport,
    HistDelete,
    NumArm(u8),                    // RESET NUMBERS: first click (History or Benchmark)
    NumReset(u8, Option<String>),  // this game's (key) or every game's
    NumUndo(u8),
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
    GamesScan,               // Games tab: read the launchers' lists again now
    GamesGrid(bool),         // Games tab: picture cards or the list
    GamesSort,               // Games tab: next sort (last played, most played, A to Z)
    GamesFilter(i32),        // Games tab: all, played, with a profile
    GamesFeat,               // Games tab: next feature filter
    BenchGame(String),
    BenchStart(u32),
    BenchTimes(u8),    // Start run: once or three times
    BenchRow(i64),     // open or close a run's own menu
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
    /// open or close a reading's list of options on Sensors
    Drop(&'static str),
    /// close the open list (a click anywhere else)
    DropClose,
    /// download, check and put the newer version in place
    UpdateInstall,
    /// start the newer version and close this one
    UpdateRestart,
    /// open a Sensors card that has nothing working on this PC
    ShowUnavail(&'static str),
    /// a group's tick on Sensors: all of its readings on or off
    GroupTick(&'static str),
    ResetFigures,
    SepPanels(bool),         // Look: the vertical panel as one card per section
    LowSpan(u32),            // the Frame card: how far back Average FPS and the lows reach (0 the session)
    EditReset,
    ClearReset,              // back to the whole session after a reset               // Hotkeys: choose the reset figures key            // the Frame card: Average FPS and the lows start again from now
    ResetOrder(&'static str), // Sensors: a card's boxes back in their own order
    TempF(bool),             // temperatures in °F (else °C)
    TourGo(u8),              // the welcome (0), a tour step (1 to 7), or closed (TOUR_OFF)
    TourDontShow,            // the welcome's "Don't show again"
    SetupShow(bool),         // the getting started checklist: show again, or close
    NewsClose,               // What's new: seen
    GameOpen(String),
    EditGamesSearch,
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
    ResetKey,
    Ignore(String),
    Label(String),
    BenchSearch(String),
    HistSearch(String),
    GamesSearch(String),
    IdleW(String),
    Stock(u8, String),
    GsCustom(String),        // the Game settings upscaler's custom %, being typed
    GsName(String),          // the game's own name for its preset, being typed
    GsKey(u8),               // a Game settings key: next mode, previous mode, next preset, show / hide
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
        let p = self.s(readable(px));
        self.cv.text(a, b, c, d, s, face, p, rgb, align);
    }
    fn width(&self, s: &str, face: Face, px: f64) -> f64 {
        draw::measure(s, face, self.s(readable(px))).0 as f64 / self.k
    }
    /// The lines a description wraps to: no wider than PARA_MAX (long lines
    /// are hard to follow), "**...**" marking words to stand out. Each line
    /// is its parts: (text, stands out).
    fn para_lines(&self, w: f64, s: &str, px: f64) -> Vec<Vec<(String, bool)>> {
        let w = w.min(PARA_MAX);
        let mut out: Vec<Vec<(String, bool)>> = Vec::new();
        for hard in s.split('\n') {
            let mut line: Vec<(String, bool)> = Vec::new();
            let mut lw = 0.0;
            let mut bright = false;
            for word in hard.split(' ').filter(|x| !x.is_empty()) {
                // "**" at either end of a word switches standing out
                let mut wd = word.to_string();
                let starts = wd.starts_with("**");
                if starts {
                    wd = wd[2..].to_string();
                    bright = true;
                }
                let ends = wd.ends_with("**") || wd.contains("**");
                let b = bright;
                if ends {
                    wd = wd.replacen("**", "", 1);
                    bright = false;
                }
                let face = Face::Medium;
                let ww = self.width(&wd, face, px);
                let sp = if line.is_empty() { 0.0 } else { self.width(" ", Face::Medium, px) };
                if !line.is_empty() && lw + sp + ww > w {
                    out.push(std::mem::take(&mut line));
                    lw = 0.0;
                } else if !line.is_empty() {
                    lw += sp;
                }
                lw += ww;
                match line.last_mut() {
                    Some((t, lb)) if *lb == b => { t.push(' '); t.push_str(&wd); }
                    Some(_) => line.push((format!(" {wd}"), b)),
                    None => line.push((wd, b)),
                }
            }
            out.push(line);
        }
        out
    }
    /// How tall para() draws.
    fn para_h(&self, w: f64, s: &str, px: f64) -> f64 {
        self.para_lines(w, s, px).len() as f64 * (px * 1.56).round()
    }
    /// A description: wrapped (no wider than PARA_MAX), in rgb, with
    /// "**...**" parts brighter. Returns its height.
    fn para(&mut self, x: f64, y: f64, w: f64, s: &str, px: f64, rgb: u32) -> f64 {
        let lh = (px * 1.56).round();
        let lines = self.para_lines(w, s, px);
        for (i, line) in lines.iter().enumerate() {
            let mut cx = x;
            for (t, b) in line {
                let face = Face::Medium;
                let tw = self.width(t, face, px);
                self.text(cx, y + i as f64 * lh, tw + 4.0, lh, t, face, px, if *b { TEXT } else { rgb }, LEFT);
                cx += tw;
            }
        }
        lines.len() as f64 * lh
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
        (Some(w), Some(c)) => format!("{} \u{b7} limit {:.0}/{:.0}{}", hw.ssd_drive, settings::temp(w), settings::temp(c), settings::deg()),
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
    // testing: FLFPS_NO_GAME=1 shows the card as with no game running
    if crate::testenv("FLFPS_NO_GAME").is_ok() {
        return Now { game: String::new(), exe: String::new() };
    }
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
/// Ticked readings with nothing coming in that HWiNFO64 would give.
fn missing_ticked(st: &Settings) -> usize {
    METRICS.iter().enumerate()
        .filter(|(i, m)| m.group > 0 && st.on[*i] && settings::fan_slot(*i).is_none()
                && crate::overlay::no_data(m.key) && source_of(m.key).contains("HWiNFO"))
        .count()
}

/// The Sources tag: all well, or what needs a look (text, 1 lit / 2 amber).
fn sources_status(st: &Settings) -> (String, u8) {
    let pm_down = source_cards().first().map_or(false, |c| c.4 == 1);
    if pm_down {
        return ("NO FPS".into(), 2);
    }
    match missing_ticked(st) {
        0 => ("ALL OK".into(), 1),
        n => (format!("{n} MISSING"), 2),
    }
}

fn hwinfo_note(p: &mut P, st: &Settings) {
    let n = missing_ticked(st);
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
    // in the Now playing strip, left of the playtime (Sensors runs to the
    // bottom edge)
    let (x1, ny) = (990.0, 170.0);
    p.text(x1 - lw, ny, lw, 18.0, link, Face::Bold, 11.0, AMBER, LEFT);
    p.hit(x1 - lw - 6.0, ny - 4.0, lw + 12.0, 26.0, Act::OpenSources);
    p.text(x1 - lw - 14.0 - tw, ny, tw, 18.0, &t, Face::Medium, 11.0, MUTED, LEFT);
}

fn source_of(key: &str) -> String {
    let fd = crate::sensors::found().lock().unwrap().clone();
    if ["fps", "avg", "ft", "low1", "low01", "gpu_busy", "cpu_busy", "bottleneck", "session", "stutters", "anim"].contains(&key) {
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
static LOGO: &[u8] = include_bytes!("../../assets/logo128.rgba");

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
/// Sources: the tools that aren't running, unfolded.
static SRC_ALL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Sources: the hardware changes list, unfolded.
static HW_SHOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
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
    let mut tabs_at: Vec<(u8, f64, f64)> = Vec::new();
    // the dashboard is the last tab (it opens in its own window)
    if settings::get_normal().dash {
        let l = "DASHBOARD";
        let w = p.width(l, Face::Semi, 13.0) + 30.0;
        x -= w;
        p.button(x, 56.0, w, 34.0, l, dash_is_open(), 13.0, Act::DashOpen);
        x -= 4.0;
    }
    for i in (0..TABS.len()).rev() {
        // Alerts and Sources live in App settings now
        if i == 3 || i == 4 {
            continue;
        }
        let w = p.width(TABS[i], Face::Semi, 13.0) + 30.0;
        x -= w;
        p.button(x, 56.0, w, 34.0, TABS[i], i as u8 == tab, 13.0, Act::Tab(i as u8));
        tabs_at.push((i as u8, x, w));
        x -= 4.0;
    }
    let _ = x;
    *HEAD_TABS.lock().unwrap() = tabs_at;

    // a newer FrameLens is out: a small lime note above the title, one click
    // to update (or to restart once it's in place)
    let note = match crate::update::phase() {
        crate::update::Phase::Ready(v) => Some((format!("FRAMELENS {v} IS READY \u{b7} RESTART"), Act::UpdateRestart)),
        crate::update::Phase::Busy(t) => Some((t.to_uppercase(), Act::Nothing)),
        _ => crate::update::newer().map(|(v, _)| (format!("FRAMELENS {v} IS OUT \u{b7} UPDATE NOW"), Act::UpdateInstall)),
    };
    if let Some((l, a)) = note {
        let w = p.width(&l, Face::Bold, 10.5) + 20.0;
        p.fill(154.0 + 260.0, 24.0, w, 22.0, lime());
        p.text(154.0 + 260.0, 24.0, w, 22.0, &l, Face::Bold, 10.5, 0x07090C, CENTRE);
        p.hit(154.0 + 260.0, 24.0, w, 22.0, a);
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
            // a soft halo that breathes out round the whole button (and its
            // arrow), brightest at the edge, fading over a few pixels
            let beat = (t * std::f64::consts::TAU * 0.7).sin() * 0.5 + 0.5;
            let spread = 5.0 + 7.0 * beat;
            let (bx, by, bw2, bh) = (1568.0 - bw, 16.0, bw, 30.0);
            let rings = 7;
            for i in 0..rings {
                let d = spread * (i as f64 + 1.0) / rings as f64;
                let a = (0.95 - 0.35 * beat) * (1.0 - i as f64 / rings as f64).powf(1.3);
                p.cv.round_frame(((bx - d) * p.k) as i32, ((by - d) * p.k) as i32, ((bw2 + 2.0 * d) * p.k) as i32,
                                 ((bh + 2.0 * d) * p.k) as i32, ((4.0 + d) * p.k) as f32, ((spread / rings as f64 + 0.6) * p.k) as f32,
                                 profile_colour(), a as f32);
            }
            // and a crisp edge on the button itself
            p.cv.round_frame(((bx - 1.0) * p.k) as i32, ((by - 1.0) * p.k) as i32, ((bw2 + 2.0) * p.k) as i32,
                             ((bh + 2.0) * p.k) as i32, (4.0 * p.k) as f32, (2.0 * p.k) as f32, 0xFFFFFF, (0.35 + 0.45 * beat) as f32);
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

/// Small writing a little bigger, everywhere in the window (2.55): the
/// smallest sizes grow most; 12 and up stay as they are.
fn readable(px: f64) -> f64 {
    if px < 10.5 { px + 1.0 } else if px < 12.0 { px + 0.5 } else { px }
}

/// The Look tab's open group of styles (None: the group of the style in use).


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
        46 => {
            // meter: rows with a hairline bar under each
            p.fill_a(cx - 28.0, cy - 19.0, 56.0, 38.0, INK, 0.7);
            for (i, (c, f)) in [(lime(), 0.8), (0x4FC3F7, 0.95), (0xFF8A65, 0.6)].iter().enumerate() {
                let ry = cy - 14.0 + i as f64 * 11.0;
                p.fill(cx - 22.0, ry, 14.0, 3.0, MUTED);
                p.fill(cx + 10.0, ry, 12.0, 3.0, TEXT);
                p.fill(cx - 22.0, ry + 5.0, 44.0, 1.5, 0x3A4450);
                p.fill(cx - 22.0, ry + 5.0, 44.0 * f, 1.5, *c);
            }
        }
        47 => {
            // big type: large figures, tiny names, no panel
            p.text(cx - 34.0, cy - 19.0, 40.0, 22.0, "144", Face::Bold, 17.0, TEXT, LEFT);
            p.text(cx + 4.0, cy - 13.0, 30.0, 16.0, "97%", Face::Bold, 11.0, 0x4FC3F7, LEFT);
            p.text(cx - 34.0, cy + 3.0, 30.0, 14.0, "132", Face::Bold, 11.0, 0x7FE3A0, LEFT);
            p.text(cx + 4.0, cy + 3.0, 30.0, 14.0, "73\u{b0}", Face::Bold, 11.0, 0xFF8A65, LEFT);
            p.fill(cx - 34.0, cy + 16.0, 14.0, 2.0, MUTED);
            p.fill(cx + 4.0, cy + 16.0, 14.0, 2.0, MUTED);
        }
        48 => {
            // cards: each section its own small card
            for i in 0..3 {
                let ry = cy - 19.0 + i as f64 * 13.5;
                p.fill_a(cx - 26.0, ry, 52.0, 11.0, INK, 0.75);
                p.fill(cx - 21.0, ry + 4.0, 14.0, 3.0, MUTED);
                p.fill(cx + 8.0, ry + 4.0, 13.0, 3.0, [lime(), 0x4FC3F7, 0xCE93D8][i]);
            }
        }
        6 => {
            // retro LCD
            p.fill(cx - 34.0, cy - 18.0, 68.0, 36.0, 0x3B4430);
            p.fill(cx - 31.0, cy - 15.0, 62.0, 30.0, 0x9EAE7E);
            p.text(cx - 31.0, cy - 15.0, 62.0, 30.0, "144", Face::Lcd, 20.0, 0x1C2214, CENTRE);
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


/// The section the Place tab moves when split.
static SPLIT_SEL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);


// ---- welcome, tour, getting started, what's new (2.60) -----------------------

/// The header's tab buttons as last drawn: (tab, x, width), at y 56, 34 tall.
static HEAD_TABS: std::sync::Mutex<Vec<(u8, f64, f64)>> = std::sync::Mutex::new(Vec::new());
/// The welcome or tour showing: 0 the welcome card, 1 to 7 the tour's steps.
static TOUR: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(TOUR_OFF);
const TOUR_OFF: u8 = 255;
const TOUR_LAST: u8 = 7;
static TOUR_CHECKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TOUR_DONT_SHOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn tour_step() -> u8 {
    TOUR.load(std::sync::atomic::Ordering::Relaxed)
}

/// The tab each step of the tour is about (and App settings' page for Sources).
fn tour_tab(step: u8) -> u8 {
    match step {
        3 => 1,
        4 => 2,
        5 => 5,
        6 => {
            APP_PAGE.store(8, std::sync::atomic::Ordering::Relaxed);
            APP_TAB
        }
        _ => 0,
    }
}

/// The welcome card or the tour, over everything: the rest of the window dims,
/// one part of it lit, a note beside it. Clicks elsewhere do nothing.
fn tour_overlay(ui: &mut Ui) {
    let step = tour_step();
    if step == TOUR_OFF {
        return;
    }
    let Some(mut cv) = ui.cv.take() else { return };
    let k = ui.k;
    let (vy, vh) = (ui.wy as f64 / k, ui.view_h as f64 / k);
    {
        let mut p = P { cv: &mut cv, k, hits: &mut ui.hits, maxy: 0.0, off: None };
        let hk = hotkey_text(settings::get_normal().hotkey);
        // what's lit: (x, y, w, h)
        let tab_rect = |ts: &[u8]| -> Option<(f64, f64, f64, f64)> {
            let tabs = HEAD_TABS.lock().unwrap();
            let r: Vec<&(u8, f64, f64)> = tabs.iter().filter(|t| ts.contains(&t.0)).collect();
            let l = r.iter().map(|t| t.1).fold(f64::MAX, f64::min);
            let rr = r.iter().map(|t| t.1 + t.2).fold(f64::MIN, f64::max);
            (!r.is_empty()).then(|| (l - 4.0, 52.0, rr - l + 8.0, 42.0))
        };
        let lit: Option<(f64, f64, f64, f64)> = match step {
            2 => {
                // the first card's boxes
                let rects = tab_sensors::TILE_RECTS.lock().unwrap();
                rects.first().map(|f| f.card).and_then(|c| {
                    let m: Vec<_> = rects.iter().filter(|r| r.card == c).collect();
                    let l = m.iter().map(|r| r.x).fold(f64::MAX, f64::min);
                    let t = m.iter().map(|r| r.y).fold(f64::MAX, f64::min);
                    let rr = m.iter().map(|r| r.x + r.w).fold(f64::MIN, f64::max);
                    let b = m.iter().map(|r| r.y + r.h).fold(f64::MIN, f64::max);
                    (!m.is_empty()).then(|| (l - 8.0, t - 8.0, rr - l + 16.0, (b - t + 16.0).min(360.0)))
                })
            }
            3 => Some((26.0, 112.0, 1048.0, 330.0)),
            4 => tab_rect(&[2]),
            5 => tab_rect(&[5, 6]),
            6 => Some((26.0, 33.0, 52.0, 52.0)),
            _ => None,
        };
        // dim all but what's lit
        let (ww, wh) = (1600.0, 960.0);
        match lit {
            Some((x, y, w, h)) => {
                p.fill_a(0.0, 0.0, ww, y, 0x040609, 0.74);
                p.fill_a(0.0, y + h, ww, wh - y - h, 0x040609, 0.74);
                p.fill_a(0.0, y, x, h, 0x040609, 0.74);
                p.fill_a(x + w, y, ww - x - w, h, 0x040609, 0.74);
                p.outline(x, y, w, h, 2.0, lime());
            }
            None => p.fill_a(0.0, 0.0, ww, wh, 0x040609, 0.74),
        }
        // clicks only reach the card
        p.hit(0.0, 0.0, ww, wh, Act::Nothing);
        if step == 0 {
            // ---- the welcome card ----
            let (cw, ch) = (560.0, 272.0);
            let (cx, cy) = ((ww - cw) / 2.0, vy + ((vh - ch) / 2.0).max(110.0));
            p.fill(cx, cy, cw, ch, CARD);
            p.outline(cx, cy, cw, ch, 1.0, lime());
            let t1 = "Welcome to ";
            let w1 = p.width(t1, Face::Bold, 26.0);
            p.text(cx + 28.0, cy + 24.0, w1 + 4.0, 36.0, t1, Face::Bold, 26.0, TEXT, LEFT);
            p.text(cx + 28.0 + w1, cy + 24.0, 400.0, 36.0, "FrameLens FPS", Face::Bold, 26.0, lime(), LEFT);
            p.para(cx + 28.0, cy + 68.0, cw - 56.0, "See how your games run on your PC: frame times, latency and your hardware.", 13.0, MUTED);
            let pts = ["**Read only:** it measures from outside and never opens or touches a game.",
                       "Nothing about you or your PC is sent anywhere.",
                       "Start a game and FrameLens starts measuring by itself."];
            let mut y = cy + 104.0;
            for t in pts {
                p.fill(cx + 30.0, y + 7.0, 6.0, 6.0, lime());
                y += p.para(cx + 46.0, y, cw - 74.0, t, 12.5, 0xC9D1D9) + 6.0;
            }
            let by = cy + ch - 58.0;
            p.button(cx + 28.0, by, 170.0, 34.0, "SHOW ME AROUND", true, 11.5, Act::TourGo(1));
            p.button(cx + 206.0, by, 130.0, 34.0, "JUST START", false, 11.5, Act::TourGo(TOUR_OFF));
            let dont = TOUR_DONT_SHOW.load(std::sync::atomic::Ordering::Relaxed);
            let dw = p.width("Don't show again", Face::Medium, 12.0);
            let dx = cx + cw - 28.0 - dw - 22.0;
            p.tick(dx, by + 9.0, 16.0, dont);
            p.text(dx + 22.0, by, dw + 4.0, 34.0, "Don't show again", Face::Medium, 12.0, MUTED, LEFT);
            p.hit(dx - 4.0, by, dw + 30.0, 34.0, Act::TourDontShow);
        } else {
            // ---- a tour step ----
            let (kind, head, body): (&str, &str, String) = match step {
                1 => ("START A GAME", "The overlay comes by itself",
                      format!("Once a game draws frames, the overlay shows over it. **{hk}** shows or hides it any time (your own hotkey, App settings, General).")),
                2 => ("SENSORS", "Pick what the overlay shows",
                      "**Click a box** to put that reading on the overlay. The buttons along its bottom choose how it shows. **Right click and hold** a box to move it.".into()),
                3 => ("LOOK", "Make it yours",
                      "Pick a **style**, your colour and size. Units sit at the bottom: superscript, and **°C or °F**.".into()),
                4 => ("PLACE", "Where it sits",
                      "Put the overlay in any corner or along an edge, and set the **order of its sections**.".into()),
                5 => ("HISTORY AND BENCHMARK", "Every session, kept",
                      "History keeps each session by itself. For a benchmark, **press the benchmark hotkey** to start and stop a run, then compare runs here.".into()),
                6 => ("APP SETTINGS", "When something's missing",
                      "**Sources** says whether HWiNFO64 and PresentMon are working: green means all good. **Hardware** can learn your stock clocks to spot an overclock.".into()),
                _ => ("ALL SET", "You're set. Start a game.",
                      "Show the tour again any time from App settings, About and backup.".into()),
            };
            let tw = 320.0;
            let th = 70.0 + p.para_h(tw - 28.0, &body, 12.5) + 52.0;
            let (tx, ty) = match lit {
                Some((x, y, w, h)) => {
                    if x + w + 16.0 + tw < ww - 20.0 && y + th < vy + vh {
                        (x + w + 16.0, y.max(vy + 110.0))
                    } else if y + h + 14.0 + th < vy + vh {
                        ((x + w - tw).clamp(32.0, ww - 32.0 - tw), y + h + 14.0)
                    } else {
                        ((ww - tw) / 2.0, vy + (vh - th) / 2.0)
                    }
                }
                None => ((ww - tw) / 2.0, vy + ((vh - th) / 2.0).max(110.0)),
            };
            p.fill(tx, ty, tw, th, CARD);
            p.outline(tx, ty, tw, th, 1.0, lime());
            p.text(tx + 14.0, ty + 12.0, tw - 28.0, 14.0, kind, Face::Bold, 10.0, lime(), LEFT);
            p.text(tx + 14.0, ty + 30.0, tw - 28.0, 22.0, head, Face::Bold, 15.5, TEXT, LEFT);
            p.para(tx + 14.0, ty + 60.0, tw - 28.0, &body, 12.5, MUTED);
            let ny = ty + th - 40.0;
            // where you are: a dot per step
            for d in 1..=TOUR_LAST {
                p.fill(tx + 14.0 + (d - 1) as f64 * 10.0, ny + 12.0, 6.0, 6.0, if d == step { lime() } else { 0x2A3440 });
            }
            if step < TOUR_LAST {
                p.button(tx + tw - 84.0, ny, 70.0, 28.0, "NEXT", true, 10.5, Act::TourGo(step + 1));
                if step > 1 {
                    p.button(tx + tw - 160.0, ny, 70.0, 28.0, "BACK", false, 10.5, Act::TourGo(step - 1));
                }
                let sk = "Skip the tour";
                let sw = p.width(sk, Face::Medium, 11.0);
                let sx = tx + 14.0 + TOUR_LAST as f64 * 10.0 + 8.0;
                p.text(sx, ny, sw + 4.0, 28.0, sk, Face::Medium, 11.0, FAINT, LEFT);
                p.fill(sx, ny + 20.0, sw, 1.0, 0x3A4654);
                p.hit(sx - 2.0, ny, sw + 6.0, 28.0, Act::TourGo(TOUR_OFF));
            } else {
                p.button(tx + tw - 84.0, ny, 70.0, 28.0, "DONE", true, 10.5, Act::TourGo(TOUR_OFF));
            }
        }
    }
    ui.cv = Some(cv);
}

/// What's new in this version, three short lines at most, shown once after an
/// update.
const WHATS_NEW: [&str; 3] = [
    "Average FPS and the lows over the last 30 s to 15 min",
    "Paper and Meter styles, and greyed choices that say why",
    "Better game detection, and simpler App settings",
];

/// Getting started (a new install, until done or closed) or What's new (after
/// an update, once), at the right of the now playing card. True when shown.
const NEWS_ON_SENSORS: bool = false;

fn first_steps(p: &mut P, x: f64, y: f64, w: f64) -> bool {
    let st = settings::get_normal();
    let hk = hotkey_text(st.hotkey);
    if !st.setup_done && st.welcome_seen {
        let hw = crate::sensors::found().lock().unwrap().hwinfo;
        let items: [(bool, String, Act); 3] = [
            (hw, if hw { "HWiNFO64 running".into() } else { "HWiNFO64 isn't running \u{b7} set up \u{203a}".into() }, Act::OpenSources),
            (st.saw_game, "Run a game for a moment".into(), Act::Nothing),
            (st.used_hotkey, format!("Show or hide the overlay: {hk}"), Act::Nothing),
        ];
        let n = items.iter().filter(|i| i.0).count();
        if n == 3 {
            // all done: it goes for good
            settings::update(|s| s.setup_done = true);
            return false;
        }
        p.text(x, y, w - 24.0, 14.0, &format!("GETTING STARTED \u{b7} {n} OF 3"), Face::Bold, 10.0, lime(), LEFT);
        p.text(x + w - 18.0, y - 3.0, 18.0, 18.0, "\u{d7}", Face::Bold, 15.0, MUTED, CENTRE);
        p.hit(x + w - 22.0, y - 4.0, 24.0, 20.0, Act::SetupShow(false));
        for (j, (done, t, a)) in items.iter().enumerate() {
            let iy = y + 17.0 + j as f64 * 15.0;
            if *done {
                p.fill(x, iy + 2.0, 10.0, 10.0, lime());
            } else {
                p.border(x, iy + 2.0, 10.0, 10.0, 0x3A4654);
            }
            p.text(x + 16.0, iy, w - 16.0, 14.0, t, Face::Medium, 11.0, if *done { FAINT } else if j == 0 { AMBER } else { 0xC9D1D9 }, LEFT);
            if j == 0 && !*done {
                p.hit(x, iy - 1.0, w, 16.0, a.clone());
            }
        }
        return true;
    }
    // What's new is off the Sensors tab for now (its new place is still to be
    // decided); the list and the code stay for then
    if NEWS_ON_SENSORS && st.welcome_seen && st.seen_version != crate::VERSION && !WHATS_NEW.is_empty() {
        p.text(x, y, w - 24.0, 14.0, &format!("WHAT'S NEW IN {}", crate::VERSION), Face::Bold, 10.0, lime(), LEFT);
        p.text(x + w - 18.0, y - 3.0, 18.0, 18.0, "\u{d7}", Face::Bold, 15.0, MUTED, CENTRE);
        p.hit(x + w - 22.0, y - 4.0, 24.0, 20.0, Act::NewsClose);
        for (j, t) in WHATS_NEW.iter().take(3).enumerate() {
            let iy = y + 17.0 + j as f64 * 15.0;
            p.fill(x + 2.0, iy + 5.0, 5.0, 5.0, lime());
            p.text(x + 14.0, iy, w - 14.0, 14.0, t, Face::Medium, 11.0, 0xC9D1D9, LEFT);
        }
        return true;
    }
    false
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
            } else if a.unit == "\u{b0}C" {
                format!("{:.0}{}", settings::temp(v), settings::deg())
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
            // the card's own driver library: NVIDIA's NVML, AMD's ADL or Intel's
            // IGCL (an Intel card without it is read through Windows)
            let make = crate::winsens::main_adapter().map(|a| a.make().to_string()).unwrap_or_default();
            let lib = match make.as_str() {
                "AMD" => "AMD ADL, and ADLX for Anti-Lag (read only)",
                "Intel" if fd.nvml => "ControlLib.dll (Intel IGCL), part of the driver",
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
             (Some(w), Some(c)) => format!("SSD temperature and the drive's limits ({:.0} / {:.0}{})", settings::temp(w), settings::temp(c), settings::deg()),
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
    p.text(x0 + 14.0, by, tw - 20.0, 20.0, "READ ONLY: never opens the game or reads its memory, injects nothing, installs no drivers.",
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
fn game_detection_card(p: &mut P, st: &Settings, ed: &Editing, x0: f64, iy: f64, w0: f64, ih: f64) {
    let np = now_playing();
    // two tall lists side by side: apps that never count as the game on the
    // left, every app that has drawn frames on the right
    let gap = 16.0;
    let lw = ((w0 - gap) * 0.4).round();
    let (sx, rw) = (x0, lw);
    p.card(sx, iy, rw, ih, CARD, LINE);
    p.heading(sx + 16.0, iy + 10.0, "APPS THAT NEVER COUNT AS THE GAME");
    p.text(sx + 16.0, iy + 28.0, rw - 32.0, 18.0, "Click one to take it off. Chrome over the game keeps the game.",
           Face::Medium, 11.0, MUTED, LEFT);
    // add one: at the top
    let ey = iy + 54.0;
    let editing = if let Editing::Ignore(t) = ed { Some(t.clone()) } else { None };
    p.fill(sx + 16.0, ey, rw - 110.0, 30.0, 0x0A0D11);
    p.border(sx + 16.0, ey, rw - 110.0, 30.0, if editing.is_some() { lime() } else { LINE2 });
    match &editing {
        Some(t) => p.text(sx + 26.0, ey, rw - 130.0, 30.0, &format!("{t}_"), Face::Mono, 13.0, TEXT, LEFT),
        None => p.text(sx + 26.0, ey, rw - 130.0, 30.0, "click and type an app, e.g. vlc.exe", Face::Medium, 12.0, FAINT, LEFT),
    }
    p.hit(sx + 16.0, ey, rw - 110.0, 30.0, Act::EditIgnore);
    p.button(sx + rw - 86.0, ey, 70.0, 30.0, "ADD", true, 12.0, Act::AddIgnore);
    // the list, one app to a row, as many rows as the card holds
    let irow = 34.0;
    let itop = ey + 44.0;
    let irows = (((iy + ih - 8.0) - itop) / irow).floor().max(1.0) as usize;
    let first_row = IGN_FIRST.load(std::sync::atomic::Ordering::Relaxed).min(st.ignore.len().saturating_sub(irows));
    IGN_FIRST.store(first_row, std::sync::atomic::Ordering::Relaxed);
    p.text(sx + rw - 140.0, iy + 8.0, 124.0, 20.0, &format!("{} apps", st.ignore.len()), Face::Medium, 11.0, FAINT, RIGHT);
    for (ri, e) in st.ignore.iter().skip(first_row).take(irows).enumerate() {
        let ry = itop + ri as f64 * irow;
        p.fill(sx + 1.0, ry, rw - 2.0, 1.0, LINE3);
        p.text(sx + 16.0, ry, rw - 70.0, irow, e, Face::Mono, 13.0, TEXT, LEFT);
        p.text(sx + rw - 40.0, ry, 20.0, irow, "\u{d7}", Face::Bold, 14.0, MUTED, CENTRE);
        p.hit(sx + 8.0, ry, rw - 16.0, irow, Act::Unignore(e.clone()));
    }
    p.wheel(sx, itop, rw, irows as f64 * irow, Act::IgnScroll(1), irow);
    p.scrollbar(sx + rw - 8.0, itop + 2.0, irows as f64 * irow - 4.0, first_row, irows, st.ignore.len());
    // the right-hand list
    let (sx, rw) = (x0 + lw + gap, w0 - lw - gap);
    p.card(sx, iy, rw, ih, CARD, LINE);
    let ly = iy;
    // every app that has drawn frames, kept after it stops, each with Ignore
    p.heading(sx + 16.0, ly + 10.0, "APPS THAT HAVE DRAWN FRAMES");
    let game_exe = np.exe.to_ascii_lowercase();
    let live = crate::frames::active_apps();
    let all = crate::apps::list();
    let hist: Vec<String> = history::games().iter().map(|g| g.key.clone()).collect();
    let row_h = 40.0;
    let top = ly + 40.0;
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
    p.text(x + 300.0, y + 14.0, w - 420.0, 18.0,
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
        // testing only: FLFPS_K forces the window's scale (a big window on a 5K screen)
        let k = crate::testenv("FLFPS_K").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(k);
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

thread_local! {
    /// How far the App settings page is scrolled, so its sidebar can stay put.
    static APP_SCROLL: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
    /// How far the Games tab is scrolled, so its top row can stay put.
    static GAMES_SCROLL: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
    /// Where the games list was scrolled to when a game was opened.
    static GAMES_LIST_SCROLL: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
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
    // a new install: the welcome card, once (each start until "Don't show again")
    if !TOUR_CHECKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        if let Ok(n) = crate::testenv("FLFPS_TOUR") {
            // (tests: open the tour at a step)
            let n = n.parse::<u8>().unwrap_or(0).min(TOUR_LAST);
            TOUR.store(n, std::sync::atomic::Ordering::Relaxed);
            ui.tab = tour_tab(n);
        } else if !settings::get_normal().welcome_seen {
            TOUR.store(0, std::sync::atomic::Ordering::Relaxed);
            ui.tab = 0;
        }
    }
    // getting started: a game seen drawing frames
    if !settings::get_normal().saw_game && !now_playing().exe.is_empty() {
        settings::update(|s| s.saw_game = true);
    }
    // the Sensors, Look and Place tabs show the running game's profile when it's on
    let st = if ui.tab <= 2 { settings::get_for_tabs() } else { settings::get_normal() };
    let (w, h) = ((1600.0 * ui.k).round() as i32, (960.0 * ui.k).round() as i32);
    let mut fresh = false;
    let mut cv = match ui.cv.take() {
        Some(c) if c.w == w && c.h == h => c,
        _ => { fresh = true; Canvas::new(w, h) }
    };
    let light = ui_light();
    cv.light = light;
    cv.cleartype = true;
    tc_title(ui.hwnd, light);
    // Sensors, moving a box: the same, the tab kept still and only the box
    // held and its landing bar drawn over it
    if ui.tab == 0 && tab_sensors::MOVE.lock().unwrap().is_some() {
        let t0 = std::time::Instant::now();
        if tab_sensors::paint_move(&mut cv, ui.k, fresh) {
            if crate::testenv("FLFPS_DRAGTIME").is_ok() {
                crate::log(&format!("move frame {:.2} ms at {}x{}", t0.elapsed().as_secs_f64() * 1000.0, cv.w, cv.h));
            }
            ui.cv = Some(cv);
            return;
        }
        // (only when the tab fits the window, as it's built to: a scrolled
        // tab is drawn in full each move instead)
        if ui.tab_h[0] <= 962.0 {
            tab_sensors::MOVE_MODE.store(1, std::sync::atomic::Ordering::Relaxed);
        }
    } else {
        tab_sensors::drop_move_back();
    }
    // Place, mid-drag: the still picture of the window kept when the drag
    // began, with only what moves drawn over it (smooth, not laggy)
    if ui.tab == 2 && tab_place::dragging() {
        let t0 = std::time::Instant::now();
        if tab_place::paint_backdrop(&mut cv, fresh) {
            let t1 = t0.elapsed().as_secs_f64() * 1000.0;
            let mut none = Vec::new();
            let mut p = P { cv: &mut cv, k: ui.k, hits: &mut none, maxy: 0.0, off: None };
            tab_place::set_mode(2);
            tab_place(&mut p, &st, &ui.edit);
            tab_place::set_mode(0);
            if crate::testenv("FLFPS_DRAGTIME").is_ok() {
                crate::log(&format!("drag frame {:.2} ms (restore {:.2}) at {}x{} {}", t0.elapsed().as_secs_f64() * 1000.0, t1, cv.w, cv.h, tab_place::timing()));
            }
            ui.cv = Some(cv);
            return;
        }
        // the first frame of the drag: draw it without what moves, keep that
        tab_place::set_mode(1);
    }
    cv.clear(BG);
    ui.hits.clear();
    WHEEL.with(|z| z.borrow_mut().clear());
    let tab = ui.tab as usize;
    let k = ui.k;
    {
        let mut p = P { cv: &mut cv, k, hits: &mut ui.hits, maxy: 0.0, off: None };
        header(&mut p, ui.tab);
        // (Sensors: its boxes reach the bottom edge, so no footer line there)
        if ui.tab != 0 {
            let foot = format!("{APP} {VERSION} \u{b7} closing this window keeps the overlay running (tray icon by the clock)");
            p.text(32.0, 936.0, 600.0, 18.0, &foot, Face::Medium, 11.0, FAINT, LEFT);
        }
        if ui.tab == 0 {
            hwinfo_note(&mut p, &st);
        }
    }
    // the tab itself: drawn straight onto the window when it fits, or onto a
    // taller picture that the window shows part of, scrolled with the wheel
    const TOP: f64 = 102.0;
    // (Sensors runs to the window's bottom edge)
    let bottom: f64 = if tab == 0 { 952.0 } else { 928.0 };
    let tall = ui.tab_h[tab] > bottom + 10.0;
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
            APP_TAB => {
                // the sidebar stays put while the page beside it scrolls
                let max_scroll = (ui.tab_h[tab] + 16.0 - bottom).max(0.0);
                APP_SCROLL.with(|c| c.set(if tall { ui.scroll[tab].clamp(0.0, max_scroll) } else { 0.0 }));
                tab_app(&mut p, &st, &ui.edit)
            }
            _ => {
                let max_scroll = (ui.tab_h[tab] + 16.0 - bottom).max(0.0);
                GAMES_SCROLL.with(|c| c.set(if tall { ui.scroll[tab].clamp(0.0, max_scroll) } else { 0.0 }));
                tab_games(&mut p, &st, &ui.edit)
            }
        };
        PROFILE_INK.with(|c| c.set(None));
        let _ = r;
        p.maxy
    };
    let was_tall = tall;
    if was_tall {
        // (a scrolled tab never keeps a still picture for moving a box)
        tab_sensors::MOVE_MODE.store(0, std::sync::atomic::Ordering::Relaxed);
    }
    ui.tab_h[tab] = used;
    if crate::testenv("FLFPS_PROFILE").is_ok() {
        crate::log(&format!("tab {tab} content ends at {used:.0}"));
    }
    if !was_tall {
        ui.scroll[tab] = 0.0;
        ui.hits.extend(tab_hits);
        if tab_sensors::MOVE_MODE.swap(0, std::sync::atomic::Ordering::Relaxed) == 1 {
            // keep the tab still, then draw the box held over it
            tab_sensors::keep_move_back(&cv);
            let _ = tab_sensors::paint_move(&mut cv, k, false);
        }
        if tab_place::mode() == 1 {
            // keep the still picture, then draw what moves over it
            tab_place::keep_backdrop(&cv);
            let mut none = Vec::new();
            let mut p = P { cv: &mut cv, k, hits: &mut none, maxy: 0.0, off: None };
            tab_place::set_mode(2);
            tab_place(&mut p, &st, &ui.edit);
            tab_place::set_mode(0);
        }
        ui.cv = Some(cv);
        // it no longer fits: draw it again, scrollable
        if used > bottom + 10.0 {
            render_tab(ui);
        } else {
            tour_overlay(ui);
        }
        return;
    }
    // copy the part in view onto the window
    let max_scroll = (used + 16.0 - bottom).max(0.0);
    let sc = ui.scroll[tab].clamp(0.0, max_scroll);
    ui.scroll[tab] = sc;
    let (vt, vb, off) = ((TOP * k).round() as i32, (bottom * k).round() as i32, (sc * k).round() as i32);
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
        let vh = bottom - TOP;
        let th = (vh * vh / (used + 16.0 - TOP)).max(40.0);
        let ty = TOP + (vh - th) * if max_scroll > 0.0 { sc / max_scroll } else { 0.0 };
        p.fill_a(1590.0, TOP, 5.0, vh, 0xFFFFFF, 0.06);
        p.fill(1590.0, ty, 5.0, th, lime());
    }
    ui.tall = Some(tcv);
    ui.cv = Some(cv);
    tour_overlay(ui);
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
        if crate::testenv("FLFPS_PROFILE").is_ok() {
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
                // a temperature is typed in your unit, kept in °C
                let v = if settings::ALERTS[i].unit == "\u{b0}C" { (settings::temp_in(v) * 10.0).round() / 10.0 } else { v };
                settings::update(|s| if crit { s.limits[i].crit = v } else { s.limits[i].warn = v });
            }
        }
        Editing::BenchSearch(t) => {
            *BENCH_SEARCH.lock().unwrap() = t.trim().to_string();
        }
        Editing::Stock(i, t) => {
            // cleared: back to the figure FrameLens reads
            let v = t.trim().parse::<i32>().unwrap_or(0).clamp(0, 20000);
            settings::update(|s| s.stock[(i as usize).min(5)] = v);
        }
        Editing::HistSearch(t) => {
            *HIST_SEARCH.lock().unwrap() = t.trim().to_string();
        }
        Editing::GamesSearch(t) => {
            *GAMES_SEARCH.lock().unwrap() = t.trim().to_string();
        }
        Editing::GsCustom(t) => {
            let n = crate::gamesettings::now();
            if let Ok(v) = t.trim().replace(',', ".").parse::<f64>() {
                if (20.0..=100.0).contains(&v) {
                    crate::gamesettings::set(&n.key, &n.exe, |p| { p.mode = crate::gamesettings::CUSTOM; p.custom = v; });
                }
            }
        }
        Editing::GsName(t) => {
            let n = crate::gamesettings::now();
            crate::gamesettings::set(&n.key, &n.exe, |p| p.name = t.trim().to_string());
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
                            | (Some(Act::EditGamesSearch), Editing::GamesSearch(..))
                            | (Some(Act::EditIdleW), Editing::IdleW(..))
                            | (Some(Act::EditGsCustom), Editing::GsCustom(..))
                            | (Some(Act::EditGsName), Editing::GsName(..)))
            || matches!((&hit, &ui.edit), (Some(Act::EditStock(a)), Editing::Stock(b, _)) if a == b);
        if ui.edit != Editing::None && !keep {
            commit_edit(&mut ui);
        }
        hit
    });
    // an open menu closes with any click that isn't a choice in it
    if POPUP.load(std::sync::atomic::Ordering::Relaxed) != 0 && !act.as_ref().is_some_and(keeps_popup) {
        POPUP.store(0, std::sync::atomic::Ordering::Relaxed);
    }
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


/// The game the History tab is showing.
/// RESET NUMBERS in a tab's header: the button, then THIS GAME / ALL GAMES
/// once armed. Buttons go leftwards from bx; returns where they end. What
/// goes and stays (or the done line with UNDO) is written right-aligned on
/// the line at note_y, ending at right.
fn numbers_controls(p: &mut P, which: u8, key: Option<&str>, mut bx: f64, y: f64, h: f64, note_y: f64, right: f64) -> f64 {
    let armed = crate::numbers::armed(which);
    let lab = if armed { "CANCEL" } else { "RESET NUMBERS" };
    let bw = p.width(lab, Face::Semi, 11.5) + 22.0;
    bx -= bw;
    p.button(bx, y, bw, h, lab, false, 11.5, Act::NumArm(which));
    if armed {
        for (l, k) in [("ALL GAMES", None), ("THIS GAME", key.map(|k| k.to_string()))] {
            if l == "THIS GAME" && k.is_none() {
                continue;
            }
            let w = p.width(l, Face::Semi, 11.5) + 22.0;
            bx -= w + 4.0;
            p.button(bx, y, w, h, l, false, 11.5, Act::NumReset(which, k));
            p.border(bx, y, w, h, AMBER);
        }
        p.text(right - 760.0, note_y, 760.0, 16.0, crate::numbers::explain(which), Face::Medium, 11.5, AMBER, RIGHT);
    } else if let Some(t) = crate::numbers::done_line(which) {
        let uw = p.width("UNDO", Face::Semi, 10.5) + 18.0;
        p.button(right - uw, note_y - 2.0, uw, 20.0, "UNDO", false, 10.5, Act::NumUndo(which));
        p.text(right - uw - 708.0, note_y, 700.0, 16.0, &t, Face::Medium, 11.5, C_OK, RIGHT);
    }
    bx
}

fn current_hist_key() -> Option<String> {
    let games = history::games();
    let v = history::view().lock().unwrap().game.clone();
    v.filter(|k| games.iter().any(|g| &g.key == k)).or_else(|| games.first().map(|g| g.key.clone()))
}

/// Keys another app already holds: show / hide, peek, benchmark.
static HK_TAKEN: [std::sync::atomic::AtomicBool; 8] = [const { std::sync::atomic::AtomicBool::new(false) }; 8];
/// Why the key just pressed wasn't taken (shown beside the key while choosing).
static HK_NOTE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Why a key can't be a hotkey: a lone key (Windows would take it from the
/// game), or one already used by another FrameLens key.
fn hotkey_refused(key: (u32, u32), which: u8) -> Option<&'static str> {
    let st = settings::get_normal();
    let fkey = (0x70..=0x87).contains(&key.1);
    // the other FrameLens keys (0 show / hide, 1 peek, 2 reset figures, 3 to 6
    // the Game settings keys)
    let others = [(0u8, st.hotkey, "That's the show / hide key"), (1, st.peek_key, "That's the peek key"),
                  (2, st.reset_key, "That's the reset figures key"), (3, st.gs_keys[0], "That's the next mode key"),
                  (4, st.gs_keys[1], "That's the previous mode key"), (5, st.gs_keys[2], "That's the next preset key"),
                  (6, st.gs_keys[3], "That's the Game settings show / hide key")];
    let clash = others.iter().find(|(w, k, _)| *w != which && k.1 != 0 && *k == key);
    if key.0 == 0 && !fkey {
        Some("Add Ctrl, Shift or Alt: a single key would stop working in games")
    } else if let Some((_, _, why)) = clash {
        Some(why)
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
    if lone(st.reset_key) {
        st.reset_key = (0, 0);
    }
    for k in st.gs_keys.iter_mut() {
        if lone(*k) {
            *k = (0, 0);
        }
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
        // the reset figures key (none to start with)
        UnregisterHotKey(h, RESET_HOTKEY);
        taken(3, st.reset_key.1 != 0 && RegisterHotKey(h, RESET_HOTKEY, st.reset_key.0 | 0x4000, st.reset_key.1) == 0);
        // the Game settings keys (none to start with)
        for (j, k) in st.gs_keys.iter().enumerate() {
            UnregisterHotKey(h, GS_HOTKEY0 + j as i32);
            taken(4 + j, k.1 != 0 && RegisterHotKey(h, GS_HOTKEY0 + j as i32, k.0 | 0x4000, k.1) == 0);
        }
        for (i, n) in ["show / hide", "peek", "benchmark", "reset figures", "next mode", "previous mode", "next preset", "Game settings show / hide"].iter().enumerate() {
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
            notify(&format!("{n} alerts during the session"), &body, false);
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
            // Place: the overlay, a section or an order row picked up to drag
            let pd = UI.with(|u| u.borrow().hits.iter().rev()
                .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                .and_then(|(_, a)| if let Act::PlaceDrag(w, i) = a { Some((*w, *i)) } else { None }));
            if let Some((what, id)) = pd {
                *tab_place::PDRAG.lock().unwrap() = Some(tab_place::PDrag { what, id, x0: x, y0: y, x, y });
                if what == 1 {
                    SPLIT_SEL.store(id as usize, std::sync::atomic::Ordering::Relaxed);
                }
                SetCapture(h);
                redraw();
                return 0;
            }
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
        WM_RBUTTONDOWN => {
            // Sensors: right click and hold on a box picks it up to move
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32 + win_y());
            let k = UI.with(|u| u.borrow().k);
            if UI.with(|u| u.borrow().tab) == 0 && tab_sensors::move_start(x, y, k) {
                SetCapture(h);
                redraw();
            }
            0
        }
        WM_RBUTTONUP => {
            if tab_sensors::MOVE.lock().unwrap().is_some() {
                tab_sensors::move_end(false);
                ReleaseCapture();
                redraw();
            }
            0
        }
        WM_MOUSEMOVE => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32 + win_y();
            let placing = {
                let mut g = tab_place::PDRAG.lock().unwrap();
                if let Some(d) = g.as_mut() { d.x = x; d.y = y; true } else { false }
            };
            if placing {
                let since = MOVE_AT.with(|t| t.get().map_or(u128::MAX, |t| t.elapsed().as_millis()));
                if since >= 16 {
                    MOVE_AT.with(|t| t.set(Some(std::time::Instant::now())));
                    redraw();
                }
                return 0;
            }
            if tab_sensors::MOVE.lock().unwrap().is_some() {
                tab_sensors::move_to(x, y);
                let since = MOVE_AT.with(|t| t.get().map_or(u128::MAX, |t| t.elapsed().as_millis()));
                if since >= 16 {
                    MOVE_AT.with(|t| t.set(Some(std::time::Instant::now())));
                    redraw();
                }
                return 0;
            }
            // the Games list: a hint for the row under the mouse
            if UI.with(|u| u.borrow().tab) == 7 && games_hover_at(x, y) {
                redraw();
            }
            // a greyed control says why as soon as the mouse is over it
            let why_here = UI.with(|u| u.borrow().hits.iter().rev()
                .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                .and_then(|(_, a)| if let Act::Why(t) = a { Some(t.clone()) } else { None }));
            if let Some(t) = why_here {
                let fresh = WHY.lock().unwrap().as_ref().map_or(true, |(w, at)| *w != t || at.elapsed().as_secs_f64() > 3.0);
                if fresh {
                    *WHY.lock().unwrap() = Some((t, std::time::Instant::now()));
                    redraw();
                }
            }
            // the note on moving boxes shows over a card until a box is moved once
            if UI.with(|u| u.borrow().tab) == 0 && !settings::get_normal().moved_tile && tab_sensors::hover_at(x, y) {
                redraw();
            }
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
            let pd = tab_place::PDRAG.lock().unwrap().take();
            tab_place::drop_backdrop();
            if let Some(mut d) = pd {
                d.x = (lp & 0xFFFF) as i16 as i32;
                d.y = ((lp >> 16) & 0xFFFF) as i16 as i32 + win_y();
                ReleaseCapture();
                // to the profile shown on the tab, as a click would
                settings::TAB_EDITS.store(true, std::sync::atomic::Ordering::Relaxed);
                if d.moved() {
                    tab_place::drop_drag(d);
                } else {
                    tab_place::select(d);
                }
                settings::TAB_EDITS.store(false, std::sync::atomic::Ordering::Relaxed);
                redraw();
                return 0;
            }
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
                    Editing::Stock(_, t) => {
                        if ch.is_ascii_digit() {
                            if t.len() < 5 {
                                t.push(ch);
                            }
                        } else if ch == '\u{8}' {
                            t.pop();
                        } else if ch == '\r' {
                            done = true;
                        }
                    }
                    Editing::GsCustom(t) => {
                        if ch.is_ascii_digit() || ch == '.' {
                            if t.len() < 5 {
                                t.push(ch);
                            }
                        } else if ch == '\u{8}' {
                            t.pop();
                        } else if ch == '\r' {
                            done = true;
                        }
                    }
                    Editing::GsName(t) => {
                        if ch == '\u{8}' {
                            t.pop();
                        } else if ch == '\r' {
                            done = true;
                        } else if !ch.is_control() && ch != '|' && t.chars().count() < 20 {
                            t.push(ch);
                        }
                    }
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
                    Editing::GamesSearch(t) => {
                        if ch == '\u{8}' {
                            t.pop();
                        } else if ch == '\r' || ch == '\u{1b}' {
                            done = true;
                        } else if !ch.is_control() && t.chars().count() < 40 {
                            t.push(ch);
                        }
                        *GAMES_SEARCH.lock().unwrap() = t.clone();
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
            // Esc closes the welcome or the tour
            if vk == VK_ESCAPE as u32 && tour_step() != TOUR_OFF {
                actions::run_act_on(Act::TourGo(TOUR_OFF));
                redraw();
                return 0;
            }
            // Place: the arrow keys move what's selected one spot
            if UI.with(|u| u.borrow().tab) == 2 && editing == Editing::None {
                let step = match vk { 0x25 => Some((-1, 0)), 0x27 => Some((1, 0)), 0x26 => Some((0, -1)), 0x28 => Some((0, 1)), _ => None };
                if let Some((dx, dy)) = step {
                    settings::TAB_EDITS.store(true, std::sync::atomic::Ordering::Relaxed);
                    let moved = tab_place::step(dx, dy);
                    settings::TAB_EDITS.store(false, std::sync::atomic::Ordering::Relaxed);
                    if moved {
                        redraw();
                        return 0;
                    }
                }
                if vk == VK_ESCAPE as u32 && tab_place::deselect() {
                    redraw();
                    return 0;
                }
            }
            // Esc puts a box being moved back
            if vk == VK_ESCAPE as u32 && tab_sensors::MOVE.lock().unwrap().is_some() {
                tab_sensors::move_end(true);
                ReleaseCapture();
                redraw();
                return 0;
            }
            // Esc closes an open list of options on Sensors
            if vk == VK_ESCAPE as u32 && editing == Editing::None && DROP_OPEN.lock().unwrap().take().is_some() {
                redraw();
                return 0;
            }
            // Esc closes the benchmark's bigger view
            if vk == VK_ESCAPE as u32 && editing == Editing::None
                && (BENCH_BIG.swap(false, std::sync::atomic::Ordering::Relaxed) | LOOK_BIG.swap(false, std::sync::atomic::Ordering::Relaxed)) {
                redraw();
                return 0;
            }
            match editing {
                Editing::Hotkey | Editing::PeekKey | Editing::ResetKey | Editing::GsKey(_) => {
                    let which: u8 = match editing { Editing::PeekKey => 1, Editing::ResetKey => 2, Editing::GsKey(j) => 3 + j.min(3), _ => 0 };
                    let set = |s: &mut settings::Settings, k: (u32, u32)| match which {
                        1 => s.peek_key = k,
                        2 => s.reset_key = k,
                        3..=6 => s.gs_keys[(which - 3) as usize] = k,
                        _ => s.hotkey = k,
                    };
                    if vk == VK_ESCAPE as u32 {
                        HK_NOTE.lock().unwrap().clear();
                        UI.with(|u| u.borrow_mut().edit = Editing::None);
                    } else if vk == VK_BACK as u32 {
                        HK_NOTE.lock().unwrap().clear();
                        settings::update(|s| set(s, (0, 0)));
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
                        if let Some(why) = hotkey_refused((m, vk), which) {
                            // keep choosing, and say why
                            *HK_NOTE.lock().unwrap() = why.to_string();
                        } else {
                            HK_NOTE.lock().unwrap().clear();
                            settings::update(|s| set(s, (m, vk)));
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
                settings::update(|s| { s.overlay = !s.overlay; s.used_hotkey = true; });
                redraw();
            } else if wp as i32 == RESET_HOTKEY {
                crate::frames::reset_figures();
                crate::overlay::refresh(true);
                redraw();
            } else if (GS_HOTKEY0..GS_HOTKEY0 + 4).contains(&(wp as i32)) {
                // the Game settings keys: change the label mid recording, with a
                // short note on the overlay to confirm it
                let n = crate::gamesettings::now();
                let note = match wp as i32 - GS_HOTKEY0 {
                    0 => crate::gamesettings::step_mode(&n.key, &n.exe, 1),
                    1 => crate::gamesettings::step_mode(&n.key, &n.exe, -1),
                    2 => crate::gamesettings::step_preset(&n.key, &n.exe),
                    _ => {
                        settings::update(|s| s.gs_show = !s.gs_show);
                        Some(if settings::get_normal().gs_show { "Game settings shown" } else { "Game settings hidden" }.to_string())
                    }
                };
                if let Some(t) = note {
                    crate::gamesettings::note(t);
                }
                crate::overlay::refresh(true);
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

/// The settings window (it owns the tray icon: closing it ends FrameLens).
static MAIN_H: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// End FrameLens as Exit in the tray does (on the window's own thread).
pub fn quit() {
    let h = MAIN_H.load(std::sync::atomic::Ordering::Relaxed);
    if h != 0 {
        unsafe { DestroyWindow(h as HWND) };
    }
}

pub fn run() {
    unsafe {
        let (k, view_h) = win_k(null_mut());
        UI.with(|u| {
            let mut ui = u.borrow_mut();
            ui.k = k;
            // FLFPS_TAB=0..4 opens on a tab (used for testing)
            if let Ok(t) = crate::testenv("FLFPS_TAB") {
                ui.tab = old_tab(t.parse::<u8>().unwrap_or(0).min(APP_TAB));
            }
            if crate::testenv("FLFPS_LOOKBIG").is_ok() {
                LOOK_BIG.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            if let Ok(pg) = crate::testenv("FLFPS_PAGE") {
                APP_PAGE.store(pg.parse::<u8>().unwrap_or(0).min(11), std::sync::atomic::Ordering::Relaxed);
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
        MAIN_H.store(h as isize, std::sync::atomic::Ordering::Relaxed);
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

/// A whole count with thousands marked: 4,660.
fn fmt_count(v: f32) -> String {
    let n = v.round().max(0.0) as u64;
    let d = n.to_string();
    let mut out = String::new();
    for (i, ch) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn num_or(v: f32, d: usize) -> String {
    if v.is_finite() { format!("{v:.d$}") } else { "\u{2013}".into() }
}

/// A change between two numbers as "+16%" (None when either is missing).
/// The widest a description runs before wrapping (about 110 characters).
const PARA_MAX: f64 = 760.0;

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
    /// A filled shape (any outline, even with dents).
    fn poly(&mut self, pts: &[(f64, f64)], rgb: u32, a: f32) {
        let k = self.k as f32;
        let v: Vec<(f32, f32)> = pts.iter().map(|(x, y)| (*x as f32 * k, *y as f32 * k)).collect();
        self.cv.fill_poly(&v, rgb, a);
    }
    /// A filled round dot.
    fn dot(&mut self, cx: f64, cy: f64, r: f64, rgb: u32) {
        let pts: Vec<(f64, f64)> = (0..24).map(|i| {
            let a = i as f64 / 24.0 * std::f64::consts::TAU;
            (cx + r * a.cos(), cy + r * a.sin())
        }).collect();
        self.poly(&pts, rgb, 1.0);
    }
    /// The small "⋯" button that opens a tab's menu.
    fn more_button(&mut self, x: f64, y: f64, which: u8) {
        let on = popup_is(which);
        self.fill(x, y, 44.0, 30.0, if on { 0x18212B } else { 0x0B0F14 });
        self.border(x, y, 44.0, 30.0, if on { lime() } else { LINE2 });
        for k in 0..3 {
            self.dot(x + 15.0 + k as f64 * 7.0, y + 15.0, 1.8, TEXT);
        }
        self.hit(x, y, 44.0, 30.0, Act::Popup(which));
    }
    /// A small menu under a button, its right edge at `right`: one row per item.
    fn menu(&mut self, right: f64, y: f64, items: &[(String, Act, u32)]) {
        let w = items.iter().map(|(t, _, _)| self.width(t, Face::Medium, 13.0)).fold(160.0f64, f64::max) + 36.0;
        let h = items.len() as f64 * 34.0 + 8.0;
        let x = right - w;
        self.fill(x - 3.0, y - 3.0, w + 6.0, h + 6.0, 0x000000);
        self.fill(x, y, w, h, 0x141C25);
        self.border(x, y, w, h, 0x2E3A48);
        self.hit(x, y, w, h, Act::Noop);
        for (i, (t, a, rgb)) in items.iter().enumerate() {
            let ry = y + 4.0 + i as f64 * 34.0;
            self.text(x + 18.0, ry, w - 30.0, 34.0, t, Face::Medium, 13.0, *rgb, LEFT);
            self.hit(x + 2.0, ry, w - 4.0, 34.0, a.clone());
        }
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

/// The small menu or panel open over a tab, if any (see Act::Popup).
static POPUP: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
const POP_HIST: u8 = 1;
const POP_BENCH: u8 = 2;
const POP_RUN: u8 = 3;
const POP_GAMES: u8 = 4;
const POP_ROW: u8 = 5;
/// The benchmark run whose own menu is open (POP_ROW).
static BENCH_ROW: std::sync::Mutex<Option<i64>> = std::sync::Mutex::new(None);
/// Start run: once (1) or three times (3).
static BENCH_TIMES: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(1);

fn popup_is(which: u8) -> bool {
    POPUP.load(std::sync::atomic::Ordering::Relaxed) == which
}

/// What a click does to an open menu: these leave it open (choices made in
/// it, a delete waiting for its second click), anything else closes it.
fn keeps_popup(a: &Act) -> bool {
    matches!(a, Act::Popup(_) | Act::Noop | Act::HistDelete | Act::PatchNotes | Act::BenchLen(_) | Act::BenchTimes(_) | Act::BenchRow(_) | Act::EditLabel)
}

/// History's games list: the search typed and the order (0 last played,
/// 1 most played, 2 A to Z).
static HIST_SEARCH: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
static HIST_SORT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
const HIST_PER: usize = 12;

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


fn hist_list(p: &mut P, all: &[history::Game], key: &str, v: &history::View, ed: &Editing) {
    let (x, y, w, h) = (32.0, 116.0, 300.0, 804.0);
    // search and order
    let typing = matches!(ed, Editing::HistSearch(_));
    let q = match ed { Editing::HistSearch(t) => t.clone(), _ => HIST_SEARCH.lock().unwrap().clone() };
    let shown_list = hist_shown(all, &q);
    let games = &shown_list[..];
    let head = if q.trim().is_empty() { format!("YOUR GAMES \u{b7} {}", all.len()) } else { format!("YOUR GAMES \u{b7} {} OF {}", games.len(), all.len()) };
    p.text(x, y, 200.0, 16.0, &head, Face::Semi, 10.5, FAINT, LEFT);
    let sort = HIST_SORT.load(std::sync::atomic::Ordering::Relaxed);
    let sl = format!("{} \u{25bc}", ["LAST PLAYED", "MOST PLAYED", "A TO Z"][sort as usize % 3]);
    let sw = p.width(&sl, Face::Semi, 10.5);
    p.text(x + w - sw - 4.0, y, sw + 4.0, 16.0, &sl, Face::Semi, 10.5, MUTED, LEFT);
    p.hit(x + w - sw - 10.0, y - 4.0, sw + 14.0, 24.0, Act::HistSort((sort + 1) % 3));
    p.fill(x, y + 24.0, w, 30.0, if typing { 0x121A23 } else { 0x0E1319 });
    p.border(x, y + 24.0, w, 30.0, if typing { lime() } else { LINE2 });
    let qs = if typing { format!("{q}|") } else if q.is_empty() { "search your games".into() } else { q.clone() };
    p.text(x + 10.0, y + 24.0, w - 20.0, 30.0, &qs, Face::Medium, 12.0, if q.is_empty() && !typing { FAINT } else { TEXT }, LEFT);
    p.hit(x, y + 24.0, w, 30.0, Act::EditHistSearch);
    let per = HIST_PER;
    let rh = 56.0;
    let ly = y + 62.0;
    let first = v.list.min(games.len().saturating_sub(per));
    if games.len() > per {
        p.scrollbar(x + w - 4.0, ly, per as f64 * rh, first, per, games.len());
    }
    p.wheel(x, ly, w, per as f64 * rh, Act::HistList(1), rh);
    if games.is_empty() {
        p.text(x + 14.0, ly + 12.0, w - 28.0, 20.0, "No game matches", Face::Medium, 12.5, MUTED, LEFT);
    }
    for (i, g) in games.iter().skip(first).take(per).enumerate() {
        let gy = ly + i as f64 * rh;
        if g.key == key {
            p.fill(x, gy, w - 8.0, rh, 0x121A23);
            p.fill(x, gy, 3.0, rh, lime());
        }
        p.fill(x, gy + rh, w - 8.0, 1.0, LINE3);
        // real FPS from the first session to the latest
        let (t, c) = match g.trend.first().zip(g.trend.last()).filter(|_| g.trend.len() >= 2).and_then(|(a, b)| pct(*a, *b)) {
            Some(c) if c >= 0.5 => (format!("\u{25b2} {c:.0}%"), C_OK),
            Some(c) if c <= -0.5 => (format!("\u{25bc} {:.0}%", -c), 0xFF8A80),
            Some(_) => ("steady".into(), MUTED),
            None => ("new".into(), FAINT),
        };
        let tw = p.width(&t, Face::Bold, 12.0);
        p.text(x + w - 22.0 - tw, gy, tw + 4.0, rh, &t, Face::Bold, 12.0, c, LEFT);
        p.text(x + 16.0, gy + 9.0, w - tw - 50.0, 20.0, &g.title, Face::Semi, 14.5, TEXT, LEFT);
        p.text(x + 16.0, gy + 30.0, w - tw - 50.0, 16.0, &history::played(g.secs), Face::Medium, 11.5, MUTED, LEFT);
        p.hit(x, gy, w - 8.0, rh, Act::HistGame(g.key.clone()));
    }
    p.text(x, y + h - 22.0, w, 16.0, "\u{25b2} \u{25bc} real FPS since the first session \u{b7} saved on this PC only", Face::Medium, 11.0, FAINT, LEFT);
}


/// Something that changed between two sessions: a game patch, a driver, Windows.
struct Change {
    at: usize,     // the session it came before (index into the sessions)
    label: String, // "New driver 591.59", "Game update 1.2.4"...
    url: String,   // the Steam patch notes, when found
}

fn changes(sel: &[&history::Sess], notes: &[crate::patches::Note]) -> Vec<Change> {
    let mut out = Vec::new();
    let mut used: Vec<&str> = Vec::new();
    for i in 1..sel.len() {
        let (a, b) = (sel[i - 1], sel[i]);
        let (ka, kb) = (a.version_key(), b.version_key());
        if !ka.is_empty() && !kb.is_empty() && ka != kb {
            // the newest patch note from around the time the version changed,
            // and each note confirms one patch only
            let note = notes.iter().filter(|n| n.patch && n.t > a.start - 86400 && n.t <= b.start + 86400 && !used.contains(&n.url.as_str())).last();
            if let Some(n) = note {
                used.push(n.url.as_str());
            }
            out.push(Change { at: i, label: format!("Game update {}", b.version_text()), url: note.map(|n| n.url.clone()).unwrap_or_default() });
        } else if ka.is_empty() || kb.is_empty() {
            // no version on disk to compare: Steam's note alone says a patch came out
            if let Some(n) = notes.iter().filter(|n| n.patch && n.t > a.end() && n.t <= b.start).last() {
                out.push(Change { at: i, label: "Steam patch notes posted".into(), url: n.url.clone() });
            }
        }
        if !a.driver.is_empty() && !b.driver.is_empty() && a.driver != b.driver {
            out.push(Change { at: i, label: format!("New driver {}", b.driver), url: String::new() });
        }
        if !a.os.is_empty() && !b.os.is_empty() && a.os != b.os {
            out.push(Change { at: i, label: "Windows update".into(), url: String::new() });
        }
    }
    out
}


/// One point on the History chart: a day, or a month (which opens on a click).
struct Bucket {
    label: String,
    days: Vec<usize>, // into history::Days::days
    month: Option<(i32, u32)>,
}

/// The chart's points for the stretch in view.
fn hist_buckets(dd: &history::Days, v: &history::View) -> Vec<Bucket> {
    let days = &dd.days;
    let mon = history::MONTHS;
    let of = |f: &dyn Fn(&history::Day) -> bool| -> Vec<usize> { (0..days.len()).filter(|&i| f(&days[i])).collect() };
    // nothing past today
    let (ty, tm, _, _, _, _) = history::local(history::unix_now());
    match v.level {
        // every month from the first played to the last
        0 => {
            let (Some(a), Some(b)) = (days.first(), days.last()) else { return Vec::new() };
            let (t0, t1) = (a.y * 12 + a.m as i32 - 1, b.y * 12 + b.m as i32 - 1);
            (t0..=t1).map(|t| {
                let (y, m) = (t.div_euclid(12), t.rem_euclid(12) as u32 + 1);
                let label = if m == 1 || t == t0 { format!("{} {y}", mon[m as usize - 1]) } else { mon[m as usize - 1].to_string() };
                Bucket { label, days: of(&|d| d.y == y && d.m == m), month: Some((y, m)) }
            }).collect()
        }
        // a year's months
        1 => {
            let last = if v.year == ty { tm } else { 12 };
            (1..=last).map(|m| Bucket { label: mon[m as usize - 1].into(), days: of(&|d| d.y == v.year && d.m == m), month: Some((v.year, m)) }).collect()
        }
        // a week's seven days
        2 => {
            let (y, m, d) = v.wk;
            let n0 = history::day_num(y, m, d);
            (0..7).map(|k| {
                let (yy, mm, dd2) = history::date_of(n0 + k);
                Bucket { label: format!("{} {dd2}", history::DAYS[((k + 1) % 7) as usize]), days: of(&|x| (x.y, x.m, x.d) == (yy, mm, dd2)), month: None }
            }).collect()
        }
        // a month's days played
        _ => of(&|d| d.y == v.year && d.m == v.month).into_iter().map(|i| Bucket { label: days[i].d.to_string(), days: vec![i], month: None }).collect(),
    }
}

/// The view a game opens on: the latest month played.
fn hist_fit(v: &mut history::View, dd: &history::Days) {
    let Some(b) = dd.days.last() else { return };
    v.level = 3;
    v.year = b.y;
    v.month = b.m;
    v.wk = history::monday_of(b.y, b.m, b.d);
    v.sel = None;
    v.page = 0;
}

fn sum_of(dd: &history::Days, ds: &[usize]) -> history::Sum {
    history::merge(ds.iter().map(|&i| &dd.days[i].sum))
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
        STYLES[(st.style_all.max(0) as usize).min(STYLES.len() - 1)].to_string()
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


/// The Games list's search, the row under the mouse (its key) and where
/// each row sits on screen (for the hint under the mouse).
static GAMES_SEARCH: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
static GAMES_HOVER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static GAMES_ROWS: std::sync::Mutex<Vec<(RECT, String)>> = std::sync::Mutex::new(Vec::new());

/// The mouse moved on the Games tab: true when it's over a different row.
fn games_hover_at(x: i32, y: i32) -> bool {
    let now = GAMES_ROWS.lock().unwrap().iter().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, k)| k.clone());
    let mut g = GAMES_HOVER.lock().unwrap();
    if *g != now {
        *g = now;
        return true;
    }
    false
}

/// When SCAN FOR GAMES was last pressed.
pub(super) static GAMES_SCANNED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

fn games_list(p: &mut P, st: &Settings, games: &[crate::games::Game], ed: &Editing) {
    let (list, active, playing) = {
        let pr = settings::profiles().lock().unwrap();
        (pr.list.clone(), pr.active.clone(), pr.game.clone())
    };
    let (x, w) = (32.0, 1536.0);
    // the top rows stay put while the games scroll under them
    let sc = GAMES_SCROLL.with(|c| c.get());
    let typing = matches!(ed, Editing::GamesSearch(_));
    let q = match ed { Editing::GamesSearch(t) => t.clone(), _ => GAMES_SEARCH.lock().unwrap().clone() };
    let ql = q.trim().to_lowercase();
    let running = |g: &crate::games::Game| playing.as_deref().map_or(false, |k| k == g.key || g.exes.iter().any(|e| e == k));
    let has_prof = |g: &crate::games::Game| list.iter().any(|pf| pf.key == g.key);
    // search, filter, feature, then the sort (the running game first)
    let mut shown: Vec<&crate::games::Game> = games.iter().filter(|g| ql.is_empty() || g.title.to_lowercase().contains(&ql))
        .filter(|g| match st.games_filter { 1 => g.played > 0.0, 2 => has_prof(g), _ => true })
        .filter(|g| st.games_feat == 0 || game_feats(g).iter().any(|(n, _)| feat_matches(st.games_feat, n)))
        .collect();
    shown.sort_by(|a, b| {
        running(b).cmp(&running(a)).then_with(|| match st.games_sort {
            1 => b.played.partial_cmp(&a.played).unwrap_or(std::cmp::Ordering::Equal),
            2 => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
            // last played, then the never played A to Z
            _ => b.last.cmp(&a.last).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
        })
    });
    let top = 200.0;
    let hover = GAMES_HOVER.lock().unwrap().clone();
    let mut rows: Vec<(RECT, String)> = Vec::new();
    let mut hint: Option<(f64, &crate::games::Game)> = None;
    if st.games_grid {
        // ---- picture cards, four a row ----
        let cols = 4usize;
        let gap = 16.0;
        let cw = (w - gap * (cols as f64 - 1.0)) / cols as f64;
        let ph = 140.0;
        let ch = ph + 82.0;
        if shown.is_empty() && !games.is_empty() {
            p.text(x, top, 600.0, 24.0, "No game matches", Face::Medium, 13.0, MUTED, LEFT);
        }
        let mut yy = top;
        for (i, g) in shown.iter().enumerate() {
            let (cx, cy) = (x + (i % cols) as f64 * (cw + gap), top + (i / cols) as f64 * (ch + gap));
            yy = cy + ch;
            let on = hover.as_deref() == Some(g.key.as_str());
            let now = running(g);
            p.fill(cx, cy, cw, ch, if on { 0x121A23 } else { CARD });
            // the picture: the store banner or wide background, else the icon
            p.game_thumb(cx, cy, cw, ph, &g.key, &g.title, &[crate::art::Kind::Banner, crate::art::Kind::Hero]);
            if now {
                let t = "RUNNING NOW";
                let tw = p.width(t, Face::Bold, 10.0) + 14.0;
                p.fill(cx + 8.0, cy + 8.0, tw, 20.0, C_OK);
                p.text(cx + 8.0, cy + 8.0, tw, 20.0, t, Face::Bold, 10.0, INK, CENTRE);
            }
            let launcher = if g.launcher.is_empty() { "Played" } else { g.launcher.as_str() };
            let lw = p.width(launcher, Face::Semi, 10.5) + 14.0;
            p.fill(cx + 8.0, cy + ph - 28.0, lw, 20.0, 0x000000);
            p.text(cx + 8.0, cy + ph - 28.0, lw, 20.0, launcher, Face::Semi, 10.5, 0xE6EDF3, CENTRE);
            // name, play time and when, and a profile mark
            p.text(cx + 12.0, cy + ph + 8.0, cw - 24.0, 24.0, &g.title, Face::Semi, 15.0, TEXT, LEFT);
            let when = match (g.played > 0.0, g.last > 0) {
                (true, true) => format!("{} \u{b7} {}", history::played(g.played), history::ago(g.last)),
                (true, false) => history::played(g.played),
                _ => "Not played yet".to_string(),
            };
            p.text(cx + 12.0, cy + ph + 32.0, cw - 110.0, 18.0, &when, Face::Medium, 12.0, if g.played > 0.0 { MUTED } else { FAINT }, LEFT);
            if let Some(pf) = list.iter().find(|pf| pf.key == g.key) {
                let (t, c) = if !pf.auto { ("PROFILE \u{b7} OFF", FAINT) }
                    else if now && active.as_deref() == Some(g.key.as_str()) { ("PROFILE \u{b7} ON", lime()) } else { ("PROFILE", lime()) };
                let tw = p.width(t, Face::Bold, 10.0);
                p.dot(cx + cw - 20.0 - tw, cy + ph + 41.0, 3.0, c);
                p.text(cx + cw - 12.0 - tw, cy + ph + 32.0, tw, 18.0, t, Face::Bold, 10.0, c, RIGHT);
            }
            // up to three features, the ones used last time first (green)
            let fs = game_feats(g);
            let mut fx = cx + 12.0;
            let room = cx + cw - 12.0;
            let more_w = p.width("+9", Face::Bold, 10.0) + 14.0;
            for (k, (n, used)) in fs.iter().enumerate() {
                let lab = n.to_uppercase();
                let tw = p.width(&lab, Face::Bold, 10.0) + 12.0;
                let left = fs.len() - k;
                if k >= 3 || fx + tw + if left > 1 { more_w + 6.0 } else { 0.0 } > room {
                    let t = format!("+{left}");
                    let mw = p.width(&t, Face::Bold, 10.0) + 12.0;
                    p.border(fx, cy + ph + 56.0, mw, 18.0, LINE2);
                    p.text(fx, cy + ph + 56.0, mw, 18.0, &t, Face::Bold, 10.0, FAINT, CENTRE);
                    break;
                }
                if *used {
                    p.fill(fx, cy + ph + 56.0, tw, 18.0, 0x1E3A12);
                    p.text(fx, cy + ph + 56.0, tw, 18.0, &lab, Face::Bold, 10.0, lime(), CENTRE);
                } else {
                    let col = crate::tech::colour(n);
                    p.border(fx, cy + ph + 56.0, tw, 18.0, col);
                    p.text(fx, cy + ph + 56.0, tw, 18.0, &lab, Face::Bold, 10.0, col, CENTRE);
                }
                fx += tw + 6.0;
            }
            p.border(cx, cy, cw, ch, if now { C_OK } else if on { 0x3A4656 } else { LINE });
            if now {
                p.border(cx + 1.0, cy + 1.0, cw - 2.0, ch - 2.0, C_OK);
            }
            p.hit(cx, cy, cw, ch, Act::GameOpen(g.key.clone()));
            rows.push((RECT { left: p.s(cx), top: p.s(cy - sc), right: p.s(cx + cw), bottom: p.s(cy + ch - sc) }, g.key.clone()));
        }
        p.text(x, yy + 14.0, 800.0, 18.0, "Click a game for its details, requirements, tech and profile", Face::Medium, 11.5, FAINT, LEFT);
        p.maxy = p.maxy.max(yy + 50.0);
    } else {
        // the games: name, played, last played, profile
        let mut yy = top;
        let cols: [(&str, f64); 4] = [("GAME", x + 16.0), ("PLAYED", x + 880.0), ("LAST PLAYED", x + 1090.0), ("PROFILE", x + 1340.0)];
        for (l, cx) in cols {
            p.text(cx, yy, 200.0, 16.0, l, Face::Semi, 11.0, FAINT, LEFT);
        }
        yy += 24.0;
        p.fill(x, yy, w, 1.0, LINE);
        let rh = 54.0;
        if shown.is_empty() && !games.is_empty() {
            p.text(x + 16.0, yy + 12.0, 600.0, 24.0, "No game matches", Face::Medium, 13.0, MUTED, LEFT);
        }
        for g in &shown {
            let on = hover.as_deref() == Some(g.key.as_str());
            if on {
                p.fill(x, yy + 1.0, w, rh - 1.0, 0x121A23);
                hint = Some((yy, g));
            }
            p.hit(x, yy, w, rh, Act::GameOpen(g.key.clone()));
            rows.push((RECT { left: p.s(x), top: p.s(yy - sc), right: p.s(x + w), bottom: p.s(yy + rh - sc) }, g.key.clone()));
            let now = playing.as_deref().map_or(false, |k| k == g.key || g.exes.iter().any(|e| e == k));
            p.text(x + 16.0, yy, 820.0, rh, &g.title, Face::Semi, 16.0, TEXT, LEFT);
            if now {
                let tw = p.width(&g.title, Face::Semi, 16.0);
                p.dot(x + 30.0 + tw, yy + rh / 2.0, 3.5, C_OK);
                p.text(x + 38.0 + tw, yy, 140.0, rh, "RUNNING NOW", Face::Bold, 11.0, C_OK, LEFT);
            }
            p.text(x + 880.0, yy, 180.0, rh, &if g.played > 0.0 { history::played(g.played) } else { "\u{2013}".into() }, Face::Medium, 14.5, TEXT, LEFT);
            p.text(x + 1090.0, yy, 220.0, rh, &if g.last > 0 { history::ago(g.last) } else { "Not yet".into() }, Face::Medium, 14.5,
                   if g.last > 0 { TEXT } else { FAINT }, LEFT);
            // only a game with a profile shows anything here
            if let Some(pf) = list.iter().find(|pf| pf.key == g.key) {
                let (t, c, ink) = if pf.auto {
                    (if now && active.as_deref() == Some(g.key.as_str()) { "PROFILE \u{b7} ON" } else { "PROFILE" }, lime(), INK)
                } else {
                    ("PROFILE \u{b7} OFF", 0x2A3441, TEXT)
                };
                let tw = p.width(t, Face::Bold, 11.0) + 16.0;
                p.fill(x + 1340.0, yy + (rh - 22.0) / 2.0, tw, 22.0, c);
                p.text(x + 1340.0, yy + (rh - 22.0) / 2.0, tw, 22.0, t, Face::Bold, 11.0, ink, CENTRE);
            }
            p.text(x + w - 30.0, yy, 16.0, rh, "\u{203a}", Face::Medium, 16.0, if on { TEXT } else { FAINT }, CENTRE);
            p.fill(x, yy + rh, w, 1.0, LINE3);
            yy += rh;
        }
        p.text(x, yy + 14.0, 800.0, 18.0, "Click a game for its details, requirements, tech and profile", Face::Medium, 11.5, FAINT, LEFT);
        p.maxy = p.maxy.max(yy + 50.0);
    }
    *GAMES_ROWS.lock().unwrap() = rows;

    // under the mouse: where it's from and what it ships
    if let Some((ry, g)) = hint {
        let mut bits: Vec<String> = Vec::new();
        if !g.launcher.is_empty() { bits.push(g.launcher.clone()); } else { bits.push("Found while games ran".into()); }
        if !g.version.is_empty() { bits.push(g.version.clone()); }
        if g.size_gb.is_some() { bits.push(size_text(g.size_gb)); }
        if let Some(r) = crate::games::peek(&g.appid).map(|d| d.release.clone()).filter(|r| !r.is_empty()) { bits.push(format!("released {r}")); }
        let tech: Vec<String> = game_tech(g).into_iter().map(|(n, _)| n).collect();
        let t = bits.join(" \u{b7} ");
        let tw = p.width(&t, Face::Medium, 12.0);
        let techw: f64 = tech.iter().map(|n| p.width(&n.to_uppercase(), Face::Bold, 10.5) + 18.0).sum();
        let hx = x + 16.0 + p.width(&g.title, Face::Semi, 16.0).min(560.0) + if playing.as_deref().map_or(false, |k| k == g.key) { 150.0 } else { 24.0 };
        let hwid = tw + techw + 28.0;
        p.fill(hx - 2.0, ry + 11.0, hwid + 4.0, 34.0, 0x000000);
        p.fill(hx, ry + 13.0, hwid, 30.0, 0x141C25);
        p.border(hx, ry + 13.0, hwid, 30.0, 0x2E3A48);
        p.text(hx + 12.0, ry + 13.0, tw + 4.0, 30.0, &t, Face::Medium, 12.0, 0xC9D1D9, LEFT);
        let mut tx = hx + 20.0 + tw;
        for n in tech {
            let lab = n.to_uppercase();
            let w2 = p.width(&lab, Face::Bold, 10.5) + 12.0;
            p.border(tx, ry + 20.0, w2, 16.0, crate::tech::colour(&n));
            p.text(tx, ry + 20.0, w2, 16.0, &lab, Face::Bold, 10.5, crate::tech::colour(&n), CENTRE);
            tx += w2 + 6.0;
        }
    }


    // ---- the top rows, pinned: drawn last, over the games scrolled under them ----
    let hy = 112.0 + sc;
    p.fill(0.0, 98.0 + sc, x + w + 40.0, top - 108.0, BG);
    p.hit(0.0, 98.0 + sc, x + w + 40.0, top - 108.0, Act::Noop);
    // one quiet line: how many, and what games without a profile use
    let head = if games.is_empty() && crate::games::scanning() { "Looking for games\u{2026}".to_string() }
        else { format!("{} game{} installed \u{b7} games without a profile use your normal settings", games.len(), if games.len() == 1 { "" } else { "s" }) };
    p.text(x, hy, 900.0, 30.0, &head, Face::Medium, 13.5, MUTED, LEFT);
    let hw = p.width(&head, Face::Medium, 13.5);
    let link = "Edit normal settings \u{203a}";
    let lw = p.width(link, Face::Semi, 13.0);
    p.text(x + hw + 12.0, hy, lw + 4.0, 30.0, link, Face::Semi, 13.0, lime(), LEFT);
    p.hit(x + hw + 6.0, hy, lw + 14.0, 30.0, Act::Tab(0));
    // search and the menu
    let mx = x + w - 44.0;
    p.more_button(mx, hy, POP_GAMES);
    let (sx, sw) = (mx - 10.0 - 280.0, 280.0);
    // SCAN FOR GAMES: read every launcher's list again now (read only)
    {
        let busy = crate::games::scanning();
        // a few seconds after a scan: how many it found
        let just = GAMES_SCANNED.lock().unwrap().map_or(false, |t| t.elapsed().as_secs() < 4);
        let found = format!("FOUND {} GAME{}", games.len(), if games.len() == 1 { "" } else { "S" });
        let lab = if busy { "SCANNING\u{2026}" } else if just { found.as_str() } else { "SCAN FOR GAMES" };
        let bw = 150.0;
        p.button(sx - 10.0 - bw, hy, bw, 30.0, lab, busy, 10.5, if busy { Act::Nothing } else { Act::GamesScan });
    }
    p.fill(sx, hy, sw, 30.0, if typing { 0x121A23 } else { 0x0E1319 });
    p.border(sx, hy, sw, 30.0, if typing { lime() } else { LINE2 });
    let qs = if typing { format!("{q}|") } else if q.is_empty() { "search games".into() } else { q.clone() };
    p.text(sx + 10.0, hy, sw - 20.0, 30.0, &qs, Face::Medium, 12.0, if q.is_empty() && !typing { FAINT } else { TEXT }, LEFT);
    p.hit(sx, hy, sw, 30.0, Act::EditGamesSearch);
    // the second row: which games, the feature, the sort, and cards or list
    let ry = hy + 40.0;
    let mut bx = x;
    for (i, l) in ["ALL", "PLAYED", "WITH A PROFILE"].iter().enumerate() {
        let bw = p.width(l, Face::Bold, 10.5) + 28.0;
        p.button(bx, ry, bw, 28.0, l, st.games_filter == i as i32, 10.5, Act::GamesFilter(i as i32));
        bx += bw + 6.0;
    }
    bx += 14.0;
    let feat = ["ANY FEATURE", "DLSS", "FSR", "XESS", "FRAME GENERATION"][st.games_feat.clamp(0, 4) as usize];
    let fl = format!("{feat} \u{25be}");
    let fw = 190.0;
    p.button(bx, ry, fw, 28.0, &fl, st.games_feat > 0, 10.5, Act::GamesFeat);
    bx += fw + 6.0;
    let sort = ["SORT: LAST PLAYED", "SORT: MOST PLAYED", "SORT: A TO Z"][st.games_sort.clamp(0, 2) as usize];
    let sl = format!("{sort} \u{25be}");
    p.button(bx, ry, 200.0, 28.0, &sl, false, 10.5, Act::GamesSort);
    let tx = x + w - 150.0;
    p.button(tx, ry, 72.0, 28.0, "CARDS", st.games_grid, 10.5, Act::GamesGrid(true));
    p.button(tx + 78.0, ry, 72.0, 28.0, "LIST", !st.games_grid, 10.5, Act::GamesGrid(false));

    // once: what FrameLens reads to show a game's settings
    if !st.set_seen {
        let (bw, bh) = (470.0, 92.0);
        let (bx, by) = (x + w - bw, 900.0 - bh + sc);
        p.fill(bx - 3.0, by - 3.0, bw + 6.0, bh + 6.0, 0x000000);
        p.fill(bx, by, bw, bh, 0x141C25);
        p.border(bx, by, bw, bh, 0x3A5A1A);
        p.hit(bx, by, bw, bh, Act::Noop);
        p.text(bx + 16.0, by + 10.0, 60.0, 20.0, "NEW", Face::Bold, 10.5, lime(), LEFT);
        p.text(bx + 16.0, by + 30.0, bw - 32.0, 20.0, "Beta: FrameLens reads games' settings files: read only, never sent.", Face::Medium, 12.0, TEXT, LEFT);
        p.button(bx + bw - 166.0, by + bh - 34.0, 70.0, 24.0, "MORE", false, 10.0, Act::SetMore);
        p.button(bx + bw - 88.0, by + bh - 34.0, 72.0, 24.0, "GOT IT", true, 10.0, Act::SetSeen);
    }

    if popup_is(POP_GAMES) {
        let busy = settings::scanning();
        let back = settings::restored();
        let note = match settings::last_scan() {
            Some((t, _)) if !back.is_empty() => format!("Checked {}: profile put back for {}", history::clock(t), back.join(", ")),
            Some((t, r)) if r.is_empty() => format!("Checked {}: nothing uninstalled", history::clock(t)),
            Some((t, r)) => format!("Checked {}: profile taken off {}", history::clock(t), r.join(", ")),
            None => "Checked by itself every half hour".to_string(),
        };
        let items: Vec<(String, Act, u32)> = vec![
            (if busy { "Checking\u{2026}".into() } else { "Check for uninstalled games".into() }, if busy { Act::Noop } else { Act::ProfRescan }, TEXT),
            (note, Act::Noop, FAINT),
        ];
        p.menu(mx + 44.0, hy + 34.0, &items);
    }
}

/// A game's features for its card: what it ships (DLSS, FSR, XeSS, frame
/// generation, Reflex and the like), each marked when the last time it was
/// played used it. Used ones first.
fn game_feats(g: &crate::games::Game) -> Vec<(String, bool)> {
    let last = history::load(&g.key).last().cloned();
    let up = last.as_ref().map(|s| s.up.to_uppercase()).unwrap_or_default();
    let fg = last.as_ref().map(|s| s.fg.clone()).unwrap_or_default();
    let lat = last.as_ref().map(|s| format!("{} {}", s.lat_src, s.lowlat).to_uppercase()).unwrap_or_default();
    let mut v: Vec<(String, bool)> = game_tech(g).into_iter().map(|(n, _)| {
        let u = n.to_uppercase();
        let used = if u.ends_with(" FG") { !fg.is_empty() && (up.is_empty() || up.starts_with(u.trim_end_matches(" FG"))) }
            else if ["DLSS", "FSR", "XESS"].contains(&u.as_str()) { up.starts_with(&u) }
            else if u == "DLSS RR" { false }
            else { lat.contains(&u) };
        (n, used)
    }).collect();
    v.dedup_by(|a, b| a.0 == b.0);
    v.sort_by_key(|(_, used)| !*used);
    v
}

/// Does a feature name match the Games tab's feature filter?
fn feat_matches(f: i32, n: &str) -> bool {
    let u = n.to_uppercase();
    match f {
        1 => u.starts_with("DLSS"),
        2 => u.starts_with("FSR"),
        3 => u.starts_with("XESS"),
        4 => u.ends_with(" FG"),
        _ => true,
    }
}

/// What a game ships (upscalers, frame generation) and whether it's been seen
/// with Reflex on. Read from its folder in the background; empty until then.
fn game_tech(g: &crate::games::Game) -> crate::tech::Tech {
    let mut t = if g.folder.is_empty() { crate::tech::of_key(&g.key) } else { crate::tech::of_dir(&g.folder, &g.version) }
        .unwrap_or_default();
    if crate::tech::had_reflex(&g.key, &g.exes) {
        t.push(("Reflex".into(), String::new()));
    }
    if crate::tech::had_xell(&g.key, &g.exes) {
        t.push(("XeLL".into(), String::new()));
    }
    // AMD Anti-Lag 2 last, with the other low latency tags: found in its exe,
    // or on FrameLens's list of games that have it
    let al = t.iter().position(|(n, _)| n == crate::tech::AL2).map(|i| t.remove(i))
        .or_else(|| crate::tech::al2_known(&g.key, &g.exes).then(|| (crate::tech::AL2.to_string(), "list".to_string())));
    if let Some(a) = al {
        t.push(a);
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
    let mut set = settings_rows(um.as_ref());
    if um.is_some() {
        // the game has Anti-Lag 2 but its settings file doesn't say if it's on
        let al_set = set.iter().any(|(k, v)| *k == "Low latency" && v.contains("Anti-Lag"));
        if !al_set && t.iter().any(|(n, _)| n == crate::tech::AL2) {
            set.push(("Anti-Lag 2", "Not saved".into()));
        }
        // the driver's Anti-Lag, on AMD cards (beta)
        if let Some(d) = crate::amd::driver_antilag() {
            set.push(("Driver Anti-Lag", d.text().into()));
        }
    }
    let no_mode = false;
    // playing now: whether V-Sync is really on, from the frames
    let sv = live.as_ref().map(crate::overlay::sync_view).filter(|v| v.on.is_some() || v.cap.is_some());
    let extra = if no_mode { 34.0 } else { 0.0 } + if sv.is_some() { 26.0 } else { 0.0 } + if sv.as_ref().map_or(false, |v| v.gsync) { 22.0 } else { 0.0 };
    let set_h = if um.is_some() { ((set.len() + 1) / 2) as f64 * 22.0 + 50.0 } else { 52.0 } + extra;
    let h = 46.0 + rows * 26.0 + 14.0 + set_h + 34.0;
    p.card(x, y, w, h, CARD, LINE);
    p.text(x + 16.0, y + 14.0, 300.0, 18.0, "TECH IN THIS GAME", Face::Bold, 12.0, TEXT, LEFT);
    if t.is_empty() {
        let why = if g.folder.is_empty() { "Run it once with FrameLens open and its folder is looked through." }
                  else { "None found in its folder (or still looking)." };
        p.text(x + 16.0, y + 44.0, w - 32.0, 20.0, why, Face::Medium, 12.0, MUTED, LEFT);
    }
    for (i, (n, v)) in t.iter().enumerate() {
        let yy = y + 44.0 + i as f64 * 26.0;
        let c = crate::tech::colour(n);
        p.fill(x + 16.0, yy + 6.0, 8.0, 8.0, c);
        let full = match n.as_str() {
            "DLSS" => "DLSS Super Resolution", "DLSS FG" => "DLSS Frame Generation", "DLSS RR" => "DLSS Ray Reconstruction",
            "FSR" => "AMD FSR", "XeSS" => "Intel XeSS", "XeSS FG" => "XeSS Frame Generation", "Reflex" => "NVIDIA Reflex", "XeLL" => "Intel XeLL",
            "Anti-Lag 2" => "AMD Anti-Lag 2", o => o,
        };
        p.text(x + 32.0, yy, 220.0, 20.0, full, Face::Semi, 12.0, TEXT, LEFT);
        // on now: frame generation and Reflex can be seen in the frames
        let on = live.as_ref().map_or(false, |f| match n.as_str() {
            "Reflex" => f.lat_src == 1,
            "XeLL" => f.lat_src == 3,
            "DLSS FG" => f.fg.is_some() && f.fg_name.as_deref().map_or(false, |m| m.contains("DLSS")),
            "XeSS FG" => f.fg.is_some() && f.fg_name.as_deref().map_or(false, |m| m.contains("XeSS")),
            "FSR" => f.fg.is_some() && f.fg_name.as_deref().map_or(false, |m| m.contains("FSR")),
            _ => false,
        });
        // Anti-Lag 2: on when the game's settings file says so
        let on = on || (n == crate::tech::AL2 && live.is_some() && um.as_ref().map_or(false, |u| u.other_latency.contains(&"Anti-Lag 2")));
        let right = if on { "ON NOW".to_string() } else if n == "Reflex" || n == "XeLL" { "seen in use".into() }
                    else if n == crate::tech::AL2 { if v == "list" { "on FrameLens's list".into() } else { "in the game's exe".into() } }
                    else if v.is_empty() { "found".into() } else { format!("v{v}") };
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
            p.text(x + 16.0, sy + 30.0, w - 32.0, 18.0, "Reading games' settings files is off (App settings, Games).", Face::Medium, 11.5, MUTED, LEFT);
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
    let body = format!("Game: {game}\n\nWhat isn't read (frame limit, V-Sync, window mode or quality), and what it's set to in the game's menu:\n\nPaste the contents of \"{game}.txt\" from FrameLens's settings log folder below (App settings, Games, OPEN FOLDER):\n\n");
    let url = format!("https://github.com/nyessien/FrameLensFPS/issues/new?title={}&body={}", enc(&title), enc(&body));
    unsafe {
        ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&url).as_ptr(), null(), null(), SW_SHOWNORMAL);
    }
}

/// The bug report form (Google Forms), filled in with what FrameLens knows
/// about this PC so the person doesn't have to look it up. It opens in the
/// browser; nothing is sent unless they press Submit there.
const BUG_FORM: &str = "https://docs.google.com/forms/d/e/1FAIpQLSd3lvsl8_toFToMR9cJ_uJhUn8JCZzhT57xHeXQfsajP9XPvw/viewform";
const FAQ_PAGE: &str = "https://nyessien.github.io/FrameLensFPS/faq.html";

fn open_link(url: &str) {
    unsafe {
        ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL);
    }
}

pub(super) fn report_bug() {
    let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let os = crate::patches::os_build();
    // builds from 22000 are Windows 11
    let build: u32 = os.split(|c: char| !c.is_ascii_digit()).next().and_then(|b| b.parse().ok()).unwrap_or(0);
    let windows = match build {
        0 => "Windows".to_string(),
        b if b >= 22000 => format!("Windows 11, build {os}"),
        _ => format!("Windows 10, build {os}"),
    };
    let parts = [hw.gpu_full.trim(), hw.cpu_full.trim()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" / ");
    let url = format!("{BUG_FORM}?usp=pp_url&entry.32497456={}&entry.1028162957={}&entry.1109840724={}",
                      enc(crate::VERSION), enc(&windows), enc(&parts));
    open_link(&url);
}

/// The FAQ in the language Windows is shown in (the page falls back to the
/// browser's languages, then English, for one it doesn't have).
pub(super) fn open_faq() {
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    match faq_lang(id) {
        Some(l) => open_link(&format!("{FAQ_PAGE}?lang={l}")),
        None => open_link(FAQ_PAGE),
    }
}

/// A Windows language ID as the FAQ's language code: its primary language
/// (the low 10 bits) and, for Chinese, the region (the high 6 bits).
pub(super) fn faq_lang(id: u16) -> Option<&'static str> {
    let (pri, sub) = (id & 0x3FF, id >> 10);
    Some(match pri {
        0x09 => "en", 0x0A => "es", 0x16 => "pt", 0x0C => "fr", 0x07 => "de", 0x10 => "it", 0x13 => "nl",
        0x15 => "pl", 0x05 => "cs", 0x18 => "ro", 0x1D => "sv", 0x06 => "da", 0x14 => "nb", 0x19 => "ru",
        0x22 => "uk", 0x1F => "tr", 0x08 => "el", 0x11 => "ja", 0x12 => "ko", 0x21 => "id", 0x2A => "vi",
        0x36 => "af", 0x41 => "sw", 0x01 => "ar", 0x39 => "hi",
        // Taiwan, Hong Kong and Macao: Traditional; China and Singapore: Simplified
        0x04 => if matches!(sub, 0x01 | 0x03 | 0x05) { "zh-TW" } else { "zh-CN" },
        _ => return None,
    })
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
            p.text(x + 16.0, ry, w - 32.0, 70.0, "No games found yet: run a game with FrameLens open.", Face::Medium, 12.5, FAINT, LEFT);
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

thread_local! {
    // when a moved box was last drawn (drawn at most about 60 times a second)
    static MOVE_AT: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}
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
    BMeasure { name: "1% low", short: "1% LOW", get: |r| r.lo1(), d: 0, up: true, unit: "" },
    BMeasure { name: "0.1% low", short: "0.1% LOW", get: |r| r.lo01(), d: 0, up: true, unit: "" },
    BMeasure { name: "99th pct", short: "99TH PCT", get: |r| r.p99, d: 1, up: false, unit: " ms" },
    BMeasure { name: "Stutters", short: "STUTTERS", get: |r| r.stut, d: 0, up: false, unit: "" },
    BMeasure { name: "Latency", short: "LATENCY", get: |r| r.lat, d: 0, up: false, unit: " ms" },
    BMeasure { name: "GPU bound", short: "GPU BOUND", get: |r| r.bound, d: 0, up: true, unit: "%" },
    BMeasure { name: "GPU power", short: "POWER", get: |r| r.power, d: 0, up: false, unit: " W" },
    BMeasure { name: "GPU temp max", short: "TEMP", get: |r| settings::temp32(r.gpu_t), d: 0, up: false, unit: "\u{b0}" },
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

/// The first run shown in the runs list (it scrolls).
static BENCH_RUN_FIRST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// The benchmark chart is open over the whole settings window.
static BENCH_BIG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);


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
           "A stutter: a frame (with FG, a gap) over 2\u{d7} the average and at least 10 ms above it (gentle 3\u{d7} and 15 ms, strict 1.5\u{d7} and 6 ms).",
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
    let mut counts = [0usize; crate::clues::N_CAUSES];
    for z in &s.stutters {
        counts[crate::clues::cause_ix(z.cause)] += 1;
    }
    let top = (0..crate::clues::N_CAUSES).max_by_key(|&i| (counts[i], crate::clues::N_CAUSES - i)).unwrap_or(5);
    let head = if n == 0 {
        "No stutters with a cause in this session".to_string()
    } else {
        format!("{n} stutter{} \u{b7} most were {}", if n == 1 { "" } else { "s" }, CAUSES[top].to_lowercase())
    };
    p.text(x + 14.0, y + 8.0, w - bw1 - bw2 - 60.0, 20.0, &head, Face::Bold, 14.0, TEXT, LEFT);
    if n == 0 {
        p.text(x + 14.0, y + 40.0, w - 28.0, 20.0, "Causes are recorded while Stutter warning and Likely cause are on (Alerts tab).",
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
        p.fill(tx + f * (tw - 3.0), ty + 30.0 - bh, 3.0, bh, CAUSE_RGB[crate::clues::cause_ix(z.cause)]);
    }
    // how many of each
    let by = y + 92.0;
    let mx = *counts.iter().max().unwrap_or(&1) as f64;
    // the causes this session had, most first (six rows at most; they fit the panel)
    let mut shown: Vec<usize> = (0..crate::clues::N_CAUSES).filter(|&i| counts[i] > 0).collect();
    shown.sort_by_key(|&i| std::cmp::Reverse(counts[i]));
    shown.truncate(6);
    for (row, &i) in shown.iter().enumerate() {
        let ry = by + row as f64 * 22.0;
        p.fill(x + 14.0, ry + 7.0, 8.0, 8.0, CAUSE_RGB[i]);
        p.text(x + 28.0, ry, 190.0, 22.0, CAUSES[i], Face::Medium, 12.0, if counts[i] > 0 { TEXT } else { FAINT }, LEFT);
        p.fill(x + 220.0, ry + 7.0, 120.0, 8.0, LINE3);
        p.fill(x + 220.0, ry + 7.0, 120.0 * counts[i] as f64 / mx.max(1.0), 8.0, CAUSE_RGB[i]);
        p.text(x + 344.0, ry, 30.0, 22.0, &counts[i].to_string(), Face::Mono, 12.0, TEXT, RIGHT);
    }
    // each one, newest first, with a tip
    let fix = HIST_STUT_FIX.load(std::sync::atomic::Ordering::Relaxed);
    // (only causes something on this PC can change: not unknown, nor the game's own loading, shaders, streaming or clean-up)
    let list: Vec<&history::StutterRec> = s.stutters.iter().rev().filter(|z| !fix || !matches!(z.cause, 0 | 5 | 6 | 7 | 8)).collect();
    let lx = x + 396.0;
    let lw = w - 396.0 - 14.0;
    let fl = "ONLY CAUSES ON THIS PC";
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
        let c = crate::clues::cause_ix(z.cause);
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
        // the same games with the same run counts (a reset or a new run shows at once)
        let same = v.len() == games.len() && v.iter().zip(games).all(|(a, b)| a.0 == b.0 && a.2 == b.2);
        if at.elapsed() < std::time::Duration::from_secs(3) && same {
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
    p.text(x, y, 220.0, 16.0, &format!("BENCHMARKED GAMES \u{b7} {}", games.len()), Face::Semi, 10.5, FAINT, LEFT);
    let bw = p.width("BEST FPS", Face::Semi, 10.5);
    p.text(x + w - 18.0 - bw, y, bw + 4.0, 16.0, "BEST FPS", Face::Semi, 10.5, FAINT, LEFT);
    // search
    let typing = matches!(ed, Editing::BenchSearch(_));
    let q = match ed { Editing::BenchSearch(t) => t.clone(), _ => BENCH_SEARCH.lock().unwrap().clone() };
    p.fill(x, y + 24.0, w, 30.0, if typing { 0x121A23 } else { 0x0E1319 });
    p.border(x, y + 24.0, w, 30.0, if typing { lime() } else { LINE2 });
    let shown = if typing { format!("{q}|") } else if q.is_empty() { "search games".into() } else { q.clone() };
    p.text(x + 10.0, y + 24.0, w - 20.0, 30.0, &shown, Face::Medium, 12.0, if q.is_empty() && !typing { FAINT } else { TEXT }, LEFT);
    p.hit(x, y + 24.0, w, 30.0, Act::EditBenchSearch);
    let ql = q.to_lowercase();
    let all = bench_games_cached(games);
    let list: Vec<&(String, String, usize, i64, f32)> = all.iter().filter(|g| ql.is_empty() || g.1.to_lowercase().contains(&ql)).collect();
    let row_h: f64 = 46.0;
    let top = y + 62.0;
    let rows = ((h - 62.0 - 40.0) / row_h).floor() as usize;
    let first = BENCH_LIST_FIRST.load(std::sync::atomic::Ordering::Relaxed).min(list.len().saturating_sub(rows));
    BENCH_LIST_FIRST.store(first, std::sync::atomic::Ordering::Relaxed);
    for (i, (k, t, best)) in list.iter().skip(first).take(rows).map(|g| (&g.0, &g.1, g.4)).enumerate() {
        let ry = top + i as f64 * row_h;
        if Some(k.as_str()) == key {
            p.fill(x, ry, w - 8.0, row_h, 0x121A23);
            p.fill(x, ry, 3.0, row_h, lime());
        }
        p.fill(x, ry + row_h, w - 8.0, 1.0, LINE3);
        let bt = if best.is_finite() { format!("{best:.0}") } else { "\u{2013}".into() };
        let bw = p.width(&bt, Face::Bold, 12.5);
        p.text(x + w - 22.0 - bw, ry, bw + 4.0, row_h, &bt, Face::Bold, 12.5, lime(), LEFT);
        p.text(x + 16.0, ry, w - bw - 50.0, row_h, t, Face::Semi, 14.5, TEXT, LEFT);
        p.hit(x, ry, w - 8.0, row_h, Act::BenchGame(k.clone()));
    }
    if list.is_empty() {
        p.text(x + 14.0, top + 10.0, w - 28.0, 40.0, if games.is_empty() { "No runs yet" } else { "No game matches" },
               Face::Medium, 12.5, FAINT, LEFT);
    }
    p.wheel(x, top, w, rows as f64 * row_h, Act::BenchListScroll(1), row_h);
    p.scrollbar(x + w - 4.0, top + 2.0, rows as f64 * row_h - 4.0, first, rows, list.len());
    // the game open now: its runs open when you come to this tab
    let nk = (!np.game.is_empty()).then(|| history::key_of(&np.exe));
    let t = if np.game.is_empty() { "Ctrl + Shift + B starts and stops a run while a game is open".to_string() }
            else { format!("Open now: {} \u{b7} Ctrl + Shift + B", np.game) };
    p.text(x, y + h - 22.0, w, 16.0, &t, Face::Medium, 11.0, FAINT, LEFT);
    if let Some(nk) = nk.filter(|nk| Some(nk.as_str()) != key) {
        p.hit(x, y + h - 26.0, w, 24.0, Act::BenchGame(nk));
    }
}

fn prof_mark(name: &str) {
    thread_local! { static T: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) }; }
    if crate::testenv("FLFPS_PROFILE").is_err() { return; }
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


/// The benchmark's FPS group: for each ticked run, its average FPS, 1% low
/// and 0.1% low as three bars side by side in shades of the run's colour.
fn bench_group_bars(p: &mut P, sel: &[&crate::bench::Run], cx: f64, cy: f64, cw: f64, ch: f64, col: &dyn Fn(usize) -> u32) {
    let parts: [(&str, fn(&crate::bench::Run) -> f32, f32); 3] =
        [("AVG", |r| r.avg, 1.0), ("1% LOW", |r| r.lo1(), 0.68), ("0.1% LOW", |r| r.lo01(), 0.42)];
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
            let avg = if crate::frames::low_avg() { " avg" } else { "" };
            let low_l = if real.is_some() { format!("1% low{avg} shown") } else { format!("1% low{avg}") };
            let low_l = low_l.as_str();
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
            let shown = matches!(m.key, "avg" | "low1" | "low01") && crate::overlay::FG_NOW.load(std::sync::atomic::Ordering::Relaxed);
            let label = format!("{} \u{b7} {}{}", settings::GROUPS[m.group as usize % 6].to_uppercase(), settings::metric_full(i), if shown { " (shown)" } else { "" });
            let lab_px = fit_px(&mut p, &label, Face::Semi, lab_px, w - if edit { 78.0 } else { 24.0 });
            p.text(x + 12.0, y + 8.0, w - 24.0, lab_px * 1.4, &label, Face::Semi, lab_px, if on || !edit { MUTED } else { 0x3A444F }, LEFT);
            // a figure's small tag (HOT, SES) as a word after it here
            let val = crate::overlay::text_now(m.key).replace('\x1e', " ");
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

// ---- parts kept in their own files ----------------------------------------------

mod tab_sensors;
use tab_sensors::*;
mod tab_look;
use tab_look::*;
mod tab_place;
use tab_place::*;
mod tab_history;
use tab_history::*;
mod tab_games;
use tab_games::*;
mod tab_tune;
use tab_tune::*;
mod tab_bench;
use tab_bench::*;
mod tab_app;
use tab_app::*;
mod actions;
use actions::*;
