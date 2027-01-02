// What a game is set to, read from its own settings files: the upscaler and
// its mode (DLSS Quality, FSR Balanced...), the frame limit, V-Sync, window
// mode, resolution, HDR, low latency, ray tracing and overall quality. The
// same as opening the files in Notepad.
//
// Read only: files are opened for reading and shared, so the game can still
// save while FrameLens looks, and nothing is ever written to them. Files that
// live only in OneDrive's cloud are skipped, so reading never downloads one.
// The game itself is never opened.
//
// How the upscaler mode is named, most sure first:
//  - recipes: built in (Silent Hill f, Gears of War: E-Day, Oblivion
//    Remastered, The Witcher 3, Capcom's RE Engine games, Remedy's games)
//    and any in recipes.txt beside FrameLens's exe
//  - words the game writes ("UpscaleQuality=Quality", "DLSS_Balanced")
//  - the upscaler's own scale (0.667 is Quality) or render size against output
// A bare number with no recipe is never named: the same number means
// different modes in different games.
//
// Optionally (App settings, off unless switched on) a settings log notes what
// was found beside what the frames showed, in FrameLens's own folder, so a
// recipe can be written for a game that isn't recognised. Lines naming a
// user, account or install are never written there.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default)]
pub struct UpMode {
    /// "DLSS", "FSR", "XeSS", "TSR", "OFF" (no upscaler), or "" (not found).
    pub up: String,
    /// "Q", "B", "P", "UP", "UQ", "DLAA", "NAA", "AUTO", or None when the
    /// file doesn't say in a way FrameLens can trust.
    pub mode: Option<String>,
    /// The share of width and height rendered (0.667), when known.
    pub scale: Option<f64>,
    pub dynamic: bool,
    /// "Off", "On", "On + Boost" (from the settings file).
    pub reflex: Option<&'static str>,
    /// AMD's and Intel's low latency: "Anti-Lag 2", "XeLL" when on.
    pub other_latency: Vec<&'static str>,
    pub rr: Option<bool>,
    /// The DLSS model the game names ("Transformer").
    pub model: Option<String>,
    /// The size the picture is shown at, when the file says.
    pub out: Option<(u32, u32)>,
    /// The game's own frame limit: Some(None) no limit, Some(Some(60)).
    pub limit: Option<Option<f64>>,
    pub vsync: Option<bool>,
    /// "Exclusive fullscreen", "Borderless", "Windowed".
    pub window: Option<&'static str>,
    pub hdr: Option<bool>,
    pub rt: Option<bool>,
    pub pt: Option<bool>,
    /// Overall quality: "Low", "Medium", "High", "Epic", "Cinematic", "Mixed".
    pub quality: Option<String>,
    /// The PC the file was saved on, when it says (F1 25: the processor's
    /// name and the graphics card's device id): a file from older hardware
    /// isn't trusted.
    pub hw: Option<(String, u32)>,
    pub file: String,
    pub saved: u64,
    /// Where the mode came from, for the settings log: "recipe", "words", "scale".
    pub how: &'static str,
}

impl UpMode {
    /// For History: the game's overall quality ("Epic"), or None.
    pub fn session_text(&self) -> Option<String> {
        self.quality.clone().filter(|q| q != "Mixed")
    }
    /// For the card: "Quality", "Balanced"...
    pub fn mode_name(&self) -> Option<&'static str> {
        Some(match self.mode.as_deref()? {
            "Q" => "Quality", "B" => "Balanced", "P" => "Performance", "UP" => "Ultra Performance",
            "UQ" => "Ultra Quality", "DLAA" => "DLAA (native)", "NAA" => "Native AA", "AUTO" => "Auto",
            _ => return None,
        })
    }
    /// Low latency as one phrase: "Reflex On + Boost", "Anti-Lag 2".
    pub fn latency(&self) -> Option<String> {
        let mut v: Vec<String> = Vec::new();
        if let Some(r) = self.reflex {
            v.push(format!("Reflex {r}"));
        }
        v.extend(self.other_latency.iter().map(|s| s.to_string()));
        (!v.is_empty()).then(|| v.join(" \u{b7} "))
    }
    fn found_anything(&self) -> bool {
        !self.up.is_empty() || self.limit.is_some() || self.vsync.is_some() || self.window.is_some() || self.quality.is_some()
            || self.reflex.is_some() || !self.other_latency.is_empty()
    }
}

// ---------------------------------------------------------------- reading

#[derive(Clone)]
struct Entry {
    group: String, // file + section (+ the bracketed group a value sits in)
    full: String,  // the whole key, lower case: "altar.dlss.quality"
    key: String,   // its last part, lower case, without an account number
    val: String,
}

/// An account number on the end of a name: "UpscalingQuality_2533274890787817".
fn drop_account(k: &str) -> &str {
    match k.rsplit_once('_') {
        Some((a, b)) if b.len() >= 8 && b.chars().all(|c| c.is_ascii_digit()) => a,
        _ => k,
    }
}

fn short_key(full: &str) -> String {
    drop_account(full.rsplit('.').next().unwrap_or(full)).to_string()
}

fn unq(s: &str) -> String {
    s.trim().trim_end_matches(',').trim().trim_matches('"').trim().to_string()
}

/// Split "a=1,b=(2,3),c=4" at the top level.
fn split_top(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut depth, mut q) = (Vec::new(), String::new(), 0i32, false);
    for ch in s.chars() {
        match ch {
            '"' => q = !q,
            '(' if !q => depth += 1,
            ')' if !q => depth -= 1,
            ',' if !q && depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

fn push(v: &mut Vec<Entry>, group: &str, k: &str, val: &str) {
    let full = unq(k).to_lowercase();
    if full.is_empty() {
        return;
    }
    v.push(Entry { group: group.to_string(), key: short_key(&full), full, val: unq(val) });
}

/// An XML attribute's value: attr(line, "Name") of `Name="x"`.
fn attr<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let pat = format!(" {name}=\"");
    let i = line.find(&pat)? + pat.len();
    let rest = &line[i..];
    Some(&rest[..rest.find('"')?])
}

/// Every attribute in a tag: ` a="1" b="x"` gives (a, 1), (b, x).
fn attrs(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(eq) = rest.find("=\"") {
        let name: String = rest[..eq].chars().rev().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<Vec<_>>().into_iter().rev().collect();
        let after = &rest[eq + 2..];
        let Some(end) = after.find('"') else { break };
        if !name.is_empty() {
            out.push((name, after[..end].to_string()));
        }
        rest = &after[end + 1..];
    }
    out
}

fn parse(file: &str, text: &str, v: &mut Vec<Entry>) {
    let mut section = String::new();
    // "Name value" lines in { } sections (Asobo's ENGINESETTINGS):
    //   {Video
    //       DLSSMode DLAA
    //   }
    let braces_style = text.lines().any(|l| {
        let t = l.trim();
        t.starts_with('{') && t[1..].chars().next().map_or(false, |c| c.is_ascii_alphabetic())
    });
    let mut braces: Vec<String> = Vec::new();
    let mut pending_name: Option<String> = None; // JSON "name" waiting for its "value"
    // sections never read at all: the monitor's and graphics card's details,
    // age checks, accounts and tokens, DLC, telemetry, controls, accessibility
    const NEVER_SECTIONS: [&str; 13] = ["render/display", "render/adapter", "agegate", "galaxy", "dlc", "marketing", "input",
                                        "accessibility", "pccontrol", "pccamera", "appspecial", "contentmanager", "startupflow"];
    const NEVER_KEYS: [&str; 8] = ["token", "telemetry", "consent", "targetdisplay", "crashreport", "serialnumber", "displayname",
                                   "deviceinstancename"];
    let mut skip_section = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with("//") {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line.to_string();
            let sl = line.trim_matches(|c| c == '[' || c == ']').to_lowercase();
            skip_section = NEVER_SECTIONS.iter().any(|n| sl == *n || sl.starts_with(&format!("{n}/")));
            continue;
        }
        if skip_section {
            continue;
        }
        if let Some((k, _)) = line.split_once('=') {
            let kl = k.trim().to_lowercase();
            if NEVER_KEYS.iter().any(|n| kl.contains(n)) || kl.starts_with("age_") {
                continue;
            }
        }
        let group = format!("{file}{section}");
        if braces_style {
            if let Some(n) = line.strip_prefix('{') {
                braces.push(n.trim().to_string());
                continue;
            }
            if line == "}" {
                braces.pop();
                continue;
            }
            if !line.contains('=') {
                let (k, val) = line.split_once(char::is_whitespace).map_or((line, ""), |(a, b)| (a, b.trim()));
                let full = if braces.is_empty() { k.to_string() } else { format!("{}.{k}", braces.join(".")) };
                push(v, &group, &full, val);
                continue;
            }
        }
        // XML: <OptionBool Name="_enableVsync" _value="Off"/>
        if line.starts_with('<') {
            if let Some(n) = attr(line, "Name") {
                if let Some(val) = attr(line, "_value").or_else(|| attr(line, "_select")) {
                    push(v, &group, n, val);
                }
                if let Some(t) = attr(line, "Template") {
                    push(v, &group, &format!("{n}.template"), t);
                }
            }
            if let Some(p) = attr(line, "_selectPreset") {
                push(v, &group, "selectpreset", p);
            }
            // a setting as its own tag, its values as attributes (F1 25):
            // <rt_pathtrace enabled="true" />, <antialiasing dlss="true" fsr3="0" />
            if attr(line, "Name").is_none() && !line.starts_with("<?") && !line.starts_with("</") && !line.starts_with("<!") {
                let body = line.trim_start_matches('<');
                let tag: String = body.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                if !tag.is_empty() {
                    for (a, val) in attrs(&body[tag.len()..]) {
                        push(v, &group, &format!("{tag}.{a}"), &val);
                    }
                }
            }
            continue;
        }
        // JSON: "m_iRenderResolutionX": 1707,  or "name": "DLSS" ... "value": "Quality"
        if line.starts_with('"') {
            if let Some((k, val)) = line.split_once("\":") {
                let k = &k[1..];
                match k {
                    "name" => pending_name = Some(unq(val)),
                    "value" => {
                        if let Some(n) = pending_name.take() {
                            push(v, &group, &n, val);
                        }
                    }
                    _ => push(v, &group, k, val),
                }
            }
            continue;
        }
        let Some((k, val)) = line.split_once('=') else { continue };
        let val = val.trim();
        if val.starts_with("((") {
            // a list: (("Settings.Graphics.UpscalingQuality_123", 2),(...))
            let inner = val.strip_prefix('(').unwrap_or(val);
            let inner = inner.strip_suffix(')').unwrap_or(inner);
            for item in split_top(inner) {
                let it = item.trim().trim_start_matches('(').trim_end_matches(')');
                if let Some((a, b)) = it.split_once(',') {
                    push(v, &group, a, b);
                }
            }
        } else if val.starts_with('(') && val.contains('=') {
            // a bracketed group, as deep as it goes:
            // CurrentSettings=(Method=DLSS,QualityMode=Quality)
            // Settings=(Display=(UpscalingMethod=(StoredValue=DLSS_Quality,...)))
            let sub = format!("{group}/{}", k.trim());
            flatten(v, &sub, k.trim(), val, 0);
        } else {
            push(v, &group, k, val);
        }
    }
}

/// One bracket's contents, without its own outer brackets.
fn unwrap_brackets(s: &str) -> &str {
    let s = s.trim();
    let s = s.strip_prefix('(').unwrap_or(s);
    s.strip_suffix(')').unwrap_or(s)
}

/// A bracketed group's settings, at any depth, under dotted names. A setting
/// that keeps its choice as StoredValue (or Value) beside its options gets
/// that choice as its own value. Lists of options ("((Story, ...),(...))")
/// aren't settings, so they're kept whole and never looked into.
fn flatten(v: &mut Vec<Entry>, group: &str, prefix: &str, val: &str, depth: usize) {
    for item in split_top(unwrap_brackets(val)) {
        let Some((a, b)) = item.split_once('=') else { continue };
        let a = a.trim();
        if a.is_empty() || !a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let key = format!("{prefix}.{a}");
        let b = b.trim();
        if b.starts_with('(') && !b.starts_with("((") && b.contains('=') && depth < 8 {
            flatten(v, group, &key, b, depth + 1);
            let kids = split_top(unwrap_brackets(b));
            let chosen = kids.iter().find_map(|c| c.trim().strip_prefix("StoredValue=").map(|s| s.to_string()))
                .or_else(|| kids.iter().find_map(|c| c.trim().strip_prefix("Value=").map(|s| s.to_string())));
            if let Some(c) = chosen {
                push(v, group, &key, &c);
            }
        } else {
            push(v, group, &key, b);
        }
    }
}

/// Only a cloud copy: reading it would make OneDrive download it.
fn cloud_only(p: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if let Ok(m) = fs::symlink_metadata(p) {
            let a = m.file_attributes();
            return a & (0x0040_0000 | 0x0004_0000 | 0x0000_1000) != 0; // recall on access / on open, offline
        }
    }
    let _ = p;
    false
}

// ---------------------------------------------------------------- Unity games
//
// Unity games keep their settings in the Windows registry, under
// HKEY_CURRENT_USER\Software\<maker>\<game>. The maker and game come from
// the app.info file beside the game, so no searching is needed. Only that one
// key is read, never written.

/// The name the game page shows for settings read from the registry.
pub const REG_NAME: &str = "Windows registry";
const REG_ROOT: &str = "HKCU\\Software\\";

fn is_reg(p: &Path) -> bool {
    p.to_string_lossy().starts_with(REG_ROOT)
}

#[cfg(windows)]
fn wz(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[cfg(windows)]
/// Open a key under HKEY_CURRENT_USER to read; closed by the caller.
fn reg_open(sub: &str) -> Option<windows_sys::Win32::System::Registry::HKEY> {
    use windows_sys::Win32::System::Registry::*;
    let mut k: HKEY = std::ptr::null_mut();
    let ok = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wz(sub).as_ptr(), 0, KEY_READ, &mut k) } == 0;
    if ok && !k.is_null() { Some(k) } else { None }
}

/// Values that could name a person or hold a save: never read.
#[cfg_attr(not(windows), allow(dead_code))]
fn reg_skip(name: &str) -> bool {
    let l = name.to_lowercase();
    ["name", "save", "slot", "account", "user", "player", "profile", "email", "token", "steam", "progress", "unity.", "achiev", "stat"]
        .iter().any(|w| l.contains(w)) || l.ends_with("id")
}

/// Unity adds "_h" and a number to each name: "VSync_h2063221" is "VSync".
#[cfg_attr(not(windows), allow(dead_code))]
fn unity_name(n: &str) -> String {
    let base = match n.rsplit_once("_h") {
        Some((a, b)) if !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()) => a,
        _ => n,
    };
    base.chars().filter(|c| !c.is_whitespace() && *c != '=').collect()
}

#[cfg(windows)]
/// The key's settings as ini lines, for the same rules as settings files.
fn reg_text(p: &Path) -> Option<String> {
    use windows_sys::Win32::System::Registry::*;
    let sub = p.to_string_lossy().strip_prefix("HKCU\\")?.to_string();
    let k = reg_open(&sub)?;
    let mut out = String::from("[Registry]\n");
    unsafe {
        for i in 0..800u32 {
            let mut name = [0u16; 512];
            let mut nlen = name.len() as u32;
            let mut data = [0u8; 4096];
            let mut dlen = data.len() as u32;
            let mut ty = 0u32;
            let r = RegEnumValueW(k, i, name.as_mut_ptr(), &mut nlen, std::ptr::null(), &mut ty, data.as_mut_ptr(), &mut dlen);
            if r == 259 {
                break; // no more values
            }
            if r != 0 {
                continue; // too long: not a setting
            }
            let n = String::from_utf16_lossy(&name[..(nlen as usize).min(name.len())]);
            if reg_skip(&n) {
                continue;
            }
            let d = &data[..(dlen as usize).min(data.len())];
            let val = match ty {
                REG_DWORD if d.len() >= 4 => (i32::from_le_bytes([d[0], d[1], d[2], d[3]])).to_string(),
                REG_QWORD if d.len() >= 8 => {
                    // Unity keeps decimals as 8-byte numbers
                    let f = f64::from_le_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]]);
                    if f.is_finite() && f.abs() < 1e7 { format!("{f}") } else { continue }
                }
                REG_BINARY | REG_SZ => {
                    let end = d.iter().position(|b| *b == 0).unwrap_or(d.len());
                    let s = String::from_utf8_lossy(&d[..end]).to_string();
                    if s.len() > 120 || s.chars().any(|c| c.is_control()) { continue }
                    s
                }
                _ => continue,
            };
            let key = unity_name(&n);
            if key.is_empty() {
                continue;
            }
            out.push_str(&format!("{key}={val}\n"));
        }
        RegCloseKey(k);
    }
    Some(out)
}

#[cfg(windows)]
/// When the key last changed, as seconds (like a file's saved time).
fn reg_stamp(p: &Path) -> u64 {
    use windows_sys::Win32::System::Registry::*;
    let Some(sub) = p.to_string_lossy().strip_prefix("HKCU\\").map(|s| s.to_string()) else { return 0 };
    let Some(k) = reg_open(&sub) else { return 0 };
    let mut ft = windows_sys::Win32::Foundation::FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let ok = unsafe {
        RegQueryInfoKeyW(k, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(),
                         std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), &mut ft)
    } == 0;
    unsafe { RegCloseKey(k) };
    if !ok {
        return 0;
    }
    let t = ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
    (t / 10_000_000).saturating_sub(11_644_473_600)
}

#[cfg(windows)]
/// A Unity game's registry key, from the app.info file beside it.
fn unity_key(dirs: &[PathBuf]) -> Option<PathBuf> {
    for d in dirs {
        let Ok(rd) = fs::read_dir(d) else { continue };
        for e in rd.flatten().take(300) {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !(n.len() > 5 && n.ends_with("_data")) {
                continue;
            }
            let Ok(t) = fs::read_to_string(e.path().join("app.info")) else { continue };
            let mut l = t.lines().map(|s| s.trim()).filter(|s| !s.is_empty());
            let (Some(maker), Some(game)) = (l.next(), l.next()) else { continue };
            if [maker, game].iter().any(|s| s.contains('\\') || s.contains('/') || s.len() > 100) {
                continue;
            }
            let sub = format!("Software\\{maker}\\{game}");
            if let Some(k) = reg_open(&sub) {
                unsafe { windows_sys::Win32::System::Registry::RegCloseKey(k) };
                return Some(PathBuf::from(format!("HKCU\\{sub}")));
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn reg_text(_: &Path) -> Option<String> { None }
#[cfg(not(windows))]
fn reg_stamp(_: &Path) -> u64 { 0 }
#[cfg(not(windows))]
fn unity_key(_: &[PathBuf]) -> Option<PathBuf> { None }

fn read_text(p: &Path) -> Option<String> {
    if is_reg(p) {
        return reg_text(p);
    }
    if cloud_only(p) {
        return None;
    }
    let meta = fs::metadata(p).ok()?;
    if meta.len() > 2_000_000 {
        return None;
    }
    let b = fs::read(p).ok()?;
    if p.file_name().map_or(false, |n| n.to_string_lossy().eq_ignore_ascii_case("save_settings.sav")) {
        return Some(altar_pairs(&b));
    }
    if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE {
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return Some(String::from_utf16_lossy(&u));
    }
    Some(String::from_utf8_lossy(&b).into_owned())
}

/// Oblivion Remastered's Save_Settings.sav: its menu settings are kept as
/// plain text pairs (a name, then its value, each as a length and the text).
/// Only the graphics names on this list are taken; everything else in the
/// file (controls, audio, subtitles, difficulty) is passed over unread.
const ALTAR_KEYS: [&str; 13] = [
    "Altar.UpscalingMethod", "Altar.DLSS.Quality", "Altar.DLSS.FG.Enabled", "Altar.FSR3.Quality", "Altar.FSR3.FI.Enabled",
    "Altar.XeSS.Quality", "Altar.Reflex.Mode", "Altar.GraphicsOptions.EnableHardwareRaytracing",
    "Altar.GraphicsOptions.HardwareRaytracingMode", "Altar.GraphicsOptions.VSync", "Altar.GraphicsOptions.FrameRateLimit",
    "Altar.GraphicsOptions.WindowMode", "Altar.GraphicsOptions.ScreenPercentage",
];

fn altar_pairs(b: &[u8]) -> String {
    // the text pieces in order: a 4 byte length (with its ending zero), then the text
    let mut strs: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i + 4 < b.len() {
        let n = i32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        if (1..200).contains(&n) {
            let n = n as usize;
            if i + 4 + n <= b.len() && b[i + 4 + n - 1] == 0 {
                let t = &b[i + 4..i + 4 + n - 1];
                if t.iter().all(|c| (32..127).contains(c)) {
                    strs.push(String::from_utf8_lossy(t).into_owned());
                    i += 4 + n;
                    continue;
                }
            }
        }
        i += 1;
    }
    let mut out = String::from("[SaveSettings]\n");
    for w in strs.windows(2) {
        if ALTAR_KEYS.contains(&w[0].as_str()) && !w[1].starts_with("Altar.") && w[1].len() <= 16 {
            out.push_str(&format!("{}={}\n", w[0], w[1]));
        }
    }
    out
}

// ---------------------------------------------------------------- naming

fn num(s: &str) -> Option<f64> {
    s.trim().trim_end_matches('%').trim().parse::<f64>().ok()
}
/// On or off, from "True", "1", "Enabled", "UI-Settings-Video-QualitySetting-Off"...
fn truthy(s: &str) -> Option<bool> {
    let last = s.rsplit(|c: char| c == '-' || c == '_' || c == ' ').next().unwrap_or(s);
    for t in [s, last] {
        match norm(t).as_str() {
            "true" | "1" | "on" | "enabled" | "yes" => return Some(true),
            "false" | "0" | "off" | "none" | "disabled" | "no" => return Some(false),
            _ => {}
        }
    }
    None
}
fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// The upscaler a value names.
fn up_word(v: &str) -> Option<&'static str> {
    let n = norm(v);
    if n.contains("dlss") { Some("DLSS") } else if n.contains("fsr") || n.contains("fidelityfx") { Some("FSR") }
    else if n.contains("xess") { Some("XeSS") } else if n.contains("tsr") { Some("TSR") }
    else if ["none", "off", "native", "disabled", "taa", "unuse"].contains(&n.as_str()) { Some("OFF") } else { None }
}

/// A mode a value names in words.
fn mode_word(v: &str, up: &str) -> Option<String> {
    let n = norm(v);
    let native = if up == "DLSS" { "DLAA" } else { "NAA" };
    Some(match n.as_str() {
        "quality" | "dlssquality" | "fsrquality" => "Q",
        "balanced" | "dlssbalanced" | "fsrbalanced" => "B",
        "performance" | "dlssperformance" | "fsrperformance" => "P",
        "ultraperformance" | "dlssultraperformance" => "UP",
        "ultraquality" => "UQ",
        "dlaa" | "nativeaa" | "native" | "nativeantialiasing" | "aa" => native,
        "auto" => "AUTO",
        _ => return None,
    }.to_string())
}

/// The mode in a value that names both: "DLSS_Balanced", "FSR Quality".
fn mode_in(v: &str, up: &str) -> Option<String> {
    let parts: Vec<&str> = v.split(|c: char| !c.is_ascii_alphanumeric()).filter(|p| !p.is_empty()).collect();
    for i in 1..parts.len() {
        if let Some(m) = mode_word(&parts[i..].concat(), up) {
            return Some(m);
        }
    }
    None
}

/// A scale that matches a standard mode closely.
fn mode_of_scale(s: f64, up: &str) -> Option<String> {
    let near = |x: f64| (s - x).abs() < 0.012;
    Some(if near(0.667) { "Q" } else if near(0.58) { "B" } else if near(0.5) { "P" } else if near(0.333) { "UP" }
         else if near(0.77) { "UQ" } else if near(1.0) { if up == "DLSS" { "DLAA" } else { "NAA" } } else { return None }.to_string())
}

fn scale_val(v: &str) -> Option<f64> {
    let x = num(v)?;
    let x = if x > 1.5 { x / 100.0 } else { x };
    (0.2..=1.0001).contains(&x).then_some(x)
}

/// A frame limit's value: None for "no limit" (0, negative, or 500 and up).
fn limit_val(v: &str) -> Option<Option<f64>> {
    let x = num(v)?;
    Some(if x <= 0.0 || x >= 500.0 { None } else { Some(x) })
}

const QUALITY: [&str; 5] = ["Low", "Medium", "High", "Epic", "Cinematic"];

/// Frame limit, V-Sync, window mode, resolution, HDR, latency, ray tracing
/// and quality: the lines every Unreal game has, and others' words.
fn extras(e: &[Entry], m: &mut UpMode) {
    let any = |k: &str| e.iter().find(|x| x.key == k);
    // the size it's shown at
    if let (Some(x), Some(y)) = (any("resolutionsizex"), any("resolutionsizey")) {
        if let (Some(x), Some(y)) = (num(&x.val), num(&y.val)) {
            if x > 0.0 && y > 0.0 {
                m.out = Some((x as u32, y as u32));
            }
        }
    }
    // Unity's own names (from the registry)
    if m.out.is_none() {
        if let (Some(x), Some(y)) = (any("screenmanagerresolutionwidth"), any("screenmanagerresolutionheight")) {
            if let (Some(x), Some(y)) = (num(&x.val), num(&y.val)) {
                if x > 0.0 && y > 0.0 {
                    m.out = Some((x as u32, y as u32));
                }
            }
        }
    }
    if m.out.is_none() {
        if let Some((a, b)) = any("resolution").and_then(|r| r.val.split_once('x')) {
            if let (Some(x), Some(y)) = (num(a), num(b)) {
                m.out = Some((x as u32, y as u32));
            }
        }
    }
    m.dynamic = ["buserdynresenabled", "busedynamicresolution", "dynamicresolutionscaling"]
        .iter().any(|k| any(k).and_then(|x| truthy(&x.val)) == Some(true));
    // the frame limit: a game's own line wins over Unreal's; one with an on/off
    // switch counts only when it's on. Targets (for dynamic resolution or
    // frame generation) aren't limits.
    let mut unreal_limit = None;
    let mut own_limit = None;
    for x in e {
        let k = &x.key;
        if ["target", "minimized", "menu", "battery", "background", "onoff", "uncapped"].iter().any(|w| k.contains(w)) {
            continue;
        }
        if k == "frameratelimit" {
            unreal_limit = limit_val(&x.val);
        } else if k == "frameratelimiter" {
            let unlocked = e.iter().find(|s| s.key == "unlockedframerate").and_then(|s| truthy(&s.val)) == Some(true);
            own_limit = if unlocked { Some(None) } else { limit_val(&x.val) };
        } else if k == "m_maxframerate" || k == "maxfps" || k == "framelimit" || k == "maximumfps_value" || k == "maxframerate" {
            let switch = e.iter().find(|s| s.key == format!("{}_onoff", k.trim_end_matches("_value")));
            own_limit = match switch.map(|s| truthy(&s.val)) {
                Some(Some(false)) => Some(None),
                _ => limit_val(&x.val),
            };
        }
    }
    m.limit = own_limit.or(unreal_limit);
    // V-Sync: a game's own line wins over Unreal's
    let own_vsync = e.iter().find(|x| matches!(x.key.as_str(), "vsync" | "_enablevsync" | "m_evsync" | "benablevsync"))
        .and_then(|x| truthy(&x.val).or_else(|| num(&x.val).map(|n| n > 0.0)));
    m.vsync = own_vsync.or_else(|| any("busevsync").and_then(|x| truthy(&x.val)));
    // window mode: Unreal's own numbers, or words
    m.window = any("fullscreenmode").and_then(|x| num(&x.val)).and_then(|n| match n as i32 {
        0 => Some("Exclusive fullscreen"), 1 => Some("Borderless"), 2 => Some("Windowed"), _ => None,
    });
    // Unity: 0 exclusive, 1 borderless, 2 maximised window, 3 windowed
    if m.window.is_none() {
        m.window = any("screenmanagerfullscreenmode").and_then(|x| num(&x.val)).and_then(|n| match n as i32 {
            0 => Some("Exclusive fullscreen"), 1 => Some("Borderless"), 2 | 3 => Some("Windowed"), _ => None,
        });
    }
    if let Some(w) = any("windowmode") {
        let n = norm(&w.val);
        m.window = if n.contains("borderless") { Some("Borderless") } else if n.contains("fullscreen") { Some("Exclusive fullscreen") }
                   else if n.contains("window") { Some("Windowed") } else { m.window };
    }
    // HDR: on if any line says so; off only when none does
    let hdr_lines: Vec<Option<bool>> = e.iter().filter(|x| {
        let k = &x.key;
        k == "busehdrdisplayoutput" || k == "bhdroutputenabled" || k == "hdrmodes" || k == "bhdrenabled"
    }).map(|x| if x.key == "hdrmodes" { Some(!matches!(norm(&x.val).as_str(), "none" | "off" | "")) } else { truthy(&x.val) }).collect();
    if hdr_lines.iter().any(|h| *h == Some(true)) {
        m.hdr = Some(true);
    } else if hdr_lines.iter().any(|h| *h == Some(false)) {
        m.hdr = Some(false);
    }
    // low latency
    for x in e {
        let (k, n) = (&x.key, norm(&x.val));
        let reflex_line = k.contains("reflex") || (k.contains("latency") && n.contains("reflex"));
        if reflex_line {
            let r = if n.contains("boost") { Some("On + Boost") }
                    else if matches!(n.as_str(), "on" | "true" | "enabled") || n.contains("lowlatency") { Some("On") }
                    else if matches!(n.as_str(), "off" | "false" | "none" | "disabled") { Some("Off") } else { None };
            if r.is_some() {
                m.reflex = r;
            }
        }
        if k.contains("antilag") && truthy(&x.val) == Some(true) && !m.other_latency.contains(&"Anti-Lag 2") {
            m.other_latency.push("Anti-Lag 2");
        }
        if (k.contains("xell") || k == "xelowlatency") && !k.contains("framecap") && truthy(&x.val) == Some(true) && !m.other_latency.contains(&"XeLL") {
            m.other_latency.push("XeLL");
        }
    }
    // Ray Reconstruction, DLSS model
    if let Some(x) = e.iter().find(|x| x.key.contains("rayreconstruction") || x.key == "dlss_d" || x.key == "m_dlssrr") {
        m.rr = truthy(&x.val);
    }
    if let Some(x) = e.iter().find(|x| x.key.contains("backendpreset")) {
        if !x.val.is_empty() {
            m.model = Some(x.val.clone());
        }
    }
    // ray tracing and path tracing
    let mut rt = None;
    let mut pt = None;
    for x in e {
        let k = &x.key;
        if k.contains("photomode") || k.contains("denois") {
            continue;
        }
        let on = truthy(&x.val).or_else(|| num(&x.val).map(|n| n > 0.0));
        // "full ray tracing" is path tracing under another name (Black Myth: Wukong)
        if k.contains("pathtrac") || k == "m_eptquality" || k.contains("fullraytrac") {
            pt = pt.or(Some(false));
            if on == Some(true) {
                pt = Some(true);
            }
        } else if ((k.contains("raytrac") || k.starts_with("m_ert")) && !x.full.starts_with("sg.")) || x.full == "r.raytracing.enableingame" {
            rt = rt.or(Some(false));
            if on == Some(true) {
                rt = Some(true);
            }
        }
    }
    // a main switch decides (Cyberpunk keeps "RayTracing" apart from its
    // reflections, shadows, lighting and path tracing, which stay saved as on
    // when the main switch is turned off)
    let master = e.iter().find(|x| matches!(x.key.as_str(), "raytracing" | "enableraytracing" | "raytracingenabled" | "raytracingenable")
                                   || x.full == "r.raytracing.enableingame")
        .and_then(|x| truthy(&x.val).or_else(|| num(&x.val).map(|n| n > 0.0)));
    match master {
        // (path tracing keeps its own switch: Cyberpunk saves the main ray
        // tracing switch as off while path tracing is on)
        Some(false) => rt = Some(false),
        Some(true) => rt = Some(true),
        None => {}
    }
    m.rt = rt;
    m.pt = pt;
    // quality: Unreal's sg lines all at one level (post processing and
    // resolution are often set apart, so they're left out)
    let sg: Vec<i32> = e.iter().filter(|x| x.full.starts_with("sg.") && x.key != "resolutionquality" && x.key != "postprocessquality")
        .filter_map(|x| num(&x.val)).map(|n| n as i32).collect();
    if sg.len() >= 4 {
        m.quality = if sg.iter().all(|v| *v == sg[0]) { QUALITY.get(sg[0].clamp(0, 4) as usize).map(|q| q.to_string()) } else { Some("Mixed".into()) };
    }
    // a template naming the preset (Crimson Desert: ".../Cinematic.engineoptiongraphics")
    if let Some(t) = e.iter().find(|x| x.full.ends_with(".template") && x.full.contains("graphics")) {
        let name = t.val.rsplit("::").next().unwrap_or("").split('.').next().unwrap_or("");
        if let Some(q) = QUALITY.iter().find(|q| q.eq_ignore_ascii_case(name)) {
            m.quality = Some(q.to_string());
        }
    }
}

// ---------------------------------------------------------------- recipes.txt

/// A recipe from recipes.txt beside FrameLens's exe:
///   [Silent Hill f]
///   match = shf, silenthill
///   upscaler = AASuperSampling
///   mode = DLSSQuality: 0=P 1=B 2=Q
/// (`upscaler = UpscalingMethod: 1=DLSS 2=FSR` for one saved as a number.)
#[derive(Clone, Default)]
struct Recipe {
    matches: Vec<String>,
    up_key: String,
    up_map: Vec<(String, String)>,
    mode_key: String,
    mode_map: Vec<(String, String)>,
}

fn user_recipes() -> Vec<Recipe> {
    let Some(p) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("recipes.txt"))) else { return Vec::new() };
    let Ok(t) = fs::read_to_string(p) else { return Vec::new() };
    let mut out: Vec<Recipe> = Vec::new();
    let map = |s: &str| -> Vec<(String, String)> {
        s.split_whitespace().filter_map(|kv| kv.split_once('=')).map(|(a, b)| (a.to_lowercase(), b.to_string())).collect()
    };
    for line in t.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if l.starts_with('[') {
            out.push(Recipe::default());
            continue;
        }
        let Some(r) = out.last_mut() else { continue };
        let Some((k, v)) = l.split_once('=') else { continue };
        let (k, v) = (k.trim().to_lowercase(), v.trim());
        let (key, rest) = v.split_once(':').map_or((v, ""), |(a, b)| (a.trim(), b.trim()));
        match k.as_str() {
            "match" => r.matches = v.split(',').map(norm).filter(|m| !m.is_empty()).collect(),
            "upscaler" => { r.up_key = key.to_lowercase(); r.up_map = map(rest); }
            "mode" => { r.mode_key = key.to_lowercase(); r.mode_map = map(rest); }
            _ => {}
        }
    }
    out.retain(|r| !r.matches.is_empty() && !r.up_key.is_empty());
    out
}

fn apply_recipe(r: &Recipe, e: &[Entry], m: &mut UpMode) -> bool {
    let find = |k: &str| e.iter().find(|x| x.key == k || x.full == k);
    let Some(u) = find(&r.up_key) else { return false };
    let up = r.up_map.iter().find(|(a, _)| *a == u.val.to_lowercase()).map(|(_, b)| up_word(b).unwrap_or("").to_string())
        .or_else(|| up_word(&u.val).map(|s| s.to_string()));
    let Some(up) = up.filter(|u| !u.is_empty()) else { return false };
    m.up = up;
    if let Some(q) = find(&r.mode_key) {
        m.mode = r.mode_map.iter().find(|(a, _)| *a == q.val.to_lowercase()).map(|(_, b)| b.to_uppercase())
            .or_else(|| mode_word(&q.val, &m.up));
    }
    m.how = "recipe";
    true
}

// ---------------------------------------------------------------- interpreting

/// Capcom's RE Engine settings (Onimusha, Dragon's Dogma 2, Resident Evil
/// Village and Requiem): each game names the same things its own way, so the
/// lines are looked for by name, the game's own section first.
fn re_engine(e: &[Entry], m: &mut UpMode) {
    let own = |x: &&Entry| !x.group.to_lowercase().ends_with("[renderconfig]");
    let get = |keys: &[&str]| -> Option<&Entry> {
        keys.iter().find_map(|k| e.iter().filter(own).find(|x| x.key == *k))
            .or_else(|| keys.iter().find_map(|k| e.iter().find(|x| x.key == *k)))
    };
    let on = |v: &str| truthy(v).or_else(|| num(v).map(|n| n > 0.0));
    // NVIDIA's internal names for the modes, as the menu shows them
    let mode_of = |v: &str, up: &str| -> Option<String> {
        let n = norm(v);
        let n = match n.as_str() { "maxquality" => "quality", "maxperformance" => "performance", "ultraperformance" | "ultraperf" => "ultraperformance", o => o };
        mode_word(n, up)
    };
    // the upscaler: named (UpscaleTypeOption, UpscalingAlgorithm), or
    // Village's single line holding only FSR 1's mode
    if let Some(u) = get(&["upscaletypeoption", "upscalingalgorithm", "upscalealgorithm"]) {
        m.up = up_word(&u.val).unwrap_or("").to_string();
        if !m.up.is_empty() && m.up != "OFF" {
            // one mode line per upscaler (Requiem): the one for the upscaler in use
            let own_line = e.iter().find(|x| {
                let k = &x.key;
                k.starts_with("upscalingquality") && k.len() > "upscalingquality".len() && norm(k).contains(&norm(&m.up))
            });
            let line = own_line.or_else(|| get(&["upscalemodeoption", "upscalingquality"]));
            m.mode = line.and_then(|l| mode_of(&l.val, &m.up));
        }
    } else if let Some(u) = e.iter().find(|x| x.key == "upscale" && x.group.to_lowercase().ends_with("[apprenderconfig]")) {
        if truthy(&u.val) == Some(false) {
            m.up = "OFF".into();
        } else if let Some(md) = mode_of(&u.val, "FSR") {
            m.up = "FSR".into();
            m.mode = Some(md);
        }
    }
    // ray tracing and path tracing
    m.rt = None;
    m.pt = None;
    if let Some(r) = get(&["raytracingsetting"]) {
        let n = norm(&r.val);
        if n.starts_with("pathtracing") {
            m.pt = Some(true);
            m.rt = Some(true);
        } else {
            m.pt = Some(false);
            m.rt = Some(!matches!(n.as_str(), "off" | "none" | "disable" | "disabled" | "false" | "0" | ""));
        }
    } else if let Some(r) = get(&["raytracingenable", "raytracing"]).filter(|x| own(x)) {
        m.rt = on(&r.val);
    } else if let Some(r) = get(&["raytracequality"]).filter(|x| own(x)) {
        m.rt = Some(!matches!(norm(&r.val).as_str(), "none" | "off" | "disable" | "disabled" | ""));
    }
    // V-Sync, window, frame cap
    if let Some(v) = get(&["vsync"]) {
        m.vsync = on(&v.val);
    }
    if let Some(w) = get(&["windowmode"]) {
        let n = norm(&w.val);
        m.window = if n.contains("borderless") { Some("Borderless") } else if n.contains("fullscreen") { Some("Exclusive fullscreen") }
                   else if n.contains("window") { Some("Windowed") } else { m.window };
    }
    let unlimited = get(&["framerateunlimited"]).and_then(|x| truthy(&x.val)) == Some(true);
    m.limit = if unlimited {
        Some(None)
    } else if let Some(f) = get(&["fps", "framerate"]) {
        let digits: String = f.val.chars().filter(|c| c.is_ascii_digit()).collect();
        match digits.parse::<f64>().ok().filter(|v| *v > 0.0) {
            Some(v) => Some(Some(v)),
            None => Some(None),
        }
    } else {
        get(&["maxfps"]).and_then(|x| num(&x.val)).map(|v| (v > 0.0).then_some(v))
    };
    // low latency: Reflex's own line, or [Graphics/Reflex] LatencyMode
    if let Some(r) = get(&["dlss_reflexlowlatency", "dlss_reflex"])
        .or_else(|| e.iter().find(|x| x.key == "latencymode" && x.group.to_lowercase().ends_with("[graphics/reflex]")))
    {
        let n = norm(&r.val);
        m.reflex = if n.contains("boost") { Some("On + Boost") } else { truthy(&r.val).map(|o| if o { "On" } else { "Off" }) };
    }
    // the size it's shown at: "3440x1440" or "(3440,1440)"
    if m.out.is_none() {
        if let Some(r) = get(&["resolution", "normalwindowresolution"]) {
            let p: Vec<f64> = r.val.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|t| t.parse().ok()).collect();
            if p.len() >= 2 && p[0] > 0.0 && p[1] > 0.0 {
                m.out = Some((p[0] as u32, p[1] as u32));
            }
        }
    }
    if let Some(h) = get(&["hdrmode"]) {
        m.hdr = truthy(&h.val);
    }
}

fn interpret(e: &[Entry], who: &str) -> Option<UpMode> {
    let any = |k: &str| e.iter().find(|x| x.key == k);
    let full = |k: &str| e.iter().find(|x| x.full == k);
    let mut m = UpMode::default();
    extras(e, &mut m);

    // ---- recipes from recipes.txt
    if !who.trim().is_empty() {
        for r in user_recipes() {
            if r.matches.iter().any(|t| who.contains(t.as_str())) && apply_recipe(&r, e, &mut m) {
                return Some(m);
            }
        }
    }
    // ---- built-in recipes
    // Silent Hill f: AASuperSampling names the upscaler, DLSSQuality its mode
    if let Some(a) = any("aasupersampling") {
        m.up = up_word(&a.val).unwrap_or("OFF").to_string();
        if m.up == "DLSS" {
            m.mode = any("dlssquality").and_then(|q| num(&q.val)).and_then(|q| match q as i32 {
                0 => Some("P"), 1 => Some("B"), 2 => Some("Q"), _ => None }).map(|s| s.to_string());
        }
        m.how = "recipe";
        return Some(m);
    }
    // Gears of War: E-Day: numbered settings in lists (its own quality list,
    // so Unreal's sg lines, which it doesn't keep up to date, aren't used)
    if let (Some(me), Some(q)) = (any("upscalingmethod"), any("upscalingquality")) {
        if e.iter().any(|x| x.full.starts_with("settings.graphics.")) {
            m.quality = None;
            m.up = if num(&me.val) == Some(1.0) { "DLSS".into() } else { String::new() };
            if m.up == "DLSS" {
                m.mode = num(&q.val).and_then(|q| match q as i32 {
                    0 => Some("UP"), 1 => Some("P"), 2 => Some("B"), 3 => Some("Q"), 4 => Some("DLAA"), _ => None }).map(|s| s.to_string());
            }
            if let Some(r) = any("reflex").and_then(|r| num(&r.val)) {
                m.reflex = match r as i32 { 0 => Some("Off"), 1 => Some("On"), 2 => Some("On + Boost"), _ => None };
            }
            if let Some(v) = e.iter().find(|x| x.full.starts_with("settings.graphics.vsync")) {
                m.vsync = truthy(&v.val);
            }
            if let Some(l) = e.iter().find(|x| x.full.starts_with("settings.graphics.maxfps")) {
                m.limit = limit_val(&l.val);
            }
            m.how = "recipe";
            return Some(m);
        }
    }
    // Oblivion Remastered (Save_Settings.sav, or Engine.ini lines added by
    // hand): NVIDIA's own numbers, published
    if let Some(q) = full("altar.dlss.quality") {
        if let Some(r) = full("altar.reflex.mode").and_then(|r| num(&r.val)) {
            m.reflex = match r as i32 { 0 => Some("Off"), 1 => Some("On"), 3 => Some("On + Boost"), _ => None };
        }
        // Lumen with hardware ray tracing: the menu's on/off (its level isn't named there)
        if let Some(h) = full("altar.graphicsoptions.enablehardwareraytracing").and_then(|x| num(&x.val)) {
            m.rt = Some(h > 0.0);
            m.pt = Some(false);
        }
        if let Some(v) = full("altar.graphicsoptions.vsync").and_then(|x| num(&x.val)) {
            m.vsync = Some(v > 0.0);
        }
        if let Some(l) = full("altar.graphicsoptions.frameratelimit").and_then(|x| num(&x.val)) {
            m.limit = Some((l > 0.0).then_some(l));
        }
        if full("altar.upscalingmethod").and_then(|x| num(&x.val)) == Some(1.0) {
            m.up = "DLSS".into();
            m.mode = num(&q.val).and_then(|q| match q as i32 {
                4 => Some("Q"), 5 => Some("B"), 6 => Some("P"), 7 => Some("UP"), _ => None }).map(|s| s.to_string());
            m.how = "recipe";
            return Some(m);
        }
        // another upscaler: its numbers aren't known yet, so it isn't named
        if full("altar.upscalingmethod").is_some() {
            m.how = "recipe";
            return Some(m);
        }
    }
    // The Witcher 3 (dx12user.settings): numbers checked against the menu
    if let (Some(aa), true) = (any("aamode"), any("dlssgmode").is_some() && any("dlssquality").is_some()) {
        m.up = match num(&aa.val).map(|x| x as i32) { Some(6) => "DLSS", _ => "" }.to_string();
        if m.up == "DLSS" {
            m.mode = any("dlssquality").and_then(|q| num(&q.val)).and_then(|q| match q as i32 {
                1 => Some("Q"), 2 => Some("B"), 3 => Some("P"), 4 => Some("UP"), 5 => Some("DLAA"), _ => None }).map(|s| s.to_string());
        }
        let pt = any("ptenable").and_then(|x| truthy(&x.val));
        let rt = e.iter().find(|x| x.key == "enablert" && x.group.to_lowercase().ends_with("[rendering/rt]")).and_then(|x| truthy(&x.val));
        m.pt = pt;
        m.rt = match (rt, pt) { (_, Some(true)) => Some(true), (r, _) => r };
        m.rr = any("enabledlssrr").and_then(|x| truthy(&x.val));
        if let Some(r) = any("reflexmode").and_then(|x| num(&x.val)) {
            m.reflex = match r as i32 { 0 => Some("Off"), 1 => Some("On"), _ => None };
        }
        if let Some(l) = any("limitfps").and_then(|x| num(&x.val)) {
            m.limit = Some((l > 0.0).then_some(l));
        }
        m.how = "recipe";
        return Some(m);
    }
    // Capcom's RE Engine (config.ini beside the game): the menu's lines sit
    // in the game's own section ([Graphics], [AppOption], [AppRenderConfig],
    // [GameOption]), which wins over [RenderConfig]
    if e.iter().any(|x| { let g = x.group.to_lowercase(); g.starts_with("config.ini[") || g.contains("_config.ini[") })
        && e.iter().any(|x| x.group.to_lowercase().ends_with("[renderconfig]") || x.group.to_lowercase().ends_with("[apprenderconfig]")
                            || x.group.to_lowercase().ends_with("[renderdevicedirectx12]"))
    {
        re_engine(e, &mut m);
        m.how = "recipe";
        return Some(m);
    }
    // Hellraiser: Revival (its own settings section): the upscaler is a
    // number not yet matched to the menu, so only the rendered share is shown
    if e.iter().any(|x| x.group.to_lowercase().contains("infernousersettings")) {
        if let (Some(dw), Some((ox, _))) = (any("desiredscreenwidth").and_then(|x| num(&x.val)), m.out) {
            if dw > 0.0 && ox > 0 && dw < ox as f64 {
                m.scale = Some(dw / ox as f64);
            }
        }
        if let Some(l) = any("framelimit").and_then(|x| num(&x.val)) {
            m.limit = Some((l > 0.0).then_some(l));
        }
        m.how = "recipe";
        return Some(m);
    }
    // Remedy's games (Alan Wake 2, Control Resonant: renderer.ini): the
    // upscaler as a number, and both sizes
    if let Some(a) = any("m_essaamethod") {
        m.up = match num(&a.val).map(|x| x as i32) { Some(2) => "DLSS", Some(3) => "FSR", Some(0) => "OFF", _ => "" }.to_string();
        let sz = |k: &str| any(k).and_then(|x| num(&x.val)).filter(|v| *v > 0.0);
        if let (Some(rx), Some(ox), Some(oy)) = (sz("m_irenderresolutionx"), sz("m_ioutputresolutionx"), sz("m_ioutputresolutiony")) {
            let s = rx / ox;
            m.scale = Some(s);
            m.out = Some((ox as u32, oy as u32));
            m.mode = mode_of_scale(s, &m.up);
        }
        m.how = "recipe";
        return if m.up.is_empty() { None } else { Some(m) };
    }
    // Black Myth: Wukong (Game Science's own list, in GameUserSettings.ini):
    // the upscaler as a number, its slider as Unreal's resolution scale, and
    // Full Ray Tracing (path tracing) as Rtx
    if let Some(s) = any("superresolutionsampling").filter(|_| e.iter().any(|x| x.group.to_lowercase().contains("gsgamesettings"))) {
        m.up = match num(&s.val).map(|x| x as i32) { Some(0) => "FSR", Some(1) => "XeSS", Some(2) => "DLSS", Some(3) => "TSR", _ => "" }.to_string();
        // the slider: the rendered height over the shown height, else Unreal's %
        let h = any("imagequality").and_then(|x| num(&x.val)).filter(|v| *v > 0.0);
        m.scale = match (h, m.out) {
            (Some(h), Some((_, oy))) if oy > 0 => Some((h / oy as f64).clamp(0.2, 1.0)),
            _ => full("sg.resolutionquality").and_then(|x| scale_val(&x.val)),
        };
        m.mode = None; // a slider, not a named mode: shown as its %
        if let Some(r) = any("rtx").and_then(|x| num(&x.val)) {
            m.rt = Some(r > 0.0);
            m.pt = Some(r > 0.0);
        }
        if let Some(l) = any("lowlatencymode").and_then(|x| num(&x.val)) {
            m.reflex = match l as i32 { 0 => Some("Off"), 1 => Some("On"), 2 => Some("On + Boost"), _ => None };
        }
        // its own preset: 1 Low ... 5 Cinematic, 6 Custom
        if let Some(q) = any("qualitylevel").and_then(|x| num(&x.val)) {
            m.quality = match q as i32 {
                1 => Some("Low"), 2 => Some("Medium"), 3 => Some("High"), 4 => Some("Very High"), 5 => Some("Cinematic"), 6 => Some("Custom"),
                _ => None,
            }.map(|s| s.to_string());
        }
        m.how = "recipe";
        return if m.up.is_empty() { m.found_anything().then_some(m) } else { Some(m) };
    }
    // F1 25 (Codemasters, hardware_settings_config.xml): each setting its own
    // tag, its values as attributes
    if let Some(dl) = full("antialiasing.dlss") {
        let on = |k: &str| full(k).and_then(|x| truthy(&x.val).or_else(|| num(&x.val).map(|n| n > 0.0))) == Some(true);
        m.up = if truthy(&dl.val) == Some(true) { "DLSS" } else if on("antialiasing.fsr3") { "FSR" }
               else if on("antialiasing.xess") { "XeSS" } else { "OFF" }.to_string();
        if m.up != "OFF" {
            m.mode = full("aa_quality.value").and_then(|x| num(&x.val)).and_then(|q| match q as i32 {
                0 => Some("Q"), 1 => Some("B"), 2 => Some("P"), 3 => Some("UP"), _ => None }).map(|s| s.to_string());
        }
        if let (Some(w), Some(h)) = (full("resolution.width").and_then(|x| num(&x.val)), full("resolution.height").and_then(|x| num(&x.val))) {
            if w > 0.0 && h > 0.0 {
                m.out = Some((w as u32, h as u32));
            }
        }
        if let Some(v) = full("resolution.vsync") {
            m.vsync = truthy(&v.val);
        }
        // ray tracing: path tracing, else any ray traced part
        let parts = ["rt_shadows.enabled", "rt_reflections.enabled", "rt_transparent_reflections.enabled", "rt_ao.enabled", "rt_ddgi.enabled"];
        let any_part = parts.iter().any(|p| on(p));
        let pt = on("rt_pathtrace.enabled");
        if full("rt_pathtrace.enabled").is_some() || parts.iter().any(|p| full(p).is_some()) {
            m.pt = Some(pt);
            m.rt = Some(pt || any_part);
        }
        m.rr = full("rt_ray_reconstruction.enabled").and_then(|x| truthy(&x.val));
        if let Some(r) = full("reflex.mode").and_then(|x| num(&x.val)) {
            m.reflex = match r as i32 { 0 => Some("Off"), 1 => Some("On"), 2 => Some("On + Boost"), _ => None };
        }
        let cpu = full("cpu.name").map(|x| x.val.clone()).unwrap_or_default();
        let dev = full("graphics_card.deviceid").and_then(|x| u32::from_str_radix(x.val.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()).unwrap_or(0);
        if !cpu.is_empty() || dev != 0 {
            m.hw = Some((cpu, dev));
        }
        m.how = "recipe";
        return Some(m);
    }
    // Asobo's engine (Resonance: A Plague Tale Legacy, ENGINESETTINGS):
    // "Name value" lines in { } sections
    if let Some(aa) = full("video.antialiasing") {
        m.up = up_word(&aa.val).unwrap_or("OFF").to_string();
        let mode_key = match m.up.as_str() { "DLSS" => "video.dlssmode", "FSR" => "video.fsrmode", "XeSS" => "video.xessmode", _ => "" };
        if !mode_key.is_empty() {
            m.mode = full(mode_key).and_then(|x| mode_word(&x.val, &m.up));
        }
        if let Some((w, h)) = full("video.resolution").and_then(|x| {
            let p: Vec<f64> = x.val.split_whitespace().filter_map(num).collect();
            (p.len() == 2 && p[0] > 0.0 && p[1] > 0.0).then(|| (p[0] as u32, p[1] as u32))
        }) {
            m.out = Some((w, h));
        }
        if let Some(r) = full("video.reflex") {
            m.reflex = truthy(&r.val).map(|o| if o { "On" } else { "Off" });
        }
        if let Some(v) = full("video.vsync") {
            m.vsync = truthy(&v.val);
        }
        if let Some(h) = full("video.hdr10") {
            m.hdr = truthy(&h.val);
        }
        if let Some(p) = full("graphics.preset").map(|x| x.val.trim().to_string()).filter(|p| !p.is_empty()) {
            let mut c = p.chars();
            m.quality = Some(c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default());
        }
        if let Some(r) = full("graphics.raytracedshadows.enabled") {
            m.rt = truthy(&r.val);
        }
        m.how = "recipe";
        return Some(m);
    }

    // ---- words, scale: group by group, the one that names the most wins
    let mut groups: Vec<&str> = e.iter().map(|x| x.group.as_str()).collect();
    groups.dedup();
    let mut best: Option<(u8, UpMode)> = None;
    for g in groups {
        // frame generation and low latency files name an upscaler maker too
        let gl = g.to_lowercase();
        if gl.contains("framegen") || gl.contains("lowlatency") {
            continue;
        }
        let ge: Vec<&Entry> = e.iter().filter(|x| x.group == g).collect();
        let not_fg = |k: &str| !k.contains("framegen") && !k.contains("frame_gen") && !k.contains("fg") && !k.contains("sharp") && !k.contains("soft");
        // the upscaler: a named method, a value naming both ("DLSS_Balanced"),
        // or an "enabled" switch
        let mut both: Option<String> = None;
        let named = ge.iter().find_map(|x| {
            let k = &x.key;
            if !not_fg(k) || k.contains("unsupported") || k.contains("modified") {
                return None;
            }
            let is_method = (k.contains("method") || k.contains("upscaletype") || k.contains("upscalertype") || k.contains("supersampling")
                || k == "upscaler" || k.ends_with("upscaler") || k == "resolutionscaling") && !k.contains("quality");
            let names_both = k.contains("upscal") && !k.contains("quality") && !k.contains("resolution");
            let u = up_word(&x.val)?;
            if names_both {
                both = mode_in(&x.val, u);
                return Some(u);
            }
            is_method.then_some(u)
        });
        let switched = || ge.iter().find_map(|x| {
            let k = &x.key;
            if !(k.starts_with('b') && k.ends_with("enabled")) || truthy(&x.val) != Some(true) || !not_fg(k) {
                return None;
            }
            if k.contains("dlss") { Some("DLSS") } else if k.contains("fsr") { Some("FSR") } else if k.contains("xess") { Some("XeSS") } else { None }
        });
        let Some(up) = named.or_else(switched) else { continue };
        let mut c = UpMode { up: up.to_string(), how: "words", ..m.clone() };
        if up != "OFF" {
            let others: Vec<&str> = ["dlss", "fsr", "xess", "tsr"].into_iter().filter(|o| !norm(up).contains(o)).collect();
            let fits = |k: &str| !others.iter().any(|o| k.contains(o));
            let own = norm(up);
            c.mode = both.clone();
            // a mode in words: the upscaler's own line first ("DLSS=Quality",
            // "m_DLSSQualityMode"), then a general one
            if c.mode.is_none() {
                let words: Vec<(bool, String)> = ge.iter()
                    .filter(|x| (x.key.contains("quality") || x.key.contains("mode") || x.key == own) && fits(&x.key) && not_fg(&x.key)
                        && !x.key.contains("window") && !x.key.contains("latency") && !x.key.contains("reflex"))
                    .filter_map(|x| mode_word(&x.val, up).map(|w| (x.key.contains(&own), w))).collect();
                c.mode = words.iter().find(|w| w.0).or(words.first()).map(|w| w.1.clone());
            }
            // the upscaler's scale
            let bad = ["min", "max", "ui", "dpi", "subtitle", "text", "fov", "gamma", "flag", "hud", "font", "secondary"];
            let scales: Vec<(bool, f64)> = ge.iter()
                .filter(|x| (x.key.contains("scale") || x.key.contains("percentage") || (x.key.contains("upscal") && x.val.ends_with('%')))
                    && fits(&x.key) && !bad.iter().any(|b| x.key.contains(b)) && x.key != "resolutionscaling")
                .filter_map(|x| scale_val(&x.val).map(|s| (x.key.contains("upscal"), s))).collect();
            c.scale = scales.iter().find(|s| s.0).or(scales.first()).map(|s| s.1);
            // "AA" in an upscaler's resolution list means DLAA
            if c.mode.is_none() && ge.iter().any(|x| x.key.contains("upscal") && x.key.contains("resolution") && norm(&x.val) == "aa") {
                c.mode = mode_word("aa", up);
            }
            if c.mode.is_none() {
                c.mode = c.scale.and_then(|s| mode_of_scale(s, up));
                if c.mode.is_some() {
                    c.how = "scale";
                }
            }
        }
        let score = 1 + c.mode.is_some() as u8 * 2 + c.scale.is_some() as u8;
        if best.as_ref().map_or(true, |b| score > b.0) {
            best = Some((score, c));
        }
    }
    match best {
        Some(b) => Some(b.1),
        None => m.found_anything().then_some(m),
    }
}

// ---------------------------------------------------------------- finding

#[cfg(windows)]
fn known_folder(name: &str) -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
    for k in [r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders",
              r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders"] {
        if let Some(p) = crate::patches::reg_str(HKEY_CURRENT_USER, k, name) {
            if !p.is_empty() && !p.contains('%') {
                return Some(PathBuf::from(p));
            }
        }
    }
    None
}
#[cfg(not(windows))]
fn known_folder(_: &str) -> Option<PathBuf> {
    None
}

/// Documents (wherever it is, OneDrive included) and Saved Games.
fn documents() -> Option<PathBuf> {
    known_folder("Personal").or_else(|| std::env::var("USERPROFILE").ok().map(|u| PathBuf::from(u).join("Documents")))
}
fn saved_games() -> Option<PathBuf> {
    known_folder("{4C5C32FF-BB9D-43b0-B5B4-2D72E54EAAA4}").or_else(|| std::env::var("USERPROFILE").ok().map(|u| PathBuf::from(u).join("Saved Games")))
}

/// A folder name that is the game: the same letters, or one inside the other
/// (at least five letters long).
fn same_name(folder: &str, names: &[String]) -> bool {
    let f = norm(folder);
    if f.len() < 3 {
        return false;
    }
    names.iter().any(|n| {
        if n.is_empty() {
            return false;
        }
        if f == *n {
            return true;
        }
        let (short, long) = if f.len() <= n.len() { (&f, n) } else { (n, &f) };
        short.len() >= 6 && short.len() * 10 >= long.len() * 6 && long.contains(short.as_str())
    })
}

/// Settings files (by name) under a folder, a few levels down. Save files,
/// logs and the like are never looked at.
fn settings_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>, budget: &mut usize) {
    if *budget == 0 {
        return;
    }
    *budget -= 1;
    let Ok(rd) = fs::read_dir(dir) else { return };
    for f in rd.flatten().take(200) {
        let p = f.path();
        let Ok(ft) = f.file_type() else { continue };
        let n = f.file_name().to_string_lossy().to_lowercase();
        if ft.is_dir() {
            if depth > 0 && !["save", "log", "crash", "cache", "screenshot", "photo", "video"].iter().any(|w| n.contains(w)) {
                settings_files(&p, depth - 1, out, budget);
            }
            continue;
        }
        let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        let named = ["setting", "config", "option", "graphic", "video", "display", "renderer", "engine", "upscal", "framegen", "superres"]
            .iter().any(|w| n.contains(w));
        // (and files with no extension named for what they are: ENGINESETTINGS)
        let small = || f.metadata().map_or(false, |m| m.len() < 256 * 1024);
        let ext_ok = ["ini", "cfg", "json", "xml", "txt", "settings"].contains(&ext.as_str()) || (ext.is_empty() && !n.contains('.') && small());
        if ext_ok && named && !n.contains("save") && out.len() < 40 {
            out.push(p);
        }
    }
}

/// Where a game keeps its settings: Unreal's Saved\Config folders under its
/// project name, Documents\My Games, Documents, Saved Games, and a few known
/// places.
fn find(exe: &str, hint: Option<&str>, title: &str, running: bool) -> Vec<PathBuf> {
    let local = std::env::var("LOCALAPPDATA").map(PathBuf::from).ok();
    let lower = norm(exe.trim_end_matches(".exe").trim_end_matches(".EXE"));
    let mut files: Vec<PathBuf> = Vec::new();
    let mut ini_dirs: Vec<PathBuf> = Vec::new();
    // names the game goes by
    let mut names: Vec<String> = Vec::new();
    let stem = exe.trim_end_matches(".exe").trim_end_matches(".EXE");
    if let Some((p, _)) = stem.split_once('-') {
        names.push(p.to_string());
    }
    names.push(stem.to_string());
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(h) = hint.filter(|h| !h.is_empty()) {
        roots.push(PathBuf::from(h));
    }
    let (_, path) = crate::patches::find_with_path(exe);
    if let Some(p) = &path {
        for a in p.ancestors().skip(1).take(5) {
            if a.file_name().map_or(false, |n| n.to_string_lossy().eq_ignore_ascii_case("binaries")) {
                if let Some(n) = a.parent().and_then(|proj| proj.file_name()) {
                    names.push(n.to_string_lossy().to_string());
                }
            }
        }
        roots.push(crate::tech::root_of(p));
        // Capcom's RE Engine games keep config.ini beside the game
        // (Steam, and C:\XboxGames\<game>\Content); never its config_default.ini
        if let Some(dir) = p.parent() {
            let c = dir.join("config.ini");
            if fs::read(&c).ok().filter(|b| b.len() < 2_000_000).map_or(false, |b| {
                let t = String::from_utf8_lossy(&b);
                t.contains("[RenderDeviceDirectX12]") || t.contains("[Render/Adapter]") || t.contains("[AppRenderConfig]")
            }) {
                files.push(c);
            }
        }
    }
    for r in &roots {
        if let Ok(rd) = fs::read_dir(r) {
            for d in rd.flatten().take(200) {
                let n = d.file_name().to_string_lossy().to_string();
                if !n.eq_ignore_ascii_case("engine") && d.path().join("Binaries").is_dir() {
                    names.push(n);
                }
            }
        }
    }
    names.sort();
    names.dedup();
    let mut matchers: Vec<String> = names.iter().map(|n| norm(n)).collect();
    if !title.is_empty() {
        matchers.push(norm(title));
    }
    matchers.retain(|m| m.len() >= 3);
    let subs = ["Windows", "WinGDK", "WindowsNoEditor", "WindowsClient"];
    if let Some(local) = &local {
        for n in &names {
            for s in subs {
                let d = local.join(n).join("Saved").join("Config").join(s);
                if d.is_dir() {
                    ini_dirs.push(d);
                }
            }
        }
        // known places
        if lower.contains("cyberpunk2077") {
            files.push(local.join("CD Projekt Red").join("Cyberpunk 2077").join("UserSettings.json"));
        }
        if lower.contains("crimsondesert") || norm(title).contains("crimsondesert") {
            for pa in ["PearlAbyss", "Pearl Abyss"] {
                files.push(local.join(pa).join("CD").join("save").join("user_engine_option_save.xml"));
            }
        }
        // Remedy's games: a folder under Remedy named like the game
        if let Ok(rd) = fs::read_dir(local.join("Remedy")) {
            for d in rd.flatten() {
                if same_name(&d.file_name().to_string_lossy(), &matchers) {
                    files.push(d.path().join("renderer.ini"));
                }
            }
        }
    }
    // Documents\My Games\<game>, Documents\<game>, Saved Games\<game>
    let mut places: Vec<PathBuf> = Vec::new();
    if let Some(d) = documents() {
        places.push(d.join("My Games"));
        places.push(d);
    }
    if let Some(s) = saved_games() {
        places.push(s);
    }
    let mut budget = 300usize;
    for pl in places {
        let Ok(rd) = fs::read_dir(&pl) else { continue };
        for d in rd.flatten().take(400) {
            if d.file_type().map_or(false, |t| t.is_dir()) && same_name(&d.file_name().to_string_lossy(), &matchers) {
                settings_files(&d.path(), 4, &mut files, &mut budget);
                // Oblivion Remastered keeps its menu settings in a file of
                // their own beside the saves (the saves themselves are never opened)
                files.push(d.path().join("Saved").join("SaveGames").join("Save_Settings.sav"));
            }
        }
    }
    // not found by name: the game being played saved its settings just now
    // (most save when they start); the newest Unreal settings file is its
    if ini_dirs.is_empty() && files.iter().all(|f| !f.is_file()) && running {
        let mut newest: Option<(SystemTime, PathBuf)> = None;
        if let Some(local) = &local {
            if let Ok(rd) = fs::read_dir(local) {
                for d in rd.flatten().take(2000) {
                    for s in subs {
                        let c = d.path().join("Saved").join("Config").join(s);
                        let f = c.join("GameUserSettings.ini");
                        if let Ok(t) = fs::metadata(&f).and_then(|m| m.modified()) {
                            let fresh = t.elapsed().map_or(false, |e| e.as_secs() < 900);
                            if fresh && newest.as_ref().map_or(true, |n| t > n.0) {
                                newest = Some((t, c));
                            }
                        }
                    }
                }
            }
        }
        if let Some((_, d)) = newest {
            ini_dirs.push(d);
        }
    }
    for d in &ini_dirs {
        let Ok(rd) = fs::read_dir(d) else { continue };
        for f in rd.flatten().take(60) {
            let p = f.path();
            if p.extension().map_or(false, |x| x.to_string_lossy().eq_ignore_ascii_case("ini")) {
                files.push(p);
            }
        }
    }
    files.retain(|f| f.is_file());
    files.sort();
    files.dedup();
    // nothing on disk: a Unity game keeps them in its registry key
    if files.is_empty() {
        let mut dirs: Vec<PathBuf> = path.as_ref().and_then(|p| p.parent()).map(|d| d.to_path_buf()).into_iter().collect();
        dirs.extend(roots.iter().cloned());
        if let Some(k) = unity_key(&dirs) {
            files.push(k);
        }
    }
    files
}

fn stamp_of(f: &Path) -> u64 {
    if is_reg(f) {
        return reg_stamp(f);
    }
    fs::metadata(f).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

fn newest(files: &[PathBuf]) -> u64 {
    files.iter().map(|f| stamp_of(f)).max().unwrap_or(0)
}

type Read = (Option<UpMode>, Vec<Entry>, BTreeMap<String, PathBuf>);

/// Read every file, and say what the game is set to.
fn read_all(files: &[PathBuf], who: &str) -> Read {
    let mut e = Vec::new();
    let mut paths: BTreeMap<String, PathBuf> = BTreeMap::new();
    for f in files {
        let name = if is_reg(f) { REG_NAME.to_string() } else { f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() };
        if let Some(t) = read_text(f) {
            parse(&name, &t, &mut e);
            paths.insert(name, f.clone());
        }
    }
    let Some(mut m) = interpret(&e, who) else { return (None, e, paths) };
    // the file it came from: where the upscaler line sits, else Unreal's
    let src = e.iter().find(|x| {
        let k = &x.key;
        k == "aasupersampling" || k == "upscalingmethod" || x.full == "altar.dlss.quality" || k == "m_essaamethod"
            || ((k.contains("method") || k.contains("upscal") || k.contains("supersampling") || k == "resolutionscaling") && up_word(&x.val).is_some())
            || (k.starts_with('b') && k.ends_with("enabled") && (k.contains("dlss") || k.contains("fsr") || k.contains("xess")))
    }).or_else(|| e.iter().find(|x| x.key == "frameratelimit" || x.key == "busevsync"))
        .map(|x| x.group.split('[').next().unwrap_or("").split('/').next().unwrap_or("").to_string()).unwrap_or_default();
    m.saved = paths.get(&src).map_or(0, |p| stamp_of(p));
    m.file = src;
    (Some(m), e, paths)
}

// ---------------------------------------------------------------- settings log

/// Lines worth keeping for writing a recipe: upscaling, frame generation,
/// latency and display. Nothing else from the file is ever logged, and never
/// anything that could name a person, an account or an install.
fn loggable(e: &Entry) -> bool {
    let k = e.full.as_str();
    let v = e.val.as_str();
    let never = ["user", "account", "email", "mail", "token", "telemetry", "install", "anon", "guid", "steamid", "xuid", "xbox",
                 "profile", "login", "password", "serial", "license", "machine", "hwid", "device", "displayid", "monitor", "luid", "id\""];
    if never.iter().any(|w| k.contains(w)) || k.ends_with("id") || v.contains('@') || k.ends_with("localizednames") || v.len() > 120 {
        return false;
    }
    // long runs of letters and digits look like IDs
    let run = v.chars().filter(|c| c.is_ascii_alphanumeric()).count();
    if run >= 16 && v.chars().any(|c| c.is_ascii_digit()) && !v.contains(' ') && !v.contains('.') {
        return false;
    }
    let keep = ["dlss", "fsr", "xess", "tsr", "upscal", "superres", "supersampling", "resolutionscal", "screenpercentage", "framegen",
                "frame_gen", "numframes", "reflex", "latency", "antilag", "xell", "vsync", "framerate", "framelimit", "maxfps", "maximumfps",
                "fullscreen", "windowmode", "resolutionsize", "hdr", "raytrac", "pathtrac", "rayreconstruction", "m_essaa",
                "m_irender", "m_ioutput", "m_ept", "m_ert", "backendpreset", "legacy", "template", "selectpreset"];
    k.starts_with("sg.") || keep.iter().any(|w| k.contains(w)) || e.key == "resolution"
}

/// A path without the user's own folder: "AppData\Local\...", "Documents\...".
fn tidy_path(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    let roots: Vec<(Option<PathBuf>, &str)> = vec![
        (std::env::var("LOCALAPPDATA").ok().map(PathBuf::from), "AppData\\Local"),
        (std::env::var("APPDATA").ok().map(PathBuf::from), "AppData\\Roaming"),
        (documents(), "Documents"),
        (saved_games(), "Saved Games"),
    ];
    for (r, name) in roots {
        if let Some(r) = r {
            if let Ok(rest) = p.strip_prefix(&r) {
                return format!("{name}\\{}", rest.to_string_lossy());
            }
            let rs = r.to_string_lossy().to_string();
            if !rs.is_empty() && s.len() > rs.len() && s.is_char_boundary(rs.len()) && s[..rs.len()].eq_ignore_ascii_case(&rs) {
                return format!("{name}{}", &s[rs.len()..]);
            }
        }
    }
    // somewhere else: only the file's own name
    p.file_name().map(|f| format!("...\\{}", f.to_string_lossy())).unwrap_or_default()
}

pub fn log_dir() -> Option<PathBuf> {
    crate::settings::path().and_then(|p| p.parent().map(|d| d.join("settings log")))
}

fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() { "game".into() } else { t.chars().take(60).collect() }
}

/// The last lines logged per game, to note only what changed.
static LOGGED: Mutex<BTreeMap<String, Vec<(String, String)>>> = Mutex::new(BTreeMap::new());

fn note_log(exe: &str, title: &str, m: Option<&UpMode>, e: &[Entry], paths: &BTreeMap<String, PathBuf>) {
    // the work happens on its own thread: settings and the frames are read
    // there, never while a caller (the frames, the overlay) holds them
    let (exe, title, m, e, paths) = (exe.to_string(), title.to_string(), m.cloned(), e.to_vec(), paths.clone());
    std::thread::spawn(move || {
        if crate::settings::get().set_log {
            write_log(&exe, &title, m.as_ref(), &e, &paths);
        }
    });
}

fn write_log(exe: &str, title: &str, m: Option<&UpMode>, e: &[Entry], paths: &BTreeMap<String, PathBuf>) {
    let lines: Vec<(String, String)> = e.iter().filter(|x| loggable(x))
        .map(|x| (drop_account(&x.full).to_string(), x.val.clone())).take(120).collect();
    if lines.is_empty() {
        return;
    }
    let key = exe.to_lowercase();
    let before = LOGGED.lock().unwrap().insert(key, lines.clone());
    if before.as_ref() == Some(&lines) {
        return;
    }
    let read = match m {
        Some(u) => {
            let mut parts: Vec<String> = Vec::new();
            match (u.up.as_str(), u.mode_name()) {
                ("", _) => parts.push("upscaler not found".into()),
                ("OFF", _) => parts.push("no upscaler (native)".into()),
                (up, Some(md)) => parts.push(format!("{up} {md} ({})", u.how)),
                (up, None) => parts.push(format!("{up}, mode not shown: no words, scale or recipe")),
            }
            if let Some(l) = u.latency() { parts.push(l); }
            if let Some(r) = u.rr { parts.push(format!("RR {}", if r { "on" } else { "off" })); }
            match u.limit { Some(Some(l)) => parts.push(format!("limit {l:.0}")), Some(None) => parts.push("no limit".into()), None => {} }
            if let Some(v) = u.vsync { parts.push(format!("V-Sync {}", if v { "on" } else { "off" })); }
            if let Some(w) = u.window { parts.push(w.to_string()); }
            if let Some(q) = &u.quality { parts.push(format!("quality {q}")); }
            parts.join(" \u{b7} ")
        }
        None => "nothing recognised".into(),
    };
    let files: Vec<String> = paths.values().map(|p| format!("file  {}", tidy_path(p))).collect();
    let (exe, title) = (exe.to_string(), title.to_string());
    {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let (fs_now, _, _) = crate::frames::current(0.0);
        let frames = match fs_now.filter(|f| f.exe.eq_ignore_ascii_case(&exe)) {
            Some(f) => format!("frames {:.0} fps shown{}{} \u{b7} {}", f.fps,
                               f.rendered.map_or(String::new(), |r| format!(" \u{b7} {r:.0} real")),
                               f.fg.as_ref().map_or(String::new(), |g| format!(" \u{b7} FG {g}")),
                               f.bottleneck.clone().unwrap_or_else(|| "bottleneck not known".into()).to_lowercase()),
            None => "frames game not running".into(),
        };
        let now = crate::history::clock(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64));
        let mut out = format!("\n== {now}  {}\n", if before.is_none() { "FIRST READ" } else { "CHANGED" });
        for f in &files {
            out += f;
            out.push('\n');
        }
        let old: BTreeMap<&str, &str> = before.as_ref().map(|b| b.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()).unwrap_or_default();
        let mut first = true;
        for (k, v) in &lines {
            let was = old.get(k.as_str());
            if before.is_some() && was == Some(&v.as_str()) {
                continue;
            }
            let tail = match was { Some(w) => format!("   (was {w})"), _ => String::new() };
            out += &format!("{}{k} = {v}{tail}\n", if first { "lines " } else { "      " });
            first = false;
        }
        out += &format!("read  {read}\n{frames}\n");
        let Some(dir) = log_dir() else { return };
        let _ = fs::create_dir_all(&dir);
        let name = if title.is_empty() { exe.trim_end_matches(".exe").to_string() } else { title.clone() };
        let f = dir.join(format!("{}.txt", safe_name(&name)));
        let mut text = fs::read_to_string(&f).unwrap_or_else(|_| format!(
            "FrameLens settings log: {name}\nRead only from the game's settings files, like Notepad. Only upscaler, frame generation and display lines.\nAccount and install IDs are never written here. Nothing is sent anywhere.\n"));
        text += &out;
        // at most 200 KB: the oldest entries go, the heading stays
        if text.len() > 200_000 {
            let head_end = text.find("\n== ").unwrap_or(0);
            let head = text[..head_end].to_string();
            let mut body = text[head_end..].to_string();
            while body.len() + head.len() > 200_000 {
                // past the first character (a whole one: the text may start with any)
                let skip = body.chars().next().map_or(1, |c| c.len_utf8());
                match body[skip..].find("\n== ") {
                    Some(i) => body = body[skip + i..].to_string(),
                    None => break,
                }
            }
            text = head + &body;
        }
        let _ = crate::write_safe(&f, text);
    }
}

/// The settings log was just switched on: each game is read again (within a
/// few seconds) so it gets a first entry.
pub fn relog() {
    LOGGED.lock().unwrap().clear();
    for kn in K.lock().unwrap().values_mut() {
        kn.stamp = 0;
    }
}

/// The log file written most recently, for the REPORT button.
pub fn last_log() -> Option<(String, PathBuf)> {
    let dir = log_dir()?;
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for f in fs::read_dir(dir).ok()?.flatten() {
        if let Ok(t) = f.metadata().and_then(|m| m.modified()) {
            if best.as_ref().map_or(true, |b| t > b.0) {
                best = Some((t, f.path()));
            }
        }
    }
    let p = best?.1;
    Some((p.file_stem()?.to_string_lossy().to_string(), p))
}

/// How many games are in the log, and its size in KB.
pub fn log_size() -> (usize, u64) {
    let Some(dir) = log_dir() else { return (0, 0) };
    let Ok(rd) = fs::read_dir(dir) else { return (0, 0) };
    let (mut n, mut b) = (0, 0);
    for f in rd.flatten() {
        n += 1;
        b += f.metadata().map_or(0, |m| m.len());
    }
    (n, (b + 1023) / 1024)
}

pub fn clear_log() {
    if let Some(dir) = log_dir() {
        if let Ok(rd) = fs::read_dir(&dir) {
            for f in rd.flatten() {
                if f.path().extension().map_or(false, |x| x == "txt") {
                    let _ = fs::remove_file(f.path());
                }
            }
        }
    }
    LOGGED.lock().unwrap().clear();
}

// ---------------------------------------------------------------- cache

struct Known {
    files: Vec<PathBuf>,
    stamp: u64,
    result: Option<UpMode>,
    checked: Instant,
    found: bool,
    title: String,
}

static K: Mutex<BTreeMap<String, Known>> = Mutex::new(BTreeMap::new());
static BUSY: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn title_of(exe: &str) -> String {
    let k = crate::history::key_of(exe);
    crate::games::list().iter().find(|g| g.key == k || g.exes.contains(&k)).map(|g| g.title.clone()).unwrap_or_default()
}

/// What the game with this exe is set to, as far as known now. Looks for its
/// settings in the background the first time; afterwards notices within a few
/// seconds when the game saves new ones.
/// Reading games' settings is switched on (App settings, Games; beta).
pub static READ_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);


/// What a game is set to, for the app and overlay. The upscaler and its mode
/// (DLSS Quality, FSR Balanced, the render scale, the DLSS model) are left
/// out: read from settings files they were too often wrong, so FrameLens
/// doesn't show them. The settings log still notes them, for recipes.
/// The game's settings file says AMD Anti-Lag 2 is on (only what's already
/// been read: cheap enough for the overlay).
pub fn al2_on(exe: &str) -> bool {
    if let Ok(f) = crate::testenv("FLFPS_FAKE_AL2") {
        return f == "1";
    }
    let k = K.lock().unwrap();
    k.get(&exe.to_lowercase()).and_then(|kn| kn.result.as_ref()).map_or(false, |u| u.other_latency.contains(&"Anti-Lag 2"))
}

/// Forgets the game settings already read (read again when next shown).
pub fn clear() {
    K.lock().unwrap().clear();
}

pub fn of(exe: &str, hint: Option<&str>, running: bool) -> Option<UpMode> {
    of_full(exe, hint, running).map(|mut u| {
        u.up.clear();
        u.mode = None;
        u.scale = None;
        u.dynamic = false;
        u.model = None;
        u
    })
}

/// Everything read, the upscaler and its mode included, for the Game settings
/// card's suggestion only (you confirm it there; elsewhere the mode isn't
/// shown, as files too often get it wrong).
pub fn suggestion(exe: &str) -> Option<UpMode> {
    of_full(exe, None, true)
}

fn of_full(exe: &str, hint: Option<&str>, running: bool) -> Option<UpMode> {
    let key = exe.to_lowercase();
    if key.is_empty() || !READ_ON.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    // testing: FLFPS_FAKE_UP=DLSS,Q pretends the game is set to that
    if let Ok(f) = crate::testenv("FLFPS_FAKE_UP") {
        let (u, m) = f.split_once(',').unwrap_or((f.as_str(), ""));
        return Some(UpMode { up: u.into(), mode: (!m.is_empty()).then(|| m.to_string()), reflex: Some("On + Boost"), rr: Some(true),
                             limit: Some(Some(60.0)), vsync: Some(false), window: Some("Borderless"), hdr: Some(false), rt: Some(true),
                             quality: Some("Epic".into()), file: "GameUserSettings.ini".into(), how: "recipe",
                             saved: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() - 120),
                             ..Default::default() });
    }
    let mut changed: Option<(Read, String)> = None;
    let out = {
        let mut k = K.lock().unwrap();
        match k.get_mut(&key) {
            // not found while it wasn't running: look again once it runs
            Some(kn) if !(!kn.found && running && kn.checked.elapsed().as_secs() >= 30) => {
                if kn.checked.elapsed().as_secs() >= 3 && !kn.files.is_empty() {
                    kn.checked = Instant::now();
                    let s = newest(&kn.files);
                    if s != kn.stamp {
                        kn.stamp = s;
                        let who = format!("{} {}", norm(exe), norm(&kn.title));
                        let r = read_all(&kn.files, &who);
                        kn.result = r.0.clone();
                        changed = Some((r, kn.title.clone()));
                    }
                }
                Some(kn.result.clone())
            }
            _ => None,
        }
    };
    if let Some(((r, e, p), t)) = changed {
        note_log(exe, &t, r.as_ref(), &e, &p);
    }
    if let Some(o) = out {
        return o;
    }
    let mut busy = BUSY.lock().unwrap();
    if !busy.contains(&key) {
        busy.push(key.clone());
        let (exe, hint) = (exe.to_string(), hint.map(|h| h.to_string()));
        std::thread::spawn(move || {
            let title = title_of(&exe);
            let files = find(&exe, hint.as_deref(), &title, running);
            let stamp = newest(&files);
            let who = format!("{} {}", norm(&exe), norm(&title));
            let (result, e, paths) = read_all(&files, &who);
            note_log(&exe, &title, result.as_ref(), &e, &paths);
            let found = !files.is_empty();
            K.lock().unwrap().insert(exe.to_lowercase(), Known { files, stamp, result, checked: Instant::now(), found, title });
            BUSY.lock().unwrap().retain(|b| *b != exe.to_lowercase());
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(name: &str, t: &str) -> Option<UpMode> {
        let mut e = Vec::new();
        parse(name, t, &mut e);
        interpret(&e, "")
    }
    #[test]
    fn re_engine_and_more() {
        // Onimusha: [Graphics] wins over the stale [RenderConfig]
        let m = run("config.ini", include_str!("../testdata/oni.txt")).unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref()), ("DLSS", Some("Q")));
        assert_eq!((m.rt, m.vsync, m.limit, m.window, m.reflex), (Some(true), Some(false), Some(None), Some("Borderless"), Some("On")));
        assert_eq!(m.out, Some((3440, 1440)));
        // Dragon's Dogma 2: [AppOption], NVIDIA's own mode names
        let m = run("config.ini", include_str!("../testdata/dd2.txt")).unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref()), ("DLSS", Some("Q")));
        assert_eq!((m.rt, m.vsync, m.limit, m.reflex), (Some(true), Some(false), Some(None), Some("Off")));
        // Village: FSR 1 named by its mode alone, RT's quality ignored while it's off
        let m = run("config.ini", include_str!("../testdata/vil.txt")).unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref()), ("FSR", Some("UQ")));
        assert_eq!((m.rt, m.vsync, m.limit, m.window), (Some(false), Some(false), Some(None), Some("Borderless")));
        // Requiem: the mode line for the upscaler in use; path tracing, then RT alone
        let m = run("config.ini", include_str!("../testdata/req.txt")).unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref()), ("DLSS", Some("B")));
        assert_eq!((m.rt, m.pt, m.reflex, m.limit), (Some(true), Some(true), Some("On"), Some(None)));
        let m = run("config.ini", include_str!("../testdata/req2.txt")).unwrap();
        assert_eq!((m.rt, m.pt), (Some(true), Some(false)));
        let t = include_str!("../testdata/req2.txt").replace("RayTracingSetting=High", "RayTracingSetting=Off");
        assert_eq!(run("config.ini", &t).unwrap().rt, Some(false));
        // The Witcher 3: DLSS 2 Balanced, path tracing; then 4 Ultra Performance, RT alone
        let m = run("dx12user.settings", include_str!("../testdata/w3.txt")).unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref()), ("DLSS", Some("B")));
        assert_eq!((m.rt, m.pt, m.reflex, m.vsync, m.limit, m.window), (Some(true), Some(true), Some("On"), Some(false), Some(None), Some("Borderless")));
        let m = run("dx12user.settings", include_str!("../testdata/w3b.txt")).unwrap();
        assert_eq!((m.mode.as_deref(), m.rt, m.pt), (Some("UP"), Some(true), Some(false)));
        // Hellraiser: Revival: no upscaler name, the rendered share only
        let m = run("GameUserSettings.ini", include_str!("../testdata/hr.txt")).unwrap();
        assert_eq!(m.up, "");
        assert!((m.scale.unwrap() - 0.67).abs() < 0.01);
        // Oblivion Remastered: the named pairs from Save_Settings.sav only
        let t = altar_pairs(include_bytes!("../testdata/oblivion.sav"));
        assert!(!t.contains("Mouse") && !t.contains("Audio") && !t.contains("Difficulty"));
        let m = run("Save_Settings.sav", &t).unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref(), m.reflex, m.rt, m.vsync), ("DLSS", Some("P"), Some("On + Boost"), Some(true), Some(false)));
        // never read: the monitor's and card's sections, age checks, tokens
        let mut e = Vec::new();
        parse("config.ini", "[Render/Display]\nDisplayName=R34w-30\n[Render/Adapter]\nDeviceId=11266\n[AgeGate]\nage_1=45\n[Galaxy]\ntokenRefA=x\n[AppOption]\nTargetDisplay=0:R34w-30\nVSync=OFF\n", &mut e);
        assert_eq!(e.iter().map(|x| x.key.as_str()).collect::<Vec<_>>(), vec!["vsync"]);
    }
    #[test]
    fn antilag2() {
        let m = run("Engine.ini", "[SystemSettings]\nr.AMD.AntiLag2=1\nr.ScreenPercentage=67\n").unwrap();
        assert_eq!(m.latency().as_deref(), Some("Anti-Lag 2"));
        let m = run("Engine.ini", "[ConsoleVariables]\nr.AMD.AntiLag2=0\nr.ScreenPercentage=67\n");
        assert!(m.map_or(true, |m| m.latency().is_none()));
        let m = run("GameUserSettings.ini", "[/Script/M]\nbAntiLag2Enabled=True\nbUseVSync=False\n").unwrap();
        assert_eq!(m.latency().as_deref(), Some("Anti-Lag 2"));
    }
    #[test]
    fn games() {
        let m = run("GameUserSettings.ini", "[/Script/GameNoce.NoceLocalGameUserSettings]\nAASuperSampling=NVIDIA_DLSS\nTSRQuality=2\nFSRQuality=1\nDLSSQuality=2\nbUseVSync=True\nFullscreenMode=0\nFrameRateLimit=60.000000\n").unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref(), m.vsync, m.window, m.limit), ("DLSS", Some("Q"), Some(true), Some("Exclusive fullscreen"), Some(Some(60.0))));
        let m = run("GSCReXSuperResolution.ini", "[/Script/X]\nCurrentSettings=(Method=DLSS,QualityMode=Quality,ScreenPercentage=66.699997,Sharpness=0.180000,bRayReconstruction=False)\n").unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref(), m.rr), ("DLSS", Some("Q"), Some(false)));
        let m = run("G.ini", "[/Script/AE.AESettingsLocal]\nm_SuperResolutionMethod=DLSS\nm_DLSSQualityMode=Balanced\nm_FSR3QualityMode=NativeAA\n").unwrap();
        assert_eq!(m.mode.as_deref(), Some("B"));
        let m = run("G.ini", "[/Script/B]\nUpscaleType=DLSS\nMinResolutionPercentage=74.010002\nResolutionPercentage=66.700005\nUpscaleQuality=Quality\nNvidiaReflex=On\nbUserDynResEnabled=True\nTargetFrameRate=30.000000\n").unwrap();
        assert_eq!((m.mode.as_deref(), m.reflex, m.dynamic, m.limit), (Some("Q"), Some("On"), true, None));
        let m = run("G.ini", "[/Script/M]\nUpscalerIndex=4\nResolutionScale=0.670000\nUpscalerResolutionScale=0.667000\nbDLSSEnabled=True\nDLSSMode=4\nDLSSFGMode=17\nbFSREnabled=False\nFSRMode=3\nbAntiLag2Enabled=False\n").unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref()), ("DLSS", Some("Q")));
        let m = run("G.ini", "[/Script/TC]\nSaveValuesUInt8=((\"Settings.Graphics.UpscalingQuality_2533274890787817\", 0),(\"Settings.Graphics.UpscalingMethod_2533274890787817\", 1))\nSaveValuesInt32=((\"Settings.Graphics.Reflex_2533274890787817\", 2))\n").unwrap();
        assert_eq!((m.mode.as_deref(), m.reflex), (Some("UP"), Some("On + Boost")));
        assert!(run("G.ini", "[ScalabilityGroups]\nsg.ResolutionQuality=0\n").is_none());
        let m = run("renderer.ini", "{\n\"m_eSSAAMethod\": 2,\n\"m_iOutputResolutionX\": 2560,\n\"m_iOutputResolutionY\": 1600,\n\"m_iRenderResolutionX\": 1707,\n\"m_DLSSRR\": true,\n\"m_eVSync\": 0,\n\"m_maxFrameRate\": -1.0,\n").unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref(), m.rr, m.vsync, m.limit), ("DLSS", Some("Q"), Some(true), Some(false), Some(None)));
        // Hogwarts Legacy: both in one value
        let m = run("G.ini", "[/Script/Phoenix.PhoenixGameSettings]\nFrameRateLimit=-1.000000\nbUseVSync=False\nUpscaleMode=DLSS_Balanced\nUpscaleSoftness=0.41\nbIsUpscaleModeModified=True\nLatencyMode=Nvidia_Reflex_LowLatency\nNvidiaRayReconstruction=True\nbEnableRaytracingShadows=True\nFullscreenMode=1\n[ScalabilityGroups]\nsg.ViewDistanceQuality=3\nsg.AntiAliasingQuality=3\nsg.ShadowQuality=3\nsg.PostProcessQuality=0\nsg.TextureQuality=3\n").unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref(), m.reflex, m.rr, m.limit, m.quality.as_deref(), m.rt), ("DLSS", Some("B"), Some("On"), Some(true), Some(None), Some("Epic"), Some(true)));
        // Cyberpunk: name and value pairs
        // Black Myth: Wukong: its own list, the slider, Full Ray Tracing
        let wk = |rtx: u8, srs: u8, q: u8| format!("[/Script/GSGameSettings.GSGameUserSettings]\nUISettingData=((\"Vsync\", \"0\"),(\"Dlss\", \"1\"),(\"ImageQuality\", \"835\"),(\"SuperResolutionSampling\", \"{srs}\"),(\"InsertFrame\", \"4\"),(\"LowLatencyMode\", \"1\"),(\"Rtx\", \"{rtx}\"),(\"QualityLevel\", \"{q}\"),(\"RtxLevel\", \"3\"))\nbUseVSync=False\nResolutionSizeX=3440\nResolutionSizeY=1440\n\n[ScalabilityGroups]\nsg.ResolutionQuality=58\nsg.ShadowQuality=4\nsg.RayTracingQuality=0\n\n[RayTracing]\nr.RayTracing.EnableInGame={}\n", if rtx > 0 { "True" } else { "False" });
        let m = run("GameUserSettings.ini", &wk(1, 2, 5)).unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref(), m.rt, m.pt, m.reflex, m.vsync, m.quality.as_deref()),
                   ("DLSS", None, Some(true), Some(true), Some("On"), Some(false), Some("Cinematic")));
        assert!((m.scale.unwrap() - 835.0 / 1440.0).abs() < 0.001);
        let m = run("GameUserSettings.ini", &wk(0, 0, 6)).unwrap();
        assert_eq!((m.up.as_str(), m.rt, m.pt, m.quality.as_deref()), ("FSR", Some(false), Some(false), Some("Custom")));
        assert_eq!(run("GameUserSettings.ini", &wk(0, 1, 6)).unwrap().up, "XeSS");
        assert_eq!(run("GameUserSettings.ini", &wk(0, 3, 6)).unwrap().up, "TSR");
        // F1 25: tags and attributes, and the PC the file was saved on
        let f1 = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<hardware_settings_config applyOOTB=\"false\">\n<cpu name=\"AMD Ryzen 7 9800X3D 8-Core Processor\" processors=\"12\" />\n<graphics_card deviceId=\"0x2C02\">\n<resolution width=\"3440\" height=\"1440\" displayMode=\"2\" vsync=\"false\" frameRateLimiterEnabled=\"false\">\n</resolution>\n</graphics_card>\n<antialiasing taa=\"false\" cas=\"1\" dlss=\"true\" fsr3=\"0\" xess=\"false\" />\n<aa_quality value=\"1\" />\n<frame_gen mode=\"1\" />\n<rt_pathtrace enabled=\"true\" />\n<rt_ray_reconstruction enabled=\"true\" />\n<rt_shadows enabled=\"true\" />\n<reflex mode=\"1\" />\n</hardware_settings_config>\n";
        let m = run("hardware_settings_config.xml", f1).unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref(), m.rt, m.pt, m.reflex, m.vsync, m.out, m.rr),
                   ("DLSS", Some("B"), Some(true), Some(true), Some("On"), Some(false), Some((3440, 1440)), Some(true)));
        assert_eq!(m.hw, Some(("AMD Ryzen 7 9800X3D 8-Core Processor".to_string(), 0x2C02)));
        let old = f1.replace("dlss=\"true\" fsr3=\"0\"", "dlss=\"false\" fsr3=\"1\"").replace("<rt_pathtrace enabled=\"true\" />", "<rt_pathtrace enabled=\"false\" />");
        let m = run("hardware_settings_config.xml", &old).unwrap();
        assert_eq!((m.up.as_str(), m.rt, m.pt), ("FSR", Some(true), Some(false)));
        // Resonance: A Plague Tale Legacy: "Name value" lines in { } sections
        let rs = "Version 66\n{Video\n\tAdapter \"NVIDIA GeForce RTX 5080\"\n\tResolution 3440 1440\n\tAntiAliasing DLSS\n\tDLSSMode DLAA\n\tReflex ON\n\tAntiLag 0\n\tFSRMode BALANCED\n\tFrameGeneration NONE\n\tVSync 0\n\tHDR10 1\n}\n{Graphics\n\tVersion 1.3.0\n\tPreset Custom\n\t{Shadows\n\t\tSize 2048\n\t}\n\t{RaytracedShadows\n\t\tEnabled 0\n\t}\n}\nInstalledPackagesPath \"\"\n";
        let m = run("ENGINESETTINGS", rs).unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref(), m.rt, m.reflex, m.vsync, m.hdr, m.out, m.quality.as_deref()),
                   ("DLSS", Some("DLAA"), Some(false), Some("On"), Some(false), Some(true), Some((3440, 1440)), Some("Custom")));
        // "full ray tracing" means path tracing
        let m = run("GameUserSettings.ini", "[/Script/X]\nUpscaler=DLSS\nFullRayTracing=True\n").unwrap();
        assert_eq!(m.pt, Some(true));
        // Cyberpunk: the main switch off, its parts still saved as on
        let rt_json = |main: bool, path: bool| format!("{{\n\"name\": \"ResolutionScaling\",\n\"type\": \"string_list\",\n\"value\": \"DLSS\",\n\"index\": 1\n}},{{\n\"name\": \"RayTracing\",\n\"type\": \"Bool\",\n\"value\": {main},\n}},{{\n\"name\": \"RayTracedReflections\",\n\"value\": true,\n}},{{\n\"name\": \"RayTracedLighting\",\n\"value\": \"UI-Settings-Video-QualitySetting-Ultra\",\n}},{{\n\"name\": \"RayTracedPathTracing\",\n\"value\": {path},\n}},{{\n\"name\": \"DLSS\",\n\"value\": \"Quality\",\n}}\n");
        let m = run("UserSettings.json", &rt_json(false, true)).unwrap();
        assert_eq!((m.rt, m.pt), (Some(false), Some(true)));
        let m = run("UserSettings.json", &rt_json(false, false)).unwrap();
        assert_eq!((m.rt, m.pt), (Some(false), Some(false)));
        let m = run("UserSettings.json", &rt_json(true, false)).unwrap();
        assert_eq!((m.rt, m.pt), (Some(true), Some(false)));
        let m = run("UserSettings.json", &rt_json(true, true)).unwrap();
        assert_eq!((m.rt, m.pt), (Some(true), Some(true)));
        let m = run("UserSettings.json", "{\n\"name\": \"ResolutionScaling\",\n\"type\": \"string_list\",\n\"value\": \"DLSS\",\n\"index\": 1\n},\n{\n\"name\": \"DLSS\",\n\"value\": \"Quality\",\n},{\n\"name\": \"FSR2\",\n\"value\": \"Balanced\",\n},{\n\"name\": \"DLSS_D\",\n\"value\": true,\n},{\n\"name\": \"MaximumFPS_OnOff\",\n\"value\": false,\n},{\n\"name\": \"MaximumFPS_Value\",\n\"value\": 30,\n},{\n\"name\": \"VSync\",\n\"value\": \"UI-Settings-Video-QualitySetting-Off\",\n},{\n\"name\": \"WindowMode\",\n\"value\": \"BorderlessWindowed\",\n},{\n\"name\": \"ReflexMode\",\n\"value\": \"Enabled\",\n},{\n\"name\": \"HDRModes\",\n\"value\": \"None\",\n}\n").unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref(), m.rr, m.limit, m.vsync, m.window, m.reflex, m.hdr), ("DLSS", Some("Q"), Some(true), Some(None), Some(false), Some("Borderless"), Some("On"), Some(false)));
        // Crimson Desert: XML
        let m = run("user_engine_option_save.xml", "<EngineOptionSave ReflectObjectXMLDataVersion=\"9\" _selectPreset=\"Custom\">\n<OptionBool Name=\"_enableRayReconstruction\" _value=\"True\"/>\n<OptionBool Name=\"_enableNvidiaReflex\" _value=\"True\"/>\n<OptionStringVector Name=\"_enableVsync\" _value=\"Off\"/>\n<OptionStringVector Name=\"_upscaleModeSelect\" _value=\"NVIDIA DLSS 4.5\"/>\n<EnumSelectResolutionScale Name=\"_upscaleResolution\" _select=\"59%\">\n<EngineOptionGraphics Name=\"_graphicsOption\" Template=\"/OS_M_Windows::Cinematic.engineoptiongraphics\">\n").unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref(), m.rr, m.vsync, m.reflex, m.quality.as_deref()), ("DLSS", Some("B"), Some(true), Some(false), Some("On"), Some("Cinematic")));
        // Unreal lines alone (The Sinking City 2)
        let m = run("G.ini", "[/Script/F]\nbUseVSync=False\nFullscreenMode=1\nFrameRateLimit=0.000000\nDynamicResolutionFrameTarget=0.000000\nbUseHDRDisplayOutput=True\nSecondaryScreenPercentage=100.000000\n").unwrap();
        assert_eq!((m.up.as_str(), m.vsync, m.limit, m.hdr), ("", Some(false), Some(None), Some(true)));
        // Star Wars: HDR's own line wins over Unreal's
        let m = run("G.ini", "[/Script/B]\nbHDROutputEnabled=True\nbUseHDRDisplayOutput=False\nbUseVSync=False\n").unwrap();
        assert_eq!(m.hdr, Some(true));
        // privacy: account numbers and IDs aren't logged
        let mut e = Vec::new();
        parse("G.ini", "[X]\nAnonInstallId=0VYNO9Z0ANGHR0DUGE7T3S1L5\nSaveValuesUInt8=((\"Settings.Graphics.UpscalingQuality_2533274890787817\", 0))\nDisplayID=\"MONITOR\\\\LEN67C7\"\nbUseVSync=False\n", &mut e);
        let logged: Vec<String> = e.iter().filter(|x| loggable(x)).map(|x| drop_account(&x.full).to_string()).collect();
        assert_eq!(logged, vec!["settings.graphics.upscalingquality".to_string(), "busevsync".to_string()]);
    }
}

#[cfg(test)]
mod unity_tests {
    use super::*;
    #[test]
    fn unity() {
        assert_eq!(unity_name("Screenmanager Fullscreen mode_h3630240806"), "ScreenmanagerFullscreenmode".to_string());
        assert_eq!(unity_name("VSync_h2063221"), "VSync");
        assert_eq!(unity_name("graphics_hq"), "graphics_hq");
        assert!(reg_skip("PlayerName_h3301178") && reg_skip("SaveSlot1_h71102") && reg_skip("unity.player_session_count_h9273"));
        assert!(!reg_skip("UpscalerMode_h2947621"));
        let mut e = Vec::new();
        parse(REG_NAME, "[Registry]\nUpscaler=DLSS\nDLSSQuality=Balanced\nTargetFrameRate=120\nVSync=0\nScreenmanagerFullscreenmode=1\nScreenmanagerResolutionWidth=3440\nScreenmanagerResolutionHeight=1440\n", &mut e);
        let m = interpret(&e, "").unwrap();
        assert_eq!((m.up.as_str(), m.mode.as_deref(), m.vsync, m.window, m.out), ("DLSS", Some("B"), Some(false), Some("Borderless"), Some((3440, 1440))));
    }
}
