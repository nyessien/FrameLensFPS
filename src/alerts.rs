// Alerts: every reading is checked against its limits all the time, whether
// or not it is shown on the overlay. A reading that crosses a limit pops up
// on the overlay for a few seconds and (optionally) as a Windows
// notification; one that is shown also turns amber or red.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::frames::Stats;
use crate::sensors::{Hardware, Readings};
use crate::settings::{Settings, ALERTS};

#[derive(Clone)]
pub struct Popup {
    pub level: u8, // 0 a note from FrameLens (lime), 1 warning, 2 critical
    pub title: String,
    pub value: String,
    pub hidden: bool, // not on the overlay
}

#[derive(Default)]
struct State {
    level: HashMap<&'static str, u8>,
    popup: HashMap<&'static str, (Popup, Instant)>,
    notified: HashMap<&'static str, Instant>,
    busy_since: Option<Instant>,
}

fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(State::default()))
}

/// The limits in force for alert i: automatic ones come from the hardware.
pub fn limits(i: usize, st: &Settings, hw: &Hardware) -> (f64, f64) {
    let l = &st.limits[i];
    let a = &ALERTS[i];
    match a.key {
        "gpu_pwr" => {
            let lim = hw.gpu_power_limit.unwrap_or(360.0);
            (if l.warn > 0.0 { l.warn } else { (lim * 0.95).round() }, if l.crit > 0.0 { l.crit } else { lim.round() })
        }
        "pin16w" => {
            // the card's own cables: 16-pin 550 / 600 W; 8-pin and 6-pin plugs
            // at their rating, then a fifth over (the old 550 / 600 counts as automatic)
            let (w, c) = if (l.warn, l.crit) == (550.0, 600.0) { (0.0, 0.0) } else { (l.warn, l.crit) };
            let (aw, ac) = match crate::sensors::cables() {
                Some(k) if k.rated >= 600.0 && k.short == "16-pin" => (k.rated - 50.0, k.rated),
                Some(k) => (k.rated, (k.rated * 1.2).round()),
                None => (550.0, 600.0),
            };
            (if w > 0.0 { w } else { aw }, if c > 0.0 { c } else { ac })
        }
        "ssd_t" => (if l.warn > 0.0 { l.warn } else { hw.ssd_warn.unwrap_or(70.0) },
                    if l.crit > 0.0 { l.crit } else { hw.ssd_crit.unwrap_or(80.0) }),
        "cpu_t" | "cpu_pwr" | "gpu_t" | "gpu_hot" => {
            // the old fixed defaults (before 1.87) count as automatic too
            let old = match a.key { "cpu_t" => (85.0, 95.0), "cpu_pwr" => (150.0, 162.0), "gpu_t" => (83.0, 88.0), _ => (95.0, 105.0) };
            let (w, c) = if (l.warn, l.crit) == old { (0.0, 0.0) } else { (l.warn, l.crit) };
            // CPU power for a CPU it doesn't know: off rather than a guess
            let (aw, ac) = auto_limits(a.key, hw).unwrap_or(if a.key == "cpu_pwr" { (0.0, 0.0) } else { old });
            (if w > 0.0 { w } else { aw }, if c > 0.0 { c } else { ac })
        }
        _ => (l.warn, l.crit),
    }
}

/// Whether alert i uses an automatic limit (set from the hardware) for its
/// warning or critical level.
pub fn is_auto(i: usize, crit: bool, st: &Settings) -> bool {
    let a = &ALERTS[i];
    let l = &st.limits[i];
    let v = if crit { l.crit } else { l.warn };
    let old = match a.key { "cpu_t" => (85.0, 95.0), "cpu_pwr" => (150.0, 162.0), "gpu_t" => (83.0, 88.0), "gpu_hot" => (95.0, 105.0), _ => (-1.0, -1.0) };
    match a.key {
        "gpu_pwr" | "ssd_t" => v <= 0.0,
        "pin16w" => v <= 0.0 || (l.warn, l.crit) == (550.0, 600.0),
        "cpu_t" | "cpu_pwr" | "gpu_t" | "gpu_hot" => v <= 0.0 || (l.warn, l.crit) == old,
        _ => false,
    }
}

/// Limits that suit this PC: CPU power from the CPU's model (its own power
/// limit), temperatures from each maker's safe maximum. None: not known.
fn auto_limits(key: &str, hw: &Hardware) -> Option<(f64, f64)> {
    let cpu = hw.cpu_full.to_lowercase();
    let gpu = if hw.gpu_full.is_empty() {
        crate::winsens::main_adapter().map(|a| a.name.to_lowercase()).unwrap_or_default()
    } else {
        hw.gpu_full.to_lowercase()
    };
    let amd_gpu = gpu.contains("radeon") || gpu.contains("amd");
    let intel_gpu = gpu.contains("intel") || gpu.contains("arc");
    match key {
        "cpu_pwr" => cpu_power_limit(&cpu).map(|lim| ((lim * 0.95).round(), lim.round())),
        "cpu_t" => Some(cpu_temp_limits(&cpu)),
        // NVIDIA slows down from about 88 to 90°C; AMD's edge and Intel Arc run warmer
        "gpu_t" => Some(if amd_gpu { (90.0, 100.0) } else if intel_gpu { (95.0, 100.0) } else { (83.0, 88.0) }),
        // AMD's hotspot (junction) is rated to 110°C
        "gpu_hot" => Some(if amd_gpu { (100.0, 110.0) } else { (95.0, 105.0) }),
        _ => None,
    }
}

/// The model word in a CPU name: the first word that starts with three or
/// more digits ("ryzen 7 9800x3d 8-core processor" -> "9800x3d",
/// "13th gen intel core i9-13900k" -> "13900k"; the first, so "radeon 780m"
/// in a laptop chip's name doesn't count).
fn model_word(cpu: &str) -> &str {
    cpu.split(|c: char| !c.is_ascii_alphanumeric())
        .find(|w| w.chars().take_while(|c| c.is_ascii_digit()).count() >= 3).unwrap_or("")
}

fn model_no(cpu: &str) -> Option<u32> {
    let d: String = model_word(cpu).chars().take_while(|c| c.is_ascii_digit()).collect();
    d.parse().ok()
}

fn suffix(cpu: &str) -> String {
    model_word(cpu).trim_start_matches(|c: char| c.is_ascii_digit()).to_string()
}

/// Testing only (FLFPS_CPUTEST): the limits worked out for a CPU name.
pub fn test_cpu(name: &str) -> String {
    let c = name.to_lowercase();
    format!("{name}: power {:?}, temp {:?}", cpu_power_limit(&c).map(|v| v.round()), cpu_temp_limits(&c))
}

/// The CPU's own package power limit in watts (AMD PPT, Intel PL2), from
/// its model. Desktop and laptop chips, AMD and Intel.
fn cpu_power_limit(cpu: &str) -> Option<f64> {
    let sfx = suffix(cpu);
    let laptop = matches!(sfx.as_str(), "h" | "hs" | "hx" | "hx3d" | "u" | "p" | "h45" | "v") || cpu.contains("mobile") || cpu.contains(" ai ");
    // handhelds (ROG Ally, Legion Go): about 30 W
    if cpu.contains("ryzen z1") || cpu.contains("ryzen z2") {
        return Some(30.0);
    }
    let n = model_no(cpu)?;
    if cpu.contains("ryzen") {
        if laptop {
            return Some(match sfx.as_str() { "hx" | "hx3d" => 75.0, "h" | "hs" => 54.0, _ => 30.0 });
        }
        // AMD desktop: PPT = TDP x 1.35
        let tdp = match (n, sfx.as_str()) {
            (9950 | 7950, "x3d") => 120.0 + if n == 9950 { 50.0 } else { 0.0 },
            (5000..=5999, "x3d") => 105.0,
            (_, "x3d") => 120.0,
            (9950 | 9900 | 7950 | 7900, "x") if n == 7950 || n == 7900 || n == 9950 => 170.0,
            (9900, "x") => 120.0,
            (9700 | 9600, "x") => 65.0,
            (7700 | 7600, "x") => 105.0,
            (5950 | 5900 | 5800 | 5700 | 5600 | 3950 | 3900 | 3800 | 3700 | 3600, "x" | "xt") => 105.0,
            (_, "x" | "xt") if n >= 5000 => 105.0,
            (_, "g" | "ge") => 65.0,
            _ => 65.0,
        };
        return Some(tdp * 1.35);
    }
    if cpu.contains("intel") || cpu.contains("core") {
        if laptop {
            return Some(match sfx.as_str() { "hx" => 157.0, "h" => 115.0, "p" => 64.0, "v" => 37.0, _ => 57.0 });
        }
        let ultra = cpu.contains("ultra");
        let tier = if cpu.contains("i9") || cpu.contains("ultra 9") { 9 } else if cpu.contains("i7") || cpu.contains("ultra 7") { 7 }
                   else if cpu.contains("i5") || cpu.contains("ultra 5") { 5 } else { 3 };
        let k = sfx.starts_with('k');
        return Some(match (k, tier, ultra) {
            (true, 9, true) | (true, 7, true) => 250.0,
            (true, 9, _) | (true, 7, _) => if n >= 12000 { 253.0 } else { 200.0 },
            (true, 5, true) => 159.0,
            (true, 5, false) => if n >= 13000 { 181.0 } else { 150.0 },
            (false, 9, _) => 219.0,
            (false, 7, _) => 219.0,
            (false, 5, _) => if n >= 13000 { 148.0 } else { 117.0 },
            _ => 89.0,
        });
    }
    None
}

/// Warning and critical CPU temperatures from the maker's maximum.
fn cpu_temp_limits(cpu: &str) -> (f64, f64) {
    let n = model_no(cpu).unwrap_or(0);
    let sfx = suffix(cpu);
    if cpu.contains("ryzen") {
        return match (n, sfx.as_str()) {
            (7000..=7999, "x3d") => (84.0, 89.0),   // Ryzen 7000 X3D: 89°C maximum
            (7000..=9999, _) => (90.0, 95.0),       // Ryzen 7000 / 9000: run to 95°C by design
            _ => (85.0, 90.0),                      // older Ryzen: about 90°C
        };
    }
    if cpu.contains("intel") || cpu.contains("core") {
        return (95.0, 100.0); // Intel: 100°C maximum
    }
    (85.0, 95.0)
}

/// The value an alert watches now, and how it reads.
pub fn value(key: &str, r: &Readings, fs: Option<&Stats>) -> Option<(f64, String)> {
    let pct = |u: Option<f64>, t: Option<f64>| match (u, t) {
        (Some(u), Some(t)) if t > 0.0 => Some(u / t * 100.0),
        _ => None,
    };
    let v = match key {
        "fps" => fs.map(|s| s.fps),
        "spike" => fs.map(|s| s.spike),
        "lat" => fs.and_then(|s| s.lat),
        "anim" => fs.and_then(|s| s.anim_pct),
        // the one its box shows: the last 30 seconds (so one bad second doesn't
        // set it off), or SESSION, so the number's colour always fits the number
        "low1" => fs.and_then(|s| if crate::settings::ses_of("low1") { s.shown_low1 } else { s.low1 }),
        "avg" => fs.and_then(|s| if crate::settings::ses_of("avg") { s.shown_avg } else { s.avg }),
        "gpu_t" => r.gpu_temp,
        "gpu_hot" => r.gpu_hot,
        "gpu_mem" => r.gpu_mem_t,
        "vram" => pct(r.vram_used, r.vram_total),
        "gpu_pwr" => r.gpu_power,
        "cpu_t" => r.cpu_temp,
        "cpu_pwr" => r.cpu_power,
        "ram" => pct(r.ram_used, r.ram_total),
        "ssd_t" => r.ssd_temp,
        "ssd_act" => r.ssd_act,
        "pin16" => r.pin_v,
        "pin16w" => r.pin_w,
        "ram_t" => r.ram_temp,
        // only while unplugged: a low battery on the charger is no worry
        "ping" => r.ping,
        "battery" => r.battery.filter(|_| crate::sensors::battery().map_or(false, |b| !b.plugged)),
        // the slowest fan that's spinning: a fan at 0 may be resting on purpose
        // (zero-RPM modes), which nothing can tell from a stopped one
        "fan_slow" => r.fans.iter().flatten().cloned().filter(|v| *v > 0.0)
            .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.min(v)))),
        "ssd_free" => r.free_gb,
        _ => None,
    }?;
    let unit = ALERTS.iter().find(|a| a.key == key).map(|a| a.unit).unwrap_or("");
    let text = match key {
        "spike" => format!("{v:.0} ms"),
        "pin16" => format!("{v:.2} V"),
        _ if unit == "\u{b0}C" => format!("{:.0}{}", crate::settings::temp(v), crate::settings::deg()),
        _ => format!("{v:.0}{unit}"),
    };
    Some((v, text))
}

/// The level of alert i for value v: 0 fine, 1 warning, 2 critical.
fn level(i: usize, v: f64, st: &Settings, hw: &Hardware, fs: Option<&Stats>) -> u8 {
    let a = &ALERTS[i];
    let (w, c) = limits(i, st, hw);
    if a.key == "spike" {
        // a frame much longer than usual, or simply very long
        let avg = fs.map(|s| s.ft).unwrap_or(0.0);
        return if c > 0.0 && v >= c { 2 } else if avg > 0.0 && w > 0.0 && v >= w * avg && v > 20.0 { 1 } else { 0 };
    }
    if a.low_is_bad {
        return if c > 0.0 && v <= c { 2 } else if w > 0.0 && v <= w { 1 } else { 0 };
    }
    if c > 0.0 && v >= c { 2 } else if w > 0.0 && v >= w { 1 } else { 0 }
}

/// Which overlay metric an alert colours.
pub fn metric_of(key: &str) -> &str {
    match key {
        "spike" => "ft",
        "pin16" => "pin16v",
        "pin16w" => "gpu_pwr",
        k => k,
    }
}

/// Check everything (about four times a second). Returns the pop-ups to show
/// now and the level of each overlay metric (for amber / red numbers).
pub fn check(st: &Settings, r: &Readings, fs: Option<&Stats>, hw: &Hardware, game: &str)
             -> (Vec<Popup>, HashMap<String, u8>) {
    let mut s = state().lock().unwrap();
    let mut colours = HashMap::new();
    for (i, a) in ALERTS.iter().enumerate() {
        if !st.limits[i].on {
            s.level.insert(a.key, 0);
            continue;
        }
        let Some((v, text)) = value(a.key, r, fs) else {
            s.level.insert(a.key, 0);
            continue;
        };
        let mut lv = level(i, v, st, hw, fs);
        // a reading hovering right on a limit (FPS 59, 61, 59...) would pop up
        // again and again: it only counts as back to normal once it is clear
        // of the limit by a small margin
        let before_lv = s.level.get(a.key).copied().unwrap_or(0);
        if lv < before_lv && a.key != "spike" && a.key != "ssd_act" {
            let (w, c) = limits(i, st, hw);
            let lim = if before_lv == 2 { c } else { w };
            let margin = (lim.abs() * 0.03).max(if a.key == "pin16" { 0.05 } else { 1.0 });
            let still = if a.low_is_bad { v < lim + margin } else { v > lim - margin };
            if lim > 0.0 && still {
                lv = before_lv;
            }
        }
        if a.key == "ssd_act" {
            // only when the drive stays busy for 30 seconds
            if lv > 0 {
                let since = *s.busy_since.get_or_insert_with(Instant::now);
                if since.elapsed() < Duration::from_secs(30) {
                    lv = 0;
                }
            } else {
                s.busy_since = None;
            }
        }
        if a.key == "fps" && fs.is_none() {
            lv = 0;
        }
        // the stutter warning (Alerts tab) covers the same moment with its own
        // flash and note, so this older alert stays quiet while that one is on
        if a.key == "spike" && st.stutter_mode > 0 {
            lv = 0;
        }
        let before = s.level.get(a.key).copied().unwrap_or(0);
        s.level.insert(a.key, lv);
        let mi = crate::settings::METRICS.iter().position(|m| m.key == metric_of(a.key));
        let hidden = mi.map_or(true, |m| !st.on[m]);
        if lv > 0 {
            // two alerts can colour one reading (GPU power and 16-pin power): the worse wins
            let e = colours.entry(metric_of(a.key).to_string()).or_insert(0);
            *e = (*e).max(lv);
        }
        if lv > before {
            let group = crate::overlay::group_title(a.group, st);
            let title = match a.group {
                0 => format!("{} {}", a.name, if game.is_empty() { String::new() } else { format!("\u{b7} {game}") }),
                _ => format!("{group} {}", a.name.to_lowercase()),
            };
            let p = Popup { level: lv, title: title.trim().to_string(), value: text.clone(), hidden };
            if st.notify_popup {
                s.popup.insert(a.key, (p.clone(), Instant::now()));
            }
            let quiet = s.notified.get(a.key).map_or(false, |t| t.elapsed() < Duration::from_secs(60));
            if !quiet {
                s.notified.insert(a.key, Instant::now());
                if st.notify_windows {
                    let (w, c) = limits(i, st, hw);
                    let lim = if lv == 2 { c } else { w };
                    let body = format!("{} at {}{}.", if lv == 2 { "Critical" } else { "Warning" },
                                       if a.key == "spike" && lv == 1 { format!("{lim:.0}\u{d7} the usual frame time") }
                                       else if a.unit == "\u{b0}C" { format!("{:.0}", crate::settings::temp(lim)) } else { format!("{lim:.0}") },
                                       if a.key == "spike" && lv == 1 { String::new() } else { crate::settings::unit_shown(a.unit).to_string() });
                    crate::hud::notify(&format!("{}: {}", p.title, text), &body, lv == 2);
                }
                if st.notify_sound {
                    unsafe {
                        windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(
                            if lv == 2 { 0x10 } else { 0x30 });
                    }
                }
            }
        }
    }
    s.popup.retain(|_, (_, t)| t.elapsed() < Duration::from_secs(6));
    let mut pops: Vec<Popup> = s.popup.values().map(|(p, _)| p.clone()).collect();
    pops.sort_by(|a, b| b.level.cmp(&a.level).then(a.title.cmp(&b.title)));
    (pops, colours)
}
