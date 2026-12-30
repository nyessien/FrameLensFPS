// Every app that has drawn frames, remembered between restarts, so it stays in
// the Sources tab's list (with an Ignore button) after it stops or closes.
// Saved in %APPDATA%\FrameLens FPS\apps.txt as "exe|last seen (Unix seconds)".

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

struct Seen {
    apps: HashMap<String, (String, i64)>, // lower case name -> (name as shown, last seen)
    saved: Option<Instant>,
    dirty: bool,
}

fn file() -> Option<PathBuf> {
    let a = std::env::var("APPDATA").ok()?;
    Some(PathBuf::from(a).join("FrameLens FPS").join("apps.txt"))
}

fn seen() -> &'static Mutex<Seen> {
    static S: OnceLock<Mutex<Seen>> = OnceLock::new();
    S.get_or_init(|| {
        let mut apps = HashMap::new();
        if let Some(text) = file().and_then(|p| fs::read_to_string(p).ok()) {
            for line in text.lines() {
                let mut it = line.splitn(2, '|');
                let (Some(name), Some(t)) = (it.next(), it.next()) else { continue };
                let name = name.trim();
                if !name.is_empty() {
                    apps.insert(name.to_ascii_lowercase(), (name.to_string(), t.trim().parse().unwrap_or(0)));
                }
            }
        }
        Mutex::new(Seen { apps, saved: None, dirty: false })
    })
}

fn save(s: &mut Seen) {
    let Some(p) = file() else { return };
    if let Some(d) = p.parent() {
        let _ = fs::create_dir_all(d);
    }
    let mut v: Vec<&(String, i64)> = s.apps.values().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    let text: String = v.iter().map(|(n, t)| format!("{n}|{t}\n")).collect();
    let _ = crate::write_safe(&p, text);
    s.saved = Some(Instant::now());
    s.dirty = false;
}

/// Note the apps drawing frames now (called once a second).
pub fn note(live: &[(String, f64)]) {
    let now = crate::history::unix_now();
    let mut s = seen().lock().unwrap();
    for (name, _) in live {
        let key = name.to_ascii_lowercase();
        let new = !s.apps.contains_key(&key);
        s.apps.insert(key, (name.clone(), now));
        s.dirty = true;
        if new {
            // a new app is saved straight away
            save(&mut s);
        }
    }
    // last-seen times are saved once a minute
    if s.dirty && s.saved.map_or(true, |t| t.elapsed().as_secs() >= 60) {
        save(&mut s);
    }
}

/// Every app seen: name and when it was last drawing frames, newest first.
pub fn list() -> Vec<(String, i64)> {
    let s = seen().lock().unwrap();
    let mut v: Vec<(String, i64)> = s.apps.values().cloned().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase())));
    v
}

/// Forget every app that isn't drawing frames now.
pub fn clear(live: &[(String, f64)]) {
    let mut s = seen().lock().unwrap();
    s.apps.retain(|k, _| live.iter().any(|(n, _)| n.eq_ignore_ascii_case(k)));
    save(&mut s);
}

/// "now", "2 min ago", "3 h ago", "Yesterday", "5 days ago", "12 Oct"
pub fn ago(t: i64) -> String {
    let d = (crate::history::unix_now() - t).max(0);
    if d < 120 {
        "a moment ago".into()
    } else if d < 3600 {
        format!("{} min ago", d / 60)
    } else if d < 86400 {
        format!("{} h ago", d / 3600)
    } else {
        crate::history::ago(t)
    }
}

/// Forgets the list (apps that draw frames are added again as they're seen).
pub fn forget_all() {
    let mut s = seen().lock().unwrap();
    s.apps.clear();
    s.dirty = false;
    if let Some(p) = file() {
        let _ = fs::remove_file(p);
    }
}
