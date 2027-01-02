// Small things: a backup of your settings and profiles, a benchmark result
// saved as a picture, and a check for a newer FrameLens. None of it touches
// a game; the update check only runs when you click it.

use crate::draw::{Canvas, Face};
use std::path::PathBuf;
use std::sync::Mutex;

/// Where a newer FrameLens would be published (a GitHub "owner/repo").
/// Empty: the update check is hidden until an address is set.

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn today() -> String {
    unsafe {
        let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
    }
}

/// The Windows save or open box; None if cancelled.
fn file_box(save: bool, title: &str, name: &str, filter: &str, ext: &str) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut buf = [0u16; 1024];
    for (i, c) in name.encode_utf16().take(1000).enumerate() {
        buf[i] = c;
    }
    // filter pairs are separated by NULs and end with two
    let filt: Vec<u16> = filter.encode_utf16().map(|c| if c == '|' as u16 { 0 } else { c }).chain([0, 0]).collect();
    let title_w = wide(title);
    let ext_w = wide(ext);
    let mut o: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    o.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    o.hwndOwner = crate::hud::window() as _;
    o.lpstrFilter = filt.as_ptr();
    o.lpstrFile = buf.as_mut_ptr();
    o.nMaxFile = buf.len() as u32;
    o.lpstrTitle = title_w.as_ptr();
    o.lpstrDefExt = ext_w.as_ptr();
    o.Flags = if save { OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST } else { OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST } | OFN_NOCHANGEDIR;
    let ok = unsafe { if save { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) } };
    if ok == 0 {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

/// Show a file selected in Explorer.
pub fn show_in_folder(p: &std::path::Path) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let arg = format!("/select,\"{}\"", p.display());
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide("explorer.exe").as_ptr(), wide(&arg).as_ptr(),
                      std::ptr::null(), windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL);
    }
}

/// The last message from a backup, picture or update check, for the app to show.
pub static NOTE: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);

fn note(s: String) {
    crate::log(&s);
    *NOTE.lock().unwrap() = Some((s, std::time::Instant::now()));
}

pub fn note_text() -> Option<String> {
    let g = NOTE.lock().unwrap();
    g.as_ref().filter(|(_, t)| t.elapsed().as_secs() < 12).map(|(s, _)| s.clone())
}

// ---- backup ------------------------------------------------------------------

const MAGIC: &str = "FRAMELENS BACKUP 1";

/// Your settings and every game profile in one text file you choose.
pub fn export_backup() {
    let name = format!("FrameLens backup {}.txt", today());
    let Some(dest) = file_box(true, "Save a FrameLens backup", &name, "FrameLens backup (*.txt)|*.txt", "txt") else { return };
    let mut out = format!("{MAGIC}\nversion = {}\n", crate::VERSION);
    let mut count = 0;
    crate::settings::settings().lock().unwrap().save();
    if let Some(p) = crate::settings::path() {
        if let Ok(t) = std::fs::read_to_string(&p) {
            out += &format!("#FILE settings.txt\n{}\n", t.trim_end());
        }
    }
    if let Some(d) = crate::settings::profile_dir() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) == Some("txt") {
                    if let (Some(n), Ok(t)) = (p.file_name().and_then(|n| n.to_str()), std::fs::read_to_string(&p)) {
                        out += &format!("#FILE profiles/{n}\n{}\n", t.trim_end());
                        count += 1;
                    }
                }
            }
        }
    }
    match std::fs::write(&dest, out) {
        Ok(()) => {
            note(format!("Backup saved: your settings and {count} game profile{}", if count == 1 { "" } else { "s" }));
            show_in_folder(&dest);
        }
        Err(e) => note(format!("Couldn't save the backup: {e}")),
    }
}

/// Put a backup's settings and profiles back. Your current ones are kept as
/// "before restore" copies first.
pub fn import_backup() {
    let Some(src) = file_box(false, "Restore a FrameLens backup", "", "FrameLens backup (*.txt)|*.txt", "txt") else { return };
    let Ok(text) = std::fs::read_to_string(&src) else {
        note("Couldn't read that file".into());
        return;
    };
    if !text.starts_with(MAGIC) {
        note("That file isn't a FrameLens backup".into());
        return;
    }
    let (Some(sp), Some(pd)) = (crate::settings::path(), crate::settings::profile_dir()) else { return };
    // keep what's there now, just in case
    let _ = std::fs::copy(&sp, sp.with_file_name("settings before restore.txt"));
    let mut files: Vec<(String, String)> = Vec::new();
    let mut cur: Option<(String, String)> = None;
    for line in text.lines().skip(1) {
        if let Some(n) = line.strip_prefix("#FILE ") {
            if let Some(f) = cur.take() {
                files.push(f);
            }
            cur = Some((n.trim().to_string(), String::new()));
        } else if let Some((_, body)) = cur.as_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    if let Some(f) = cur.take() {
        files.push(f);
    }
    let mut profiles = 0;
    let mut got_settings = false;
    let _ = std::fs::create_dir_all(&pd);
    for (name, body) in &files {
        // only these two places, and plain file names
        if name == "settings.txt" {
            got_settings = std::fs::write(&sp, body).is_ok();
        } else if let Some(n) = name.strip_prefix("profiles/") {
            if !n.contains(['/', '\\', ':']) && n.ends_with(".txt") && std::fs::write(pd.join(n), body).is_ok() {
                profiles += 1;
            }
        }
    }
    crate::settings::reload_all();
    note(format!("Backup restored: {}{profiles} game profile{}", if got_settings { "settings and " } else { "" }, if profiles == 1 { "" } else { "s" }));
}

// ---- benchmark picture ----------------------------------------------------------

/// The chosen runs (or the latest) as a picture to share, saved where you choose.
pub fn bench_picture(key: &str, picked: &[i64]) {
    let all = crate::bench::runs(key);
    let mut runs: Vec<crate::bench::Run> = all.iter().filter(|r| picked.contains(&r.start)).cloned().collect();
    if runs.is_empty() {
        if let Some(r) = all.last() {
            runs.push(r.clone());
        }
    }
    if runs.is_empty() {
        note("No benchmark runs to save yet".into());
        return;
    }
    let title = runs[0].title.clone();
    let cv = share_card(&title, &runs);
    let name = format!("{} benchmark {}.png", title.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], ""), today());
    let Some(dest) = file_box(true, "Save the benchmark picture", &name, "PNG picture (*.png)|*.png", "png") else { return };
    match std::fs::write(&dest, png(&cv)) {
        Ok(()) => {
            note(format!("Picture saved: {}", dest.file_name().and_then(|n| n.to_str()).unwrap_or("")));
            show_in_folder(&dest);
        }
        Err(e) => note(format!("Couldn't save the picture: {e}")),
    }
}

fn share_card(title: &str, runs: &[crate::bench::Run]) -> Canvas {
    let k = 2.0;
    let px = |v: f64| (v * k).round() as i32;
    let row = 58.0;
    // two or more runs: an average row under them
    let with_avg = runs.len() >= 2;
    let rows = runs.len() + with_avg as usize;
    let (w, h) = (px(720.0), px(118.0 + row * rows as f64 + 34.0));
    let mut cv = Canvas::new(w, h);
    cv.fill(0, 0, w, h, 0x0B0F14, 1.0);
    let acc = 0x71A6D2; // Iceberg
    cv.fill(0, 0, w, px(4.0), acc, 1.0);
    cv.text(px(28.0), px(20.0), px(500.0), px(18.0), "FRAMELENS FPS \u{b7} BENCHMARK", Face::OBold, px(11.0), acc, 0);
    cv.text(px(28.0), px(38.0), w - px(56.0), px(34.0), title, Face::OBold, px(24.0), 0xF2F5F8, 0);
    // columns
    let cols: [(&str, f64); 5] = [("AVG FPS", 300.0), ("1% LOW", 390.0), ("0.1% LOW", 480.0), ("LATENCY", 570.0), ("LENGTH", 650.0)];
    for (n, x) in cols {
        cv.text(px(x - 40.0), px(86.0), px(80.0), px(16.0), n, Face::OSemi, px(9.5), 0x7C848C, 1);
    }
    let best = runs.iter().map(|r| r.avg).fold(0.0f32, f32::max).max(1.0);
    for (i, r) in runs.iter().enumerate() {
        let y = px(108.0 + row * i as f64);
        cv.round_rect(px(20.0), y, w - px(40.0), px(row - 8.0), px(6.0) as f32, 0x141A22, 1.0);
        cv.text(px(34.0), y + px(8.0), px(200.0), px(20.0), &r.label, Face::OBold, px(14.0), 0xF2F5F8, 0);
        // a bar for the average, against the best run here
        let bw = ((px(200.0) as f32) * (r.avg / best)).round() as i32;
        cv.round_rect(px(34.0), y + px(32.0), px(200.0), px(8.0), px(4.0) as f32, 0x232B35, 1.0);
        cv.round_rect(px(34.0), y + px(32.0), bw.max(px(8.0)), px(8.0), px(4.0) as f32, acc, 1.0);
        let fmt = |v: f32, unit: &str| if v.is_finite() && v > 0.0 { format!("{v:.0}{unit}") } else { "\u{2013}".to_string() };
        let vals = [(fmt(r.avg, ""), 0x7EE787), (fmt(r.lo1(), ""), 0xFFB74D), (fmt(r.lo01(), ""), 0xFF8A80),
                    (fmt(r.lat, " ms"), 0xCE93D8), (format!("{:.0} s", r.secs), 0xB5BDC6)];
        for ((v, c), (_, x)) in vals.iter().zip(cols.iter()) {
            cv.text(px(x - 45.0), y, px(90.0), px(row - 8.0), v, Face::OMono, px(17.0), *c, 1);
        }
    }
    if with_avg {
        // the average of the runs shown: each figure over the runs that have it
        let mean = |f: &dyn Fn(&crate::bench::Run) -> f32| -> f32 {
            let v: Vec<f32> = runs.iter().map(|r| f(r)).filter(|v| v.is_finite() && *v > 0.0).collect();
            if v.is_empty() { f32::NAN } else { v.iter().sum::<f32>() / v.len() as f32 }
        };
        let y = px(108.0 + row * runs.len() as f64);
        cv.round_rect(px(20.0), y, w - px(40.0), px(row - 8.0), px(6.0) as f32, 0x13202C, 1.0);
        cv.round_frame(px(20.0), y, w - px(40.0), px(row - 8.0), px(6.0) as f32, 2.0, acc, 1.0);
        cv.text(px(34.0), y + px(8.0), px(220.0), px(20.0), "AVERAGE", Face::OBold, px(14.0), acc, 0);
        cv.text(px(34.0), y + px(28.0), px(220.0), px(16.0), &format!("of {} runs", runs.len()), Face::OMedium, px(10.5), 0x9AA4AE, 0);
        let fmt = |v: f32, unit: &str| if v.is_finite() && v > 0.0 { format!("{v:.0}{unit}") } else { "\u{2013}".to_string() };
        let vals = [(fmt(mean(&|r| r.avg), ""), 0x7EE787), (fmt(mean(&|r| r.lo1()), ""), 0xFFB74D), (fmt(mean(&|r| r.lo01()), ""), 0xFF8A80),
                    (fmt(mean(&|r| r.lat), " ms"), 0xCE93D8), (format!("{:.0} s", mean(&|r| r.secs)), 0xB5BDC6)];
        for ((v, c), (_, x)) in vals.iter().zip(cols.iter()) {
            cv.text(px(x - 45.0), y, px(90.0), px(row - 8.0), v, Face::OMono, px(17.0), *c, 1);
        }
    }
    if crate::settings::get_normal().credit_mark {
        cv.text(px(28.0), h - px(28.0), w - px(56.0), px(18.0), &format!("Measured with FrameLens FPS {} \u{b7} {}", crate::VERSION, today()),
                Face::OMedium, px(10.0), 0x6B7680, 0);
    } else {
        cv.text(px(28.0), h - px(28.0), w - px(56.0), px(18.0), &today(), Face::OMedium, px(10.0), 0x6B7680, 0);
    }
    cv
}

/// A canvas as a PNG file (stored, not compressed: simple and quick).
fn png(cv: &Canvas) -> Vec<u8> {
    fn crc32(d: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in d {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend(&body);
        out.extend(crc32(&body).to_be_bytes());
    }
    let (w, h) = (cv.w as usize, cv.h as usize);
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            let p = cv.px[y * w + x];
            raw.extend([(p >> 16) as u8, (p >> 8) as u8, p as u8]);
        }
    }
    // zlib with stored blocks
    let mut z = vec![0x78, 0x01];
    for (i, part) in raw.chunks(65535).enumerate() {
        let last = (i + 1) * 65535 >= raw.len();
        z.push(last as u8);
        let n = part.len() as u16;
        z.extend(n.to_le_bytes());
        z.extend((!n).to_le_bytes());
        z.extend_from_slice(part);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &raw {
        a = (a + v as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend((w as u32).to_be_bytes());
    ihdr.extend((h as u32).to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}


// ---- reset ---------------------------------------------------------------------
// Three resets, each saying what goes and what stays (App settings > Backup,
// restore and reset). Game history, benchmarks and profiles are never touched.

/// Which reset last finished (1 tips, 2 lookups, 3 settings, 4 undo), for the
/// "done" line beside its button.
pub static RESET_DONE: Mutex<Option<(u8, std::time::Instant)>> = Mutex::new(None);
/// Reset settings needs a second click within 5 seconds.
pub static RESET_ARMED: Mutex<Option<std::time::Instant>> = Mutex::new(None);

fn done(n: u8) {
    *RESET_DONE.lock().unwrap() = Some((n, std::time::Instant::now()));
}

/// The reset that finished in the last 10 seconds.
pub fn reset_done() -> Option<u8> {
    RESET_DONE.lock().unwrap().filter(|(_, t)| t.elapsed().as_secs() < 10).map(|(n, _)| n)
}

pub fn reset_armed() -> bool {
    RESET_ARMED.lock().unwrap().map_or(false, |t| t.elapsed().as_secs() < 5)
}

/// Brings back the one-time tips: the welcome tour, the checklist, the
/// "right click" note on boxes and What's new. Nothing else changes.
pub fn show_tips() {
    crate::settings::update(|s| {
        s.welcome_seen = false;
        s.setup_done = false;
        s.moved_tile = false;
        s.seen_version.clear();
    });
    crate::log("reset: tips shown again");
    done(1);
}

/// Forgets what FrameLens worked out and saved, so it's found again: game
/// tags, cover art and the list of other apps.
pub fn clear_lookups() {
    crate::tech::clear();
    crate::art::clear();
    crate::apps::forget_all();
    crate::upmode::clear();
    crate::log("reset: saved lookups cleared");
    done(2);
}

fn before_reset() -> Option<std::path::PathBuf> {
    crate::settings::path().map(|p| p.with_file_name("settings before reset.txt"))
}

/// A reset can be undone (until the next reset).
pub fn can_undo() -> bool {
    before_reset().map_or(false, |p| p.exists())
}

/// Settings back to how a new install starts. The current ones are put aside
/// first, for UNDO RESET.
pub fn reset_settings() {
    if !reset_armed() {
        *RESET_ARMED.lock().unwrap() = Some(std::time::Instant::now());
        return;
    }
    *RESET_ARMED.lock().unwrap() = None;
    let (Some(sp), Some(bp)) = (crate::settings::path(), before_reset()) else { return };
    crate::settings::get_normal().save();
    if std::fs::copy(&sp, &bp).is_err() {
        note("Couldn't keep a copy of your settings, so nothing was reset".into());
        return;
    }
    crate::settings::Settings::default().save();
    crate::settings::reload_all();
    crate::log("reset: settings back to defaults");
    done(3);
}

/// Puts back the settings from before the last reset.
pub fn undo_reset() {
    let (Some(sp), Some(bp)) = (crate::settings::path(), before_reset()) else { return };
    let Ok(body) = std::fs::read_to_string(&bp) else { return };
    if std::fs::write(&sp, body).is_ok() {
        let _ = std::fs::remove_file(&bp);
        crate::settings::reload_all();
        crate::log("reset: undone");
        done(4);
    }
}
