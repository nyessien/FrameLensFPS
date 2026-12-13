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

pub const GROUPS: [&str; 6] = ["Frame", "GPU", "CPU", "System", "Cooling", "SSD"];

pub const METRICS: &[Metric] = &[
    Metric { key: "fps", group: 0, full: "FPS", short: "FPS", colour: 0x7EE787, widest: "000" },
    Metric { key: "ft", group: 0, full: "Frame time", short: "Frame time", colour: 0xFFB74D, widest: "00.0 ms" },
    Metric { key: "low1", group: 0, full: "1% low", short: "1% low", colour: 0x7EE787, widest: "000" },
    Metric { key: "low01", group: 0, full: "0.1% low", short: "0.1% low", colour: 0x7EE787, widest: "000" },
    Metric { key: "lat", group: 0, full: "Latency", short: "Latency", colour: 0xB39DDB, widest: "000 ms" },
    Metric { key: "gpu_busy", group: 0, full: "GPU busy", short: "GPU busy", colour: 0x4FC3F7, widest: "00.0 ms" },
    Metric { key: "cpu_busy", group: 0, full: "CPU busy", short: "CPU busy", colour: 0xCE93D8, widest: "00.0 ms" },
    Metric { key: "bottleneck", group: 0, full: "Bottleneck", short: "Bottleneck", colour: 0xC6FF3D, widest: "CPU BOUND" },
    Metric { key: "session", group: 0, full: "Session", short: "Session", colour: 0xE6EDF3, widest: "00 h 00 m" },
    Metric { key: "gpu", group: 1, full: "Utilisation", short: "Util", colour: 0x4FC3F7, widest: "100%" },
    Metric { key: "gpu_t", group: 1, full: "Core temp", short: "Temp", colour: 0xFF8A80, widest: "000\u{b0}C" },
    Metric { key: "gpu_hot", group: 1, full: "Hotspot", short: "Hotspot", colour: 0xFFAB91, widest: "000\u{b0}C" },
    Metric { key: "gpu_mem", group: 1, full: "Memory temp", short: "Memory", colour: 0xFFCC80, widest: "000\u{b0}C" },
    Metric { key: "vram", group: 1, full: "VRAM", short: "VRAM", colour: 0x80DEEA, widest: "00.0 GB 100%" },
    Metric { key: "gpu_pwr", group: 1, full: "Power draw", short: "Power", colour: 0xFFD54F, widest: "000 W" },
    Metric { key: "pin16v", group: 1, full: "16-pin voltage", short: "16-pin V", colour: 0xFFE0B2, widest: "00.00 V" },
    Metric { key: "gpu_clk", group: 1, full: "GPU clock", short: "Clock", colour: 0x4FC3F7, widest: "0000 MHz" },
    Metric { key: "mem_clk", group: 1, full: "Memory clock", short: "Mem clock", colour: 0x80DEEA, widest: "00000 MHz" },
    Metric { key: "gpu_fan", group: 1, full: "Fan", short: "Fan", colour: 0xB0BEC5, widest: "100%" },
    Metric { key: "cpu", group: 2, full: "Utilisation", short: "Util", colour: 0xCE93D8, widest: "100%" },
    Metric { key: "cpu_max", group: 2, full: "Busiest thread", short: "Busiest", colour: 0xCE93D8, widest: "100%" },
    Metric { key: "cpu_t", group: 2, full: "Temperature", short: "Temp", colour: 0xFF8A80, widest: "000\u{b0}C" },
    Metric { key: "cpu_pwr", group: 2, full: "Power draw", short: "Power", colour: 0xFFD54F, widest: "000 W" },
    Metric { key: "cpu_clk", group: 2, full: "CPU clock", short: "Clock", colour: 0xCE93D8, widest: "0000 MHz" },
    Metric { key: "ram", group: 3, full: "RAM", short: "RAM", colour: 0xFFF59D, widest: "00.0 GB 100%" },
    Metric { key: "sys_pwr", group: 3, full: "System power", short: "PC power", colour: 0xFFD54F, widest: "0000 W" },
    Metric { key: "clock", group: 3, full: "Clock", short: "Clock", colour: 0xE6EDF3, widest: "00:00" },
    Metric { key: "pump", group: 4, full: "Pump", short: "Pump", colour: 0xB0BEC5, widest: "0000 RPM" },
    Metric { key: "rad_fans", group: 4, full: "Radiator fans", short: "Radiator", colour: 0xB0BEC5, widest: "0000 RPM" },
    Metric { key: "case_fans", group: 4, full: "Case fans", short: "Case fans", colour: 0xB0BEC5, widest: "0000 RPM" },
    Metric { key: "ssd_t", group: 5, full: "SSD temp", short: "Temp", colour: 0xA5D6A7, widest: "000\u{b0}C" },
    Metric { key: "ssd_r", group: 5, full: "SSD read", short: "Read", colour: 0x90CAF9, widest: "0.0 GB/s" },
    Metric { key: "ssd_w", group: 5, full: "SSD write", short: "Write", colour: 0xF48FB1, widest: "0.0 GB/s" },
    Metric { key: "ssd_act", group: 5, full: "SSD active", short: "Active", colour: 0xB0BEC5, widest: "100%" },
    Metric { key: "ssd_free", group: 5, full: "Free space", short: "Free", colour: 0xA5D6A7, widest: "0000 GB" },
];

/// Readings shown as words rather than numbers (no bar, ring or history).
pub fn is_text(key: &str) -> bool {
    matches!(key, "bottleneck" | "session" | "clock")
}

pub fn metric(key: &str) -> usize {
    METRICS.iter().position(|m| m.key == key).unwrap_or(0)
}

/// The overlay styles: A glass pill, B list, C rings, D bars, E graph, F no panel.
pub const STYLES: [&str; 9] = ["Glass pill", "List", "Rings", "Bars", "Graph", "No panel",
                               "Retro LCD", "Light", "Underline"];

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
    AlertDef { key: "lat", group: 0, name: "Latency", unit: " ms", warn: 50.0, crit: 80.0, low_is_bad: false, on: true },
    AlertDef { key: "gpu_t", group: 1, name: "Core temp", unit: "\u{b0}C", warn: 83.0, crit: 88.0, low_is_bad: false, on: true },
    AlertDef { key: "gpu_hot", group: 1, name: "Hotspot", unit: "\u{b0}C", warn: 95.0, crit: 105.0, low_is_bad: false, on: true },
    AlertDef { key: "gpu_mem", group: 1, name: "Memory temp", unit: "\u{b0}C", warn: 95.0, crit: 105.0, low_is_bad: false, on: true },
    AlertDef { key: "vram", group: 1, name: "VRAM nearly full", unit: "%", warn: 90.0, crit: 97.0, low_is_bad: false, on: true },
    AlertDef { key: "gpu_pwr", group: 1, name: "Power draw", unit: " W", warn: 0.0, crit: 0.0, low_is_bad: false, on: true },
    AlertDef { key: "pin16", group: 1, name: "16-pin voltage low", unit: " V", warn: 11.6, crit: 11.4, low_is_bad: true, on: true },
    AlertDef { key: "cpu_t", group: 2, name: "Temperature", unit: "\u{b0}C", warn: 85.0, crit: 95.0, low_is_bad: false, on: true },
    AlertDef { key: "cpu_pwr", group: 2, name: "Power draw", unit: " W", warn: 150.0, crit: 162.0, low_is_bad: false, on: true },
    AlertDef { key: "ram", group: 3, name: "RAM nearly full", unit: "%", warn: 90.0, crit: 95.0, low_is_bad: false, on: true },
    AlertDef { key: "pump", group: 4, name: "Pump slow or stopped", unit: " RPM", warn: 800.0, crit: 300.0, low_is_bad: true, on: true },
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
    pub ft_graph: bool,
    pub bar_style: i32,     // frame time bar: 0 real and shown, 1 with marks, 2 LED, 3 with number
    pub horizontal: bool,
    pub names: bool,
    pub mix: bool,          // a style per section (else one style for all)
    pub style_all: i32,     // 0..5
    pub style_sec: [i32; 6],
    pub background: i32,    // 0 glass (blurred), 1 clear glass, 2 solid
    pub tint: i32,          // percent
    pub hud_colours: bool,  // numbers in HUD lime (else each sensor's colour)
    pub scale: i32,         // percent, 60 to 250
    pub game_name: bool,
    pub hw_names: i32,      // 0 full, 1 short, 2 plain GPU / CPU
    pub place: i32,
    pub patch_notes: bool,   // fetch Steam patch notes for the game history
    pub split: bool,         // each section in its own spot on the screen
    pub split_at: [i32; 6],  // where each section goes when split (PLACES index)
    pub gap: i32,
    pub nudge_x: i32,
    pub nudge_y: i32,
    pub only_in_game: bool,
    pub hotkey: (u32, u32), // (modifiers, virtual key); (0, 0) = none
    pub overlay: bool,
    pub limits: Vec<Limit>, // per ALERTS entry
    pub notify_popup: bool,
    pub notify_windows: bool,
    pub notify_colour: bool,
    pub notify_sound: bool,
    pub game_names: BTreeMap<String, String>, // exe -> name typed by the user
    pub clk_fast: bool,         // CPU clock: the fastest core
    pub clk_avg: bool,          // and / or the cores' average
    pub vram_gb: bool,
    pub vram_pct: bool,
    pub ram_gb: bool,
    pub ram_pct: bool,
    pub ignore: Vec<String>,    // apps that never count as the game (lower case exe names)
    pub src_order: Vec<String>, // "hwinfo", "nvidia", "gpuz", "afterburner"
    pub fps_pos: i32,           // 0 left of the other figures, 1 between them, 2 right of them
    pub frame_slot: i32,        // where the frame panel sits: 0 first, 1 after GPU ... 5 last
    pub fps_size: i32,          // percent, 75 to 300
    pub accent: i32,            // index into ACCENTS
    pub font: i32,              // index into FONTS (the overlay's font)
}

/// The accent colours.
pub const ACCENTS: [(&str, u32); 12] = [
    ("Lime", 0xC6FF3D), ("Teal", 0x2DD4BF), ("Light blue", 0x7DD3FC), ("Blue", 0x3B82F6), ("Indigo", 0x818CF8),
    ("Purple", 0xC084FC), ("Pink", 0xF472B6), ("Red", 0xF87171), ("Orange", 0xFB923C), ("Gold", 0xFACC15),
    ("White", 0xF2F4F7), ("Grey", 0x9AA4AF),
];

/// The overlay fonts. The first two are built in.
/// The overlay fonts: (name shown, Windows font name). The first two are built in.
/// Windows keeps font names to 31 letters, so some Bahnschrift ones are cut short.
pub const FONTS: [(&str, &str); 19] = [
    ("Chakra Petch", "Chakra Petch"), ("JetBrains Mono", "JetBrains Mono"), ("Unispace", "Unispace"),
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
        let on = METRICS.iter().map(|m| !matches!(m.key, "ssd_act" | "ssd_w" | "gpu_mem" | "session" | "gpu_clk"
            | "mem_clk" | "gpu_fan" | "cpu_clk" | "clock" | "rad_fans" | "case_fans" | "ssd_free" | "pump")).collect();
        let limits = ALERTS.iter().map(|a| Limit { on: a.on, warn: a.warn, crit: a.crit }).collect();
        Settings {
            on, ft_number: true, ft_graph: true, bar_style: 0, horizontal: false, names: true, mix: true,
            style_all: 1, style_sec: [4, 3, 2, 1, 1, 1], background: 0, tint: 55, hud_colours: false, scale: 100,
            game_name: true, hw_names: 1, place: 0, patch_notes: true, split: false, split_at: [1, 0, 0, 2, 2, 5], gap: 20, nudge_x: 0, nudge_y: 0, only_in_game: false,
            hotkey: (0x0002 | 0x0004, 0x4F), overlay: true, limits, notify_popup: true, notify_windows: true,
            notify_colour: true, notify_sound: false, game_names: BTreeMap::new(),
            clk_fast: true, clk_avg: false, vram_gb: true, vram_pct: true, ram_gb: true, ram_pct: true,
            ignore: DEFAULT_IGNORE.iter().map(|x| x.to_string()).collect(),
            src_order: SOURCES.iter().map(|x| x.to_string()).collect(),
            fps_pos: 0, frame_slot: 0, fps_size: 100, accent: 0, font: 0,
        }
    }
}

fn path() -> Option<PathBuf> {
    let a = std::env::var("APPDATA").ok()?;
    let d = PathBuf::from(a).join("FrameLens FPS");
    let _ = std::fs::create_dir_all(&d);
    Some(d.join("settings.txt"))
}

impl Settings {
    /// The style a section uses.
    pub fn style_of(&self, group: usize) -> i32 {
        if self.mix { self.style_sec[group.min(5)] } else { self.style_all }
    }

    pub fn load() -> Settings {
        let mut s = Settings::default();
        let Some(p) = path() else { return s };
        let Ok(txt) = std::fs::read_to_string(p) else { return s };
        for line in txt.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let n = v.parse::<i32>().ok();
            let b = v == "1" || v == "true";
            match k {
                "ft_number" => s.ft_number = b,
                "ft_graph" => s.ft_graph = b,
                "bar_style" => s.bar_style = n.unwrap_or(0).clamp(0, 3),
                "horizontal" => s.horizontal = b,
                "names" => s.names = b,
                "mix" => s.mix = b,
                "style_all" => s.style_all = n.unwrap_or(1).clamp(0, STYLES.len() as i32 - 1),
                "style_sec" => {
                    for (i, x) in v.split(',').take(6).enumerate() {
                        s.style_sec[i] = x.trim().parse::<i32>().unwrap_or(1).clamp(0, STYLES.len() as i32 - 1);
                    }
                }
                "background" => s.background = n.unwrap_or(0).clamp(0, 2),
                "tint" => s.tint = n.unwrap_or(55).clamp(0, 100),
                "hud_colours" => s.hud_colours = b,
                "scale" => s.scale = n.unwrap_or(100).clamp(60, 250),
                "game_name" => s.game_name = b,
                "hw_names" => s.hw_names = n.unwrap_or(1).clamp(0, 2),
                "place" => s.place = n.unwrap_or(0).clamp(0, 8),
                "split" => s.split = b,
                "patch_notes" => s.patch_notes = b,
                "split_at" => {
                    for (i, x) in v.split(',').take(6).enumerate() {
                        s.split_at[i] = x.trim().parse::<i32>().unwrap_or(0).clamp(0, 8);
                    }
                }
                "gap" => s.gap = n.unwrap_or(20).clamp(0, 400),
                "nudge_x" => s.nudge_x = n.unwrap_or(0).clamp(-2000, 2000),
                "nudge_y" => s.nudge_y = n.unwrap_or(0).clamp(-2000, 2000),
                "only_in_game" => s.only_in_game = b,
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
                "font" => s.font = n.unwrap_or(0).clamp(0, FONTS.len() as i32 - 1),
                _ => {
                    if let Some(key) = k.strip_prefix("show.") {
                        if let Some(i) = METRICS.iter().position(|m| m.key == key) {
                            s.on[i] = b;
                        }
                    } else if let Some(key) = k.strip_prefix("alert.") {
                        if let Some(i) = ALERTS.iter().position(|a| a.key == key) {
                            let p: Vec<&str> = v.split(',').map(|x| x.trim()).collect();
                            if p.len() == 3 {
                                s.limits[i] = Limit { on: p[0] == "1", warn: p[1].parse().unwrap_or(ALERTS[i].warn),
                                                      crit: p[2].parse().unwrap_or(ALERTS[i].crit) };
                            }
                        }
                    } else if let Some(exe) = k.strip_prefix("name.") {
                        if !v.is_empty() {
                            s.game_names.insert(exe.to_string(), v.to_string());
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
        if !(s.ram_gb || s.ram_pct) {
            s.ram_gb = true;
        }
        s
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        let b = |v: bool| if v { "1" } else { "0" };
        let mut out = String::new();
        let mut put = |k: &str, v: String| {
            out += &format!("{k} = {v}\n");
        };
        put("ft_number", b(self.ft_number).into());
        put("ft_graph", b(self.ft_graph).into());
        put("bar_style", self.bar_style.to_string());
        put("horizontal", b(self.horizontal).into());
        put("names", b(self.names).into());
        put("mix", b(self.mix).into());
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
        put("gap", self.gap.to_string());
        put("nudge_x", self.nudge_x.to_string());
        put("nudge_y", self.nudge_y.to_string());
        put("only_in_game", b(self.only_in_game).into());
        put("hotkey", format!("{},{}", self.hotkey.0, self.hotkey.1));
        put("overlay", b(self.overlay).into());
        put("notify_popup", b(self.notify_popup).into());
        put("notify_windows", b(self.notify_windows).into());
        put("notify_colour", b(self.notify_colour).into());
        put("notify_sound", b(self.notify_sound).into());
        put("clk_fast", b(self.clk_fast).into());
        put("clk_avg", b(self.clk_avg).into());
        put("vram_gb", b(self.vram_gb).into());
        put("vram_pct", b(self.vram_pct).into());
        put("ram_gb", b(self.ram_gb).into());
        put("ram_pct", b(self.ram_pct).into());
        put("ignore", self.ignore.join(","));
        put("src_order", self.src_order.join(","));
        put("fps_pos", self.fps_pos.to_string());
        put("frame_slot", self.frame_slot.to_string());
        put("fps_size", self.fps_size.to_string());
        put("accent", self.accent.to_string());
        put("font", self.font.to_string());
        for (m, on) in METRICS.iter().zip(&self.on) {
            put(&format!("show.{}", m.key), b(*on).into());
        }
        for (a, l) in ALERTS.iter().zip(&self.limits) {
            put(&format!("alert.{}", a.key), format!("{},{},{}", b(l.on), l.warn, l.crit));
        }
        for (exe, name) in &self.game_names {
            put(&format!("name.{exe}"), name.clone());
        }
        let _ = std::fs::write(p, out);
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
pub fn accent_now() -> u32 {
    let _ = settings();
    ACCENT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get() -> Settings {
    settings().lock().unwrap().clone()
}

/// Change the settings, save them and redraw the overlay.
pub fn update(f: impl FnOnce(&mut Settings)) {
    let s = {
        let mut g = settings().lock().unwrap();
        f(&mut g);
        ACCENT.store(g.accent(), std::sync::atomic::Ordering::Relaxed);
        crate::draw::set_overlay_font(FONTS[g.font.max(0) as usize].1);
        g.clone()
    };
    s.save();
    crate::overlay::refresh(true);
}
