// RESET NUMBERS (History and Benchmark, 1.0.3): a game's recorded figures
// cleared so it can start fresh, its time kept.
//
//   History:   FPS, lows, frame times, latency, temperatures, power, VRAM and
//              stutters cleared. Every session and its length stay, so time
//              in the game, days and session counts don't change.
//   Benchmark: the saved runs, their frames and the stock comparison cleared.
//              The time spent benchmarking is kept on a T line:
//              T|seconds|runs|title|last run (Unix seconds)
//
// Only FrameLens's own files change. UNDO puts everything back for a minute
// afterwards; after that the cleared benchmark frames are deleted.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const HIST: u8 = 1;
pub const BENCH: u8 = 2;

/// How long UNDO stays.
const UNDO_FOR: Duration = Duration::from_secs(60);
/// How long the first click waits for the second.
const ARM_FOR: Duration = Duration::from_secs(8);

struct Undo {
    which: u8,
    /// each file before, and what was written in its place
    files: Vec<(PathBuf, String, String)>,
    /// benchmark frames moved aside: (where it was, where it is now)
    moved: Vec<(PathBuf, PathBuf)>,
    at: Instant,
    what: String,
}

static UNDO: Mutex<Option<Undo>> = Mutex::new(None);
static ARM: Mutex<Option<(u8, Instant)>> = Mutex::new(None);

/// The History logger looks here when GEN changes: which games' numbers were
/// reset (or put back), so only their running sessions start their lows again
/// (or get the frames from before the reset back).
pub static GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static LAST: Mutex<(Vec<String>, bool)> = Mutex::new((Vec::new(), false)); // (game keys, an undo)

/// For the logger: was this game's History reset (Some(false)) or put back
/// (Some(true)) by the change it just noticed?
pub fn change_for(key: &str) -> Option<bool> {
    let l = LAST.lock().unwrap();
    l.0.iter().any(|k| k == key).then_some(l.1)
}

fn note_change(keys: Vec<String>, undo: bool) {
    *LAST.lock().unwrap() = (keys, undo);
    GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// At start: benchmark frames set aside by a reset whose UNDO closed with the
/// app go now.
pub fn startup_tidy() {
    if let Some(d) = crate::bench::dir() {
        let _ = std::fs::remove_dir_all(d.join("cleared"));
    }
}

/// First click: shows what goes and what stays, and the choice of this game
/// or every game.
pub fn arm(which: u8) {
    let mut a = ARM.lock().unwrap();
    *a = if armed_now(&a, which) { None } else { Some((which, Instant::now())) };
}

fn armed_now(a: &Option<(u8, Instant)>, which: u8) -> bool {
    a.map_or(false, |(w, t)| w == which && t.elapsed() < ARM_FOR)
}

pub fn armed(which: u8) -> bool {
    armed_now(&ARM.lock().unwrap(), which)
}

/// What a reset clears and keeps, in words.
pub fn explain(which: u8) -> &'static str {
    if which == HIST {
        "Clears FPS, lows, frame times, latency, temperatures, power and stutters. Keeps time and sessions."
    } else {
        "Clears saved runs, their frames and the stock comparison. Keeps the time spent benchmarking."
    }
}

/// The line after a reset, while UNDO is open.
pub fn done_line(which: u8) -> Option<String> {
    tidy();
    UNDO.lock().unwrap().as_ref().filter(|u| u.which == which).map(|u| u.what.clone())
}

/// A minute after a reset: the cleared benchmark frames go for good.
pub fn tidy() {
    let mut g = UNDO.lock().unwrap();
    if g.as_ref().map_or(false, |u| u.at.elapsed() >= UNDO_FOR) {
        if let Some(u) = g.take() {
            for (_, now) in u.moved {
                let _ = std::fs::remove_file(now);
            }
        }
    }
}

/// Clear the numbers of one game (key) or every game (None).
pub fn reset(which: u8, key: Option<&str>) {
    *ARM.lock().unwrap() = None;
    tidy();
    // a newer reset replaces the last one's UNDO: its frames go now
    if let Some(u) = UNDO.lock().unwrap().take() {
        for (_, now) in u.moved {
            let _ = std::fs::remove_file(now);
        }
    }
    let dir = if which == HIST { crate::history::dir() } else { crate::bench::dir() };
    let Some(dir) = dir else { return };
    let keys: Vec<String> = match key {
        Some(k) => vec![k.to_string()],
        None => std::fs::read_dir(&dir).map(|rd| rd.flatten()
            .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".txt").map(|s| s.to_string()))
            .collect()).unwrap_or_default(),
    };
    let mut files = Vec::new();
    let mut moved = Vec::new();
    for k in &keys {
        let path = dir.join(format!("{k}.txt"));
        let Ok(before) = std::fs::read_to_string(&path) else { continue };
        let after = if which == HIST { blank_history(&before) } else { clear_bench(&before) };
        if after == before {
            continue;
        }
        if crate::write_safe(&path, &after).is_err() {
            continue;
        }
        if which == BENCH {
            // each run's frames, set aside for UNDO
            let aside = dir.join("cleared");
            let _ = std::fs::create_dir_all(&aside);
            for l in before.lines().filter(|l| l.starts_with("R|")) {
                if let Some(start) = l.split('|').nth(1) {
                    let name = format!("{k} {start}.csv");
                    let (from, to) = (dir.join(&name), aside.join(&name));
                    if std::fs::rename(&from, &to).is_ok() {
                        moved.push((from, to));
                    }
                }
            }
        } else {
            crate::history::forget(k);
        }
        files.push((path, before, after));
    }
    if files.is_empty() {
        return;
    }
    if which == HIST {
        note_change(files.iter().filter_map(|f| f.0.file_stem().map(|s| s.to_string_lossy().to_string())).collect(), false);
    }
    let what = match (key, which) {
        (Some(_), HIST) => "This game's History numbers were reset".to_string(),
        (Some(_), _) => "This game's benchmark runs were cleared".to_string(),
        (None, HIST) => format!("History numbers reset for {} game{}", files.len(), if files.len() == 1 { "" } else { "s" }),
        (None, _) => format!("Benchmark runs cleared for {} game{}", files.len(), if files.len() == 1 { "" } else { "s" }),
    };
    crate::log(&format!("reset numbers: {what}"));
    *UNDO.lock().unwrap() = Some(Undo { which, files, moved, at: Instant::now(), what });
}

/// Put back what the last reset cleared. Lines added since (a minute of a
/// game still running) are kept.
pub fn undo(which: u8) {
    let Some(u) = UNDO.lock().unwrap().take_if(|u| u.which == which) else { return };
    for (path, before, after) in &u.files {
        let now = std::fs::read_to_string(path).unwrap_or_default();
        let added = now.strip_prefix(after.as_str()).unwrap_or("");
        let _ = crate::write_safe(path, format!("{before}{added}"));
        if which == HIST {
            if let Some(k) = path.file_stem().map(|s| s.to_string_lossy().to_string()) {
                crate::history::forget(&k);
            }
        }
    }
    for (was, now) in &u.moved {
        let _ = std::fs::rename(now, was);
    }
    if which == HIST {
        note_change(u.files.iter().filter_map(|f| f.0.file_stem().map(|s| s.to_string_lossy().to_string())).collect(), true);
    }
    crate::log("reset numbers: undone");
}

/// A History file with its figures cleared: every minute keeps its time and
/// length; the session lows and stutters go.
pub fn blank_history(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let p: Vec<&str> = line.split('|').collect();
        match p[0] {
            "M" if p.len() >= 3 => {
                out.push_str(&p[..3].join("|"));
                out.push_str(&"|".repeat(p.len() - 3));
            }
            "Q" | "Z" => continue,
            _ => out.push_str(line),
        }
        out.push('\n');
    }
    out
}

/// A Benchmark file with its runs cleared, their time added to its T line.
pub fn clear_bench(text: &str) -> String {
    let (mut secs, mut n, mut title, mut last) = (0.0f64, 0u64, String::new(), 0i64);
    let mut out = String::new();
    for line in text.lines() {
        let p: Vec<&str> = line.split('|').collect();
        match p[0] {
            "T" => {
                secs += p.get(1).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
                n += p.get(2).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
                if let Some(t) = p.get(3).filter(|t| !t.is_empty()) { title = t.to_string(); }
                last = last.max(p.get(4).and_then(|v| v.parse().ok()).unwrap_or(0));
            }
            "R" if p.len() >= 6 => {
                secs += p[5].parse::<f64>().unwrap_or(0.0);
                n += 1;
                title = p[3].to_string();
                last = last.max(p[1].parse().unwrap_or(0));
            }
            _ => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    if n > 0 {
        out.push_str(&format!("T|{secs:.0}|{n}|{title}|{last}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_keeps_time() {
        let t = "S|100|Game|g.exe|GPU|CPU|32|drv|3440x1440||1.0|1|Steam|1.0|26100|1\nM|160|60|143.2|143.2|120.1|90.0|7.0|7.0|0|12|70|300|60|8.1|90||0\nQ|100|118.0|88.0\nZ|1|50|1|x\nP|100|HIGH\n";
        let b = blank_history(t);
        assert_eq!(b, "S|100|Game|g.exe|GPU|CPU|32|drv|3440x1440||1.0|1|Steam|1.0|26100|1\nM|160|60|||||||||||||||\nP|100|HIGH\n");
        let (ss, _) = crate::history::parse(&b);
        assert_eq!(ss.len(), 1);
        let s = ss[0].sum();
        assert_eq!(s.secs, 60.0);
        assert!(s.shown.is_nan() && s.low1.is_nan());
        assert!(!ss[0].older_count());
    }

    #[test]
    fn bench_keeps_time() {
        let t = "R|100|g|Game|Run 1|60.0|143\nR|200|g|Game|Run 2|30.0|140\n";
        assert_eq!(clear_bench(t), "T|90|2|Game|200\n");
        assert_eq!(clear_bench(&format!("T|90|2|Game|200\n{}", "R|300|g|Game|x|10.0|1\n")), "T|100|3|Game|300\n");
    }
}

#[cfg(test)]
mod help_tests {
    #[test]
    fn windows_languages() {
        use crate::hud::faq_lang;
        assert_eq!(faq_lang(0x0809), Some("en")); // English (UK)
        assert_eq!(faq_lang(0x0407), Some("de"));
        assert_eq!(faq_lang(0x0416), Some("pt")); // Portuguese (Brazil)
        assert_eq!(faq_lang(0x0404), Some("zh-TW"));
        assert_eq!(faq_lang(0x0C04), Some("zh-TW")); // Hong Kong
        assert_eq!(faq_lang(0x0804), Some("zh-CN"));
        assert_eq!(faq_lang(0x1004), Some("zh-CN")); // Singapore
        assert_eq!(faq_lang(0x0401), Some("ar"));
        assert_eq!(faq_lang(0x0441), Some("sw"));
        assert_eq!(faq_lang(0x0468), None); // Hausa: not on the page yet
    }
}
