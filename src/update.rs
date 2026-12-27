// Looks once a day for a newer FrameLens on GitHub (the project's latest
// release). Only that one page is asked for: nothing about you or your PC is
// sent. Nothing is downloaded or installed; FrameLens only says it's there.

use std::sync::Mutex;
use std::time::{Duration, Instant};

struct State {
    checked: Option<Instant>,
    busy: bool,
    newer: Option<(String, String)>, // (version, release page)
    reached: bool,
}

/// When FrameLens first asked (soon after it starts).
fn started() -> Instant {
    static T: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *T.get_or_init(Instant::now)
}

static S: Mutex<State> = Mutex::new(State { checked: None, busy: false, newer: None, reached: false });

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
            if found.is_some() {
                s.newer = found;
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
        if found.is_some() {
            s.newer = found;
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

fn check() -> Option<(String, String)> {
    REACHED.store(false, std::sync::atomic::Ordering::Relaxed);
    let b = crate::patches::https_bytes("api.github.com", "/repos/nyessien/FrameLensFPS/releases/latest", false)?;
    let t = String::from_utf8_lossy(&b);
    // only a real answer from GitHub counts as reached (not a proxy's page)
    let tag = crate::patches::json_str(&t, "tag_name")?;
    REACHED.store(true, std::sync::atomic::Ordering::Relaxed);
    let page = crate::patches::json_str(&t, "html_url").filter(|u| u.starts_with("https://github.com/nyessien/"))
        .unwrap_or_else(|| "https://github.com/nyessien/FrameLensFPS/releases/latest".into());
    let v = parts(&tag).iter().map(|n| n.to_string()).collect::<Vec<_>>().join(".");
    is_newer(&tag, current()).then_some((v, page))
}
