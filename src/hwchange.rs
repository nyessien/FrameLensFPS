// Noticing new hardware: a GPU, CPU, RAM, monitor or drive swapped, or a new
// GPU driver or Windows version. The PC's parts are written down, and when
// they differ the change is checked again a few minutes later (or at the next
// start) before it's announced, so a sensor that hasn't answered yet or a
// monitor that's switched off doesn't announce a "new" part.
//
// Kept in %APPDATA%\FrameLens FPS\hardware.txt:
//   C|part|value            the parts as last confirmed
//   W|unix time|part|value  a difference seen once, waiting to be seen again
//   H|unix time|part|old|new|seen (1 once you've pressed Got it)
// Nothing here touches any game: the values come from Windows and NVIDIA
// readings the app already makes.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

/// Small changes (updates) get a quieter note than new parts.
pub fn is_update(part: &str) -> bool {
    part == "GPU driver" || part == "Windows"
}

#[derive(Clone, Debug)]
pub struct Change {
    pub t: i64,
    pub part: String,
    pub old: String,
    pub new: String,
    pub seen: bool,
}

fn file() -> Option<PathBuf> {
    std::env::var("APPDATA").ok().map(|a| PathBuf::from(a).join("FrameLens FPS").join("hardware.txt"))
}

fn clean(s: &str) -> String {
    s.replace(['|', '\n', '\r'], " ").trim().to_string()
}

#[derive(Default)]
struct Book {
    confirmed: BTreeMap<String, String>,
    waiting: BTreeMap<String, (i64, String)>,
    log: Vec<Change>,
}

fn read() -> Book {
    let mut b = Book::default();
    let text = file().and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
    for line in text.lines() {
        let p: Vec<&str> = line.split('|').collect();
        match p.first().copied() {
            Some("C") if p.len() >= 3 => {
                b.confirmed.insert(p[1].into(), p[2].into());
            }
            Some("W") if p.len() >= 4 => {
                b.waiting.insert(p[2].into(), (p[1].parse().unwrap_or(0), p[3].into()));
            }
            Some("H") if p.len() >= 6 => b.log.push(Change {
                t: p[1].parse().unwrap_or(0),
                part: p[2].into(),
                old: p[3].into(),
                new: p[4].into(),
                seen: p[5] == "1",
            }),
            _ => {}
        }
    }
    b
}

fn write(b: &Book) {
    let Some(p) = file() else { return };
    let mut out = String::new();
    for (k, v) in &b.confirmed {
        out += &format!("C|{}|{}\n", clean(k), clean(v));
    }
    for (k, (t, v)) in &b.waiting {
        out += &format!("W|{t}|{}|{}\n", clean(k), clean(v));
    }
    for c in &b.log {
        out += &format!("H|{}|{}|{}|{}|{}\n", c.t, clean(&c.part), clean(&c.old), clean(&c.new), if c.seen { 1 } else { 0 });
    }
    if let Some(d) = p.parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = crate::write_safe(&p, out);
}

static LOCK: Mutex<()> = Mutex::new(());

/// The PC's parts now. A part that can't be read yet is left out.
fn snapshot() -> BTreeMap<String, String> {
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let mut m = BTreeMap::new();
    let mut put = |k: &str, v: String| {
        if !v.trim().is_empty() {
            m.insert(k.to_string(), v.trim().to_string());
        }
    };
    put("GPU", hw.gpu_full.clone());
    put("CPU", hw.cpu_full.clone());
    put("RAM", hw.ram_gb.map(|g| format!("{g:.0} GB")).unwrap_or_default());
    let (w, h) = unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
        (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
    };
    if w > 0 && h > 0 && hw.refresh_hz > 0 {
        put("Monitor", format!("{w} \u{d7} {h}, {} Hz", hw.refresh_hz));
    }
    put("Drives", drives());
    put("GPU driver", hw.driver.clone());
    // the Windows version without its monthly revision (those come every month)
    let os = crate::patches::os_build();
    let base = os.split(' ').next().unwrap_or("").split('.').next().unwrap_or("").to_string();
    let dv = os.split_once(' ').map(|x| x.1.to_string()).unwrap_or_default();
    put("Windows", if base.is_empty() { String::new() } else { format!("build {base} {dv}") });
    m
}

/// Fixed drives and their sizes: "C: 2 TB, D: 4 TB".
fn drives() -> String {
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW};
    let mut v = Vec::new();
    for d in b'C'..=b'Z' {
        let root: Vec<u16> = format!("{}:\\", d as char).encode_utf16().chain(Some(0)).collect();
        unsafe {
            if GetDriveTypeW(root.as_ptr()) != 3 {
                continue; // fixed drives only
            }
            let mut total = 0u64;
            if GetDiskFreeSpaceExW(root.as_ptr(), std::ptr::null_mut(), &mut total, std::ptr::null_mut()) == 0 || total == 0 {
                continue;
            }
            let gb = total as f64 / 1e9;
            v.push(if gb >= 1000.0 { format!("{}: {:.1} TB", d as char, gb / 1000.0) } else { format!("{}: {gb:.0} GB", d as char) });
        }
    }
    v.join(", ")
}

/// Compare the PC with the book. Called a little after start, then every few minutes.
pub fn check() {
    // the demo PC's parts are pretend: never record them as a change
    if crate::testenv("FLFPS_DEMO").is_ok() {
        return;
    }
    let now_parts = snapshot();
    if now_parts.is_empty() {
        return;
    }
    let _g = LOCK.lock().unwrap();
    let mut b = read();
    let now = crate::history::unix_now();
    let first_time = b.confirmed.is_empty();
    let mut changed = false;
    for (k, v) in &now_parts {
        match b.confirmed.get(k) {
            None => {
                // first sight of this part: just write it down
                b.confirmed.insert(k.clone(), v.clone());
                changed = true;
            }
            Some(old) if old == v => {
                if b.waiting.remove(k).is_some() {
                    changed = true; // it went back: it was a blip
                }
            }
            Some(old) => {
                let old = old.clone();
                // a GPU driver or Windows update can't be a blip: take it at once
                let sure = is_update(k);
                match b.waiting.get(k) {
                    Some((t, w)) if w == v && (now - t >= 120 || sure) => {
                        b.log.push(Change { t: now, part: k.clone(), old, new: v.clone(), seen: false });
                        b.confirmed.insert(k.clone(), v.clone());
                        b.waiting.remove(k);
                    }
                    Some((_, w)) if w == v => {}
                    _ if sure => {
                        b.log.push(Change { t: now, part: k.clone(), old, new: v.clone(), seen: false });
                        b.confirmed.insert(k.clone(), v.clone());
                        b.waiting.remove(k);
                    }
                    _ => {
                        b.waiting.insert(k.clone(), (now, v.clone()));
                    }
                }
                changed = true;
            }
        }
    }
    let _ = first_time;
    if changed {
        write(&b);
    }
    *cache().lock().unwrap() = None;
}

fn cache() -> &'static Mutex<Option<Vec<Change>>> {
    static C: Mutex<Option<Vec<Change>>> = Mutex::new(None);
    &C
}

/// Every change seen, newest first.
pub fn log() -> Vec<Change> {
    let mut c = cache().lock().unwrap();
    if c.is_none() {
        let mut v = read().log;
        v.reverse();
        *c = Some(v);
    }
    c.clone().unwrap_or_default()
}

/// Changes you haven't pressed Got it on.
pub fn unseen() -> Vec<Change> {
    log().into_iter().filter(|c| !c.seen).collect()
}

/// Got it: the welcome card goes away.
pub fn mark_seen() {
    let _g = LOCK.lock().unwrap();
    let mut b = read();
    for c in b.log.iter_mut() {
        c.seen = true;
    }
    write(&b);
    *cache().lock().unwrap() = None;
}

/// Look 20 seconds after start (sensors have answered by then), then every 5 minutes.
pub fn start() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(20));
        loop {
            check();
            std::thread::sleep(Duration::from_secs(300));
        }
    });
}
