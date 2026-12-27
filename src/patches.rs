// Game versions, patch notes and Windows updates, for the game history.
//
// Nothing here touches the game. Versions come from the files game launchers
// keep on disk (Steam, Epic, GOG, Xbox app), else from Windows' list of
// installed apps (the one Settings > Apps shows, read only), and from the
// game's exe file details, read from disk the way Explorer's Properties does. Patch notes come
// from Steam's public news service, which is only told the game's Steam number.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Default, Debug)]
pub struct GameVer {
    pub launcher: String, // Steam, Epic, GOG, Xbox, or from Windows' installed apps (EA app, Ubisoft...)
    pub version: String,  // the launcher's version, or Steam's build number
    pub build: String,    // Steam build ID
    pub appid: String,    // Steam app number
    pub exe_ver: String,  // the exe file's own version
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ---- the registry ------------------------------------------------------------------

pub(crate) fn reg_str(root: windows_sys::Win32::System::Registry::HKEY, key: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(),
                     buf.as_mut_ptr() as *mut _, &mut len)
    };
    if r != 0 {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buf[..n]))
}

pub(crate) fn reg_dword(root: windows_sys::Win32::System::Registry::HKEY, key: &str, name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_DWORD};
    let mut v = 0u32;
    let mut len = 4u32;
    let r = unsafe {
        RegGetValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(),
                     &mut v as *mut u32 as *mut _, &mut len)
    };
    (r == 0).then_some(v)
}

pub(crate) fn reg_subkeys(root: windows_sys::Win32::System::Registry::HKEY, key: &str) -> Vec<String> {
    use windows_sys::Win32::System::Registry::{RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY, KEY_READ};
    let mut out = Vec::new();
    unsafe {
        let mut h: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(root, wide(key).as_ptr(), 0, KEY_READ, &mut h) != 0 {
            return out;
        }
        for i in 0..4096u32 {
            let mut name = [0u16; 256];
            let mut len = 256u32;
            if RegEnumKeyExW(h, i, name.as_mut_ptr(), &mut len, std::ptr::null_mut(), std::ptr::null_mut(),
                             std::ptr::null_mut(), std::ptr::null_mut()) != 0 {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        RegCloseKey(h);
    }
    out
}

use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER as HKCU, HKEY_LOCAL_MACHINE as HKLM};

/// The Windows build, as Settings > About shows it: "26100.4652 (24H2)".
pub fn os_build() -> String {
    let k = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = reg_str(HKLM, k, "CurrentBuild").unwrap_or_default();
    if build.is_empty() {
        return String::new();
    }
    let ubr = reg_dword(HKLM, k, "UBR").map(|u| format!(".{u}")).unwrap_or_default();
    let dv = reg_str(HKLM, k, "DisplayVersion").map(|d| format!(" ({d})")).unwrap_or_default();
    format!("{build}{ubr}{dv}")
}

// ---- finding the game's folder and version -------------------------------------------

/// Look for a file by name under a folder (not too deep, not too many files).
fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    find_file_in(dir, name, 6, 20000)
}

fn find_file_in(dir: &Path, name: &str, max_depth: usize, max_seen: usize) -> Option<PathBuf> {
    let mut stack = vec![(dir.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            seen += 1;
            if seen > max_seen {
                return None;
            }
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if depth < max_depth {
                    stack.push((p, depth + 1));
                }
            } else if e.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
                return Some(p);
            }
        }
    }
    None
}

/// Values of a Steam text file ("key"  "value" pairs).
pub(crate) fn vdf_values(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('"').collect();
        if parts.len() >= 5 {
            out.push((parts[1].to_string(), parts[3].replace("\\\\", "\\")));
        }
    }
    out
}

fn steam(exe: &str) -> Option<(GameVer, PathBuf)> {
    let root = reg_str(HKCU, r"Software\Valve\Steam", "SteamPath")
        .map(|p| p.replace('/', "\\"))
        .unwrap_or_else(|| r"C:\Program Files (x86)\Steam".into());
    let mut libs = vec![PathBuf::from(&root)];
    if let Ok(t) = fs::read_to_string(Path::new(&root).join("steamapps").join("libraryfolders.vdf")) {
        for (k, v) in vdf_values(&t) {
            if k == "path" {
                libs.push(PathBuf::from(v));
            }
        }
    }
    libs.dedup();
    for lib in libs {
        let apps = lib.join("steamapps");
        let Ok(rd) = fs::read_dir(&apps) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
                continue;
            }
            let Ok(t) = fs::read_to_string(e.path()) else { continue };
            let v: HashMap<String, String> = vdf_values(&t).into_iter().map(|(a, b)| (a.to_lowercase(), b)).collect();
            let Some(dir) = v.get("installdir") else { continue };
            let folder = apps.join("common").join(dir);
            if let Some(path) = find_file(&folder, exe) {
                return Some((GameVer {
                    launcher: "Steam".into(),
                    version: v.get("buildid").map(|b| format!("build {b}")).unwrap_or_default(),
                    build: v.get("buildid").cloned().unwrap_or_default(),
                    appid: v.get("appid").cloned().unwrap_or_default(),
                    exe_ver: String::new(),
                }, path));
            }
        }
    }
    None
}

/// A text value from a small JSON file: "key": "value".
pub fn json_str(text: &str, key: &str) -> Option<String> {
    let k = format!("\"{key}\"");
    let i = text.find(&k)? + k.len();
    let rest = text[i..].trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    Some(unescape(rest).0)
}

/// Read a JSON string body (after its opening quote): the text and its length.
pub(crate) fn unescape(s: &str) -> (String, usize) {
    let mut out = String::new();
    let mut it = s.char_indices();
    while let Some((i, c)) = it.next() {
        match c {
            '"' => return (out, i + 1),
            '\\' => match it.next().map(|x| x.1) {
                Some('n') => out.push('\n'),
                Some('t') => out.push(' '),
                Some('r') => {}
                Some('u') => {
                    let hex: String = (0..4).filter_map(|_| it.next().map(|x| x.1)).collect();
                    if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        out.push(ch);
                    }
                }
                Some(o) => out.push(o),
                None => break,
            },
            _ => out.push(c),
        }
    }
    (out, s.len())
}

fn epic(exe: &str) -> Option<(GameVer, PathBuf)> {
    let dir = Path::new(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests");
    for e in fs::read_dir(dir).ok()?.flatten() {
        if !e.file_name().to_string_lossy().ends_with(".item") {
            continue;
        }
        let Ok(t) = fs::read_to_string(e.path()) else { continue };
        let Some(loc) = json_str(&t, "InstallLocation") else { continue };
        if let Some(path) = find_file(Path::new(&loc), exe) {
            return Some((GameVer {
                launcher: "Epic".into(),
                version: json_str(&t, "AppVersionString").unwrap_or_default(),
                ..Default::default()
            }, path));
        }
    }
    None
}

fn gog(exe: &str) -> Option<(GameVer, PathBuf)> {
    let base = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    for id in reg_subkeys(HKLM, base) {
        let k = format!(r"{base}\{id}");
        let Some(path) = reg_str(HKLM, &k, "path") else { continue };
        if let Some(p) = find_file(Path::new(&path), exe) {
            return Some((GameVer { launcher: "GOG".into(), version: reg_str(HKLM, &k, "ver").unwrap_or_default(), ..Default::default() }, p));
        }
    }
    None
}

fn xbox(exe: &str) -> Option<(GameVer, PathBuf)> {
    for d in b'C'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\XboxGames", d as char));
        let Ok(rd) = fs::read_dir(&root) else { continue };
        for e in rd.flatten() {
            let content = e.path().join("Content");
            if let Some(p) = find_file(&content, exe) {
                // the package's version, from its manifest: <Identity ... Version="1.2.3.0" />
                let ver = fs::read_to_string(content.join("appxmanifest.xml")).ok().and_then(|t| {
                    let i = t.find("<Identity")?;
                    let tail = &t[i..];
                    let j = tail.find("Version=\"")? + 9;
                    Some(tail[j..].split('"').next()?.to_string())
                }).unwrap_or_default();
                return Some((GameVer { launcher: "Xbox".into(), version: ver, ..Default::default() }, p));
            }
        }
    }
    None
}

/// Windows' list of installed apps (Settings > Apps > Installed apps), for
/// games from other launchers (EA app, Ubisoft Connect, Battle.net, Riot,
/// Rockstar) or their own installers: the entry whose folder holds the game's
/// exe. Read only, like Settings itself. Entries named like the game are
/// searched first and deeper; the rest only a little way in.
fn installed(exe: &str) -> Option<(GameVer, PathBuf)> {
    // (name, version, publisher, folder), and every exe a little way into each
    // folder: read once and kept ten minutes, so looking up several games
    // doesn't walk the folders again for each
    struct List {
        at: Instant,
        all: Vec<(String, String, String, String)>,
        exes: HashMap<String, (usize, PathBuf)>,
    }
    static LIST: Mutex<Option<List>> = Mutex::new(None);
    let mut g = LIST.lock().unwrap();
    if g.as_ref().map_or(true, |l| l.at.elapsed() > Duration::from_secs(600)) {
        let mut all: Vec<(String, String, String, String)> = Vec::new();
        for (root, base) in [(HKLM, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
                             (HKLM, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
                             (HKCU, r"Software\Microsoft\Windows\CurrentVersion\Uninstall")] {
            for id in reg_subkeys(root, base) {
                let k = format!(r"{base}\{id}");
                let Some(ver) = reg_str(root, &k, "DisplayVersion").filter(|v| !v.trim().is_empty()) else { continue };
                let Some(loc) = reg_str(root, &k, "InstallLocation").map(|l| l.trim().trim_matches('"').to_string()).filter(|l| l.len() > 3) else { continue };
                all.push((reg_str(root, &k, "DisplayName").unwrap_or_default(), ver, reg_str(root, &k, "Publisher").unwrap_or_default(), loc));
            }
        }
        let mut exes = HashMap::new();
        for (i, e) in all.iter().enumerate() {
            let mut stack = vec![(PathBuf::from(&e.3), 0usize)];
            let mut seen = 0;
            while let Some((d, depth)) = stack.pop() {
                let Ok(rd) = fs::read_dir(&d) else { continue };
                for f in rd.flatten() {
                    seen += 1;
                    if seen > 400 {
                        break;
                    }
                    let Ok(ft) = f.file_type() else { continue };
                    let n = f.file_name().to_string_lossy().to_lowercase();
                    if ft.is_dir() {
                        if depth < 2 {
                            stack.push((f.path(), depth + 1));
                        }
                    } else if n.ends_with(".exe") {
                        exes.entry(n).or_insert((i, f.path()));
                    }
                }
            }
        }
        *g = Some(List { at: Instant::now(), all, exes });
    }
    let list = g.as_ref()?;
    let ver_of = |i: usize, p: PathBuf| {
        let e = &list.all[i];
        let pl = format!("{} {}", e.2.to_lowercase(), e.3.to_lowercase());
        let launcher = if pl.contains("electronic arts") || pl.contains("\\ea games") { "EA app" }
            else if pl.contains("ubisoft") { "Ubisoft Connect" }
            else if pl.contains("blizzard") || pl.contains("battle.net") { "Battle.net" }
            else if pl.contains("riot") { "Riot" }
            else if pl.contains("rockstar") { "Rockstar" }
            else { "Installed apps" };
        (GameVer { launcher: launcher.into(), version: e.1.trim().to_string(), ..Default::default() }, p)
    };
    // near the top of an app's folder
    if let Some((i, p)) = list.exes.get(&exe.to_lowercase()) {
        return Some(ver_of(*i, p.clone()));
    }
    // deeper, only in apps named like the game
    let stem = exe.trim_end_matches(".exe").trim_end_matches(".EXE").to_lowercase();
    let words: Vec<&str> = stem.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| w.len() >= 4).collect();
    if words.is_empty() {
        return None;
    }
    for (i, e) in list.all.iter().enumerate() {
        let t = format!("{} {}", e.0.to_lowercase(), e.3.to_lowercase());
        if words.iter().any(|w| t.contains(w)) {
            if let Some(p) = find_file(Path::new(&e.3), exe) {
                return Some(ver_of(i, p));
            }
        }
    }
    None
}

/// The version written in an exe file's details (Properties > Details).
pub(crate) fn file_version(p: &Path) -> String {
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
    let w = wide(&p.to_string_lossy());
    unsafe {
        let n = GetFileVersionInfoSizeW(w.as_ptr(), std::ptr::null_mut());
        if n == 0 {
            return String::new();
        }
        let mut buf = vec![0u8; n as usize];
        if GetFileVersionInfoW(w.as_ptr(), 0, n, buf.as_mut_ptr() as *mut _) == 0 {
            return String::new();
        }
        let mut fi: *mut VS_FIXEDFILEINFO = std::ptr::null_mut();
        let mut len = 0u32;
        if VerQueryValueW(buf.as_ptr() as *const _, wide("\\").as_ptr(), &mut fi as *mut _ as *mut *mut _, &mut len) == 0 || fi.is_null() {
            return String::new();
        }
        let f = &*fi;
        format!("{}.{}.{}.{}", f.dwProductVersionMS >> 16, f.dwProductVersionMS & 0xFFFF, f.dwProductVersionLS >> 16,
                f.dwProductVersionLS & 0xFFFF)
    }
}

/// A game's launcher, version and Steam number, found from its exe name
/// (looked up again at most every 10 minutes).
pub fn find(exe: &str) -> GameVer {
    find_with_path(exe).0
}

/// The same, with where the game's exe is on disk (when a launcher knows).
fn found_cache() -> &'static Mutex<HashMap<String, (Instant, GameVer, Option<PathBuf>)>> {
    static C: OnceLock<Mutex<HashMap<String, (Instant, GameVer, Option<PathBuf>)>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Look again now, not from the last ten minutes (for the uninstall check).
pub fn find_fresh(exe: &str) -> (GameVer, Option<PathBuf>) {
    found_cache().lock().unwrap().remove(&exe.to_lowercase());
    find_with_path(exe)
}

pub fn find_with_path(exe: &str) -> (GameVer, Option<PathBuf>) {
    let c = found_cache();
    let key = exe.to_lowercase();
    if let Some((at, v, p)) = c.lock().unwrap().get(&key) {
        if at.elapsed() < Duration::from_secs(600) {
            return (v.clone(), p.clone());
        }
    }
    let found = steam(exe).or_else(|| epic(exe)).or_else(|| xbox(exe)).or_else(|| gog(exe)).or_else(|| installed(exe));
    let (v, path) = match found {
        Some((mut g, path)) => {
            g.exe_ver = file_version(&path);
            (g, Some(path))
        }
        None => (GameVer::default(), None),
    };
    c.lock().unwrap().insert(key, (Instant::now(), v.clone(), path.clone()));
    (v, path)
}

/// Where Steam is installed.
pub fn steam_root() -> PathBuf {
    PathBuf::from(reg_str(HKCU, r"Software\Valve\Steam", "SteamPath")
        .map(|p| p.replace('/', "\\"))
        .unwrap_or_else(|| r"C:\Program Files (x86)\Steam".into()))
}

// ---- Steam patch notes ----------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Note {
    pub t: i64,
    pub patch: bool, // tagged as patch notes, or a title that says update/patch/hotfix
    pub title: String,
    pub url: String,
}

/// Steam's news list for a game (JSON) into notes.
pub fn parse_news(json: &str) -> Vec<Note> {
    let mut out = Vec::new();
    for chunk in json.split("{\"gid\"").skip(1) {
        let title = json_str(chunk, "title").unwrap_or_default();
        let url = json_str(chunk, "url").unwrap_or_default();
        let t = chunk.find("\"date\":").and_then(|i| {
            chunk[i + 7..].trim_start().split(|c: char| !c.is_ascii_digit()).next()?.parse::<i64>().ok()
        }).unwrap_or(0);
        let tagged = chunk.find("\"tags\":").map_or(false, |i| chunk[i..].split(']').next().unwrap_or("").contains("patchnotes"));
        let tl = title.to_lowercase();
        let says = ["patch", "update", "hotfix", "hot fix", "fix"].iter().any(|w| tl.contains(w));
        if t > 0 && !title.is_empty() {
            out.push(Note { t, patch: tagged || says, title: title.trim().to_string(), url });
        }
    }
    out
}

/// GET over HTTPS (WinHTTP, Windows' own), the body as text.
fn https_get(host: &str, path: &str) -> Option<String> {
    https_bytes(host, path, false).map(|b| String::from_utf8_lossy(&b).to_string())
}

/// GET over HTTPS, the body as bytes; with `ok_only`, only a 200 answer.
pub fn https_bytes(host: &str, path: &str, ok_only: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Networking::WinHttp::*;
    unsafe {
        let s = WinHttpOpen(wide("FrameLens FPS").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0);
        if s.is_null() {
            return None;
        }
        WinHttpSetTimeouts(s, 5000, 5000, 8000, 8000);
        let c = WinHttpConnect(s, wide(host).as_ptr(), 443, 0);
        let mut body = None;
        if !c.is_null() {
            let r = WinHttpOpenRequest(c, wide("GET").as_ptr(), wide(path).as_ptr(), std::ptr::null(), std::ptr::null(),
                                       std::ptr::null(), WINHTTP_FLAG_SECURE);
            if !r.is_null() {
                let mut status = 0u32;
                let mut sl = 4u32;
                if WinHttpSendRequest(r, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) != 0
                    && WinHttpReceiveResponse(r, std::ptr::null_mut()) != 0
                    && (!ok_only || (WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, std::ptr::null(),
                                                          &mut status as *mut u32 as *mut _, &mut sl, std::ptr::null_mut()) != 0
                                     && status == 200)) {
                    let mut out: Vec<u8> = Vec::new();
                    loop {
                        let mut n = 0u32;
                        if WinHttpQueryDataAvailable(r, &mut n) == 0 || n == 0 || out.len() > 12_000_000 {
                            break;
                        }
                        let mut buf = vec![0u8; n as usize];
                        let mut got = 0u32;
                        if WinHttpReadData(r, buf.as_mut_ptr() as *mut _, n, &mut got) == 0 || got == 0 {
                            break;
                        }
                        out.extend_from_slice(&buf[..got as usize]);
                    }
                    body = Some(out);
                }
                WinHttpCloseHandle(r);
            }
            WinHttpCloseHandle(c);
        }
        WinHttpCloseHandle(s);
        body
    }
}

/// The game's latest official news from Steam (patch notes and others).
pub fn steam_notes(appid: &str) -> Vec<Note> {
    if appid.is_empty() || !appid.chars().all(|c| c.is_ascii_digit()) {
        return Vec::new();
    }
    let path = format!("/ISteamNews/GetNewsForApp/v2/?appid={appid}&count=20&maxlength=1&feeds=steam_community_announcements&format=json");
    https_get("api.steampowered.com", &path).map(|b| parse_news(&b)).unwrap_or_default()
}


/// Windows' own "apps use light mode" choice (read only, checked every few seconds).
pub fn windows_light() -> bool {
    static AT: std::sync::Mutex<Option<(std::time::Instant, bool)>> = std::sync::Mutex::new(None);
    let mut g = AT.lock().unwrap();
    if let Some((t, v)) = *g {
        if t.elapsed().as_secs() < 5 {
            return v;
        }
    }
    let v = reg_dword(windows_sys::Win32::System::Registry::HKEY_CURRENT_USER,
                      "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "AppsUseLightTheme") == Some(1);
    *g = Some((std::time::Instant::now(), v));
    v
}
