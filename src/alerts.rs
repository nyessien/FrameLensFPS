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
    pub level: u8, // 1 warning, 2 critical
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
        "ssd_t" => (if l.warn > 0.0 { l.warn } else { hw.ssd_warn.unwrap_or(70.0) },
                    if l.crit > 0.0 { l.crit } else { hw.ssd_crit.unwrap_or(80.0) }),
        _ => (l.warn, l.crit),
    }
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
        "pump" => r.pump,
        "ssd_free" => r.free_gb,
        _ => None,
    }?;
    let unit = ALERTS.iter().find(|a| a.key == key).map(|a| a.unit).unwrap_or("");
    let text = match key {
        "spike" => format!("{v:.0} ms"),
        "pin16" => format!("{v:.2} V"),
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
fn metric_of(key: &str) -> &str {
    match key {
        "spike" => "ft",
        "pin16" => "pin16v",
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
        let before = s.level.get(a.key).copied().unwrap_or(0);
        s.level.insert(a.key, lv);
        let mi = crate::settings::METRICS.iter().position(|m| m.key == metric_of(a.key));
        let hidden = mi.map_or(true, |m| !st.on[m]);
        if lv > 0 {
            colours.insert(metric_of(a.key).to_string(), lv);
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
                                       else { format!("{lim:.0}") },
                                       if a.key == "spike" && lv == 1 { String::new() } else { a.unit.to_string() });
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
