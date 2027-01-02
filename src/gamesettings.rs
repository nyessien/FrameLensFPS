// The Game settings card (Sensors) and section (overlay), 1.0.4.
//
// For live benchmarks: the overlay shows what's being tested (the upscaler and
// its mode, the resolution it renders at and shows at, the preset, frame
// generation, V-Sync and low latency) without captions added afterwards.
//
// Where each comes from, read only:
//   output resolution  the game's window (real pixels), else the screen
//   upscaler and mode  your pick (remembered per game); the game's settings
//                      file suggests one where FrameLens can read it, and the
//                      NVIDIA app's DLSS override (driver profile) wins when set
//   render resolution  the output times the mode's standard scale
//   preset             your pick; the settings file suggests one
//   frame generation, V-Sync, low latency: the frames, as elsewhere
//
// Scales are of each side (width and height), from each maker's own figures:
//   DLSS: DLAA 1.0, Quality 1.5x, Balanced 1.72x (58%), Performance 2x,
//         Ultra Performance 3x
//   FSR: Native AA 1.0, Ultra Quality 1.3x, Quality 1.5x, Balanced 1.7x,
//        Performance 2x, Ultra Performance 3x
//   XeSS 1.3 and later (Intel's developer guide): Native AA 1.0, Ultra
//        Quality Plus 1.3x, Ultra Quality 1.5x, Quality 1.7x, Balanced 2x,
//        Performance 2.3x, Ultra Performance 3x
//   XeSS 1.2 and older: Ultra Quality 1.3x, Quality 1.5x, Balanced 1.7x,
//        Performance 2x
//
// Picks are kept in %APPDATA%\FrameLens FPS\game settings.txt, one line a game:
//   key|maker|mode|custom %|preset|game's own preset name

use std::collections::HashMap;
use std::sync::Mutex;

pub const MAKERS: [&str; 6] = ["Off", "DLSS", "FSR", "XeSS", "XeSS 1.2 and older", "TSR"];
pub const PRESETS: [&str; 7] = ["Very low", "Low", "Medium", "High", "Very high", "Ultra", "Custom"];
/// A mode index meaning "Custom" (a typed percentage).
pub const CUSTOM: i32 = 99;

/// A maker's modes: (name, share of each side rendered).
pub fn modes(maker: u8) -> &'static [(&'static str, f64)] {
    const DLSS: [(&str, f64); 5] = [("DLAA", 1.0), ("Quality", 1.0 / 1.5), ("Balanced", 0.58), ("Performance", 0.5), ("Ultra Performance", 1.0 / 3.0)];
    const FSR: [(&str, f64); 6] = [("Native AA", 1.0), ("Ultra Quality", 1.0 / 1.3), ("Quality", 1.0 / 1.5), ("Balanced", 1.0 / 1.7),
                                   ("Performance", 0.5), ("Ultra Performance", 1.0 / 3.0)];
    const XESS: [(&str, f64); 7] = [("Native AA", 1.0), ("Ultra Quality Plus", 1.0 / 1.3), ("Ultra Quality", 1.0 / 1.5), ("Quality", 1.0 / 1.7),
                                    ("Balanced", 0.5), ("Performance", 1.0 / 2.3), ("Ultra Performance", 1.0 / 3.0)];
    const XESS_OLD: [(&str, f64); 4] = [("Ultra Quality", 1.0 / 1.3), ("Quality", 1.0 / 1.5), ("Balanced", 1.0 / 1.7), ("Performance", 0.5)];
    // Unreal's own upscaler: Epic's usual screen percentages
    const TSR: [(&str, f64); 5] = [("Native", 1.0), ("Quality", 1.0 / 1.5), ("Balanced", 0.58), ("Performance", 0.5), ("Ultra Performance", 1.0 / 3.0)];
    match maker {
        1 => &DLSS,
        2 => &FSR,
        3 => &XESS,
        4 => &XESS_OLD,
        5 => &TSR,
        _ => &[],
    }
}

/// A mode's name as shown, shortened to save space: "Ultra Perf", "Perf".
/// (Picks are saved and matched by the full name.)
pub fn short(mode: &str) -> String {
    mode.replace("Ultra Performance", "Ultra Perf").replace("Performance", "Perf")
}

/// The render size for an output size at a share of each side.
pub fn render((w, h): (i32, i32), share: f64) -> (i32, i32) {
    ((w as f64 * share).round().max(1.0) as i32, (h as f64 * share).round().max(1.0) as i32)
}

/// A share as the percentage people know it by (66.7%, 58%, 50%).
pub fn pct_text(share: f64) -> String {
    let p = share * 100.0;
    if (p - p.round()).abs() < 0.05 { format!("{:.0}%", p) } else { format!("{:.1}%", p) }
}

/// What you picked for a game (or what's suggested, until you pick).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pick {
    pub maker: u8,     // MAKERS
    pub mode: i32,     // into modes(maker), CUSTOM, or -1 (none)
    pub custom: f64,   // percent, for CUSTOM
    pub preset: i32,   // PRESETS, or -1 (none)
    pub name: String,  // the game's own word for its preset ("Epic"), shown instead
    /// what the game's settings file said when this was picked ("Epic",
    /// "Mixed"): when the file changes after, the preset follows the file
    pub file_q: String,
    /// ray tracing: -1 not set, 0 off, 1 on, 2 path tracing
    pub rt: i32,
    /// what the settings file said about ray tracing when it was picked ("0",
    /// "1", "2"): when the file changes after, the pick follows it
    pub file_rt: String,
    /// ray tracing always on in this game: 0 not set (FrameLens's list
    /// decides), 1 always on (your tick), 2 not always on (unticked)
    pub always: i32,
}

/// Games whose ray tracing can't be turned off (checked against each game's
/// own requirements): matched on the program's or the game's name.
const ALWAYS_ON: [&str; 4] = ["gearsofwareday", "indianajonesandthegreatcircle", "thegreatcircle", "doomthedarkages"];

/// The game is on FrameLens's list of games that always use ray tracing.
pub fn always_listed(exe: &str) -> bool {
    let n = |s: &str| s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
    let (e, t) = (n(exe.trim_end_matches(".exe").trim_end_matches(".EXE")), n(&crate::upmode::title_of(exe)));
    ALWAYS_ON.iter().any(|a| e.contains(a) || (!t.is_empty() && t.contains(a)))
}

/// Ray tracing is always on in this game: your tick, else FrameLens's list.
pub fn always_on(p: &Pick, exe: &str) -> bool {
    match p.always {
        1 => true,
        2 => false,
        _ => always_listed(exe),
    }
}

/// The ray tracing choices, as shown.
pub const RT_NAMES: [&str; 3] = ["Off", "On", "Path tracing"];

fn store() -> &'static Mutex<Option<HashMap<String, Pick>>> {
    static S: Mutex<Option<HashMap<String, Pick>>> = Mutex::new(None);
    &S
}

fn file() -> Option<std::path::PathBuf> {
    crate::settings::path().map(|p| p.with_file_name("game settings.txt"))
}

fn load() -> HashMap<String, Pick> {
    let mut m = HashMap::new();
    let Some(t) = file().and_then(|f| std::fs::read_to_string(f).ok()) else { return m };
    for l in t.lines() {
        let p: Vec<&str> = l.split('|').collect();
        if p.len() < 6 || p[0].is_empty() {
            continue;
        }
        m.insert(p[0].to_string(), Pick {
            maker: p[1].parse::<u8>().unwrap_or(0).min(5),
            mode: p[2].parse().unwrap_or(-1),
            custom: p[3].parse::<f64>().unwrap_or(0.0).clamp(0.0, 100.0),
            preset: p[4].parse::<i32>().unwrap_or(-1).clamp(-1, 6),
            name: p[5].trim().to_string(),
            file_q: p.get(6).map_or(String::new(), |s| s.trim().to_string()),
            rt: p.get(7).and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(-1).clamp(-1, 2),
            file_rt: p.get(8).map_or(String::new(), |s| s.trim().to_string()),
            always: p.get(9).and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(0).clamp(0, 2),
        });
    }
    m
}

fn save(m: &HashMap<String, Pick>) {
    let Some(f) = file() else { return };
    let mut keys: Vec<&String> = m.keys().collect();
    keys.sort();
    let clean = |s: &str| s.replace(['|', '\n', '\r'], " ");
    let body: String = keys.iter().map(|k| {
        let p = &m[*k];
        format!("{}|{}|{}|{}|{}|{}|{}|{}|{}|{}\n", clean(k), p.maker, p.mode, p.custom, p.preset, clean(&p.name), clean(&p.file_q), p.rt, clean(&p.file_rt), p.always)
    }).collect();
    let _ = crate::write_safe(&f, body);
}

/// Whether a settings file names a processor or graphics card that isn't
/// this PC's (a file from older hardware, before the game was run again).
fn from_old_hardware(u: &crate::upmode::UpMode) -> bool {
    let Some((cpu, dev)) = &u.hw else { return false };
    let n = |s: &str| s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
    let cpu_differs = match crate::sensors::cpu_brand() {
        Some(b) if !cpu.is_empty() => n(&b) != n(cpu),
        _ => false,
    };
    let gpu_differs = match crate::winsens::main_adapter() {
        Some(a) if *dev != 0 && a.device != 0 => a.device != *dev,
        _ => false,
    };
    cpu_differs || gpu_differs
}

/// The game's settings file is from older hardware (for the card's note).
pub fn file_is_old(exe: &str) -> bool {
    crate::upmode::suggestion(exe).map_or(false, |u| from_old_hardware(&u))
}

/// What the game's settings file suggests (FrameLens reads it like Notepad).
pub fn suggested(exe: &str) -> (Pick, Option<String>) {
    let mut p = Pick { mode: -1, preset: -1, rt: -1, ..Default::default() };
    let Some(u) = crate::upmode::suggestion(exe) else { return (p, None) };
    // a file saved on other hardware (F1 25 names the PC): not trusted
    if from_old_hardware(&u) {
        return (p, None);
    }
    // ray tracing: path tracing on, ray tracing on, or both off
    p.rt = match (u.pt, u.rt) {
        (Some(true), _) => 2,
        (_, Some(true)) => 1,
        (_, Some(false)) | (Some(false), None) => 0,
        _ => -1,
    };
    p.maker = match u.up.as_str() { "DLSS" => 1, "FSR" => 2, "XeSS" => 3, "TSR" => 5, _ => 0 };
    if p.maker > 0 {
        let want = match u.mode.as_deref() {
            Some("Q") => Some("Quality"), Some("B") => Some("Balanced"), Some("P") => Some("Performance"),
            Some("UP") => Some("Ultra Performance"), Some("UQ") => Some("Ultra Quality"),
            Some("DLAA") => Some("DLAA"), Some("NAA") => Some("Native AA"), _ => None,
        };
        // (Unreal's TSR calls its native mode just "Native")
        let want = if p.maker == 5 && want == Some("Native AA") { Some("Native") } else { want };
        p.mode = want.and_then(|w| modes(p.maker).iter().position(|m| m.0 == w)).map_or(-1, |i| i as i32);
        if p.mode < 0 {
            if let Some(s) = u.scale.filter(|s| *s > 0.2 && *s <= 1.0) {
                p.mode = CUSTOM;
                p.custom = (s * 1000.0).round() / 10.0;
            }
        }
    }
    let q = u.quality.clone();
    let (preset, own) = preset_of(q.as_deref().unwrap_or(""));
    p.preset = preset;
    // a game's own words for its top level (Epic, Cinematic, Insane...) stay
    // on the overlay
    if own {
        p.name = q.clone().unwrap_or_default();
    }
    (p, q)
}

/// A settings file's preset word as one of PRESETS, in any case or spacing
/// ("Very High", "veryhigh", "ULTRA"), and whether the game's own word should
/// be shown instead (the top levels with names of their own).
fn preset_of(q: &str) -> (i32, bool) {
    let k: String = q.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    match k.as_str() {
        "verylow" | "lowest" | "minimum" | "min" => (0, false),
        "low" => (1, false),
        "medium" | "normal" | "mid" => (2, false),
        "high" => (3, false),
        "veryhigh" | "higher" => (4, false),
        "ultra" => (5, false),
        "epic" | "cinematic" | "extreme" | "insane" | "max" | "maximum" | "ultimate" | "nightmare" => (5, true),
        "custom" | "mixed" | "user" => (6, false),
        _ => (-1, false),
    }
}

/// A preset's name for the change note ("EPIC", "CUSTOM").
fn follow_name(preset: i32, name: &str) -> String {
    if !name.is_empty() { name.to_uppercase() } else { PRESETS[preset.clamp(0, 6) as usize].to_uppercase() }
}

/// The game's pick: yours if you've made one, else the settings file's
/// suggestion. The bool says whether it's yours.
pub fn pick(key: &str, exe: &str) -> (Pick, bool) {
    let mut g = store().lock().unwrap();
    let m = g.get_or_insert_with(load);
    match m.get(key) {
        Some(p) => (p.clone(), true),
        None => (suggested(exe).0, false),
    }
}

/// Change a game's pick (starting from what shows now) and keep it.
pub fn set(key: &str, exe: &str, f: impl FnOnce(&mut Pick)) {
    if key.is_empty() {
        return;
    }
    let (mut p, _) = pick(key, exe);
    f(&mut p);
    // (what the game's file says now: a later change to it is followed)
    let (sug, q) = suggested(exe);
    p.file_q = q.unwrap_or_default();
    p.file_rt = if sug.rt >= 0 { sug.rt.to_string() } else { String::new() };
    let mut g = store().lock().unwrap();
    let m = g.get_or_insert_with(load);
    m.insert(key.to_string(), p);
    save(m);
    drop(g);
    *NOW.lock().unwrap() = None;
}

/// Step the mode on (or back) by one, for the hotkeys: through the maker's
/// modes, wrapping round. Returns the note to show.
pub fn step_mode(key: &str, exe: &str, d: i32) -> Option<String> {
    let (p, _) = pick(key, exe);
    let n = modes(p.maker).len() as i32;
    if n == 0 {
        return None;
    }
    let cur = if p.mode >= 0 && p.mode < n { p.mode } else if d > 0 { -1 } else { n };
    let next = (cur + d).rem_euclid(n);
    set(key, exe, |p| p.mode = next);
    let now = now();
    Some(match now.render {
        Some((w, h)) => format!("{} {} \u{b7} ~{w} \u{d7} {h}", MAKERS[p.maker as usize], modes(p.maker)[next as usize].0),
        None => format!("{} {}", MAKERS[p.maker as usize], modes(p.maker)[next as usize].0),
    })
}

/// Step the preset on by one (Very low to Ultra, then Custom), for the hotkey.
pub fn step_preset(key: &str, exe: &str) -> Option<String> {
    if key.is_empty() {
        return None;
    }
    let (p, _) = pick(key, exe);
    let next = (p.preset + 1).rem_euclid(PRESETS.len() as i32);
    set(key, exe, |p| { p.preset = next; p.name.clear(); });
    Some(format!("Preset {}", PRESETS[next as usize]))
}

/// The preset as History keeps it ("ULTRA", "VERY HIGH"), when picked.
pub fn history_preset(key: &str) -> Option<String> {
    let mut g = store().lock().unwrap();
    let m = g.get_or_insert_with(load);
    // (the game's own word for it when you gave one, as the overlay shows)
    m.get(key).filter(|p| p.preset >= 0).map(|p| {
        if !p.name.is_empty() { p.name.to_uppercase() } else { PRESETS[(p.preset as usize).min(6)].to_uppercase() }
    })
}

/// Everything the card and the panel show, now.
#[derive(Clone, Debug, Default)]
pub struct Now {
    pub game: bool,
    pub key: String,
    pub exe: String,
    pub out: Option<(i32, i32)>,
    pub out_from: &'static str,     // "from the window", "from the screen"
    pub maker: u8,
    pub mode: Option<String>,       // "Quality", "Custom 77%"
    pub share: Option<f64>,
    pub render: Option<(i32, i32)>,
    pub up_from: &'static str,      // "your pick", "settings file", "NVIDIA app"
    pub preset: Option<String>,     // as shown ("Ultra", or the game's "Epic")
    pub preset_from: &'static str,
    pub file_quality: Option<String>, // what the settings file says ("Epic")
    pub fg: Option<String>,         // "2× DLSS", "Off"
    pub vsync: Option<String>,      // "On", "Off"
    pub vsync_why: String,
    pub lowlat: Option<String>,     // "Reflex", "XeLL", "Anti-Lag 2", "Off"
    pub lowlat_from: &'static str,
    pub rt: Option<String>,         // "Off", "On", "Path tracing"
    pub rt_from: &'static str,      // "your pick", "settings file"
    pub file_rt: Option<String>,    // what the settings file says
    /// the game's settings file is from older hardware, so it isn't used
    pub file_old: bool,
    /// ray tracing is always on in this game (FrameLens's list, or your tick)
    pub rt_always: bool,
    pub rt_always_yours: bool,
}

/// The screen's own resolution (the main screen), when the game's window
/// can't be read.
fn screen_size() -> Option<(i32, i32)> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    (w > 0 && h > 0).then_some((w, h))
}

/// What now() last worked out, kept a quarter of a second (the overlay asks
/// every frame); a change of pick clears it.
static NOW: Mutex<Option<(std::time::Instant, Now)>> = Mutex::new(None);

pub fn now() -> Now {
    if let Some((t, n)) = NOW.lock().unwrap().as_ref() {
        if t.elapsed().as_millis() < 250 {
            return n.clone();
        }
    }
    let n = now_fresh();
    *NOW.lock().unwrap() = Some((std::time::Instant::now(), n.clone()));
    n
}

fn now_fresh() -> Now {
    let mut n = Now::default();
    let Some(f) = crate::frames::current(0.0).0 else { return n };
    n.game = true;
    n.exe = f.exe.clone();
    n.key = crate::history::key_of(&f.exe);
    // the size the game shows at: its window, in real pixels
    match crate::game_window_size(f.pid).filter(|s| s.0 >= 320 && s.1 >= 200) {
        Some(s) => { n.out = Some(s); n.out_from = "from the window"; }
        None => { n.out = screen_size(); n.out_from = "from the screen"; }
    }
    let (p, yours) = pick(&n.key, &n.exe);
    n.maker = p.maker;
    if p.maker > 0 {
        let m = modes(p.maker);
        let chosen: Option<(String, f64)> = if p.mode == CUSTOM && p.custom >= 20.0 {
            Some((format!("Custom {}", pct_text(p.custom / 100.0)), p.custom / 100.0))
        } else {
            m.get(p.mode.max(0) as usize).filter(|_| p.mode >= 0).map(|(nm, s)| (nm.to_string(), *s))
        };
        n.up_from = if yours { "your pick" } else { "settings file" };
        // the NVIDIA app's override replaces the game's DLSS mode
        let ov = if p.maker == 1 { crate::nvdrs::dlss_override(&n.exe) } else { None };
        let chosen = match ov {
            Some((s, nm)) => { n.up_from = "NVIDIA app override"; Some((nm, s)) }
            None => chosen,
        };
        if let Some((nm, s)) = chosen {
            n.mode = Some(nm);
            n.share = Some(s);
            n.render = n.out.map(|o| render(o, s));
        }
    }
    let (sug, fq) = suggested(&n.exe);
    // the game's settings file changed since your pick (set one by one in the
    // game, or another preset there): the preset follows the file
    let p = match (&fq, yours) {
        (Some(q), true) if !p.file_q.is_empty() && *q != p.file_q && sug.preset >= 0 => {
            let (preset, name) = (sug.preset, sug.name.clone());
            set(&n.key, &n.exe, |x| { x.preset = preset; x.name = name; });
            *NOTE.lock().unwrap() = Some((format!("PRESET {} \u{b7} FROM THE GAME'S SETTINGS", follow_name(preset, &sug.name)), std::time::Instant::now()));
            pick(&n.key, &n.exe).0
        }
        // a pick from before 1.0.4: remember what the file says now
        (Some(q), true) if p.file_q.is_empty() => {
            let q = q.clone();
            let mut g = store().lock().unwrap();
            let m = g.get_or_insert_with(load);
            if let Some(x) = m.get_mut(&n.key) {
                x.file_q = q;
                save(m);
            }
            drop(g);
            p
        }
        _ => p,
    };
    n.file_quality = fq;
    n.file_old = file_is_old(&n.exe);
    // ray tracing: your pick (following the file when the file changes since),
    // else what the settings file says
    let file_rt = (sug.rt >= 0).then(|| sug.rt.to_string());
    let p = match &file_rt {
        Some(f) if yours && p.rt >= 0 && !p.file_rt.is_empty() && *f != p.file_rt => {
            let r = sug.rt;
            set(&n.key, &n.exe, |x| x.rt = r);
            *NOTE.lock().unwrap() = Some((format!("RAY TRACING {} \u{b7} FROM THE GAME'S SETTINGS", RT_NAMES[r.clamp(0, 2) as usize].to_uppercase()),
                                          std::time::Instant::now()));
            pick(&n.key, &n.exe).0
        }
        _ => p,
    };
    n.file_rt = file_rt.as_ref().map(|f| RT_NAMES[f.parse::<usize>().unwrap_or(0).min(2)].to_string());
    if yours && p.rt >= 0 {
        n.rt = Some(RT_NAMES[p.rt.clamp(0, 2) as usize].to_string());
        n.rt_from = "your pick";
    } else if sug.rt >= 0 {
        n.rt = Some(RT_NAMES[sug.rt.clamp(0, 2) as usize].to_string());
        n.rt_from = "settings file";
    }
    // a game that always uses ray tracing never shows Off (path tracing,
    // an extra in some of them, still shows)
    n.rt_always = always_on(&p, &n.exe);
    n.rt_always_yours = p.always == 1;
    if n.rt_always && n.rt.as_deref() != Some(RT_NAMES[2]) {
        n.rt = Some(RT_NAMES[1].to_string());
        n.rt_from = if n.rt_always_yours { "always on \u{b7} your pick" } else { "always on" };
    }
    if p.preset >= 0 {
        n.preset = Some(if !p.name.is_empty() { p.name.clone() } else { PRESETS[p.preset.clamp(0, 6) as usize].to_string() });
        n.preset_from = if yours { "your pick" } else { "settings file" };
    }
    // frame generation, V-Sync and low latency: from the frames, as elsewhere
    n.fg = Some(match &f.fg {
        Some(m) => {
            let nm = f.fg_name.as_deref().unwrap_or("");
            let who = if nm.contains("DLSS") { " DLSS" } else if nm.contains("FSR") || nm.contains("AMD") { " FSR" } else if nm.contains("XeSS") { " XeSS" } else { "" };
            format!("{m}{who}")
        }
        None => "Off".into(),
    });
    let sv = crate::overlay::sync_view(&f);
    n.vsync = sv.on.map(|o| if o { "On".into() } else { "Off".into() });
    n.vsync_why = sv.why.clone();
    // (the settings file's Reflex when the frames carry no latency marks: not
    // every game sends them with Reflex on)
    let file_reflex = crate::upmode::suggestion(&f.exe).filter(|u| !from_old_hardware(u)).and_then(|u| u.reflex)
        .filter(|r| r.starts_with("On"));
    let (ll, from) = match f.lat_src {
        1 => ("Reflex".to_string(), "from the frames"),
        3 => ("XeLL".to_string(), "from the frames"),
        _ if crate::upmode::al2_on(&f.exe) => ("Anti-Lag 2".to_string(), "settings file"),
        _ if file_reflex.is_some() => ("Reflex".to_string(), "settings file"),
        _ => ("Off".to_string(), "none in the frames"),
    };
    n.lowlat = Some(ll);
    n.lowlat_from = from;
    n
}

/// The panel's lines: (label, value), for what's ticked. `res` 0 output,
/// 1 render, 2 both.
pub fn lines(n: &Now, on: &[bool; 7], res: i32) -> Vec<(String, String)> {
    let mut v = Vec::new();
    let sz = |s: (i32, i32)| format!("{} \u{d7} {}", s.0, s.1);
    if on[2] {
        if let Some(p) = &n.preset {
            v.push(("PRESET".into(), p.to_uppercase()));
        }
    }
    if on[1] {
        if n.maker == 0 {
            v.push(("UPSCALER".into(), "OFF".into()));
        } else if let Some(m) = &n.mode {
            v.push((MAKERS[n.maker as usize].split(' ').next().unwrap_or("").to_uppercase(), short(m).to_uppercase()));
        }
    }
    if on[0] {
        let line = match (res, n.render, n.out) {
            // (the render size is worked out from the mode's scale, not measured: "≈")
            (1, Some(r), _) => Some(("RENDER".to_string(), format!("~{}", sz(r)))),
            (2, Some(r), Some(o)) if r != o => Some(("RES".to_string(), format!("~{} \u{2192} {}", sz(r), sz(o)))),
            (_, _, Some(o)) => Some(("RES".to_string(), sz(o))),
            _ => None,
        };
        if let Some(l) = line {
            v.push(l);
        }
    }
    if on[6] {
        if let Some(r) = &n.rt {
            let always = n.rt_always && r == RT_NAMES[1];
            v.push(("RT".into(), if always { "ON (ALWAYS)".into() } else { r.to_uppercase() }));
        }
    }
    if on[3] {
        if let Some(fg) = &n.fg {
            v.push(("FG".into(), fg.to_uppercase()));
        }
    }
    if on[4] {
        if let Some(s) = &n.vsync {
            v.push(("V-SYNC".into(), s.to_uppercase()));
        }
    }
    if on[5] {
        if let Some(l) = &n.lowlat {
            v.push(("LOW LATENCY".into(), l.to_uppercase()));
        }
    }
    v
}

/// A short note on the overlay after a hotkey changes the mode or preset.
pub static NOTE: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);

pub fn note(t: String) {
    *NOTE.lock().unwrap() = Some((t, std::time::Instant::now()));
}

#[cfg(test)]
mod tests {
    #[test]
    fn history_uses_the_games_name() {
        let mut g = super::store().lock().unwrap();
        let m = g.get_or_insert_with(std::collections::HashMap::new);
        m.insert("t1".into(), super::Pick { preset: 5, name: "Insane".into(), ..Default::default() });
        m.insert("t2".into(), super::Pick { preset: 3, ..Default::default() });
        m.insert("t3".into(), super::Pick { preset: -1, ..Default::default() });
        drop(g);
        assert_eq!(super::history_preset("t1").as_deref(), Some("INSANE"));
        assert_eq!(super::history_preset("t2").as_deref(), Some("HIGH"));
        assert_eq!(super::history_preset("t3"), None);
    }

    use super::*;

    #[test]
    fn preset_words() {
        assert_eq!(preset_of("Very High"), (4, false));
        assert_eq!(preset_of("veryhigh"), (4, false));
        assert_eq!(preset_of("ULTRA"), (5, false));
        assert_eq!(preset_of("Epic"), (5, true));
        assert_eq!(preset_of("Very low"), (0, false));
        assert_eq!(preset_of("Mixed"), (6, false));
        assert_eq!(preset_of(""), (-1, false));
    }

    #[test]
    fn render_sizes() {
        // DLSS at 3440 x 1440 and at 4K, as NVIDIA's figures give them
        assert_eq!(render((3440, 1440), modes(1)[1].1), (2293, 960));
        assert_eq!(render((3440, 1440), modes(1)[2].1), (1995, 835));
        assert_eq!(render((3840, 2160), modes(1)[3].1), (1920, 1080));
        assert_eq!(render((3840, 2160), modes(1)[4].1), (1280, 720));
        // XeSS 1.3: 4K Balanced is 1080p, Quality about 2259 x 1271, as Intel lists
        assert_eq!(render((3840, 2160), modes(3)[4].1), (1920, 1080));
        assert_eq!(render((1920, 1080), modes(3)[6].1), (640, 360));
        // older XeSS and FSR: Quality is 1.5x
        assert_eq!(render((2560, 1440), modes(4)[1].1), (1707, 960));
        assert_eq!(render((2560, 1440), modes(2)[2].1), (1707, 960));
        assert_eq!(pct_text(2.0 / 3.0), "66.7%");
        assert_eq!(pct_text(0.58), "58%");
    }

    #[test]
    fn nvidia_override() {
        use crate::nvdrs::dlss_override_of;
        assert_eq!(dlss_override_of(Some(3), None, None), None); // the game decides
        assert_eq!(dlss_override_of(None, None, None), None);
        assert_eq!(dlss_override_of(Some(2), None, None).unwrap().1, "Quality");
        assert_eq!(dlss_override_of(Some(6), Some(77), None), Some((0.77, "Custom 77%".to_string())));
        assert_eq!(dlss_override_of(Some(6), Some(0), None), None);
        assert_eq!(dlss_override_of(Some(0), None, Some(1)).unwrap().1, "DLAA");
    }

    #[test]
    fn panel_lines() {
        let n = Now { game: true, out: Some((3440, 1440)), maker: 1, mode: Some("Quality".into()), share: Some(2.0 / 3.0),
                      render: Some((2293, 960)), preset: Some("Ultra".into()), fg: Some("2× DLSS".into()),
                      vsync: Some("Off".into()), lowlat: Some("Reflex".into()), ..Default::default() };
        let all = [true; 7];
        let l = lines(&n, &all, 2);
        assert_eq!(l[0], ("PRESET".into(), "ULTRA".into()));
        assert_eq!(l[1], ("DLSS".into(), "QUALITY".into()));
        assert_eq!(l[2], ("RES".into(), "~2293 \u{d7} 960 \u{2192} 3440 \u{d7} 1440".into()));
        assert_eq!(lines(&n, &all, 1)[2], ("RENDER".into(), "~2293 \u{d7} 960".into()));
        assert_eq!(lines(&n, &all, 0)[2], ("RES".into(), "3440 \u{d7} 1440".into()));
        assert!(lines(&n, &[false; 7], 2).is_empty());
        let mut n2 = n.clone();
        n2.rt = Some("Path tracing".into());
        assert_eq!(lines(&n2, &all, 2)[3], ("RT".into(), "PATH TRACING".into()));
    }
}
