// Looks once a day for a newer FrameLens on GitHub (the project's latest
// release). Only that one page is asked for: nothing about you or your PC is
// sent. Nothing is downloaded until you click UPDATE NOW: then the release's
// zip comes from the project's own GitHub releases, is checked against the
// release's SHA-256 file, and only FrameLens's own exe in its own folder is
// swapped (the running one renamed to .old), ready to restart.

use std::sync::Mutex;
use std::time::{Duration, Instant};

struct State {
    checked: Option<Instant>,
    busy: bool,
    newer: Option<(String, String)>, // (version, release page)
    tag: String,                     // the release's tag, "v2.47"
    reached: bool,
}

/// Where a one-click update is.
#[derive(Clone, PartialEq)]
pub enum Phase {
    Idle,
    Busy(String),
    /// the new version is in place: restart to use it
    Ready(String),
    Failed(String),
}

static PHASE: Mutex<Phase> = Mutex::new(Phase::Idle);

pub fn phase() -> Phase {
    PHASE.lock().unwrap().clone()
}

/// When FrameLens first asked (soon after it starts).
fn started() -> Instant {
    static T: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *T.get_or_init(Instant::now)
}

static S: Mutex<State> = Mutex::new(State { checked: None, busy: false, newer: None, tag: String::new(), reached: false });

/// This build's version, "2.28".
pub fn current() -> &'static str {
    crate::VERSION
}

/// "v2.30", "2.30", "FrameLens FPS 2.30" as numbers to compare: [2, 30].
pub fn parts(v: &str) -> Vec<u32> {
    let start = v.find(|c: char| c.is_ascii_digit()).unwrap_or(v.len());
    v[start..].split(|c: char| !c.is_ascii_digit()).take(4).take_while(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect()
}

pub fn is_newer(theirs: &str, ours: &str) -> bool {
    let (a, b) = (parts(theirs), parts(ours));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

/// A newer version, once known: (version, release page). Starts a check in
/// the background when one is due (a minute after starting, then daily).
pub fn newer() -> Option<(String, String)> {
    let st = crate::settings::get();
    let mut s = S.lock().unwrap();
    if !st.update_check {
        return None;
    }
    let due = match s.checked {
        None => started().elapsed() > Duration::from_secs(60),
        Some(t) => t.elapsed() > Duration::from_secs(24 * 3600),
    };
    if due && !s.busy {
        s.busy = true;
        std::thread::spawn(|| {
            let found = check();
            let mut s = S.lock().unwrap();
            s.checked = Some(Instant::now());
            s.busy = false;
            s.reached = REACHED.load(std::sync::atomic::Ordering::Relaxed);
            if let Some((v, page, tag)) = found {
                s.newer = Some((v, page));
                s.tag = tag;
            }
        });
    }
    s.newer.clone().filter(|n| n.0 != st.update_skip)
}

/// Look now (the CHECK NOW button), whatever the daily timer says.
pub fn check_now() {
    let mut s = S.lock().unwrap();
    if s.busy {
        return;
    }
    s.busy = true;
    drop(s);
    std::thread::spawn(|| {
        let found = check();
        let mut s = S.lock().unwrap();
        s.checked = Some(Instant::now());
        s.busy = false;
        s.reached = REACHED.load(std::sync::atomic::Ordering::Relaxed);
        if let Some((v, page, tag)) = found {
            s.newer = Some((v, page));
            s.tag = tag;
        }
    });
}

/// A line for the About page: when it last looked, and what it found.
pub fn status() -> String {
    let s = S.lock().unwrap();
    match (s.busy, s.checked) {
        (true, _) => "Looking\u{2026}".into(),
        (false, Some(_)) if !s.reached => "Couldn't reach GitHub: tried again later".into(),
        (false, Some(_)) => format!("You have the latest ({}). Only GitHub's release page is asked.", current()),
        (false, None) => "Only GitHub's release page is asked: nothing about you is sent.".into(),
    }
}

static REACHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn check() -> Option<(String, String, String)> {
    REACHED.store(false, std::sync::atomic::Ordering::Relaxed);
    // testing only: FLFPS_UPDATE_TAG=v9.99 pretends that release is out
    if let Ok(t) = crate::testenv("FLFPS_UPDATE_TAG") {
        REACHED.store(true, std::sync::atomic::Ordering::Relaxed);
        let v = parts(&t).iter().map(|n| n.to_string()).collect::<Vec<_>>().join(".");
        return Some((v, "https://github.com/nyessien/FrameLensFPS/releases/latest".into(), t));
    }
    let b = crate::patches::https_bytes("api.github.com", "/repos/nyessien/FrameLensFPS/releases/latest", false)?;
    let t = String::from_utf8_lossy(&b);
    // only a real answer from GitHub counts as reached (not a proxy's page)
    let tag = crate::patches::json_str(&t, "tag_name")?;
    REACHED.store(true, std::sync::atomic::Ordering::Relaxed);
    let page = crate::patches::json_str(&t, "html_url").filter(|u| u.starts_with("https://github.com/nyessien/"))
        .unwrap_or_else(|| "https://github.com/nyessien/FrameLensFPS/releases/latest".into());
    let v = parts(&tag).iter().map(|n| n.to_string()).collect::<Vec<_>>().join(".");
    is_newer(&tag, current()).then_some((v, page, tag))
}

// ---- one-click update ----------------------------------------------------------

/// The exe that's running, and its folder.
fn own_exe() -> Option<std::path::PathBuf> {
    std::env::current_exe().ok()
}

/// Download, check and put the new version in place (in the background).
/// Only FrameLens's own exe is replaced; settings, history and everything
/// else stay as they are.
pub fn install() {
    {
        let mut ph = PHASE.lock().unwrap();
        if matches!(*ph, Phase::Busy(_) | Phase::Ready(_)) {
            return;
        }
        *ph = Phase::Busy("Downloading\u{2026}".into());
    }
    let (v, tag) = {
        let s = S.lock().unwrap();
        (s.newer.as_ref().map(|n| n.0.clone()).unwrap_or_default(), s.tag.clone())
    };
    std::thread::spawn(move || {
        let r = fetch_and_swap(&v, &tag);
        let mut ph = PHASE.lock().unwrap();
        *ph = match r {
            Ok(()) => {
                crate::log(&format!("update: {v} is in place, restart to use it"));
                Phase::Ready(v)
            }
            Err(e) => {
                crate::log(&format!("update failed: {e}"));
                Phase::Failed(e)
            }
        };
    });
}

fn set_busy(t: &str) {
    *PHASE.lock().unwrap() = Phase::Busy(t.into());
}

fn fetch_and_swap(v: &str, tag: &str) -> Result<(), String> {
    if tag.is_empty() || !tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        return Err("Couldn't tell which release to fetch: try CHECK NOW".into());
    }
    let base = format!("/nyessien/FrameLensFPS/releases/download/{tag}");
    // testing only: FLFPS_UPDATE_DIR=<folder> serves the release's files from there
    let get = |name: &str| -> Option<Vec<u8>> {
        match crate::testenv("FLFPS_UPDATE_DIR") {
            Ok(d) => std::fs::read(std::path::Path::new(&d).join(name)).ok(),
            Err(_) => crate::patches::https_bytes("github.com", &format!("{base}/{name}"), true),
        }
    };
    // the checksum first: no checksum, no update
    let sum = get("FrameLensFPS.sha256")
        .ok_or("This release has no checksum file, so it can't be checked: use the download page instead")?;
    let want = String::from_utf8_lossy(&sum).split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    if want.len() != 64 || !want.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("The release's checksum file isn't readable: use the download page instead".into());
    }
    set_busy(&format!("Downloading {v}\u{2026}"));
    let zip = get("FrameLensFPS.zip")
        .ok_or("Couldn't download the update: check your connection and try again")?;
    set_busy("Checking the download\u{2026}");
    if hex(&sha256(&zip)) != want {
        return Err("The download didn't match its checksum, so it wasn't used. Try again later".into());
    }
    let exe = unzip_one(&zip, "FrameLens FPS.exe").ok_or("The download doesn't hold FrameLens FPS.exe")?;
    if exe.len() < 500_000 || !exe.starts_with(b"MZ") {
        return Err("The download's app doesn't look right, so it wasn't used".into());
    }
    set_busy("Putting it in place\u{2026}");
    let me = own_exe().ok_or("Couldn't find FrameLens's own folder")?;
    let dir = me.parent().ok_or("Couldn't find FrameLens's own folder")?;
    let new = dir.join("FrameLens FPS.new");
    let old = me.with_extension("old");
    std::fs::write(&new, &exe).map_err(|_| "Couldn't write to FrameLens's folder (is it read only?)".to_string())?;
    let _ = std::fs::remove_file(&old);
    // a running exe can be renamed, not overwritten
    if std::fs::rename(&me, &old).is_err() {
        let _ = std::fs::remove_file(&new);
        return Err("Couldn't make room for the new version in FrameLens's folder".into());
    }
    if std::fs::rename(&new, &me).is_err() {
        let _ = std::fs::rename(&old, &me);
        let _ = std::fs::remove_file(&new);
        return Err("Couldn't put the new version in place: nothing was changed".into());
    }
    Ok(())
}

/// Start the new version and close this one (it waits for this one to go).
pub fn restart() {
    if !matches!(phase(), Phase::Ready(_)) {
        return;
    }
    if let Some(me) = own_exe() {
        if std::process::Command::new(&me).arg("--after-update").spawn().is_ok() {
            crate::log("update: restarting into the new version");
            crate::hud::quit();
        }
    }
}

/// At start: tidy away the version an update replaced, and (just after an
/// update) wait for it to close so the two never run together.
pub fn at_start() {
    if std::env::args().any(|a| a == "--after-update") {
        let cls: Vec<u16> = "FrameLensFPSOverlay".encode_utf16().chain(Some(0)).collect();
        for _ in 0..75 {
            let h = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW(cls.as_ptr(), std::ptr::null()) };
            if h.is_null() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    if let Some(me) = own_exe() {
        let old = me.with_extension("old");
        if old.exists() {
            // the old one may take a moment to let go of its file
            std::thread::spawn(move || {
                for _ in 0..120 {
                    if !old.exists() || std::fs::remove_file(&old).is_ok() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
            });
        }
    }
}

/// One file from a zip (matched by the end of its name), stored or deflated.
fn unzip_one(z: &[u8], name: &str) -> Option<Vec<u8>> {
    let u16_at = |o: usize| -> Option<usize> { Some(u16::from_le_bytes(z.get(o..o + 2)?.try_into().ok()?) as usize) };
    let u32_at = |o: usize| -> Option<usize> { Some(u32::from_le_bytes(z.get(o..o + 4)?.try_into().ok()?) as usize) };
    // the end of the central directory, searching back from the end
    let mut eocd = None;
    let lo = z.len().saturating_sub(65_557);
    let mut i = z.len().checked_sub(22)?;
    while i >= lo {
        if u32_at(i)? == 0x0605_4b50 {
            eocd = Some(i);
            break;
        }
        if i == 0 {
            break;
        }
        i -= 1;
    }
    let e = eocd?;
    let count = u16_at(e + 10)?;
    let mut p = u32_at(e + 16)?;
    for _ in 0..count {
        if u32_at(p)? != 0x0201_4b50 {
            return None;
        }
        let method = u16_at(p + 10)?;
        let csize = u32_at(p + 20)?;
        let usize_ = u32_at(p + 24)?;
        let (nl, el, cl) = (u16_at(p + 28)?, u16_at(p + 30)?, u16_at(p + 32)?);
        let local = u32_at(p + 42)?;
        let fname = String::from_utf8_lossy(z.get(p + 46..p + 46 + nl)?).to_string();
        if fname.replace('\\', "/").rsplit('/').next() == Some(name) {
            if u32_at(local)? != 0x0403_4b50 {
                return None;
            }
            let start = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
            let data = z.get(start..start.checked_add(csize)?)?;
            let out = match method {
                0 => data.to_vec(),
                8 => miniz_oxide::inflate::decompress_to_vec_with_limit(data, 80_000_000).ok()?,
                _ => return None,
            };
            return (out.len() == usize_).then_some(out);
        }
        p += 46 + nl + el + cl;
    }
    None
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// SHA-256 (FIPS 180-4), to check a download against its release's checksum.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for t in 0..16 {
            w[t] = u32::from_be_bytes([chunk[4 * t], chunk[4 * t + 1], chunk[4 * t + 2], chunk[4 * t + 3]]);
        }
        for t in 16..64 {
            let s0 = w[t - 15].rotate_right(7) ^ w[t - 15].rotate_right(18) ^ (w[t - 15] >> 3);
            let s1 = w[t - 2].rotate_right(17) ^ w[t - 2].rotate_right(19) ^ (w[t - 2] >> 10);
            w[t] = w[t - 16].wrapping_add(s0).wrapping_add(w[t - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for t in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[t]).wrapping_add(w[t]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}
