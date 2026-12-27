// Your screen: its refresh rate (from Windows), its variable refresh range
// (G-Sync / FreeSync, from the monitor's own EDID data that Windows keeps in
// the registry), and a frame cap tip when a game runs above the range.
//
// Read only: Windows' display settings and the registry. Nothing touches the game.

use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Default)]
pub struct Screen {
    /// Refresh rate, Hz.
    pub hz: u32,
    /// The VRR range, if the monitor reports one.
    pub vrr: Option<(u32, u32)>,
}

/// The screen the game is on (else the main one), looked up every 10 s.
pub fn screen() -> Screen {
    static C: Mutex<Option<(Instant, Screen)>> = Mutex::new(None);
    let mut c = C.lock().unwrap();
    if let Some((t, s)) = *c {
        if t.elapsed() < Duration::from_secs(10) {
            return s;
        }
    }
    let hz = refresh_hz();
    let vrr = ranges().into_iter().filter(|r| r.1 + 1 >= hz && hz > 0).min_by_key(|r| r.1.saturating_sub(hz));
    let s = Screen { hz, vrr };
    *c = Some((Instant::now(), s));
    s
}

/// The VRR range to use: the monitor's, with the lowest rate you set if you set one.
pub fn range(st: &crate::settings::Settings) -> Option<(u32, u32)> {
    let s = screen();
    if s.hz == 0 {
        return None;
    }
    let (lo, hi) = s.vrr.unwrap_or((48, s.hz));
    let lo = if st.vrr_min > 0 { st.vrr_min as u32 } else { lo };
    // the top of the range can't be above the refresh rate the screen runs at
    // now (a 240 Hz monitor set to 165 Hz reports 240)
    let hi = hi.min(s.hz);
    Some((lo.min(hi), hi))
}

/// The frame cap that keeps G-Sync / FreeSync working smoothly: a little
/// under the refresh rate (the same rule NVIDIA Reflex uses: 180 Hz -> 171).
pub fn cap(hz: u32) -> u32 {
    let h = hz as f64;
    (h - h * h / 3600.0).floor().max(1.0) as u32
}

fn refresh_hz() -> u32 {
    use windows_sys::Win32::Graphics::Gdi::*;
    // testing: FLFPS_FAKE_HZ=180 pretends the screen runs at that rate
    if let Some(h) = crate::testenv("FLFPS_FAKE_HZ").ok().and_then(|v| v.parse::<u32>().ok()) {
        return h;
    }
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    unsafe {
        let mon = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFOEXW = std::mem::zeroed();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(mon, &mut mi as *mut _ as *mut MONITORINFO) == 0 {
            return 0;
        }
        let mut dm: DEVMODEW = std::mem::zeroed();
        dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(mi.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) == 0 {
            return 0;
        }
        let f = dm.dmDisplayFrequency;
        if f > 1 { f } else { 0 }
    }
}

/// Every monitor's range limits from its EDID (the 0xFD block): (lowest, highest) Hz.
fn ranges() -> Vec<(u32, u32)> {
    use windows_sys::Win32::System::Registry::*;
    let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    let mut out = Vec::new();
    unsafe {
        let mut root: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, w("SYSTEM\\CurrentControlSet\\Enum\\DISPLAY").as_ptr(), 0, KEY_READ, &mut root) != 0 {
            return out;
        }
        let enum_keys = |k: HKEY| -> Vec<String> {
            let mut v = Vec::new();
            let mut i = 0u32;
            loop {
                let mut name = [0u16; 256];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(k, i, name.as_mut_ptr(), &mut len, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) != 0 {
                    break;
                }
                v.push(String::from_utf16_lossy(&name[..len as usize]));
                i += 1;
            }
            v
        };
        for model in enum_keys(root) {
            let mut mk: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(root, w(&model).as_ptr(), 0, KEY_READ, &mut mk) != 0 {
                continue;
            }
            for inst in enum_keys(mk) {
                let mut pk: HKEY = std::ptr::null_mut();
                if RegOpenKeyExW(mk, w(&format!("{inst}\\Device Parameters")).as_ptr(), 0, KEY_READ, &mut pk) != 0 {
                    continue;
                }
                let mut buf = [0u8; 1024];
                let mut len = buf.len() as u32;
                let mut ty = 0u32;
                if RegQueryValueExW(pk, w("EDID").as_ptr(), std::ptr::null(), &mut ty, buf.as_mut_ptr(), &mut len) == 0 && len >= 128 {
                    if let Some(r) = edid_range(&buf[..len as usize]) {
                        out.push(r);
                    }
                }
                RegCloseKey(pk);
            }
            RegCloseKey(mk);
        }
        RegCloseKey(root);
    }
    out.sort();
    out.dedup();
    out
}

fn edid_range(e: &[u8]) -> Option<(u32, u32)> {
    // a short or broken EDID from the registry: nothing to read
    if e.len() < 126 {
        return None;
    }
    for off in [54usize, 72, 90, 108] {
        let d = &e[off..off + 18];
        if d[0] == 0 && d[1] == 0 && d[2] == 0 && d[3] == 0xFD {
            // EDID 1.4: 255 is added when the flags say so (over 255 Hz)
            let lo = d[5] as u32 + if d[4] & 0x01 != 0 { 255 } else { 0 };
            let hi = d[6] as u32 + if d[4] & 0x02 != 0 { 255 } else { 0 };
            if lo > 0 && hi > lo {
                return Some((lo, hi));
            }
        }
    }
    None
}

// ---- the frame cap tip, and how long each game spent above the range -------------

struct Watch {
    pid: u32,
    secs: u32,
    above: u32,
    streak: u32,
    tip_at: Option<Instant>,
    last: Option<Instant>,
    done: Option<(u32, u32, u32, u32)>, // the last game: pid, seconds, seconds above, Hz
}

static W: Mutex<Watch> = Mutex::new(Watch { pid: 0, secs: 0, above: 0, streak: 0, tip_at: None, last: None, done: None });

/// Called with each overlay redraw: counts once a second.
pub fn tick(pid: Option<u32>, fps: Option<f64>) {
    let mut w = W.lock().unwrap();
    if w.last.map_or(false, |t| t.elapsed() < Duration::from_secs(1)) {
        return;
    }
    w.last = Some(Instant::now());
    let pid = pid.unwrap_or(0);
    if pid != w.pid {
        if w.pid != 0 && w.secs > 0 {
            w.done = Some((w.pid, w.secs, w.above, screen().hz));
        }
        w.pid = pid;
        w.secs = 0;
        w.above = 0;
        w.streak = 0;
        w.tip_at = None;
    }
    let (Some(f), true) = (fps, pid != 0) else { return };
    let hz = screen().hz;
    if hz == 0 {
        return;
    }
    w.secs += 1;
    if f > hz as f64 + 2.0 {
        w.above += 1;
        w.streak += 1;
    } else {
        w.streak = 0;
    }
}

/// The tip to show beside the overlay right now: FPS has been above the
/// refresh rate for 8 s (once a game, for 8 s).
pub fn tip_now(st: &crate::settings::Settings) -> Option<String> {
    if !st.vrr_tip {
        return None;
    }
    let mut w = W.lock().unwrap();
    let hz = screen().hz;
    if hz == 0 {
        return None;
    }
    if w.tip_at.is_none() && w.streak >= 8 {
        w.tip_at = Some(Instant::now());
    }
    let shown = w.tip_at.map_or(false, |t| t.elapsed() < Duration::from_secs(8));
    shown.then(|| format!("Cap at {} for smooth G-Sync / FreeSync", cap(hz)))
}

/// The screen's refresh rate, for the tip's heading.
pub fn hz() -> u32 {
    screen().hz
}

/// For the summary card of a game that just closed: a line when it spent a
/// good part of the time above the refresh rate.
pub fn summary_line(pid: u32, st: &crate::settings::Settings) -> Option<String> {
    if !st.vrr_tip {
        return None;
    }
    let w = W.lock().unwrap();
    let (p, secs, above, hz) = w.done?;
    if p != pid || secs < 60 || hz == 0 {
        return None;
    }
    let pct = above as f64 / secs as f64 * 100.0;
    (pct >= 10.0).then(|| format!("Above your {hz} Hz {pct:.0}% of the time: cap at {} for smooth G-Sync / FreeSync", cap(hz)))
}

/// How much of a benchmark run was above the refresh rate is counted by the
/// benchmark itself; this gives it the rate.
pub fn above(fps: f64) -> bool {
    let hz = screen().hz;
    hz > 0 && fps > hz as f64 + 2.0
}
