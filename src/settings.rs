// Settings: kept in %APPDATA%\FrameLens FPS\settings.txt (key = value lines).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// One overlay metric: key, group, full name, short name (under a group
/// heading), colour (0xRRGGBB, as in FrameLens) and the widest value it can
/// show (so the overlay keeps its size while the numbers change).
pub struct Metric {
    pub key: &'static str,
    pub group: usize, // index into GROUPS
    pub full: &'static str,
    pub short: &'static str,
    pub colour: u32,
    pub widest: &'static str,
}

/// The sections' order with the frame panel at a slot (0 first, 1 after GPU
/// ... 5 last), the rest in their usual order.
pub fn order_from_slot(slot: i32) -> [u8; 6] {
    let mut v: Vec<u8> = (1..6).collect();
    v.insert((slot.max(0) as usize).min(5), 0);
    [v[0], v[1], v[2], v[3], v[4], v[5]]
}

pub const GROUPS: [&str; 6] = ["Frame", "GPU", "CPU", "System", "Cooling", "SSD"];

pub const METRICS: &[Metric] = &[
    Metric { key: "fps", group: 0, full: "FPS", short: "FPS", colour: 0x7EE787, widest: "000" },
    Metric { key: "avg", group: 0, full: "Average FPS", short: "AVG", colour: 0x7EE787, widest: "000" },
    Metric { key: "ft", group: 0, full: "Frame time", short: "FT", colour: 0xFFB74D, widest: "00.0 ms" },
    Metric { key: "low1", group: 0, full: "1% low", short: "1% low", colour: 0x7EE787, widest: "000" },
    Metric { key: "low01", group: 0, full: "0.1% low", short: "0.1% low", colour: 0x7EE787, widest: "000" },
    Metric { key: "lat", group: 0, full: "Latency", short: "Latency", colour: 0xB39DDB, widest: "000 ms" },
    Metric { key: "gpu_busy", group: 0, full: "GPU busy", short: "GPU busy", colour: 0x4FC3F7, widest: "00.0 ms" },
    Metric { key: "cpu_busy", group: 0, full: "CPU busy", short: "CPU busy", colour: 0xCE93D8, widest: "00.0 ms" },
    Metric { key: "bottleneck", group: 0, full: "Bottleneck", short: "Bottleneck", colour: 0xC6FF3D, widest: "CPU BOUND" },
    Metric { key: "session", group: 0, full: "Session", short: "Session", colour: 0xE6EDF3, widest: "00 h 00 m" },
    Metric { key: "stutters", group: 0, full: "Stutters", short: "Stutters", colour: 0xE6EDF3, widest: "000 \u{b7} 00 m ago" },
    Metric { key: "anim", group: 0, full: "Animation error", short: "Anim error", colour: 0x7EE787, widest: "+00.0 ms" },
    Metric { key: "gpu", group: 1, full: "Utilisation", short: "Util", colour: 0x4FC3F7, widest: "100%" },
    Metric { key: "gpu_t", group: 1, full: "Core temp", short: "Temp", colour: 0xFF8A80, widest: "000\u{b0}C" },
    Metric { key: "gpu_hot", group: 1, full: "Hotspot", short: "Hotspot", colour: 0xFFAB91, widest: "000\u{b0}C" },
    Metric { key: "gpu_mem", group: 1, full: "Memory temp", short: "Memory", colour: 0xFFCC80, widest: "000\u{b0}C" },
    // the hottest of the GPU's temperatures right now, tagged with which (2.60)
    Metric { key: "gpu_hi", group: 1, full: "Highest temp", short: "Highest", colour: 0xFF8A65, widest: "000\u{b0}C" },
    Metric { key: "vram", group: 1, full: "VRAM", short: "VRAM", colour: 0x80DEEA, widest: "00.0 GB 100%" },
    Metric { key: "gpu_pwr", group: 1, full: "Power draw", short: "Power", colour: 0xFFD54F, widest: "000 W" },
    Metric { key: "pin16v", group: 1, full: "Power cable voltage", short: "Cable V", colour: 0xFFE0B2, widest: "00.00 V" },
    Metric { key: "gpu_clk", group: 1, full: "GPU clock", short: "Clock", colour: 0x4FC3F7, widest: "0000 MHz" },
    Metric { key: "mem_clk", group: 1, full: "Memory clock", short: "Mem clock", colour: 0x80DEEA, widest: "00000 MHz" },
    Metric { key: "gpu_fan", group: 1, full: "Fan", short: "Fan", colour: 0xB0BEC5, widest: "100%" },
    Metric { key: "cpu", group: 2, full: "Utilisation", short: "Util", colour: 0xCE93D8, widest: "100%" },
    Metric { key: "cpu_max", group: 2, full: "Busiest thread", short: "Busiest", colour: 0xCE93D8, widest: "100%" },
    Metric { key: "cpu_t", group: 2, full: "Temperature", short: "Temp", colour: 0xFF8A80, widest: "000\u{b0}C" },
    Metric { key: "cpu_pwr", group: 2, full: "Power draw", short: "Power", colour: 0xFFD54F, widest: "000 W" },
    Metric { key: "cpu_clk", group: 2, full: "CPU clock", short: "Clock", colour: 0xCE93D8, widest: "0000 MHz" },
    Metric { key: "ram", group: 3, full: "RAM", short: "RAM", colour: 0xFFF59D, widest: "00.0 GB 100%" },
    Metric { key: "ram_t", group: 3, full: "RAM temperature", short: "RAM temp", colour: 0xFFCC80, widest: "000\u{b0}C" },
    Metric { key: "ram_rd", group: 3, full: "RAM read", short: "RAM read", colour: 0x80DEEA, widest: "000.0 GB/s" },
    Metric { key: "ram_wr", group: 3, full: "RAM write", short: "RAM write", colour: 0xCE93D8, widest: "000.0 GB/s" },
    Metric { key: "sys_pwr", group: 3, full: "System power", short: "PC power", colour: 0xFFD54F, widest: "0000 W" },
    Metric { key: "battery", group: 3, full: "Battery", short: "Battery", colour: 0xA5D6A7, widest: "100% \u{2191}00 W" },
    Metric { key: "ping", group: 3, full: "Ping", short: "Ping", colour: 0x81D4FA, widest: "000 ms" },
    Metric { key: "jitter", group: 3, full: "Jitter", short: "Jitter", colour: 0x80CBC4, widest: "00 ms" },
    Metric { key: "loss", group: 3, full: "Lost packets", short: "Lost", colour: 0xEF9A9A, widest: "00%" },
    Metric { key: "clock", group: 3, full: "Clock", short: "Clock", colour: 0xE6EDF3, widest: "00:00" },
    Metric { key: "self", group: 3, full: "FrameLens itself", short: "FrameLens", colour: 0xC6F432, widest: "000 MB 0.0%" },
    // each fan that's been seen spinning, named as its tool names it (see
    // metric_full): part of System since 1.0.5 (Cooling was its own section)
    Metric { key: "fan1", group: 3, full: "Fans", short: "Fan 1", colour: 0xB0BEC5, widest: "0000 RPM" },
    Metric { key: "fan2", group: 3, full: "Fan 2", short: "Fan 2", colour: 0xB0BEC5, widest: "0000 RPM" },
    Metric { key: "fan3", group: 3, full: "Fan 3", short: "Fan 3", colour: 0xB0BEC5, widest: "0000 RPM" },
    Metric { key: "fan4", group: 3, full: "Fan 4", short: "Fan 4", colour: 0xB0BEC5, widest: "0000 RPM" },
    Metric { key: "fan5", group: 3, full: "Fan 5", short: "Fan 5", colour: 0xB0BEC5, widest: "0000 RPM" },
    Metric { key: "fan6", group: 3, full: "Fan 6", short: "Fan 6", colour: 0xB0BEC5, widest: "0000 RPM" },
    Metric { key: "fan7", group: 3, full: "Fan 7", short: "Fan 7", colour: 0xB0BEC5, widest: "0000 RPM" },
    Metric { key: "fan8", group: 3, full: "Fan 8", short: "Fan 8", colour: 0xB0BEC5, widest: "0000 RPM" },
    Metric { key: "ssd_t", group: 5, full: "SSD temp", short: "Temp", colour: 0xA5D6A7, widest: "000\u{b0}C" },
    Metric { key: "ssd_r", group: 5, full: "SSD read", short: "Read", colour: 0x90CAF9, widest: "0.0 GB/s" },
    Metric { key: "ssd_w", group: 5, full: "SSD write", short: "Write", colour: 0xF48FB1, widest: "0.0 GB/s" },
    Metric { key: "ssd_act", group: 5, full: "SSD active", short: "Active", colour: 0xB0BEC5, widest: "100%" },
    Metric { key: "ssd_free", group: 5, full: "Free space", short: "Free", colour: 0xA5D6A7, widest: "0000 GB" },
];

/// A reading that sits under another in the Sensors tab, and shows only
/// while that one is on: the lows under FPS, the busy times under frame time.
pub fn parent_of(key: &str) -> Option<&'static str> {
    match key {
        "avg" | "low1" | "low01" => Some("fps"),
        "gpu_busy" | "cpu_busy" => Some("ft"),
        _ => None,
    }
}

/// Readings shown as words rather than numbers (no bar, ring or history).
pub fn is_text(key: &str) -> bool {
    matches!(key, "bottleneck" | "session" | "clock" | "stutters" | "threads")
}

pub fn metric(key: &str) -> usize {
    METRICS.iter().position(|m| m.key == key).unwrap_or(0)
}

/// The overlay styles: A glass pill, B list, C rings, D bars, E graph, F no panel.
pub const STYLES: [&str; 49] = ["Glass pill", "List", "Rings", "Bars", "Graph", "No panel",
                                "Retro LCD", "Light", "Underline",
                                "Sci-fi", "Horror", "Cartoon", "Arcade", "Military",
                                "Glass compact", "Glass bubble", "Starship", "Galaxy",
                                "Rev counter", "Steering wheel", "Sector colours",
                                "Mini cards", "Hull plate", "Hologram", "Cockpit HUD", "Retro shuttle", "E-ink",
                                "Slate card", "Accent line", "Moonbase", "Comic", "Rally", "Night endurance",
                                "Lens", "Stained glass", "Rain",
                                "Forgeplate", "Kente", "Adire", "B\u{f2}g\u{f2}lan",
                                "Duotone", "Hero", "Tabs", "Mono", "Columns", "Paper",
                                "Meter", "Big type", "Cards"];

/// Removed styles keep their numbers, so saved numbers keep meaning the same
/// styles; a removed one is swapped for its nearest kept style.
/// Glass compact (1.59) becomes Glass pill.
pub fn replace_gone(style: i32) -> i32 {
    match style {
        // Rings, Graph (2.49) and Bars (1.64) become List
        2..=4 => 1,
        // Underline, then Bars only (1.0.4), becomes List
        8 => 1,
        14 => 0,
        // Hull plate, Hologram, Cockpit HUD and Retro shuttle (1.73) become Starship
        22..=25 => 16,
        // removed in 1.0.4: each becomes the kept style nearest to it
        10 => 1,          // Horror becomes List
        11 => 30,         // Cartoon becomes Comic
        12 => 6,          // Arcade becomes Retro LCD
        18 | 19 => 20,    // Rev counter and Steering wheel become Sector colours
        7 | 21 | 26 => 1, // Light, Mini cards and E-ink become List
        27 => 28,         // Slate card becomes Accent line
        29 => 16,         // Moonbase becomes Starship
        32 => 31,         // Night endurance becomes Rally
        15 | 33 | 34 => 0, // Glass bubble, Lens and Stained glass become Glass pill
        36..=39 => 1,     // Forgeplate and the textiles become List
        40..=42 => 1,     // Duotone, Hero and Tabs (1.0.4 tests) become List
        44 => 1,          // Columns (1.0.5 tests) becomes List
        47 => 1,          // Big type (1.0.5 tests) becomes List
        v => v,
    }
}

/// The Look tab's groups of styles, in the order their tiles show.
pub const STYLE_GROUPS: [(&str, &[i32]); 4] = [
    ("CLEAN", &[1, 28, 43, 45, 46]),
    ("GLASS", &[0, 35]),
    ("SPACE", &[9, 16, 17]),
    ("FUN", &[6, 13, 30, 20, 31]),
];

/// Every style the Look tab offers, group by group.
pub fn shown_styles() -> Vec<i32> {
    STYLE_GROUPS.iter().flat_map(|g| g.1.iter().cloned()).collect()
}

/// The group a style belongs to.
pub fn group_of_style(style: i32) -> usize {
    STYLE_GROUPS.iter().position(|g| g.1.contains(&style)).unwrap_or(0)
}

/// A style's letter: its place in the Look tab's order.
pub fn style_letter(style: i32) -> String {
    // A to Z, then AA, AB... once there are more styles than letters
    let i = shown_styles().iter().position(|&s| s == style).unwrap_or(0);
    if i < 26 {
        ((b'A' + i as u8) as char).to_string()
    } else {
        format!("A{}", (b'A' + (i - 26) as u8) as char)
    }
}

/// The styles that go into one slim line across the top (all but Glass pill,
/// which is a slim pill of its own).
pub fn compactable(style: i32) -> bool {
    matches!(style, 1 | 5..=13 | 15 | 16 | 17 | 19 | 20 | 21 | 26..=48)
}

/// Style numbers saved before 1.31, when Drama (12) and Medieval (13) were
/// still there: those two become List, and Arcade and Military move up.
fn style_from_v1(v: i32) -> i32 {
    match v {
        12 | 13 => 1,
        14 => 12,
        15 => 13,
        _ => v,
    }
}

/// Style numbers saved by 1.31, which also had Liquid glass, Glass light and
/// Comic: those become List, and the rest move up.
fn style_from_v2(v: i32) -> i32 {
    match v {
        14 | 15 | 19 => 1,
        16 => 14,
        17 => 15,
        18 => 16,
        20 => 17,
        _ => v,
    }
}

/// Placement on the screen: 0..8
pub const PLACES: [&str; 9] = ["Top left", "Top centre", "Top right", "Middle left", "Centre",
                               "Middle right", "Bottom left", "Bottom centre", "Bottom right"];

/// An alert: which reading, its warning and critical limits, and whether a
/// low value is the bad one (FPS).
pub struct AlertDef {
    pub key: &'static str,
    pub group: usize,
    pub name: &'static str,
    pub unit: &'static str,
    pub warn: f64, // 0 = automatic (from the hardware)
    pub crit: f64,
    pub low_is_bad: bool,
    pub on: bool,
}

pub const ALERTS: &[AlertDef] = &[
    AlertDef { key: "fps", group: 0, name: "FPS drops below", unit: "", warn: 60.0, crit: 30.0, low_is_bad: true, on: true },
    AlertDef { key: "spike", group: 0, name: "Stutter spike", unit: " ms", warn: 3.0, crit: 50.0, low_is_bad: false, on: true },
    AlertDef { key: "avg", group: 0, name: "Average FPS drops below", unit: "", warn: 60.0, crit: 40.0, low_is_bad: true, on: false },
    AlertDef { key: "low1", group: 0, name: "1% low drops below", unit: "", warn: 45.0, crit: 30.0, low_is_bad: true, on: false },
    AlertDef { key: "lat", group: 0, name: "Latency", unit: " ms", warn: 50.0, crit: 80.0, low_is_bad: false, on: true },
    AlertDef { key: "anim", group: 0, name: "Animation error", unit: "%", warn: 10.0, crit: 25.0, low_is_bad: false, on: false },
    AlertDef { key: "gpu_t", group: 1, name: "Core temp", unit: "\u{b0}C", warn: 0.0, crit: 0.0, low_is_bad: false, on: true },
    AlertDef { key: "gpu_hot", group: 1, name: "Hotspot", unit: "\u{b0}C", warn: 0.0, crit: 0.0, low_is_bad: false, on: true },
    AlertDef { key: "gpu_mem", group: 1, name: "Memory temp", unit: "\u{b0}C", warn: 95.0, crit: 105.0, low_is_bad: false, on: true },
    AlertDef { key: "vram", group: 1, name: "VRAM nearly full", unit: "%", warn: 90.0, crit: 97.0, low_is_bad: false, on: true },
    AlertDef { key: "gpu_pwr", group: 1, name: "Power draw", unit: " W", warn: 0.0, crit: 0.0, low_is_bad: false, on: true },
    AlertDef { key: "pin16w", group: 1, name: "Power cable load", unit: " W", warn: 0.0, crit: 0.0, low_is_bad: false, on: true },
    AlertDef { key: "pin16", group: 1, name: "Power cable voltage low", unit: " V", warn: 11.6, crit: 11.4, low_is_bad: true, on: true },
    AlertDef { key: "cpu_t", group: 2, name: "Temperature", unit: "\u{b0}C", warn: 0.0, crit: 0.0, low_is_bad: false, on: true },
    AlertDef { key: "cpu_pwr", group: 2, name: "Power draw", unit: " W", warn: 0.0, crit: 0.0, low_is_bad: false, on: true },
    AlertDef { key: "ram", group: 3, name: "RAM nearly full", unit: "%", warn: 90.0, crit: 95.0, low_is_bad: false, on: true },
    AlertDef { key: "battery", group: 3, name: "Battery low (unplugged)", unit: "%", warn: 20.0, crit: 10.0, low_is_bad: true, on: true },
    AlertDef { key: "ping", group: 3, name: "Ping high", unit: " ms", warn: 100.0, crit: 150.0, low_is_bad: false, on: false },
    AlertDef { key: "ram_t", group: 3, name: "RAM temperature", unit: "\u{b0}C", warn: 55.0, crit: 65.0, low_is_bad: false, on: true },
    // the slowest spinning fan: quiet fans idle at 300 RPM or so, so only near a stall
    AlertDef { key: "fan_slow", group: 3, name: "A fan slow", unit: " RPM", warn: 150.0, crit: 80.0, low_is_bad: true, on: true },
    AlertDef { key: "ssd_t", group: 5, name: "SSD temp", unit: "\u{b0}C", warn: 0.0, crit: 0.0, low_is_bad: false, on: true },
    AlertDef { key: "ssd_act", group: 5, name: "SSD busy for 30 s", unit: "%", warn: 95.0, crit: 0.0, low_is_bad: false, on: false },
    AlertDef { key: "ssd_free", group: 5, name: "Free space low", unit: " GB", warn: 50.0, crit: 20.0, low_is_bad: true, on: true },
];

#[derive(Clone, PartialEq)]
pub struct Limit {
    pub on: bool,
    pub warn: f64,
    pub crit: f64,
}

#[derive(Clone, PartialEq)]
pub struct Settings {
    pub on: Vec<bool>, // per METRICS entry
    pub ft_number: bool,
    pub cb_safe: bool,    // colour-blind friendly: blue, yellow and orange instead of green, amber and red
    pub lat_from: i32,    // latency from: 0 AUTO (Reflex, else PresentMon), 1 REFLEX only, 2 PRESENTMON only
    pub anim_real: bool,  // animation error: the worst of the last second (the game's own frames)
    pub anim_avg: bool,
    /// the style group last picked on the Look tab (-1: none yet, so the
    /// group of the style in use)
    pub style_group: i32,   // animation error: the average over the last second
    pub ftg_on: bool,   // the frame time graph, its own panel
    pub ft_view: i32,   // the panel shows: 0 the line, 2 the detailed line, 1 the pacing score
    pub ft_cap: i32,    // the graph's top in ms: 0 fits the frames, else 20, 33, 50 or 100
    pub gs_style: i32,    // the Game settings part's style when mixing by section (-1: the one style)
    pub sep_panels: bool, // the vertical panel as one card per section (SECTIONS: SEPARATE)
    pub low_span: u32,  // Average FPS and the lows: 0 the whole session, else the last so many seconds (rolling)
    pub low_avg: bool,  // the lows as the average of the slowest frames (AVG), else the percentile (PCTL)
    pub outline: bool,  // No panel: a thin dark outline round the text, not a soft shadow
    pub ftg_slot: i32,  // where its panel sits: 0 first, then after Frame, GPU, CPU, System, Cooling, SSD
    pub fg_tag: bool,       // the FG 3× tag beside the FPS
    pub real_fps: bool,     // the real (game's own) FPS beside the FPS
    pub edge_lines: i32,    // accent lines on the panels: 0 left, 1 both sides, 2 none
    pub stutter_mode: i32,  // stutter warning: 0 off, 1 count only, 2 count and flash
    pub stutter_sens: i32,  // 0 gentle, 1 normal, 2 strict
    pub stutter_flash: i32, // 0 frame section outline, 1 whole overlay, 2 small red dot
    pub stutter_sound: bool,
    pub stutter_why: bool,  // name the likely cause (note beside the overlay, History)
    pub cpu_threads: bool,
    pub thr_panel: bool,  // the CPU thread panel (each thread's clock and use), its own panel
    pub thr_spot: i32,    // where it sits (PLACES index)
    pub thr_across: bool, // threads side by side (else one under another)  // CPU utilisation shown as a bar per thread instead of a percent
    pub game_art: i32,      // game pictures: 0 off, 1 from this PC, 2 this PC and Steam online
    pub bench_len: i32,     // seconds, 0 = stop it yourself
    pub bench_view: i32,    // Benchmark comparison: 0 frame times, 1 bars, 2 numbers, 3 tuning
    pub bench_metric: i32,  // which measure the bars show (index into the comparison list)
    pub horizontal: bool,
    pub names: bool,
    pub compact: bool,      // kept for old files: since 2.49 the horizontal layout is always one slim line
    pub cnames: i32,
    /// a small tag after the latency saying what lowers it (REFLEX, XELL, AL2); off by default
    pub lat_tag: bool,
    pub fg_added: bool,     // the overlay shows what frame generation adds to latency ("FG 32")        // names in the slim line: 0 off, 1 where needed, 2 above, 3 before
    pub mix: bool,          // a style per section (else one style for all)
    pub style_all: i32,     // 0..5
    pub style_sec: [i32; 6],
    pub background: i32,    // 0 glass (blurred), 1 clear glass, 2 solid, 3 none (styles that read without a panel)
    pub tint: i32,          // percent
    pub hud_colours: bool,  // numbers in HUD lime (else each sensor's colour)
    pub scale: i32,         // percent, 60 to 250
    pub game_name: bool,
    pub hw_names: i32,      // 0 full, 1 short, 2 plain GPU / CPU
    pub place: i32,
    pub patch_notes: bool,   // fetch Steam patch notes for the game history
    pub split: bool,         // each section in its own spot on the screen
    pub split_at: [i32; 6],  // where each section goes when split (PLACES index)
    /// the sections' order down (or across) the overlay (GROUPS indexes)
    pub sec_order: [u8; 6],
    /// where the Game settings section sits: 0 first, 1..6 after that section
    /// (GROUPS index + 1), 7 last
    pub gs_slot: i32,
    /// Place: fine tuning (edge distance, nudge) shown open
    pub place_fine: bool,
    pub gap: i32,
    pub nudge_x: i32,
    pub nudge_y: i32,
    pub only_in_game: bool, // before 1.74; now desk_mode HIDDEN (read once, to carry it over)
    pub game_mode: i32,     // while gaming: 0 full overlay, 1 small FPS only, 2 nothing until a problem, 3 small FPS and util
    pub quiet_alerts: i32,  // quiet mode and alerts: 0 off (still checked), 1 critical only, 2 critical and lasting warnings
    pub quiet_drops: bool,  // ... and for big FPS drops and stutters
    pub quiet_hold: bool,   // ... and holds Windows notifications until the game closes
    pub desk_mode: i32,     // no game running: 0 full overlay, 1 sensors strip, 2 hidden
    pub strip_parts: i32,   // the strip: 1 GPU, 2 CPU, 4 RAM, 8 SSD
    pub desk_summary: bool, // a summary card when a game closes
    pub summary_secs: i32,  // how long it shows, seconds
    pub summary_skip: bool, // not for sessions under 2 minutes
    pub peek_key: (u32, u32), // hold to see the full overlay; (0, 0) = none
    pub reset_key: (u32, u32), // starts Average FPS and the lows again; (0, 0) = none
    // the Game settings section (1.0.4): what's in it (resolution, upscaler,
    // preset, frame gen, V-Sync, low latency), shown or hidden (its key), its
    // spot in Split, and the resolution as output (0), render (1) or both (2)
    pub gs_on: [bool; 7],
    pub gs_show: bool,
    pub gs_spot: i32,
    pub gs_res: i32,
    // its keys (none to start with): next mode, previous mode, next preset, show / hide
    pub gs_keys: [(u32, u32); 4],
    pub units_sup: bool,      // units as small raised text (7.0 with a raised "ms")
    pub temp_f: bool,         // temperatures shown in °F (kept and compared in °C)
    pub font_figures: bool,   // themed styles: readings and names in the overlay font
    // 1.87
    pub clk_why: bool,        // GPU clock shows why it's held back (HOT, PWR, LIM)
    pub ping_to: i32,         // 0 auto (game server), 1 router, 2 1.1.1.1
    pub ping_online: bool,    // network readings only while the game is online
    pub vrr_tip: bool,        // VRR range and frame cap tip
    pub credit_mark: bool,    // the small FrameLens mark on result cards
    pub hide_na: bool,        // readings with no data leave the overlay and dashboard
    pub win_size: i32,        // this window: 0 small, 1 normal, 2 large
    pub hist_keep: i32,       // minute detail kept: 0 always, 1 two years, 2 one year, 3 six months
    pub pace_on: bool,        // the frame pacing panel
    pub pace_mins: i32,       // how long it covers: 1, 2 or 5 minutes
    pub pace_spot: i32,       // where it sits (0..8, as the overlay's spots)
    pub pace_size: i32,       // 0 small, 1 normal, 2 large, 3 extra large (a share of the screen's height)
    pub dash: bool,           // the dashboard (a big view for a second screen)
    pub online_look: bool,
    pub read_settings: bool,  // read games' settings files (beta)
    pub games_grid: bool,     // Games tab: picture cards (else the list)
    pub games_sort: i32,      // Games tab: 0 last played, 1 most played, 2 A to Z
    pub games_filter: i32,    // Games tab: 0 all, 1 played, 2 with a profile
    pub games_feat: i32,      // Games tab: 0 any feature, 1 DLSS, 2 FSR, 3 XeSS, 4 frame generation
    pub nv_vsync: bool,       // read NVIDIA Control Panel's V-Sync choice (read only)
    pub update_check: bool,   // look for a newer FrameLens once a day
    pub update_skip: String,  // a version the user said LATER to    // look up missing pictures and requirements online (Epic, Xbox, GOG games)
    pub set_log: bool,        // the settings log (games' settings files, for recipes): off unless switched on
    pub set_seen: bool,       // the note about reading games' settings files has been read
    pub dash_on: Vec<bool>,   // per METRICS entry: on the dashboard
    pub dash_col: Vec<u32>,   // per METRICS entry: its colour there (0 its own)
    pub dash_oled_ok: bool,   // the OLED note has been read
    pub vrr_min: i32,         // the screen's lowest VRR rate (0: found automatically)
    pub pc_idle_w: i32,       // the whole PC at the wall when idle, typed by the user (0: estimate)
    pub pc_idle_cg: f64,      // CPU and GPU draw when that was typed, W (0: learned)
    /// Stock figures typed by the user (0: read automatically): GPU max clock at
    /// stock MHz, GPU power limit W, CPU max boost MHz, CPU voltage under load mV,
    /// CPU power limit W, RAM rated speed MT/s
    pub stock: [i32; 6],
    pub tune_tag: bool,       // the overlay tags a tuned GPU or CPU "OC" / "UV"
    pub tile_order: Vec<(String, Vec<String>)>, // Sensors: each card's boxes as you moved them (card, box ids)
    pub moved_tile: bool,     // a box has been moved once (the "right click and hold" note stops)
    pub welcome_seen: bool,   // the welcome card won't show again (2.60)
    pub setup_done: bool,     // the getting started checklist is finished or closed
    pub saw_game: bool,       // a game has been seen drawing frames
    pub used_hotkey: bool,    // the overlay's hotkey has been pressed once
    pub seen_version: String, // the version whose "What's new" was seen (or closed)
    /// Stock figures learned while playing at stock (0: not learned): GPU clock
    /// MHz, GPU mV, GPU W, CPU MHz, CPU mV, CPU W, RAM MT/s, the GPU driver max clock MHz
    pub learned: [i32; 8],
    pub learned_tim: String,  // the RAM timings then ("30-38-38-96")
    pub learned_at: i64,      // when (unix seconds); 0 never
    pub learned_game: String, // the game played while learning
    pub show_on: i32,         // 0 on the game, 1 on a second screen
    pub show_mon: i32,        // which screen (0 the main one)
    pub show_mon_id: String,  // that screen's own identity, so rearranging screens doesn't move it
    pub show_size: i32,       // 0 as set, 1 larger, 2 largest
    pub hotkey: (u32, u32), // (modifiers, virtual key); (0, 0) = none
    pub overlay: bool,
    pub limits: Vec<Limit>, // per ALERTS entry
    pub notify_popup: bool,
    pub notify_windows: bool,
    pub notify_colour: bool,
    pub notify_sound: bool,
    pub bench_labels: BTreeMap<String, String>, // game key -> its benchmark label
    pub clk_fast: bool,         // CPU clock: the fastest core
    pub clk_avg: bool,          // and / or the cores' average
    pub vram_gb: bool,
    pub vram_pct: bool,
    pub ram_gb: bool,
    pub self_mb: bool,  // FrameLens itself: memory
    pub self_cpu: bool, // and CPU
    pub ram_pct: bool,
    pub ignore: Vec<String>,    // apps that never count as the game (lower case exe names)
    pub src_order: Vec<String>, // "hwinfo", "nvidia", "gpuz", "afterburner"
    pub fps_pos: i32,           // 0 left of the other figures, 1 between them, 2 right of them
    pub frame_slot: i32,        // where the frame panel sits: 0 first, 1 after GPU ... 5 last
    pub fps_size: i32,          // percent, 75 to 300
    pub accent: i32,            // index into ACCENTS
    pub ui_theme: i32,          // the settings window and dashboard: 0 dark, 1 light, 2 follow Windows
    pub autostart: bool,        // start FrameLens when you sign in to Windows
    pub font: i32,              // index into FONTS (the overlay's font)
}

/// The accent colours.
pub const ACCENTS: [(&str, u32); 17] = [
    ("Lime", 0xC6FF3D), ("Teal", 0x2DD4BF), ("Light blue", 0x7DD3FC), ("Blue", 0x3B82F6), ("Indigo", 0x818CF8),
    ("Purple", 0xC084FC), ("Pink", 0xF472B6), ("Red", 0xF87171), ("Orange", 0xFB923C), ("Gold", 0xFACC15),
    ("White", 0xF2F4F7), ("Grey", 0x9AA4AF),
    ("Iceberg", 0x71A6D2), ("Independence", 0x4C516D), ("Seal brown", 0x59260B), ("Japanese violet", 0x5B3256),
    ("Blue jeans", 0x5DADEC),
];

/// The overlay fonts: (name shown, Windows font name). The first three are built in;
/// Barlow Semi Condensed (2.40) is the default. Saved by name: see "font_name".
/// Windows keeps font names to 31 letters, so some Bahnschrift ones are cut short.
pub const FONTS: [(&str, &str); 20] = [
    ("Barlow Semi Condensed", crate::draw::OVERLAY_DEFAULT), ("Chakra Petch", "Chakra Petch"), ("JetBrains Mono", "JetBrains Mono"), ("Unispace", "Unispace"),
    ("Verdana", "Verdana"), ("Rockwell", "Rockwell"), ("Rockwell Condensed", "Rockwell Condensed"),
    ("Rockwell Extra Bold", "Rockwell Extra Bold"),
    ("Bahnschrift", "Bahnschrift"), ("Bahnschrift Light", "Bahnschrift Light"),
    ("Bahnschrift SemiLight", "Bahnschrift SemiLight"), ("Bahnschrift SemiBold", "Bahnschrift SemiBold"),
    ("Bahnschrift SemiCondensed", "Bahnschrift SemiCondensed"), ("Bahnschrift Condensed", "Bahnschrift Condensed"),
    ("Bahnschrift Light SemiCondensed", "Bahnschrift Light SemiCondensed"),
    ("Bahnschrift Light Condensed", "Bahnschrift Light Condensed"),
    ("Bahnschrift SemiLight SemiCondensed", "Bahnschrift SemiLight SemiConde"),
    ("Bahnschrift SemiLight Condensed", "Bahnschrift SemiLight Condensed"),
    ("Bahnschrift SemiBold SemiCondensed", "Bahnschrift SemiBold SemiConden"),
    ("Bahnschrift SemiBold Condensed", "Bahnschrift SemiBold Condensed"),
];

pub const DEFAULT_IGNORE: [&str; 8] = ["chrome.exe", "msedge.exe", "firefox.exe", "discord.exe", "spotify.exe",
                                       "steamwebhelper.exe", "obs64.exe", "explorer.exe"];
pub const SOURCES: [&str; 4] = ["hwinfo", "nvidia", "gpuz", "afterburner"];

impl Settings {
    pub fn accent(&self) -> u32 {
        ACCENTS[(self.accent.max(0) as usize).min(ACCENTS.len() - 1)].1
    }
    pub fn is_ignored(&self, exe: &str) -> bool {
        let e = exe.to_ascii_lowercase();
        self.ignore.iter().any(|x| *x == e)
    }
}

impl Default for Settings {
    fn default() -> Self {
        // a sensible starting set; everything else is a tick away
        let on = METRICS.iter().map(|m| !matches!(m.key, "avg" | "ssd_act" | "ssd_w" | "gpu_mem" | "gpu_hi" | "pin16v" | "session" | "gpu_clk"
            | "mem_clk" | "gpu_fan" | "cpu_clk" | "clock" | "fan1" | "fan2" | "fan3" | "fan4" | "fan5" | "fan6" | "fan7" | "fan8" | "ssd_free" | "anim" | "jitter" | "loss" | "self")
            // the battery only where there is one (laptops and handhelds)
            && (m.key != "battery" || crate::sensors::has_battery())).collect();
        let limits = ALERTS.iter().map(|a| Limit { on: a.on, warn: a.warn, crit: a.crit }).collect();
        Settings {
            on, ft_number: true, lat_from: 0, cb_safe: false, anim_real: true, anim_avg: false, style_group: -1, ftg_on: true, ft_view: 0, ft_cap: 33, gs_style: -1, sep_panels: false, low_span: 0, low_avg: false, outline: false, ftg_slot: 1, stutter_mode: 2, stutter_sens: 1, stutter_flash: 0, stutter_sound: false, stutter_why: true, cpu_threads: false, thr_panel: false, thr_spot: 3, thr_across: false, game_art: 2, bench_len: 60, bench_view: 0, bench_metric: -1, fg_tag: true, real_fps: true, edge_lines: 0, horizontal: false, names: true, compact: false, cnames: 2, fg_added: false, lat_tag: false, mix: true,
            style_all: 1, style_sec: [4, 3, 2, 1, 1, 1], background: 0, tint: 55, hud_colours: false, scale: 130,
            game_name: true, hw_names: 1, place: 0, patch_notes: true, split: false, split_at: [1, 0, 0, 2, 2, 5], sec_order: [0, 1, 2, 3, 4, 5], gs_slot: 7, place_fine: true, gap: 20, nudge_x: 0, nudge_y: 0, only_in_game: false,
            game_mode: 0, quiet_alerts: 2, quiet_drops: true, quiet_hold: true, desk_mode: 0, strip_parts: 7,
            desk_summary: false, summary_secs: 60, summary_skip: true, peek_key: (0x0002 | 0x0001, 0x51), reset_key: (0, 0), gs_on: [false; 7], gs_show: true, gs_spot: 6, gs_res: 2, gs_keys: [(0, 0); 4], units_sup: false, temp_f: false, font_figures: false,
            clk_why: true, ping_to: 0, ping_online: true, vrr_tip: true, credit_mark: true, hide_na: true, win_size: 1, hist_keep: 0, pace_on: false, pace_mins: 2, pace_spot: 6, pace_size: 1, vrr_min: 0, dash: true, set_log: false, set_seen: false, online_look: true, read_settings: true, games_grid: true, games_sort: 0, games_filter: 0, games_feat: 0, nv_vsync: true, update_check: true, update_skip: String::new(),
            dash_on: METRICS.iter().map(|m| matches!(m.key, "fps" | "ft" | "low1" | "lat" | "gpu" | "gpu_t" | "gpu_hot" | "vram" | "gpu_pwr"
                | "cpu" | "cpu_t" | "cpu_pwr" | "ram" | "sys_pwr" | "ping")).collect(),
            dash_col: vec![0; METRICS.len()], dash_oled_ok: false, pc_idle_w: 0, pc_idle_cg: 0.0, stock: [0; 6], tune_tag: false, tile_order: Vec::new(), moved_tile: false,
            welcome_seen: false, setup_done: false, saw_game: false, used_hotkey: false, seen_version: crate::VERSION.to_string(), learned: [0; 8], learned_tim: String::new(), learned_at: 0, learned_game: String::new(), show_on: 0, show_mon: 1, show_mon_id: String::new(), show_size: 1,
            hotkey: (0x0002 | 0x0004, 0x4F), overlay: true, limits, notify_popup: true, notify_windows: true,
            notify_colour: true, notify_sound: false, bench_labels: BTreeMap::new(),
            clk_fast: true, clk_avg: false, vram_gb: true, vram_pct: true, ram_gb: true, ram_pct: true, self_mb: true, self_cpu: true,
            ignore: DEFAULT_IGNORE.iter().map(|x| x.to_string()).collect(),
            src_order: SOURCES.iter().map(|x| x.to_string()).collect(),
            fps_pos: 0, frame_slot: 0, fps_size: 100, accent: 0, ui_theme: 0, autostart: false, font: 0,
        }
    }
}

pub fn path() -> Option<PathBuf> {
    let a = std::env::var("APPDATA").ok()?;
    let d = PathBuf::from(a).join("FrameLens FPS");
    let _ = std::fs::create_dir_all(&d);
    Some(d.join("settings.txt"))
}

impl Settings {
    /// The style a section uses.
    pub fn style_of(&self, group: usize) -> i32 {
        if self.mix && !self.combined_now() { self.style_sec[group.min(5)] } else { self.style_all }
    }

    /// The Game settings part's style: its own when mixing by section (horizontal), else the one style.
    pub fn gs_style_now(&self) -> i32 {
        if self.mix && !self.combined_now() && self.gs_style >= 0 { self.gs_style } else { self.style_all }
    }

    /// The vertical layout is always one combined panel, in one style.
    pub fn combined_now(&self) -> bool {
        !self.horizontal
    }

    pub fn load() -> Settings {
        match path() {
            Some(p) => Settings::load_from(&p),
            None => Settings::default(),
        }
    }

    pub fn load_from(p: &std::path::Path) -> Settings {
        let mut s = Settings::default();
        let Ok(txt) = std::fs::read_to_string(p) else { return s };
        let mut style_ver = 1;
        let mut desk_seen = false;
        let mut quiet_ver = 1;
        // (settings from before 2.60: a returning user, so no welcome or
        // checklist, but What's new once)
        let (mut had_welcome, mut had_ver) = (false, false);
        let mut order_seen = false;
        for line in txt.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let n = v.parse::<i32>().ok();
            let b = v == "1" || v == "true";
            match k {
                "ft_number" => s.ft_number = b,
                "anim_real" => s.anim_real = b,
                "cb_safe" => s.cb_safe = b,
                "lat_from" => s.lat_from = n.unwrap_or(0).clamp(0, 2),
                "anim_avg" => s.anim_avg = b,
                "style_group" => s.style_group = n.unwrap_or(-1),
                "ftg_on" => s.ftg_on = b,
                "outline" => s.outline = b,
                "thr_panel" => s.thr_panel = b,
                "thr_across" => s.thr_across = b,
                "thr_spot" => s.thr_spot = n.unwrap_or(3).clamp(0, 8),
                "ftg_slot" => s.ftg_slot = n.unwrap_or(1).clamp(0, 6),
                "fg_tag" => s.fg_tag = b,
                "game_art" => s.game_art = n.unwrap_or(2).clamp(0, 2),
                "stutter_mode" => s.stutter_mode = n.unwrap_or(2).clamp(0, 2),
                "ft_mode" => s.ft_view = n.filter(|v| (0..=2).contains(v)).unwrap_or(0),
                "ft_cap" => s.ft_cap = n.filter(|v| [0, 20, 33, 50, 100].contains(v)).unwrap_or(33),
                "low_avg" => s.low_avg = b,
                "sep_panels" => s.sep_panels = b,
                "gs_style" => s.gs_style = n.unwrap_or(-1).clamp(-1, STYLES.len() as i32 - 1),
                "low_span" => s.low_span = n.map(|v| v as u32).filter(|v| crate::frames::SPANS.contains(v)).unwrap_or(0),
                "stutter_sens" => s.stutter_sens = n.unwrap_or(1).clamp(0, 2),
                "stutter_flash" => s.stutter_flash = n.unwrap_or(0).clamp(0, 2),
                "stutter_sound" => s.stutter_sound = b,
                "stutter_why" => s.stutter_why = b,
                "cpu_threads" => s.cpu_threads = b,
                "bench_len" => s.bench_len = n.unwrap_or(60).clamp(0, 600),
                "bench_view" => s.bench_view = n.unwrap_or(0).clamp(0, 3),
                "bench_bars" => s.bench_metric = n.unwrap_or(-1).clamp(-1, 10),
                "real_fps" => s.real_fps = b,
                "edge_lines" => s.edge_lines = n.unwrap_or(0).clamp(0, 2),
                "horizontal" => s.horizontal = b,
                "names" => s.names = b,
                "compact" => s.compact = b,
                "cnames" => s.cnames = n.unwrap_or(2).clamp(0, 4),
                "fg_added" => s.fg_added = b,
                "lat_tag" => s.lat_tag = b,
                "mix" => s.mix = b,
                "style_all" => s.style_all = n.unwrap_or(1).clamp(0, 99),
                "style_sec" => {
                    for (i, x) in v.split(',').take(6).enumerate() {
                        s.style_sec[i] = x.trim().parse::<i32>().unwrap_or(1).clamp(0, 99);
                    }
                }
                "style_ver" => style_ver = n.unwrap_or(1),
                "background" => s.background = n.unwrap_or(0).clamp(0, 3),
                "tint" => s.tint = n.unwrap_or(55).clamp(0, 100),
                "hud_colours" => s.hud_colours = b,
                "scale" => s.scale = n.unwrap_or(100).clamp(60, 250),
                "game_name" => s.game_name = b,
                "hw_names" => s.hw_names = n.unwrap_or(1).clamp(0, 2),
                "place" => s.place = n.unwrap_or(0).clamp(0, 8),
                "split" => s.split = b,
                "patch_notes" => s.patch_notes = b,
                "sec_order" => {
                    let o: Vec<u8> = v.split(',').filter_map(|x| x.trim().parse::<u8>().ok()).filter(|x| *x < 6).collect();
                    let mut seen = [false; 6];
                    if o.len() == 6 && o.iter().all(|&x| !std::mem::replace(&mut seen[x as usize], true)) {
                        s.sec_order.copy_from_slice(&o);
                        order_seen = true;
                    }
                }
                "gs_slot" => s.gs_slot = n.unwrap_or(7).clamp(0, 7),
                "place_fine" => s.place_fine = b,
                "split_at" => {
                    for (i, x) in v.split(',').take(6).enumerate() {
                        s.split_at[i] = x.trim().parse::<i32>().unwrap_or(0).clamp(0, 8);
                    }
                }
                "gap" => s.gap = n.unwrap_or(20).clamp(0, 400),
                "nudge_x" => s.nudge_x = n.unwrap_or(0).clamp(-2000, 2000),
                "nudge_y" => s.nudge_y = n.unwrap_or(0).clamp(-2000, 2000),
                "only_in_game" => s.only_in_game = b,
                "game_mode" => s.game_mode = n.unwrap_or(0).clamp(0, 3),
                // 1.74 saved a tick (0 / 1): ticked becomes critical and lasting warnings
                "quiet_alerts" => s.quiet_alerts = match n { Some(0) => 0, Some(1) if !v.contains('.') && quiet_ver < 2 => 2, Some(x) => x.clamp(0, 2), None => 2 },
                "quiet_ver" => quiet_ver = n.unwrap_or(1),
                "quiet_drops" => s.quiet_drops = b,
                "quiet_hold" => s.quiet_hold = b,
                "desk_mode" => {
                    s.desk_mode = n.unwrap_or(0).clamp(0, 2);
                    desk_seen = true;
                }
                "strip_parts" => s.strip_parts = n.unwrap_or(7).clamp(0, 15),
                "desk_summary" => s.desk_summary = b,
                "summary_secs" => s.summary_secs = n.unwrap_or(60).clamp(15, 180),
                "summary_skip" => s.summary_skip = b,
                "units_sup" => s.units_sup = b,
                "temp_f" => s.temp_f = b,
                "font_figures" => s.font_figures = b,
                "clk_why" => s.clk_why = b,
                "ping_to" => s.ping_to = n.unwrap_or(0).clamp(0, 2),
                "ping_online" => s.ping_online = b,
                "vrr_tip" => s.vrr_tip = b,
                "credit_mark" => s.credit_mark = b,
                "hide_na" => s.hide_na = b,
                "win_size" => s.win_size = n.unwrap_or(1).clamp(0, 2),
                "hist_keep" => s.hist_keep = n.unwrap_or(0).clamp(0, 3),
                "pace_on" => s.pace_on = b,
                "pace_mins" => s.pace_mins = match n.unwrap_or(2) { 1 => 1, 5 => 5, _ => 2 },
                "pace_spot" => s.pace_spot = n.unwrap_or(6).clamp(0, 8),
                "pace_size" => s.pace_size = n.unwrap_or(1).clamp(0, 3),
                "dash" => s.dash = b,
                "set_log" => s.set_log = b,
                "online_look" => s.online_look = b,
                "read_settings" => s.read_settings = b,
                "games_grid" => s.games_grid = b,
                "games_sort" => s.games_sort = n.filter(|v| (0..=2).contains(v)).unwrap_or(0),
                "games_filter" => s.games_filter = n.filter(|v| (0..=2).contains(v)).unwrap_or(0),
                "games_feat" => s.games_feat = n.filter(|v| (0..=4).contains(v)).unwrap_or(0),
                "nv_vsync" => s.nv_vsync = b,
                "update_check" => s.update_check = b,
                "set_seen" => s.set_seen = b,
                "dash_oled_ok" => s.dash_oled_ok = b,
                "vrr_min" => s.vrr_min = n.unwrap_or(0).clamp(0, 240),
                "pc_idle_w" => s.pc_idle_w = n.unwrap_or(0).clamp(0, 2000),
                "stock" => {
                    for (i, x) in v.split(',').take(6).enumerate() {
                        s.stock[i] = x.trim().parse::<i32>().unwrap_or(0).clamp(0, 20000);
                    }
                }
                "tune_tag" => s.tune_tag = b,
                "moved_tile" => s.moved_tile = b,
                "welcome_seen" => { s.welcome_seen = b; had_welcome = true; }
                "setup_done" => s.setup_done = b,
                "saw_game" => s.saw_game = b,
                "used_hotkey" => s.used_hotkey = b,
                "seen_version" => { s.seen_version = v.to_string(); had_ver = true; }
                "learned" => {
                    for (i, x) in v.split(',').take(8).enumerate() {
                        s.learned[i] = x.trim().parse::<i32>().unwrap_or(0).clamp(0, 20000);
                    }
                }
                "learned_tim" => s.learned_tim = v.trim().chars().filter(|c| c.is_ascii_digit() || *c == '-').take(24).collect(),
                "learned_at" => s.learned_at = v.trim().parse().unwrap_or(0),
                "learned_game" => s.learned_game = v.trim().chars().take(80).collect(),
                "pc_idle_cg" => s.pc_idle_cg = v.trim().parse::<f64>().unwrap_or(0.0).clamp(0.0, 1500.0),
                "show_on" => s.show_on = n.unwrap_or(0).clamp(0, 1),
                "show_mon" => s.show_mon = n.unwrap_or(1).clamp(0, 8),
                "show_mon_id" => s.show_mon_id = v.trim().to_string(),
                "show_size" => s.show_size = n.unwrap_or(1).clamp(0, 2),
                "gs_on" => {
                    for (i, c) in v.trim().chars().take(7).enumerate() {
                        s.gs_on[i] = c == '1';
                    }
                }
                "gs_show" => s.gs_show = b,
                "gs_spot" => s.gs_spot = n.unwrap_or(6).clamp(0, 8),
                "gs_res" => s.gs_res = n.unwrap_or(2).clamp(0, 2),
                "gs_keys" => {
                    for (i, kp) in v.split(';').take(4).enumerate() {
                        if let Some((m, k)) = kp.split_once(',') {
                            s.gs_keys[i] = (m.trim().parse().unwrap_or(0), k.trim().parse().unwrap_or(0));
                        }
                    }
                }
                "reset_key" => {
                    if let Some((m, k)) = v.split_once(',') {
                        s.reset_key = (m.trim().parse().unwrap_or(0), k.trim().parse().unwrap_or(0));
                    }
                }
                "peek_key" => {
                    if let Some((m, k)) = v.split_once(',') {
                        s.peek_key = (m.trim().parse().unwrap_or(0), k.trim().parse().unwrap_or(0));
                    }
                }
                "hotkey" => {
                    if let Some((m, k)) = v.split_once(',') {
                        s.hotkey = (m.trim().parse().unwrap_or(0), k.trim().parse().unwrap_or(0));
                    }
                }
                "overlay" => s.overlay = b,
                "notify_popup" => s.notify_popup = b,
                "notify_windows" => s.notify_windows = b,
                "notify_colour" => s.notify_colour = b,
                "notify_sound" => s.notify_sound = b,
                "clk_fast" => s.clk_fast = b,
                "clk_avg" => s.clk_avg = b,
                "vram_gb" => s.vram_gb = b,
                "vram_pct" => s.vram_pct = b,
                "ram_gb" => s.ram_gb = b,
                "self_mb" => s.self_mb = b,
                "self_cpu" => s.self_cpu = b,
                "ram_pct" => s.ram_pct = b,
                "ignore" => {
                    s.ignore = v.split(',').map(|x| x.trim().to_ascii_lowercase()).filter(|x| !x.is_empty()).collect();
                }
                "src_order" => {
                    let mut o: Vec<String> = Vec::new();
                    for x in v.split(',').map(|x| x.trim()) {
                        if SOURCES.contains(&x) && !o.iter().any(|y| y == x) {
                            o.push(x.to_string());
                        }
                    }
                    for x in SOURCES {
                        if !o.iter().any(|y| y == x) {
                            o.push(x.to_string());
                        }
                    }
                    s.src_order = o;
                }
                "fps_pos" => s.fps_pos = n.unwrap_or(0).clamp(0, 2),
                "frame_slot" => s.frame_slot = n.unwrap_or(0).clamp(0, 5),
                "fps_size" => s.fps_size = n.unwrap_or(100).clamp(75, 300),
                "accent" => s.accent = n.unwrap_or(0).clamp(0, ACCENTS.len() as i32 - 1),
                "ui_theme" => s.ui_theme = n.unwrap_or(0).clamp(0, 2),
                "autostart" => s.autostart = b,
                // before 2.40 the font was saved as its place in the list, where
                // 0 was Chakra Petch, then the default: that moves to the new
                // default once; any other choice keeps its font
                "font" => s.font = n.map_or(0, |i| if i <= 0 { 0 } else { i + 1 }).clamp(0, FONTS.len() as i32 - 1),
                "font_name" => s.font = FONTS.iter().position(|f| f.0 == v.trim()).map_or(0, |i| i as i32),
                _ => {
                    if let Some(key) = k.strip_prefix("dash.") {
                        if let Some(i) = METRICS.iter().position(|m| m.key == key) {
                            s.dash_on[i] = b;
                        }
                    } else if let Some(key) = k.strip_prefix("dashcol.") {
                        if let Some(i) = METRICS.iter().position(|m| m.key == key) {
                            s.dash_col[i] = u32::from_str_radix(v.trim().trim_start_matches('#'), 16).unwrap_or(0);
                        }
                    } else if let Some(card) = k.strip_prefix("order.") {
                        let o: Vec<String> = v.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
                        s.tile_order.retain(|t| t.0 != card);
                        if !o.is_empty() {
                            s.tile_order.push((card.to_string(), o));
                        }
                    } else if let Some(key) = k.strip_prefix("show.") {
                        if let Some(i) = METRICS.iter().position(|m| m.key == key) {
                            s.on[i] = b;
                        } else if (key == "rad_fans" || key == "case_fans") && b {
                            // before 2.40: radiator and case fans; now each fan by name
                            for (i, m) in METRICS.iter().enumerate() {
                                if m.key.starts_with("fan") && m.key.len() == 4 {
                                    s.on[i] = true;
                                }
                            }
                        }
                    } else if let Some(key) = k.strip_prefix("alert.") {
                        if let Some(i) = ALERTS.iter().position(|a| a.key == key) {
                            let p: Vec<&str> = v.split(',').map(|x| x.trim()).collect();
                            if p.len() == 3 {
                                s.limits[i] = Limit { on: p[0] == "1", warn: p[1].parse().unwrap_or(ALERTS[i].warn),
                                                      crit: p[2].parse().unwrap_or(ALERTS[i].crit) };
                            }
                        }
                    } else if let Some(key) = k.strip_prefix("bench_label.") {
                        if !v.is_empty() {
                            s.bench_labels.insert(key.to_string(), v.to_string());
                        }
                    }
                }
            }
        }
        if !(s.clk_fast || s.clk_avg) {
            s.clk_fast = true;
        }
        if !(s.vram_gb || s.vram_pct) {
            s.vram_gb = true;
        }
        if !(s.self_mb || s.self_cpu) {
            s.self_mb = true;
        }
        if !(s.ram_gb || s.ram_pct) {
            s.ram_gb = true;
        }
        // jitter and lost packets are no longer offered (2.49)
        for k in ["jitter", "loss"] {
            let i = metric(k);
            if let Some(o) = s.on.get_mut(i) {
                *o = false;
            }
        }
        let fix = |v: i32| {
            let v = if style_ver < 2 { style_from_v1(v) } else { v };
            let v = if style_ver < 3 { style_from_v2(v) } else { v };
            let v = v.clamp(0, STYLES.len() as i32 - 1);
            replace_gone(v)
        };
        s.style_all = fix(s.style_all);
        s.style_sec = s.style_sec.map(fix);
        if s.gs_style >= 0 { s.gs_style = fix(s.gs_style); }
        // No panel (removed in 1.0.5) is List with BACKGROUND NONE
        if s.style_all == 5 || (s.mix && s.style_sec.contains(&5)) {
            s.background = 3;
        }
        s.style_all = if s.style_all == 5 { 1 } else { s.style_all };
        // Cards (1.0.5 tests) is List with SECTIONS: SEPARATE
        if s.style_all == 48 || (s.mix && s.style_sec.contains(&48)) {
            s.sep_panels = true;
        }
        s.style_all = if s.style_all == 48 { 1 } else { s.style_all };
        s.style_sec = s.style_sec.map(|v| if v == 48 { 1 } else { v });
        s.style_sec = s.style_sec.map(|v| if v == 5 { 1 } else { v });
        // before 1.74 "Only while a game is running" decided the desktop
        if !desk_seen {
            s.desk_mode = if s.only_in_game { 2 } else { 0 };
        }
        if !had_welcome {
            s.welcome_seen = true;
            s.setup_done = true;
        }
        if !had_ver {
            s.seen_version.clear();
        }
        // (before 1.0.4: only the frame panel's place; the rest in their
        // usual order)
        if !order_seen {
            s.sec_order = order_from_slot(s.frame_slot);
        }
        s
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        let _ = crate::write_safe(&p, self.to_text());
    }

    /// The settings as the lines of a settings file.
    pub fn to_text(&self) -> String {
        let b = |v: bool| if v { "1" } else { "0" };
        let mut out = String::new();
        let mut put = |k: &str, v: String| {
            out += &format!("{k} = {v}\n");
        };
        put("ft_number", b(self.ft_number).into());
        put("anim_real", b(self.anim_real).into());
        put("cb_safe", b(self.cb_safe).into());
        put("lat_from", self.lat_from.to_string());
        put("anim_avg", b(self.anim_avg).into());
        put("style_group", self.style_group.to_string());
        put("ftg_on", b(self.ftg_on).into());
        put("outline", b(self.outline).into());
        put("thr_panel", b(self.thr_panel).into());
        put("thr_across", b(self.thr_across).into());
        put("thr_spot", self.thr_spot.to_string());
        put("ftg_slot", self.ftg_slot.to_string());
        put("fg_tag", (if self.fg_tag { "1" } else { "0" }).to_string());
        put("game_art", self.game_art.to_string());
        put("stutter_mode", self.stutter_mode.to_string());
        put("ft_mode", self.ft_view.to_string());
        put("ft_cap", self.ft_cap.to_string());
        put("low_avg", if self.low_avg { "1" } else { "0" }.to_string());
        put("low_span", self.low_span.to_string());
        put("sep_panels", if self.sep_panels { "1" } else { "0" }.to_string());
        put("gs_style", self.gs_style.to_string());
        put("stutter_sens", self.stutter_sens.to_string());
        put("stutter_flash", self.stutter_flash.to_string());
        put("stutter_sound", (if self.stutter_sound { "1" } else { "0" }).to_string());
        put("stutter_why", (if self.stutter_why { "1" } else { "0" }).to_string());
        put("cpu_threads", (if self.cpu_threads { "1" } else { "0" }).to_string());
        put("bench_len", self.bench_len.to_string());
        put("bench_view", self.bench_view.to_string());
        put("bench_bars", self.bench_metric.to_string());
        put("real_fps", (if self.real_fps { "1" } else { "0" }).to_string());
        put("edge_lines", self.edge_lines.to_string());
        put("horizontal", b(self.horizontal).into());
        put("names", b(self.names).into());
        put("compact", b(self.compact).into());
        put("cnames", self.cnames.to_string());
        put("fg_added", b(self.fg_added).into());
        put("lat_tag", b(self.lat_tag).into());
        put("mix", b(self.mix).into());
        put("style_ver", "3".to_string());
        put("style_all", self.style_all.to_string());
        put("style_sec", self.style_sec.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","));
        put("background", self.background.to_string());
        put("tint", self.tint.to_string());
        put("hud_colours", b(self.hud_colours).into());
        put("scale", self.scale.to_string());
        put("game_name", b(self.game_name).into());
        put("hw_names", self.hw_names.to_string());
        put("place", self.place.to_string());
        put("split", (if self.split { "1" } else { "0" }).to_string());
        put("patch_notes", (if self.patch_notes { "1" } else { "0" }).to_string());
        put("split_at", self.split_at.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","));
        put("sec_order", self.sec_order.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","));
        put("gs_slot", self.gs_slot.to_string());
        put("place_fine", b(self.place_fine).into());
        put("gap", self.gap.to_string());
        put("nudge_x", self.nudge_x.to_string());
        put("nudge_y", self.nudge_y.to_string());
        put("game_mode", self.game_mode.to_string());
        put("quiet_ver", "2".into());
        put("quiet_alerts", self.quiet_alerts.to_string());
        put("quiet_drops", b(self.quiet_drops).into());
        put("quiet_hold", b(self.quiet_hold).into());
        put("desk_mode", self.desk_mode.to_string());
        put("strip_parts", self.strip_parts.to_string());
        put("desk_summary", b(self.desk_summary).into());
        put("summary_secs", self.summary_secs.to_string());
        put("summary_skip", b(self.summary_skip).into());
        put("units_sup", b(self.units_sup).into());
        put("temp_f", b(self.temp_f).into());
        put("font_figures", b(self.font_figures).into());
        put("clk_why", b(self.clk_why).into());
        put("ping_to", self.ping_to.to_string());
        put("ping_online", b(self.ping_online).into());
        put("vrr_tip", b(self.vrr_tip).into());
        put("credit_mark", b(self.credit_mark).into());
        put("hide_na", b(self.hide_na).into());
        put("win_size", self.win_size.to_string());
        put("hist_keep", self.hist_keep.to_string());
        put("pace_on", b(self.pace_on).into());
        put("pace_mins", self.pace_mins.to_string());
        put("pace_spot", self.pace_spot.to_string());
        put("pace_size", self.pace_size.to_string());
        put("dash", b(self.dash).into());
        put("set_log", b(self.set_log).into());
        put("online_look", b(self.online_look).into());
        put("read_settings", b(self.read_settings).into());
        put("games_grid", b(self.games_grid).into());
        put("games_sort", self.games_sort.to_string());
        put("games_filter", self.games_filter.to_string());
        put("games_feat", self.games_feat.to_string());
        put("nv_vsync", b(self.nv_vsync).into());
        put("update_check", b(self.update_check).into());
        put("update_skip", self.update_skip.clone());
        put("set_seen", b(self.set_seen).into());
        put("dash_oled_ok", b(self.dash_oled_ok).into());
        for (i, m) in METRICS.iter().enumerate() {
            put(&format!("dash.{}", m.key), b(self.dash_on.get(i).copied().unwrap_or(false)).into());
            let c = self.dash_col.get(i).copied().unwrap_or(0);
            if c != 0 {
                put(&format!("dashcol.{}", m.key), format!("{c:06X}"));
            }
        }
        put("vrr_min", self.vrr_min.to_string());
        put("pc_idle_w", self.pc_idle_w.to_string());
        put("stock", self.stock.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(","));
        put("tune_tag", b(self.tune_tag).into());
        put("moved_tile", b(self.moved_tile).into());
        put("welcome_seen", b(self.welcome_seen).into());
        put("setup_done", b(self.setup_done).into());
        put("saw_game", b(self.saw_game).into());
        put("used_hotkey", b(self.used_hotkey).into());
        put("seen_version", self.seen_version.clone());
        for (c, o) in &self.tile_order {
            put(&format!("order.{c}"), o.join(","));
        }
        put("learned", self.learned.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(","));
        put("learned_tim", self.learned_tim.clone());
        put("learned_at", self.learned_at.to_string());
        put("learned_game", self.learned_game.clone());
        put("pc_idle_cg", format!("{:.1}", self.pc_idle_cg));
        put("show_on", self.show_on.to_string());
        put("show_mon", self.show_mon.to_string());
        put("show_mon_id", self.show_mon_id.clone());
        put("show_size", self.show_size.to_string());
        put("peek_key", format!("{},{}", self.peek_key.0, self.peek_key.1));
        put("reset_key", format!("{},{}", self.reset_key.0, self.reset_key.1));
        put("gs_on", self.gs_on.iter().map(|o| if *o { '1' } else { '0' }).collect());
        put("gs_show", b(self.gs_show).into());
        put("gs_spot", self.gs_spot.to_string());
        put("gs_res", self.gs_res.to_string());
        put("gs_keys", self.gs_keys.iter().map(|k| format!("{},{}", k.0, k.1)).collect::<Vec<_>>().join(";"));
        put("hotkey", format!("{},{}", self.hotkey.0, self.hotkey.1));
        put("overlay", b(self.overlay).into());
        put("notify_popup", b(self.notify_popup).into());
        put("notify_windows", b(self.notify_windows).into());
        put("notify_colour", b(self.notify_colour).into());
        put("notify_sound", b(self.notify_sound).into());
        put("clk_fast", b(self.clk_fast).into());
        put("clk_avg", b(self.clk_avg).into());
        put("vram_gb", b(self.vram_gb).into());
        put("self_mb", b(self.self_mb).into());
        put("self_cpu", b(self.self_cpu).into());
        put("vram_pct", b(self.vram_pct).into());
        put("ram_gb", b(self.ram_gb).into());
        put("ram_pct", b(self.ram_pct).into());
        put("ignore", self.ignore.join(","));
        put("src_order", self.src_order.join(","));
        put("fps_pos", self.fps_pos.to_string());
        put("frame_slot", self.frame_slot.to_string());
        put("fps_size", self.fps_size.to_string());
        put("accent", self.accent.to_string());
        put("ui_theme", self.ui_theme.to_string());
        put("autostart", b(self.autostart).into());
        put("font_name", FONTS[self.font.clamp(0, FONTS.len() as i32 - 1) as usize].0.to_string());
        for (m, on) in METRICS.iter().zip(&self.on) {
            put(&format!("show.{}", m.key), b(*on).into());
        }
        for (a, l) in ALERTS.iter().zip(&self.limits) {
            put(&format!("alert.{}", a.key), format!("{},{},{}", b(l.on), l.warn, l.crit));
        }
        for (key, l) in &self.bench_labels {
            put(&format!("bench_label.{key}"), l.clone());
        }
        out
    }
}

pub fn settings() -> &'static Mutex<Settings> {
    static S: OnceLock<Mutex<Settings>> = OnceLock::new();
    S.get_or_init(|| {
        let s = Settings::load();
        ACCENT.store(s.accent(), std::sync::atomic::Ordering::Relaxed);
        crate::draw::set_overlay_font(FONTS[s.font.max(0) as usize].1);
        Mutex::new(s)
    })
}

static ACCENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0xC6FF3D);

/// The accent colour chosen now.
/// Temperatures shown in °F (App-wide; everything is kept in °C).
pub static TEMP_F: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A temperature in °C as shown: °C, or °F when chosen.
pub fn temp(c: f64) -> f64 {
    if TEMP_F.load(std::sync::atomic::Ordering::Relaxed) { c * 9.0 / 5.0 + 32.0 } else { c }
}

/// The same for f32 (History, Benchmark).
pub fn temp32(c: f32) -> f32 {
    temp(c as f64) as f32
}

/// A temperature typed in the shown unit, back to °C.
pub fn temp_in(v: f64) -> f64 {
    if TEMP_F.load(std::sync::atomic::Ordering::Relaxed) { (v - 32.0) * 5.0 / 9.0 } else { v }
}

/// The temperature unit shown: "°C" or "°F".
pub fn deg() -> &'static str {
    if TEMP_F.load(std::sync::atomic::Ordering::Relaxed) { "\u{b0}F" } else { "\u{b0}C" }
}

/// An alert's unit as shown (temperatures in your unit).
pub fn unit_shown(u: &'static str) -> &'static str {
    if u == "\u{b0}C" { deg() } else { u }
}

pub fn accent_now() -> u32 {
    let _ = settings();
    ACCENT.load(std::sync::atomic::Ordering::Relaxed)
}

/// The settings the overlay uses now: your normal settings, with the sensors,
/// look and place of the running game's profile when it has one switched on.
/// The app's own tabs always show and change your normal settings.
pub fn get() -> Settings {
    let mut s = settings().lock().unwrap().clone();
    TEMP_F.store(s.temp_f, std::sync::atomic::Ordering::Relaxed);
    // for code that mustn't wait on the settings (the frames side)
    crate::upmode::READ_ON.store(s.read_settings, std::sync::atomic::Ordering::Relaxed);
    crate::nvdrs::NV_ON.store(s.nv_vsync, std::sync::atomic::Ordering::Relaxed);
    crate::frames::LOW_AVG.store(s.low_avg, std::sync::atomic::Ordering::Relaxed);
    crate::frames::SPAN.store(s.low_span, std::sync::atomic::Ordering::Relaxed);
    // a reading that's switched off takes what hangs off it with it (what was
    // ticked under it is kept, and comes back when it's switched on again)
    for i in 0..METRICS.len() {
        if let Some(p) = parent_of(METRICS[i].key) {
            if !s.on.get(metric(p)).copied().unwrap_or(true) {
                if let Some(o) = s.on.get_mut(i) {
                    *o = false;
                }
            }
        }
    }
    if !s.on.get(metric("ft")).copied().unwrap_or(true) {
        s.ftg_on = false;
        s.pace_on = false;
    }
    if !s.on.get(metric("cpu")).copied().unwrap_or(true) {
        s.thr_panel = false;
    }
    // a profile being changed on the Sensors, Look or Place tab: the overlay
    // shows the changes straight away, before they're applied
    if let Some(d) = live_draft() {
        apply(&mut s, &d, PROFILE_PARTS);
        return s;
    }
    let pr = profiles().lock().unwrap();
    if let Some(k) = pr.active.as_ref() {
        if let Some(p) = pr.list.iter().find(|p| &p.key == k) {
            apply(&mut s, &p.s, PROFILE_PARTS);
        }
    }
    s
}

// ---- changing a game's profile on the Sensors, Look and Place tabs -------------
//
// While the running game's profile is on, those tabs show it and change a
// working copy of it. The copy is only saved into the profile with Apply; if
// the profile is switched off or the game closes first, the changes are dropped.

pub struct Draft {
    pub key: String,
    pub name: String,
    pub s: Settings,
    pub dirty: bool,
}

static DRAFT: Mutex<Option<Draft>> = Mutex::new(None);
/// A short message about the profile (saved, discarded) and when it was set.
pub static DRAFT_NOTE: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);
/// Set while a change comes from the Sensors, Look or Place tab.
pub static TAB_EDITS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Match the working copy to the profile in use: a new one when a profile
/// comes on, none when it goes off (unsaved changes are dropped).
fn sync_draft() {
    let active = {
        let pr = profiles().lock().unwrap();
        pr.active.as_ref().and_then(|k| pr.list.iter().find(|p| &p.key == k).map(|p| (p.key.clone(), p.name.clone(), p.s.clone())))
    };
    let mut d = DRAFT.lock().unwrap();
    let same = match (&*d, &active) {
        (Some(x), Some((k, _, _))) => &x.key == k,
        (None, None) => true,
        _ => false,
    };
    if same {
        return;
    }
    if d.as_ref().map_or(false, |x| x.dirty) {
        *DRAFT_NOTE.lock().unwrap() = Some(("Unsaved profile changes discarded".into(), std::time::Instant::now()));
    }
    *d = active.map(|(key, name, ps)| {
        let mut s = settings().lock().unwrap().clone();
        apply(&mut s, &ps, PROFILE_PARTS);
        Draft { key, name, s, dirty: false }
    });
}

fn live_draft() -> Option<Settings> {
    sync_draft();
    DRAFT.lock().unwrap().as_ref().map(|d| d.s.clone())
}

/// The profile the tabs are showing: (name, has unsaved changes).
pub fn draft_info() -> Option<(String, bool)> {
    sync_draft();
    DRAFT.lock().unwrap().as_ref().map(|d| (d.name.clone(), d.dirty))
}

/// What the Sensors, Look and Place tabs show: the running game's profile
/// (with any unsaved changes) when it's on, else your normal settings.
pub fn get_for_tabs() -> Settings {
    let mut s = get_normal();
    if let Some(d) = live_draft() {
        apply(&mut s, &d, PROFILE_PARTS);
    }
    s
}

/// Save the working copy into the game's profile.
pub fn apply_draft() {
    let (key, name, ds) = {
        let mut g = DRAFT.lock().unwrap();
        let Some(d) = g.as_mut() else { return };
        d.dirty = false;
        (d.key.clone(), d.name.clone(), d.s.clone())
    };
    let now = crate::history::unix_now();
    edit_profile(&key, |p| {
        apply(&mut p.s, &ds, PROFILE_PARTS);
        p.saved = now;
    });
    *DRAFT_NOTE.lock().unwrap() = Some((format!("Saved to {name}"), std::time::Instant::now()));
}

pub fn draft_note() -> Option<String> {
    DRAFT_NOTE.lock().unwrap().as_ref().filter(|(_, t)| t.elapsed().as_secs() < 5).map(|(s, _)| s.clone())
}

/// Your normal settings, whatever profile is in use.
pub fn get_normal() -> Settings {
    TEMP_F.store(settings().lock().unwrap().temp_f, std::sync::atomic::Ordering::Relaxed);
    settings().lock().unwrap().clone()
}

/// While a slider is dragged: keep changes in memory and write the file
/// once, when the mouse is let go (end_defer).
pub static DEFER_SAVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn end_defer() {
    if DEFER_SAVE.swap(false, std::sync::atomic::Ordering::Relaxed) {
        settings().lock().unwrap().save();
    }
}

/// Change your normal settings, save them and redraw the overlay. Game
/// profiles are never changed this way: only by Apply to game.
/// Counts every change of settings (the overlay drops held widths on one).
pub static EDITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn update(f: impl FnOnce(&mut Settings)) {
    EDITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // from the Sensors, Look or Place tab while a profile is on: change its
    // working copy (anything that isn't part of a profile still goes to your
    // normal settings)
    if TAB_EDITS.load(std::sync::atomic::Ordering::Relaxed) && live_draft().is_some() {
        let mut t = get_for_tabs();
        // only a change to the profile's sensors, look or place counts as unsaved
        let parts = |x: &Settings| {
            let mut only = Settings::default();
            apply(&mut only, x, PROFILE_PARTS);
            only.to_text()
        };
        let before = parts(&t);
        f(&mut t);
        let changed = parts(&t) != before;
        {
            let mut g = settings().lock().unwrap();
            let mut n = t.clone();
            apply(&mut n, &g, PROFILE_PARTS);
            *g = n;
            if !DEFER_SAVE.load(std::sync::atomic::Ordering::Relaxed) {
                g.save();
            }
        }
        // unsaved only while it differs from what the profile has saved:
        // changing something and changing it back needs no Apply
        let key = DRAFT.lock().unwrap().as_ref().map(|d| d.key.clone());
        let saved = key.and_then(|k| profiles().lock().unwrap().list.iter().find(|p| p.key == k).map(|p| p.s.clone()));
        let differs = match saved {
            Some(ps) => {
                let mut base = Settings::default();
                apply(&mut base, &ps, PROFILE_PARTS);
                parts(&t) != base.to_text()
            }
            None => changed,
        };
        if let Some(d) = DRAFT.lock().unwrap().as_mut() {
            d.s = t;
            d.dirty = differs;
        }
        side_effects();
        crate::overlay::refresh(true);
        return;
    }
    {
        let mut g = settings().lock().unwrap();
        f(&mut g);
        if !DEFER_SAVE.load(std::sync::atomic::Ordering::Relaxed) {
            g.save();
        }
    }
    side_effects();
    crate::overlay::refresh(true);
}

/// The app's accent follows your normal settings; the overlay's font follows
/// the settings it uses (a game's profile can have its own).
pub fn side_effects() {
    ACCENT.store(get_normal().accent(), std::sync::atomic::Ordering::Relaxed);
    let s = get();
    crate::draw::set_overlay_font(FONTS[s.font.max(0) as usize].1);
}

// ---- game profiles ------------------------------------------------------------------

/// What a game profile holds: sensors shown, look and style, place, and the
/// frame time bar and graph (bits of `apply`'s `controls`).
pub const PROFILE_PARTS: u32 = 2 | 4 | 8 | 32;

/// Copy the parts `controls` picks from `src` onto `dst`.
pub fn apply(dst: &mut Settings, src: &Settings, controls: u32) {
    if controls & 1 != 0 {
        dst.overlay = src.overlay;
    }
    if controls & 2 != 0 {
        dst.on = src.on.clone();
        dst.ft_number = src.ft_number;
        dst.anim_real = src.anim_real;
        dst.cb_safe = src.cb_safe;
        dst.lat_from = src.lat_from;
        dst.anim_avg = src.anim_avg;
        dst.fg_tag = src.fg_tag;
        dst.real_fps = src.real_fps;
        dst.vram_gb = src.vram_gb;
        dst.vram_pct = src.vram_pct;
        dst.ram_gb = src.ram_gb;
        dst.ram_pct = src.ram_pct;
        dst.clk_fast = src.clk_fast;
        dst.clk_avg = src.clk_avg;
        dst.names = src.names;
        dst.fg_added = src.fg_added;
        dst.lat_tag = src.lat_tag;
        dst.game_name = src.game_name;
        dst.hw_names = src.hw_names;
        dst.cpu_threads = src.cpu_threads;
        dst.thr_panel = src.thr_panel;
        dst.thr_across = src.thr_across;
        dst.thr_spot = src.thr_spot;
        dst.gs_on = src.gs_on;
        dst.gs_show = src.gs_show;
        dst.gs_spot = src.gs_spot;
        dst.gs_res = src.gs_res;
    }
    if controls & 4 != 0 {
        dst.mix = src.mix;
        dst.style_all = src.style_all;
        dst.style_sec = src.style_sec;
        dst.background = src.background;
        dst.tint = src.tint;
        dst.hud_colours = src.hud_colours;
        dst.scale = src.scale;
        dst.accent = src.accent;
        dst.font = src.font;
        dst.fps_size = src.fps_size;
        dst.edge_lines = src.edge_lines;
        dst.compact = src.compact;
        dst.cnames = src.cnames;
    }
    if controls & 8 != 0 {
        dst.place = src.place;
        dst.split = src.split;
        dst.split_at = src.split_at;
        dst.sec_order = src.sec_order;
        dst.gs_slot = src.gs_slot;
        dst.gap = src.gap;
        dst.nudge_x = src.nudge_x;
        dst.nudge_y = src.nudge_y;
        dst.horizontal = src.horizontal;
        dst.fps_pos = src.fps_pos;
        dst.frame_slot = src.frame_slot;
    }
    if controls & 16 != 0 {
        dst.limits = src.limits.clone();
    }
    if controls & 32 != 0 {
        dst.ftg_on = src.ftg_on;
        dst.ft_view = src.ft_view;
        dst.ft_cap = src.ft_cap;
        dst.low_avg = src.low_avg;
        dst.low_span = src.low_span;
        dst.sep_panels = src.sep_panels;
        dst.gs_style = src.gs_style;
        dst.outline = src.outline;
        dst.ftg_slot = src.ftg_slot;
    }
}

#[derive(Clone)]
pub struct Profile {
    pub key: String,     // the game's key (its exe name, as History names it)
    pub name: String,
    pub controls: u32,
    pub s: Settings,
    pub target_fps: i32, // 0 = none
    pub preset: String,  // default preset for History, "" = none
    pub bench_len: i32,  // seconds, 0 = use the Benchmark tab's choice
    pub auto: bool,      // when this game runs: true its profile, false your normal settings
    pub saved: i64,      // when it was saved (unix seconds)
    pub src: Option<PathBuf>, // the file it was read from
}

pub fn profile_dir() -> Option<PathBuf> {
    path().map(|p| p.with_file_name("profiles"))
}

impl Profile {
    /// The file it lives in: the one it was read from, else its own name.
    fn file(&self) -> Option<PathBuf> {
        if let Some(p) = &self.src {
            return Some(p.clone());
        }
        self.own_file()
    }
    /// Its own file name: the game's key, ".txt".
    fn own_file(&self) -> Option<PathBuf> {
        let safe: String = self.key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { ' ' }).collect();
        profile_dir().map(|d| d.join(format!("{}.txt", safe.trim())))
    }
    pub fn save(&self) {
        let Some(f) = self.file() else { return };
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let head = format!("profile.key = {}\nprofile.name = {}\nprofile.controls = {}\nprofile.target = {}\nprofile.preset = {}\nprofile.bench = {}\nprofile.auto = {}\nprofile.saved = {}\n",
                           self.key, self.name, self.controls, self.target_fps, self.preset, self.bench_len, if self.auto { 1 } else { 0 }, self.saved);
        let _ = crate::write_safe(&f, head + &self.s.to_text());
    }
    fn load(p: &std::path::Path) -> Option<Profile> {
        let txt = std::fs::read_to_string(p).ok()?;
        let val = |k: &str| txt.lines().find_map(|l| l.split_once('=').filter(|(a, _)| a.trim() == k).map(|(_, v)| v.trim().to_string()));
        Some(Profile {
            // profiles from before 1.37 were keyed by the exe ("game.exe")
            key: crate::history::key_of(&val("profile.key")?),
            name: val("profile.name").unwrap_or_default(),
            // a profile holds sensors, look, place and the bar and graph, nothing else
            controls: PROFILE_PARTS,
            s: {
                // anything this profile file doesn't mention (a sensor or panel
                // added in a later version) stays as it was when you saved it:
                // off, not switched on by default
                let mut st = Settings::load_from(p);
                let has = |k: &str| txt.lines().any(|l| l.split_once('=').map_or(false, |(a, _)| a.trim() == k));
                for (i, m) in METRICS.iter().enumerate() {
                    if !has(&format!("show.{}", m.key)) {
                        st.on[i] = false;
                    }
                }
                if !has("ftg_on") {
                    st.ftg_on = false;
                }
                if !has("compact") {
                    st.compact = false;
                }
                if !has("cpu_threads") {
                    st.cpu_threads = false;
                }
                st
            },
            target_fps: val("profile.target").and_then(|v| v.parse().ok()).unwrap_or(0),
            preset: val("profile.preset").unwrap_or_default(),
            bench_len: val("profile.bench").and_then(|v| v.parse().ok()).unwrap_or(0),
            // profiles from before 1.37 (no save time) come back set to normal
            // settings, so nothing changes until you switch them on
            auto: val("profile.saved").is_some() && val("profile.auto").map_or(true, |v| v != "0"),
            saved: val("profile.saved").and_then(|v| v.parse().ok()).unwrap_or(0),
            src: Some(p.to_path_buf()),
        })
    }
}

pub struct Profiles {
    pub list: Vec<Profile>,
    pub active: Option<String>, // the running game's profile, when switched on
    pub game: Option<String>,   // the game running now (its key)
}

/// Read the settings and profiles from disk again (after a backup is restored).
pub fn reload_all() {
    let fresh = Settings::load();
    *settings().lock().unwrap() = fresh;
    let list = profile_dir().map(|d| tidy_profiles(&d)).unwrap_or_default();
    {
        let mut pr = profiles().lock().unwrap();
        pr.list = list;
        pr.active = None;
    }
    side_effects();
    crate::overlay::refresh(true);
}

pub fn profiles() -> &'static Mutex<Profiles> {
    static P: OnceLock<Mutex<Profiles>> = OnceLock::new();
    P.get_or_init(|| {
        backup_profiles();
        let list = profile_dir().map(|d| tidy_profiles(&d)).unwrap_or_default();
        Mutex::new(Profiles { list, active: None, game: None })
    })
}

/// When a file was last changed (unix seconds), 0 if unknown.
fn modified(p: &std::path::Path) -> i64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

/// Read the profiles in a folder. When two files belong to one game (an
/// old "game.exe.txt" from before 1.37 and a newer "game.txt"), the newest
/// wins and the other is moved to "profiles\old", kept but out of the way.
/// A profile in an old-style file is renamed to its own name, unchanged.
fn tidy_profiles(d: &std::path::Path) -> Vec<Profile> {
    let mut all: Vec<Profile> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            if e.path().is_file() {
                if let Some(p) = Profile::load(&e.path()) {
                    all.push(p);
                }
            }
        }
    }
    let age = |p: &Profile| (p.saved, p.src.as_deref().map_or(0, modified));
    all.sort_by(|a, b| age(b).cmp(&age(a))); // newest first
    let mut list: Vec<Profile> = Vec::new();
    for mut p in all {
        if list.iter().any(|q| q.key == p.key) {
            // an older copy of a profile already read: out of the way
            if let Some(f) = &p.src {
                let old = d.join("old");
                let _ = std::fs::create_dir_all(&old);
                let mut to = old.join(f.file_name().unwrap_or_default());
                let mut n = 2;
                while to.exists() {
                    to = old.join(format!("{} {n}.txt", f.file_stem().unwrap_or_default().to_string_lossy()));
                    n += 1;
                }
                if std::fs::rename(f, &to).is_ok() {
                    crate::log(&format!("older copy of {}'s profile moved to profiles\\old", p.name));
                }
            }
            continue;
        }
        // an old-style file name: give it the profile's own name, contents unchanged
        if let (Some(f), Some(own)) = (p.src.clone(), p.own_file()) {
            if f != own && !own.exists() && std::fs::rename(&f, &own).is_ok() {
                p.src = Some(own);
            }
        }
        list.push(p);
    }
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

/// The first time a new version starts, the profiles are copied to
/// "profiles\backups\<version>" (the last 5 versions are kept).
fn backup_profiles() {
    let Some(d) = profile_dir() else { return };
    let mark = d.join("backups").join("last version.txt");
    if std::fs::read_to_string(&mark).map_or(false, |v| v.trim() == crate::VERSION) {
        return;
    }
    let to = d.join("backups").join(format!("before {}", crate::VERSION));
    let _ = std::fs::create_dir_all(&to);
    let mut copied = 0;
    for sub in ["", "uninstalled"] {
        let from = if sub.is_empty() { d.clone() } else { d.join(sub) };
        let Ok(rd) = std::fs::read_dir(&from) else { continue };
        for e in rd.flatten() {
            if e.path().is_file() {
                let name = if sub.is_empty() { e.file_name().to_string_lossy().to_string() }
                    else { format!("{sub} {}", e.file_name().to_string_lossy()) };
                if std::fs::copy(e.path(), to.join(name)).is_ok() {
                    copied += 1;
                }
            }
        }
    }
    let _ = std::fs::write(&mark, crate::VERSION);
    crate::log(&format!("profiles backed up before {}: {copied} files", crate::VERSION));
    // keep the 5 newest backups
    if let Ok(rd) = std::fs::read_dir(d.join("backups")) {
        let mut dirs: Vec<(i64, PathBuf)> = rd.flatten().filter(|e| e.path().is_dir()).map(|e| (modified(&e.path()), e.path())).collect();
        dirs.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, p) in dirs.into_iter().skip(5) {
            let _ = std::fs::remove_dir_all(p);
        }
    }
}

/// Settings were switched by a profile: the overlay redraws fully next time.
pub static PROFILE_CHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn pick_active(pr: &mut Profiles) {
    let game = pr.game.clone();
    let new = game.filter(|k| pr.list.iter().any(|p| &p.key == k && p.auto));
    if new != pr.active {
        pr.active = new;
        PROFILE_CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The game running now (its exe), checked once a second.
pub fn set_game(exe: Option<&str>) {
    let mut pr = profiles().lock().unwrap();
    let new = exe.map(crate::history::key_of).filter(|k| !k.is_empty());
    if new != pr.game {
        if let Some(k) = &new {
            // a game that was uninstalled is running again: it's back, and so
            // is its profile, as you left it
            if GONE.lock().unwrap().iter().any(|g| g == k) || !pr.list.iter().any(|p| &p.key == k) {
                GONE.lock().unwrap().retain(|g| g != k);
                MISSING.lock().unwrap().retain(|m| &m.0 != k);
                save_gone();
                if let Some(p) = take_back(k) {
                    crate::log(&format!("profile put back: {} is running again", p.name));
                    pr.list.push(p);
                    pr.list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                }
                crate::games::refresh();
            }
        }
    }
    pr.game = new;
    pick_active(&mut pr);
}

/// The game running now (its key), if any.
pub fn running_game() -> Option<String> {
    profiles().lock().unwrap().game.clone()
}

/// Move a game's put-away profile back from "profiles\uninstalled".
fn take_back(key: &str) -> Option<Profile> {
    let bin = profile_dir()?.join("uninstalled");
    for e in std::fs::read_dir(&bin).ok()?.flatten() {
        let Some(mut p) = Profile::load(&e.path()) else { continue };
        if p.key != key {
            continue;
        }
        let f = p.own_file()?;
        std::fs::rename(e.path(), &f).ok()?;
        p.src = Some(f);
        return Some(p);
    }
    None
}

/// A game's profile, if it has one (by exe or by key).
pub fn profile_of(exe: &str) -> Option<Profile> {
    let k = crate::history::key_of(exe);
    profiles().lock().unwrap().list.iter().find(|p| p.key == k).cloned()
}

/// Save your normal settings as the profile of each of these games (key,
/// name), replacing any profile they had. Each is switched on.
pub fn save_to_games(games: &[(String, String)]) {
    // what the tabs show: a profile being changed, or your normal settings
    let normal = get_for_tabs();
    let now = crate::history::unix_now();
    let mut pr = profiles().lock().unwrap();
    for (key, name) in games {
        let old = pr.list.iter().position(|p| &p.key == key);
        let mut p = match old {
            Some(i) => pr.list.remove(i),
            None => Profile { key: key.clone(), name: name.clone(), controls: PROFILE_PARTS, s: normal.clone(), target_fps: 0,
                              preset: String::new(), bench_len: 0, auto: true, saved: now, src: None },
        };
        p.name = name.clone();
        p.s = normal.clone();
        p.controls = PROFILE_PARTS;
        p.auto = true;
        p.saved = now;
        p.save();
        pr.list.push(p);
    }
    pr.list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    pick_active(&mut pr);
    PROFILE_CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Change a profile's own fields.
pub fn edit_profile(key: &str, f: impl FnOnce(&mut Profile)) {
    let mut pr = profiles().lock().unwrap();
    if let Some(p) = pr.list.iter_mut().find(|p| p.key == key) {
        f(p);
        p.save();
    }
    pick_active(&mut pr);
    PROFILE_CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
}

// ---- uninstalled games --------------------------------------------------------------
//
// A game from Steam, Epic, GOG or Xbox is known to be uninstalled when its
// launcher no longer has it, or its exe is gone. Its profile is then taken off
// (moved to "profiles\uninstalled", so nothing is lost for good). Its History
// and Benchmark runs are kept: they're only ever removed by you. Games from
// elsewhere can't be checked, so their profiles always stay.

static GONE: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The last check: when (unix seconds), and the profiles it took off.
static LAST_SCAN: Mutex<Option<(i64, Vec<String>)>> = Mutex::new(None);
static SCANNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The uninstalled games and the ones seen missing once are kept on disk,
/// so a restart doesn't bring uninstalled games back for 5 minutes.
fn gone_file() -> Option<PathBuf> {
    path().map(|p| p.with_file_name("uninstalled games.txt"))
}

fn load_gone() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let Some(f) = gone_file() else { return };
        let Ok(t) = std::fs::read_to_string(f) else { return };
        let (mut g, mut m) = (GONE.lock().unwrap(), MISSING.lock().unwrap());
        for line in t.lines() {
            let p: Vec<&str> = line.split('|').collect();
            match (p.first().copied(), p.len()) {
                (Some("G"), 2..) => g.push(p[1].to_string()),
                (Some("M"), 3..) => m.push((p[1].to_string(), p[2].parse().unwrap_or(0))),
                _ => {}
            }
        }
    });
}

fn save_gone() {
    let Some(f) = gone_file() else { return };
    let mut out = String::new();
    for k in GONE.lock().unwrap().iter() {
        out += &format!("G|{k}\n");
    }
    for (k, t) in MISSING.lock().unwrap().iter() {
        out += &format!("M|{k}|{t}\n");
    }
    let _ = crate::write_safe(&f, out);
}

/// Known to be uninstalled (by the last check).
pub fn is_gone(key: &str) -> bool {
    load_gone();
    GONE.lock().unwrap().iter().any(|k| k == key)
}

pub fn last_scan() -> Option<(i64, Vec<String>)> {
    LAST_SCAN.lock().unwrap().clone()
}

pub fn scanning() -> bool {
    SCANNING.load(std::sync::atomic::Ordering::Relaxed)
}

/// Games flagged as missing by an earlier check, and when (unix seconds):
/// a game only counts as uninstalled once two checks 5 minutes apart agree.
static MISSING: Mutex<Vec<(String, i64)>> = Mutex::new(Vec::new());

/// Is a game still installed? Asks the launchers' own lists first (Steam's
/// app manifests, Epic's manifests, the Xbox app's folders, GOG's entries),
/// then looks for its exe. None when FrameLens can't tell (the launcher's
/// list couldn't be read, or the game didn't come from a launcher).
fn still_installed(key: &str, found: &[crate::games::Game]) -> Option<bool> {
    let ss = crate::history::load(key);
    let launcher = ss.iter().rev().map(|s| s.launcher.clone()).find(|l| !l.is_empty()).unwrap_or_default();
    let exe = ss.iter().rev().map(|s| s.exe.clone()).find(|e| !e.is_empty()).unwrap_or_else(|| format!("{key}.exe"));
    let appid = ss.iter().rev().map(|s| s.appid.clone()).find(|a| !a.is_empty()).unwrap_or_default();
    let ek = crate::history::key_of(&exe);
    let listed = found.iter().any(|f| f.key == key || (!appid.is_empty() && f.appid == appid)
        || f.key == ek || f.exes.iter().any(|e| *e == ek || *e == key));
    if listed {
        return Some(true);
    }
    // the exe, wherever a launcher put it
    let (_, path) = crate::patches::find_fresh(&exe);
    if path.as_ref().map_or(false, |p| p.exists()) {
        return Some(true);
    }
    // not listed and not found: only trusted when that launcher's list was
    // read and has games in it (so a list that couldn't be read never counts)
    if launcher.is_empty() || !found.iter().any(|f| f.launcher.eq_ignore_ascii_case(&launcher)) {
        return None;
    }
    Some(false)
}

/// Check which games are uninstalled and take their profiles off; bring back
/// any profile taken off whose game is installed after all.
pub fn rescan() {
    if SCANNING.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    load_gone();
    let found = crate::games::scan_installed();
    let now = crate::history::unix_now();
    let running = profiles().lock().unwrap().game.clone();
    let mut keys: Vec<String> = crate::history::games().iter().map(|g| g.key.clone()).collect();
    for p in profiles().lock().unwrap().list.iter() {
        if !keys.contains(&p.key) {
            keys.push(p.key.clone());
        }
    }
    let mut gone = Vec::new();
    {
        let mut missing = MISSING.lock().unwrap();
        for key in keys {
            if running.as_deref() == Some(key.as_str()) {
                missing.retain(|m| m.0 != key);
                continue; // running, so plainly installed
            }
            let was_gone = GONE.lock().unwrap().iter().any(|g| g == &key);
            match still_installed(&key, &found) {
                // already known to be uninstalled: stays so
                Some(false) if was_gone => gone.push(key),
                Some(false) => {
                    match missing.iter().find(|m| m.0 == key) {
                        // seen missing before, 5 minutes or more ago: it's gone
                        Some((_, t)) if now - t >= 300 => gone.push(key),
                        Some(_) => {}
                        None => missing.push((key, now)),
                    }
                }
                _ => missing.retain(|m| m.0 != key),
            }
        }
    }
    let mut removed = Vec::new();
    let mut restored = Vec::new();
    {
        let mut pr = profiles().lock().unwrap();
        let mut i = 0;
        while i < pr.list.len() {
            if gone.contains(&pr.list[i].key) {
                let p = pr.list.remove(i);
                if let (Some(f), Some(d)) = (p.file(), profile_dir()) {
                    let bin = d.join("uninstalled");
                    let _ = std::fs::create_dir_all(&bin);
                    // filed under its own name, so it's found again on reinstall
                    let n = p.own_file().and_then(|o| o.file_name().map(|x| x.to_owned()))
                        .or_else(|| f.file_name().map(|x| x.to_owned()));
                    if let Some(n) = n {
                        if std::fs::rename(&f, bin.join(&n)).is_err() {
                            crate::log(&format!("couldn't move {}'s profile aside", p.name));
                        }
                    }
                }
                crate::log(&format!("profile taken off: {} is uninstalled", p.name));
                removed.push(p.name);
            } else {
                i += 1;
            }
        }
        // profiles taken off before whose game is installed: put them back
        if let Some(d) = profile_dir() {
            let bin = d.join("uninstalled");
            if let Ok(rd) = std::fs::read_dir(&bin) {
                for e in rd.flatten() {
                    let Some(p) = Profile::load(&e.path()) else { continue };
                    if pr.list.iter().any(|q| q.key == p.key) || still_installed(&p.key, &found) != Some(true) {
                        continue;
                    }
                    let mut p = p;
                    p.src = None;
                    if let Some(f) = p.own_file() {
                        if std::fs::rename(e.path(), &f).is_ok() {
                            p.src = Some(f.clone());
                            crate::log(&format!("profile put back: {} is installed", p.name));
                            restored.push(p.name.clone());
                            pr.list.push(p);
                        }
                    }
                }
            }
            pr.list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        }
        pick_active(&mut pr);
    }
    *GONE.lock().unwrap() = gone;
    save_gone();
    *LAST_SCAN.lock().unwrap() = Some((now, removed));
    *RESTORED.lock().unwrap() = restored;
    crate::games::refresh();
    PROFILE_CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
    SCANNING.store(false, std::sync::atomic::Ordering::Release);
}

/// Profiles the last check put back.
static RESTORED: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn restored() -> Vec<String> {
    RESTORED.lock().unwrap().clone()
}

pub fn delete_profile(key: &str) {
    let mut pr = profiles().lock().unwrap();
    if let Some(i) = pr.list.iter().position(|p| p.key == key) {
        if let Some(f) = pr.list[i].file() {
            let _ = std::fs::remove_file(f);
        }
        pr.list.remove(i);
    }
    pick_active(&mut pr);
    PROFILE_CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
}


/// A reading's full name: a fan's is the name its tool shows ("CPU", "System 2").
pub fn metric_full(i: usize) -> String {
    fan_slot(i).and_then(crate::sensors::fan_name).unwrap_or_else(|| METRICS[i].full.to_string())
}

/// A reading's short name (on the overlay): a fan's is its tool's name too.
pub fn metric_short(i: usize) -> String {
    fan_slot(i).and_then(crate::sensors::fan_name).unwrap_or_else(|| METRICS[i].short.to_string())
}

/// Which fan slot a reading is (fan1 is slot 0), if it's a fan.
pub fn fan_slot(i: usize) -> Option<usize> {
    let k = METRICS.get(i)?.key;
    k.strip_prefix("fan").filter(|n| n.len() == 1).and_then(|n| n.parse::<usize>().ok()).map(|n| n - 1)
}
