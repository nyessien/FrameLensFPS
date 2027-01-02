// Installed games: what each launcher says is on this PC, joined with the
// games FrameLens has seen you play, plus each Steam game's store details
// (release date, developer, system requirements).
//
// Nothing here touches any game. The list comes from the files launchers
// keep on disk (Steam's app manifests, Epic's manifests, the Xbox app's
// game folders, GOG's registry entries). Store details come from Steam's
// public store service, which is only told the game's Steam number, and are
// kept for a week in %APPDATA%\FrameLens FPS\games.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE as HKLM;

#[derive(Clone, Default, Debug)]
pub struct Game {
    pub key: String,      // History key when played, else "steam 123" / the exe's key
    pub title: String,
    pub launcher: String, // Steam, Epic, Xbox, GOG ("" when only seen played)
    pub appid: String,
    pub version: String,
    pub size_gb: Option<f64>,
    pub folder: String,
    pub played: f32, // seconds
    pub last: i64,   // last played (0: never with FrameLens)
    pub exes: Vec<String>, // every exe the launcher lists for it, as keys
    pub store_id: String,  // Epic catalog item, GOG product number, Microsoft Store id
}

// ---- the list ------------------------------------------------------------------------------

struct Scan {
    at: Option<Instant>,
    busy: bool,
    list: Arc<Vec<Game>>,
}

fn scan_state() -> &'static Mutex<Scan> {
    static S: OnceLock<Mutex<Scan>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Scan { at: None, busy: false, list: Arc::new(Vec::new()) }))
}

/// Installed games, played most recently first, then by name. The launchers'
/// files are read again in the background at most once a minute.
pub fn list() -> Arc<Vec<Game>> {
    let mut s = scan_state().lock().unwrap();
    if !s.busy && s.at.map_or(true, |t| t.elapsed() > Duration::from_secs(60)) {
        s.busy = true;
        std::thread::spawn(|| {
            let v = build_list();
            let mut s = scan_state().lock().unwrap();
            s.list = Arc::new(v);
            s.at = Some(Instant::now());
            s.busy = false;
        });
    }
    s.list.clone()
}

/// The list as last read, for the game picker: read once if it never has
/// been, but never again from here, so nothing is read from disk while a
/// game runs just for picking it.
pub fn cached() -> Arc<Vec<Game>> {
    let started = { let s = scan_state().lock().unwrap(); s.at.is_some() || s.busy };
    if !started {
        return list();
    }
    scan_state().lock().unwrap().list.clone()
}

/// Read the launchers' files again on the next look (after an uninstall check).
pub fn refresh() {
    scan_state().lock().unwrap().at = None;
}

pub fn scanning() -> bool {
    let s = scan_state().lock().unwrap();
    s.busy && s.at.is_none()
}

fn build_list() -> Vec<Game> {
    let mut found = scan_installed();
    let mut known = seen_load();
    let running = crate::settings::running_game();
    // games played with FrameLens: their History key, play time and title
    let mut out: Vec<Game> = Vec::new();
    for h in crate::history::games().iter() {
        if h.key.is_empty() || crate::settings::is_gone(&h.key) {
            continue;
        }
        let ss = crate::history::load(&h.key);
        let last = ss.last();
        let exe = last.map(|s| s.exe.clone()).unwrap_or_default();
        let appid = ss.iter().rev().map(|s| s.appid.clone()).find(|a| !a.is_empty()).unwrap_or_default();
        // the launcher's entry for it, by Steam number or exe name
        let ek = crate::history::key_of(&exe);
        let eb = base_key(&ek);
        let pos = found.iter().position(|f| (!appid.is_empty() && f.appid == appid)
            || (!exe.is_empty() && (f.key == ek || f.exes.contains(&ek)
                || (!eb.is_empty() && (base_key(&f.key) == eb || f.exes.iter().any(|x| base_key(x) == eb))))))
            // the same game under the same launcher, by its name
            .or_else(|| {
                let gv = crate::patches::find(&exe);
                found.iter().position(|f| !gv.launcher.is_empty() && f.launcher == gv.launcher && same_title(&f.title, &h.title))
            })
            // a short name inside a launcher's longer one ("Zau" in "Tales of
            // Kenzera ZAU"), when the exe is named for it too
            .or_else(|| found.iter().position(|f| title_within(&h.title, &f.title) && !eb.is_empty()
                && words(&h.title).iter().any(|w| eb.starts_with(w.as_str()))));
        let mut g = match pos {
            Some(i) => found.remove(i),
            None => {
                // on no launcher's list (uninstalled, or from a launcher
                // FrameLens doesn't read, like the EA app): listed only when
                // its exe is still on the PC, or it's running now. Its History
                // and Benchmark records stay either way.
                let (gv, path) = if exe.is_empty() { Default::default() } else { crate::patches::find_fresh(&exe) };
                // (or its folder from when a launcher last listed it)
                // (a folder that still holds a game exe: an uninstall often
                // leaves saves and settings behind in it)
                let kept = known.iter().find(|s| s.0 == h.key && std::path::Path::new(&s.1).is_dir()
                    && !folder_exes(std::path::Path::new(&s.1)).is_empty()).cloned();
                let here = running.as_deref() == Some(h.key.as_str())
                    || path.as_ref().map_or(false, |p| p.exists())
                    || kept.is_some();
                if !here {
                    continue;
                }
                Game {
                    folder: kept.as_ref().map(|s| s.1.clone()).unwrap_or_default(),
                    launcher: if gv.launcher.is_empty() { kept.map(|s| s.2).unwrap_or_default() } else { gv.launcher.clone() },
                    appid: if appid.is_empty() { gv.appid.clone() } else { appid.clone() },
                    version: if !gv.version.is_empty() { gv.version.clone() } else { gv.exe_ver.clone() },
                    ..Default::default()
                }
            }
        };
        g.key = h.key.clone();
        // the launcher's full name when the played one is its short form
        if !title_within(&h.title, &g.title) {
            g.title = h.title.clone();
        }
        // remember where it was found, for when a launcher stops listing it
        if !g.folder.is_empty() {
            known.retain(|s| s.0 != g.key);
            known.push((g.key.clone(), g.folder.clone(), g.launcher.clone()));
        }
        g.played = h.secs;
        g.last = h.last;
        if !exe.is_empty() {
            crate::art::note_exe(&exe);
        }
        out.push(g);
    }
    // the same game kept under two records (its exe changed, or it was
    // found running before its launcher listed it): one row, with the
    // launcher's details and both records' play time
    let mut i = 0;
    while i < out.len() {
        let twin = (0..i).find(|&j| same_title(&out[j].title, &out[i].title)
            && (out[j].launcher.is_empty() || out[i].launcher.is_empty() || out[j].launcher == out[i].launcher));
        let Some(j) = twin else {
            i += 1;
            continue;
        };
        let g = out.remove(i);
        let m = out[j].clone();
        let (mut keep, other) = if m.launcher.is_empty() && !g.launcher.is_empty() { (g, m) } else { (m, g) };
        // the key opens its History and profile: the one with a profile,
        // else the record played last
        let has_prof = |k: &str| crate::settings::profile_of(k).is_some();
        let use_other = if has_prof(&keep.key) != has_prof(&other.key) { has_prof(&other.key) } else { other.last > keep.last };
        let other_key = if use_other { std::mem::replace(&mut keep.key, other.key.clone()) } else { other.key.clone() };
        keep.played += other.played;
        keep.last = keep.last.max(other.last);
        for e in std::iter::once(other_key).chain(other.exes.into_iter()) {
            if !e.is_empty() && !keep.exes.contains(&e) {
                keep.exes.push(e);
            }
        }
        out[j] = keep;
    }
    seen_save(&known);
    found.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    out.extend(found);
    // every game in the list has its own key, so a click opens that game
    let mut seen: Vec<String> = Vec::new();
    for g in out.iter_mut() {
        let mut k = g.key.clone();
        let mut n = 2;
        while seen.contains(&k) {
            k = format!("{} {n}", g.key);
            n += 1;
        }
        g.key = k.clone();
        seen.push(k);
        crate::online::note(g);
    }
    out
}

/// Steam tools and runtimes that aren't games.
fn steam_tool(appid: &str, name: &str) -> bool {
    const IDS: [&str; 8] = ["228980", "1070560", "1391110", "1628350", "1493710", "250820", "1826330", "2180100"];
    let n = name.to_lowercase();
    IDS.contains(&appid) || n.contains("redistributable") || n.contains("steam linux runtime") || n.starts_with("proton")
        || n.contains("steamworks") || n == "steamvr" || n.contains("dedicated server")
}

pub(crate) fn scan_installed() -> Vec<Game> {
    let mut out = Vec::new();
    // Steam: every library's app manifests
    let root = crate::patches::steam_root();
    let mut libs = vec![root.clone()];
    if let Ok(t) = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
        for (k, v) in crate::patches::vdf_values(&t) {
            if k == "path" {
                libs.push(PathBuf::from(v));
            }
        }
    }
    let mut seen_libs: Vec<String> = Vec::new();
    for lib in libs {
        let id = lib.to_string_lossy().to_lowercase().trim_end_matches('\\').to_string();
        if seen_libs.contains(&id) {
            continue;
        }
        seen_libs.push(id);
        let apps = lib.join("steamapps");
        let Ok(rd) = fs::read_dir(&apps) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
                continue;
            }
            let Ok(t) = fs::read_to_string(e.path()) else { continue };
            let v: HashMap<String, String> = crate::patches::vdf_values(&t).into_iter().map(|(a, b)| (a.to_lowercase(), b)).collect();
            let appid = v.get("appid").cloned().unwrap_or_default();
            let name = v.get("name").cloned().unwrap_or_default();
            if appid.is_empty() || name.is_empty() || steam_tool(&appid, &name) {
                continue;
            }
            let folder = v.get("installdir").map(|d| apps.join("common").join(d).to_string_lossy().to_string()).unwrap_or_default();
            out.push(Game {
                key: format!("steam {appid}"),
                title: name,
                launcher: "Steam".into(),
                version: v.get("buildid").map(|b| format!("build {b}")).unwrap_or_default(),
                size_gb: v.get("sizeondisk").and_then(|s| s.parse::<f64>().ok()).filter(|s| *s > 0.0).map(|s| s / 1e9),
                folder,
                appid,
                ..Default::default()
            });
        }
    }
    // Epic: its manifests
    if let Ok(rd) = fs::read_dir(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests") {
        for e in rd.flatten() {
            if !e.file_name().to_string_lossy().ends_with(".item") {
                continue;
            }
            let Ok(t) = fs::read_to_string(e.path()) else { continue };
            let title = crate::patches::json_str(&t, "DisplayName").unwrap_or_default();
            let exe = crate::patches::json_str(&t, "LaunchExecutable").unwrap_or_default();
            if title.is_empty() || exe.is_empty() {
                continue;
            }
            let exe_name = exe.replace('/', "\\").rsplit('\\').next().unwrap_or("").to_string();
            crate::art::note_exe(&exe_name);
            out.push(Game {
                key: crate::history::key_of(&exe_name),
                title,
                launcher: "Epic".into(),
                version: crate::patches::json_str(&t, "AppVersionString").unwrap_or_default(),
                size_gb: json_num(&t, "InstallSize").filter(|s| *s > 0.0).map(|s| s / 1e9),
                folder: crate::patches::json_str(&t, "InstallLocation").unwrap_or_default(),
                store_id: crate::patches::json_str(&t, "CatalogItemId").unwrap_or_default(),
                ..Default::default()
            });
        }
    }
    // Xbox app: X:\XboxGames\<game>\Content
    for d in b'C'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\XboxGames", d as char));
        let Ok(rd) = fs::read_dir(&root) else { continue };
        for e in rd.flatten() {
            let content = e.path().join("Content");
            let cfg = fs::read_to_string(content.join("MicrosoftGame.config")).unwrap_or_default();
            let man = fs::read_to_string(content.join("appxmanifest.xml")).unwrap_or_default();
            if cfg.is_empty() && man.is_empty() {
                continue;
            }
            // every exe the game lists; Xbox games usually start with a small
            // launcher (gamelaunchhelper.exe) before the game itself
            let mut all: Vec<String> = xml_attrs(&cfg, "<Executable ", "Name");
            all.extend(xml_attrs(&man, "<Application ", "Executable"));
            let all: Vec<String> = all.iter().map(|e| e.replace('/', "\\").rsplit('\\').next().unwrap_or("").to_string())
                .filter(|e| !e.is_empty()).collect();
            let exe_name = all.iter().find(|e| !is_helper(e)).or_else(|| all.first()).cloned().unwrap_or_default();
            let exes: Vec<String> = all.iter().filter(|e| !is_helper(e)).map(|e| crate::history::key_of(e)).collect();
            let mut title = xml_attr(&cfg, "<ShellVisuals", "DefaultDisplayName").unwrap_or_default();
            if title.is_empty() || title.starts_with("ms-resource") {
                title = e.file_name().to_string_lossy().to_string();
            }
            if !exe_name.is_empty() {
                crate::art::note_exe(&exe_name);
            }
            out.push(Game {
                key: if exe_name.is_empty() { format!("xbox {}", e.file_name().to_string_lossy().to_lowercase()) } else { crate::history::key_of(&exe_name) },
                title,
                launcher: "Xbox".into(),
                version: xml_attr(&man, "<Identity", "Version").or_else(|| xml_attr(&cfg, "<Identity", "Version")).unwrap_or_default(),
                folder: content.to_string_lossy().to_string(),
                exes,
                store_id: tag_text(&cfg, "StoreId").unwrap_or_default(),
                ..Default::default()
            });
        }
    }
    // GOG: its registry entries
    let base = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    for id in crate::patches::reg_subkeys(HKLM, base) {
        let k = format!(r"{base}\{id}");
        let title = crate::patches::reg_str(HKLM, &k, "gameName").unwrap_or_default();
        let exe = crate::patches::reg_str(HKLM, &k, "exe").unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let exe_name = exe.rsplit('\\').next().unwrap_or("").to_string();
        if !exe_name.is_empty() {
            crate::art::note_exe(&exe_name);
        }
        out.push(Game {
            key: if exe_name.is_empty() { format!("gog {id}") } else { crate::history::key_of(&exe_name) },
            title,
            launcher: "GOG".into(),
            version: crate::patches::reg_str(HKLM, &k, "ver").unwrap_or_default(),
            folder: crate::patches::reg_str(HKLM, &k, "path").unwrap_or_default(),
            store_id: crate::patches::reg_str(HKLM, &k, "gameID").unwrap_or_else(|| id.clone()),
            ..Default::default()
        });
    }
    more_launchers(&mut out);
    out
}

/// A game folder's exes (its top two levels), as keys, the game's own first:
/// helpers, installers and crash reporters are left out. Only the folder's
/// listing is read; no exe is opened.
pub(crate) fn folder_exes(dir: &std::path::Path) -> Vec<String> {
    let mut found: Vec<(u64, String)> = Vec::new();
    let mut walk = vec![(dir.to_path_buf(), 0)];
    while let Some((d, depth)) = walk.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            let Ok(md) = e.metadata() else { continue };
            if md.is_dir() {
                // two levels, and deeper along an engine's binaries folders
                // (Unreal's Binaries\Win64 holds its real exe)
                let dn = e.file_name().to_string_lossy().to_lowercase();
                let engine = ["binaries", "win64", "wingdk", "x64", "bin", "game"].contains(&dn.as_str());
                if depth < 2 || (engine && depth < 5) {
                    walk.push((path, depth + 1));
                }
                continue;
            }
            let n = e.file_name().to_string_lossy().to_string();
            let l = n.to_lowercase();
            if !l.ends_with(".exe") || is_helper(&n)
                || ["unins", "setup", "crash", "report", "redist", "vc_", "dxsetup", "ue4prereq", "uninstall", "install", "cefprocess", "webhelper", "launcherpatcher"].iter().any(|w| l.contains(w)) {
                continue;
            }
            found.push((md.len(), crate::history::key_of(&n)));
        }
    }
    // the biggest first: a game's own exe is nearly always its largest
    found.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<String> = Vec::new();
    for (_, k) in found {
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

/// A game from a launcher that lists only its folder: named after the
/// folder, keyed by its main exe.
fn from_folder(launcher: &str, title: &str, folder: &str, id: &str) -> Option<Game> {
    let dir = PathBuf::from(folder.trim_start_matches(r"\\?\").trim_end_matches(['\\', '/']));
    if !dir.is_dir() {
        return None;
    }
    let title = if title.is_empty() { dir.file_name()?.to_string_lossy().to_string() } else { title.to_string() };
    let exes = folder_exes(&dir);
    Some(Game {
        key: exes.first().cloned().unwrap_or_else(|| format!("{} {}", launcher.to_lowercase(), id.to_lowercase())),
        title,
        launcher: launcher.into(),
        folder: dir.to_string_lossy().to_string(),
        exes,
        ..Default::default()
    })
}

/// The EA app's library folders: the install folders named in its settings
/// files (%LOCALAPPDATA%\Electronic Arts\EA Desktop\*.ini), and its usual
/// default. Read only.
fn ea_library_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![PathBuf::from(r"C:\Program Files\EA Games")];
    if let Ok(la) = std::env::var("LOCALAPPDATA") {
        let d = PathBuf::from(la).join("Electronic Arts").join("EA Desktop");
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !n.ends_with(".ini") {
                continue;
            }
            for line in fs::read_to_string(e.path()).unwrap_or_default().lines() {
                let Some((k, val)) = line.split_once('=') else { continue };
                let k = k.trim().to_lowercase();
                if k.contains("downloadinplacedir") || k.contains("installpath") || k.contains("installdir") {
                    let p = PathBuf::from(val.trim().trim_matches('"'));
                    if p.is_dir() && !v.iter().any(|o| o.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy())) {
                        v.push(p);
                    }
                }
            }
        }
    }
    v
}

// ---- remembered folders --------------------------------------------------------------------

/// Where each played game was last found on a launcher's list: its History
/// key, folder and launcher, one a line, in FrameLens's own app data. A game
/// that drops off every list stays listed while that folder is still there.
fn seen_path() -> Option<PathBuf> {
    crate::history::dir().map(|d| d.with_file_name("games seen.txt"))
}

fn seen_load() -> Vec<(String, String, String)> {
    let Some(p) = seen_path() else { return Vec::new() };
    fs::read_to_string(p).unwrap_or_default().lines().filter_map(|l| {
        let mut it = l.split('\t');
        Some((it.next()?.to_string(), it.next()?.to_string(), it.next().unwrap_or("").to_string()))
    }).collect()
}

fn seen_save(v: &[(String, String, String)]) {
    if let Some(p) = seen_path() {
        let t: String = v.iter().map(|(k, f, l)| format!("{k}\t{f}\t{l}\n")).collect();
        if fs::read_to_string(&p).ok().as_deref() != Some(t.as_str()) {
            let _ = fs::write(p, t);
        }
    }
}

/// Ubisoft Connect, Battle.net, the EA app and Game Pass games installed
/// outside XboxGames: each from what its launcher keeps in the registry or
/// on disk, read only. The EA app's own list is encrypted, so only the
/// registry entries its games write are used.
fn more_launchers(out: &mut Vec<Game>) {
    let add = |g: Option<Game>, out: &mut Vec<Game>| {
        if let Some(g) = g {
            let f = g.folder.to_lowercase();
            if !out.iter().any(|o| o.folder.to_lowercase() == f || same_title(&o.title, &g.title)) {
                out.push(g);
            }
        }
    };
    // Ubisoft Connect: Launcher\Installs\<id>, InstallDir
    let base = r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";
    for id in crate::patches::reg_subkeys(HKLM, base) {
        if let Some(dir) = crate::patches::reg_str(HKLM, &format!(r"{base}\{id}"), "InstallDir") {
            add(from_folder("Ubisoft", "", &dir, &id), out);
        }
    }
    // Battle.net: its agent's product list, for the install folders it names
    if let Ok(b) = fs::read(r"C:\ProgramData\Battle.net\Agent\product.db") {
        for dir in battlenet_dirs(&b) {
            add(from_folder("Battle.net", "", &dir, &dir), out);
        }
    }
    // EA app (and Origin): each game's registry entry, Install Dir
    for base in [r"SOFTWARE\WOW6432Node\Electronic Arts", r"SOFTWARE\WOW6432Node\EA Games"] {
        for name in crate::patches::reg_subkeys(HKLM, base) {
            let k = format!(r"{base}\{name}");
            let dir = crate::patches::reg_str(HKLM, &k, "Install Dir").or_else(|| crate::patches::reg_str(HKLM, &k, "InstallDir"));
            if let Some(dir) = dir {
                if name.eq_ignore_ascii_case("EA Desktop") || name.eq_ignore_ascii_case("EA Core") {
                    continue;
                }
                add(from_folder("EA", &name, &dir, &name), out);
            }
        }
    }
    // EA app: the library folders in its settings file (plain text; only its
    // game list is encrypted). Every game it installs has an __Installer
    // folder, whoever published it (EA Originals and partner games write
    // their registry entries under the studio's name, not EA's)
    for lib in ea_library_dirs() {
        let Ok(rd) = fs::read_dir(&lib) else { continue };
        for e in rd.flatten() {
            let d = e.path();
            if d.join("__Installer").is_dir() {
                let name = e.file_name().to_string_lossy().to_string();
                add(from_folder("EA", "", &d.to_string_lossy(), &name), out);
            }
        }
    }
    // and Windows' list of installed programs: an EA app game registers its
    // uninstaller there with its folder (the same __Installer test)
    for base in [r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall", r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"] {
        for id in crate::patches::reg_subkeys(HKLM, base) {
            let k = format!(r"{base}\{id}");
            let Some(loc) = crate::patches::reg_str(HKLM, &k, "InstallLocation") else { continue };
            let dir = PathBuf::from(loc.trim_matches('"'));
            if !loc.is_empty() && dir.join("__Installer").is_dir() {
                let name = crate::patches::reg_str(HKLM, &k, "DisplayName").unwrap_or_default();
                add(from_folder("EA", &name, &dir.to_string_lossy(), &id), out);
            }
        }
    }
    // Game Pass and Microsoft Store games anywhere (not only X:\XboxGames)
    let base = r"SOFTWARE\Microsoft\GamingServices\PackageRepository\Root";
    for g in crate::patches::reg_subkeys(HKLM, base) {
        let gk = format!(r"{base}\{g}");
        for pkg in crate::patches::reg_subkeys(HKLM, &gk) {
            let Some(root) = crate::patches::reg_str(HKLM, &format!(r"{gk}\{pkg}"), "Root") else { continue };
            let dir = PathBuf::from(root.trim_start_matches(r"\\?\"));
            let cfg = fs::read_to_string(dir.join("MicrosoftGame.config")).unwrap_or_default();
            if cfg.is_empty() {
                continue;
            }
            let mut title = xml_attr(&cfg, "<ShellVisuals", "DefaultDisplayName").unwrap_or_default();
            if title.is_empty() || title.starts_with("ms-resource") {
                title = pkg.split('_').next().unwrap_or(&pkg).to_string();
            }
            let mut g = from_folder("Xbox", &title, &dir.to_string_lossy(), &pkg);
            if let Some(g) = g.as_mut() {
                let named: Vec<String> = xml_attrs(&cfg, "<Executable ", "Name").iter()
                    .map(|e| e.replace('/', "\\").rsplit('\\').next().unwrap_or("").to_string())
                    .filter(|e| !e.is_empty() && !is_helper(e)).map(|e| crate::history::key_of(&e)).collect();
                if let Some(first) = named.first() {
                    g.key = first.clone();
                    g.exes = named;
                }
                g.store_id = tag_text(&cfg, "StoreId").unwrap_or_default();
            }
            add(g, out);
        }
    }
}

/// The install folders Battle.net's product list names: its paths are plain
/// text inside the list ("C:/Program Files (x86)/Diablo IV").
fn battlenet_dirs(b: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i + 3 < b.len() {
        // a drive path: a letter, ':' and a slash
        if b[i].is_ascii_alphabetic() && b[i + 1] == b':' && (b[i + 2] == b'/' || b[i + 2] == b'\\') {
            let mut j = i;
            while j < b.len() && b[j] >= 0x20 && b[j] < 0x7F {
                j += 1;
            }
            let p = String::from_utf8_lossy(&b[i..j]).replace('/', "\\");
            let p = p.trim_end_matches('\\').to_string();
            // the agent's own folders and the launcher itself aren't games
            let l = p.to_lowercase();
            if p.len() > 4 && !l.contains("battle.net") && !l.contains("programdata") && !out.iter().any(|o| o.eq_ignore_ascii_case(&p)) {
                out.push(p);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// `<Tag>text</Tag>` in an XML file.
fn tag_text(t: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let i = t.find(&open)? + open.len();
    let rest = t.get(i..)?;
    let end = rest.find('<')?;
    let v = rest.get(..end)?.trim();
    if v.is_empty() { None } else { Some(v.to_string()) }
}

fn json_num(text: &str, key: &str) -> Option<f64> {
    let k = format!("\"{key}\"");
    let i = text.find(&k)? + k.len();
    let rest = text[i..].trim_start().strip_prefix(':')?.trim_start();
    let n: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    n.parse().ok()
}

/// Every value of `attr` on every `tag` element.
fn xml_attrs(text: &str, tag: &str, attr: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(tag) {
        let tail = &rest[i..];
        if let Some(v) = xml_attr(tail, tag, attr) {
            out.push(v);
        }
        rest = &tail[tag.len()..];
    }
    out
}

/// Small launchers that start the real game, never the game itself.
fn is_helper(exe: &str) -> bool {
    let e = exe.to_lowercase();
    e == "gamelaunchhelper.exe" || e == "gamelaunchhelper"
}

/// Titles compared loosely: "Gears of War: E-Day" = "gears of war e day".
/// A title's words, lower case, letters and digits only.
fn words(t: &str) -> Vec<String> {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// The long title ends with the short one ("Tales of Kenzera ZAU" and
/// "Zau"), and it's not a tiny word that could match anything. "Alan Wake"
/// isn't within "Alan Wake 2": a sequel's number ends the long one.
fn title_within(short: &str, long: &str) -> bool {
    let (a, b) = (words(short), words(long));
    !a.is_empty() && a.len() < b.len() && a.iter().map(|w| w.len()).sum::<usize>() >= 3 && b.ends_with(&a)
}

/// An exe's key without an engine's build tail: "zau-win64-shipping" and
/// "zau" are the same game.
pub(crate) fn base_key(k: &str) -> String {
    let mut s = k.to_lowercase();
    for t in ["-win64-shipping", "-wingdk-shipping", "-wingdk-test", "-win64-test", "-shipping", "_dx12", "_dx11", "-dx12", "-dx11", "_x64", "-x64"] {
        if let Some(r) = s.strip_suffix(t) {
            s = r.to_string();
        }
    }
    s.trim().to_string()
}

#[cfg(test)]
mod match_tests {
    #[test]
    fn short_titles_and_engine_exes() {
        assert_eq!(super::base_key("zau-win64-shipping"), "zau");
        assert!(super::title_within("Zau", "Tales of Kenzera ZAU"));
        assert!(!super::title_within("Doom", "Doom"));
        assert!(!super::title_within("Go", "Go Go Town"));
        assert!(!super::title_within("Alan Wake", "Alan Wake 2"));
    }
}

pub fn same_title(a: &str, b: &str) -> bool {
    let n = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (a, b) = (n(a), n(b));
    !a.is_empty() && a == b
}

fn xml_attr(text: &str, tag: &str, attr: &str) -> Option<String> {
    let i = text.find(tag)?;
    let tail = &text[i..];
    let end = tail.find('>').unwrap_or(tail.len());
    let el = &tail[..end];
    let a = format!("{attr}=\"");
    let j = el.find(&a)? + a.len();
    let v = el[j..].split('"').next()?.to_string();
    (!v.is_empty()).then_some(v)
}

// ---- Steam store details --------------------------------------------------------------------

#[derive(Clone, Default, Debug)]
pub struct Details {
    pub release: String,
    pub developer: String,
    pub publisher: String,
    pub min: Vec<(String, String)>, // (label, text)
    pub rec: Vec<(String, String)>,
}

enum Slot {
    Waiting,
    Done(Option<Arc<Details>>),
}

fn details_state() -> &'static Mutex<HashMap<String, Slot>> {
    static S: OnceLock<Mutex<HashMap<String, Slot>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn queue() -> &'static Mutex<(std::collections::VecDeque<String>, bool)> {
    static Q: OnceLock<Mutex<(std::collections::VecDeque<String>, bool)>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new((std::collections::VecDeque::new(), false)))
}

/// Ask for a game's details: `now` puts it first in line.
fn ask(appid: &str, now: bool) {
    let mut m = details_state().lock().unwrap();
    if m.contains_key(appid) {
        if now {
            // already waiting in line: move it to the front
            let mut q = queue().lock().unwrap();
            if let Some(i) = q.0.iter().position(|x| x == appid) {
                let id = q.0.remove(i).unwrap();
                q.0.push_front(id);
            }
        }
        return;
    }
    m.insert(appid.to_string(), Slot::Waiting);
    let mut q = queue().lock().unwrap();
    if now { q.0.push_front(appid.to_string()) } else { q.0.push_back(appid.to_string()) }
    if !q.1 {
        q.1 = true;
        std::thread::spawn(|| loop {
            let next = queue().lock().unwrap().0.pop_front();
            let Some(id) = next else {
                std::thread::sleep(Duration::from_millis(300));
                continue;
            };
            let (d, asked_steam) = fetch(&id);
            details_state().lock().unwrap().insert(id, Slot::Done(d.map(Arc::new)));
            if asked_steam {
                // gently: Steam's store allows a couple of hundred asks every few minutes
                std::thread::sleep(Duration::from_millis(1500));
            }
        });
    }
}

/// A Steam game's store details: Some(None) when Steam has none, None while
/// they're being fetched (the window redraws, so they appear once ready).
pub fn details(appid: &str) -> Option<Option<Arc<Details>>> {
    if appid.is_empty() || !appid.chars().all(|c| c.is_ascii_digit()) {
        return Some(None);
    }
    if let Some(Slot::Done(d)) = details_state().lock().unwrap().get(appid) {
        return Some(d.clone());
    }
    ask(appid, true);
    None
}

/// The details if already known; otherwise they're fetched in the background,
/// after anything asked for directly.
pub fn peek(appid: &str) -> Option<Arc<Details>> {
    if appid.is_empty() || !appid.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if let Some(Slot::Done(d)) = details_state().lock().unwrap().get(appid) {
        return d.clone();
    }
    ask(appid, false);
    None
}

fn cache_file(appid: &str) -> Option<PathBuf> {
    std::env::var("APPDATA").ok().map(|a| PathBuf::from(a).join("FrameLens FPS").join("games").join(format!("steam {appid}.json")))
}

/// The details, and whether Steam was asked (rather than the saved copy).
fn fetch(appid: &str) -> (Option<Details>, bool) {
    let Some(f) = cache_file(appid) else { return (None, false) };
    let mut asked = false;
    let fresh = fs::metadata(&f).and_then(|m| m.modified()).ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok()).map_or(false, |d| d < Duration::from_secs(7 * 86400));
    let mut text = if fresh { fs::read_to_string(&f).unwrap_or_default() } else { String::new() };
    if text.is_empty() {
        asked = true;
        let path = format!("/api/appdetails?appids={appid}&l=english&cc=gb");
        if let Some(b) = crate::patches::https_bytes("store.steampowered.com", &path, true) {
            text = String::from_utf8_lossy(&b).to_string();
            if text.contains("\"success\":true") {
                if let Some(d) = f.parent() {
                    let _ = fs::create_dir_all(d);
                }
                let _ = crate::write_safe(&f, &text);
            }
        }
        if text.is_empty() {
            // offline: an older copy is better than nothing
            text = fs::read_to_string(&f).unwrap_or_default();
        }
    }
    (parse_details(&text), asked)
}

pub fn parse_details(text: &str) -> Option<Details> {
    if !text.contains("\"success\":true") {
        return None;
    }
    let after = |key: &str| text.find(&format!("\"{key}\"")).map(|i| &text[i..]);
    let mut d = Details::default();
    if let Some(t) = after("release_date") {
        d.release = crate::patches::json_str(t, "date").unwrap_or_default();
    }
    d.developer = after("developers").and_then(first_in_array).unwrap_or_default();
    d.publisher = after("publishers").and_then(first_in_array).unwrap_or_default();
    if let Some(t) = after("pc_requirements") {
        // only inside the PC object (mac and linux follow it)
        let end = t.find("\"mac_requirements\"").or_else(|| t.find("\"linux_requirements\"")).unwrap_or(t.len());
        let t = &t[..end];
        if let Some(h) = crate::patches::json_str(t, "minimum") {
            d.min = req_rows(&h);
        }
        if let Some(h) = crate::patches::json_str(t, "recommended") {
            d.rec = req_rows(&h);
        }
    }
    Some(d)
}

fn first_in_array(t: &str) -> Option<String> {
    let i = t.find('[')?;
    let rest = t[i + 1..].trim_start().strip_prefix('"')?;
    Some(crate::patches::unescape(rest).0)
}

/// The store's requirements (a small HTML list) as label and text rows.
fn req_rows(html: &str) -> Vec<(String, String)> {
    let h = html.replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n").replace("</li>", "\n");
    let mut plain = String::new();
    let mut in_tag = false;
    for c in h.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => plain.push(c),
            _ => {}
        }
    }
    let plain = plain.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<")
        .replace("&gt;", ">").replace("&nbsp;", " ").replace("&reg;", "\u{ae}").replace("&trade;", "\u{2122}");
    let mut rows: Vec<(String, String)> = Vec::new();
    for line in plain.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let low = l.to_lowercase();
        // said for nearly every game: not worth a row
        if low.starts_with("requires a 64-bit processor") {
            continue;
        }
        if low.starts_with("minimum") || low.starts_with("recommended") {
            // "Minimum:" heading, or "Requires a 64-bit processor..." note after it
            if let Some((_, rest)) = l.split_once(':') {
                let r = rest.trim();
                if !r.is_empty() {
                    rows.push(("Notes".into(), r.to_string()));
                }
            }
            continue;
        }
        match l.split_once(':') {
            Some((a, b)) if a.len() <= 22 && !b.trim().is_empty() => rows.push((label(a.trim()), b.trim().to_string())),
            _ => rows.push(("Notes".into(), l.to_string())),
        }
    }
    // one notes row at most, at the end
    let notes: Vec<String> = rows.iter().filter(|r| r.0 == "Notes").map(|r| r.1.clone()).collect();
    rows.retain(|r| r.0 != "Notes");
    if !notes.is_empty() {
        rows.push(("Notes".into(), notes.join(" ")));
    }
    rows
}

pub(crate) fn label(a: &str) -> String {
    match a.to_lowercase().as_str() {
        "os" | "os *" | "operating system" | "system" => "OS".into(),
        "processor" | "cpu" => "Processor".into(),
        "memory" | "ram" | "system memory" => "Memory".into(),
        "graphics" | "video card" | "video" | "gpu" => "Graphics".into(),
        "storage" | "hard drive" | "hard disk space" | "disk space" => "Storage".into(),
        "sound card" | "sound" => "Sound".into(),
        "additional notes" => "Notes".into(),
        _ => a.to_string(),
    }
}

/// The rows to show, in a fixed order: (label, minimum, recommended).
pub fn rows(d: &Details) -> Vec<(String, String, String)> {
    let order = ["OS", "Processor", "Memory", "Graphics", "DirectX", "Storage", "Network", "Sound", "Notes"];
    let mut out = Vec::new();
    let get = |v: &Vec<(String, String)>, l: &str| v.iter().find(|r| r.0 == l).map(|r| r.1.clone()).unwrap_or_default();
    for l in order {
        let (a, b) = (get(&d.min, l), get(&d.rec, l));
        if !a.is_empty() || !b.is_empty() {
            out.push((l.to_string(), a, b));
        }
    }
    for r in d.min.iter().chain(d.rec.iter()) {
        if !order.contains(&r.0.as_str()) && !out.iter().any(|o| o.0 == r.0) {
            out.push((r.0.clone(), get(&d.min, &r.0), get(&d.rec, &r.0)));
        }
    }
    out
}

// ---- against your PC --------------------------------------------------------------------------

/// What your PC has for a row, and whether it meets the text: Some(true)
/// meets, Some(false) falls short, None when FrameLens can't be sure (a
/// different make of chip, or a name it can't read).
pub fn yours(labelv: &str, need: &str) -> (String, Option<bool>) {
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    match labelv {
        "Processor" => (short_cpu(&hw.cpu_full), if need.is_empty() { None } else { cpu_meets(&hw.cpu_full, need) }),
        "Graphics" => (short_gpu(&hw.gpu_full, hw.gpu_vram_gb), if need.is_empty() { None } else { gpu_meets(&hw.gpu_full, hw.gpu_vram_gb, need) }),
        "Memory" => {
            let have = hw.ram_gb;
            let want = gb_in(need);
            (have.map(|g| format!("{g:.0} GB")).unwrap_or_default(), match (have, want) { (Some(h), Some(w)) => Some(h + 0.6 >= w), _ => None })
        }
        "OS" => {
            let b: u32 = crate::patches::os_build().split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0);
            let name = if b >= 22000 { "Windows 11" } else if b > 0 { "Windows 10" } else { "" };
            let n = need.to_lowercase();
            let ok = if b == 0 || n.is_empty() { None } else if n.contains("11") && !n.contains("10") { Some(b >= 22000) }
                else if n.contains("windows") { Some(true) } else { None };
            (name.into(), ok)
        }
        "DirectX" => {
            let v: Option<u32> = need.chars().filter(|c| c.is_ascii_digit()).collect::<String>().get(..2).and_then(|s| s.parse().ok())
                .or_else(|| need.chars().find(|c| c.is_ascii_digit()).and_then(|c| c.to_digit(10)));
            ("DirectX 12".into(), v.map(|v| v <= 12))
        }
        _ => (String::new(), None),
    }
}

fn gb_in(t: &str) -> Option<f64> {
    let low = t.to_lowercase();
    let i = low.find("gb")?;
    let num: String = low[..i].trim_end().chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().chars().rev().collect();
    num.parse().ok()
}

fn short_cpu(full: &str) -> String {
    full.replace("AMD ", "").replace("Intel(R) ", "").replace("(R)", "").replace("(TM)", "").replace(" Processor", "").trim().to_string()
}
fn short_gpu(full: &str, vram: Option<f64>) -> String {
    let n = full.replace("NVIDIA ", "").replace("AMD ", "").trim().to_string();
    match vram { Some(v) => format!("{n}, {v:.0} GB"), None => n }
}

/// Numbers in a chip name: "RTX 5080" -> (50, 80); "GTX 970" -> (9, 70);
/// "RX 6700 XT" -> (67, 0) style handled by the callers.
fn nv_model(t: &str) -> Option<(u32, u32)> {
    let up = t.to_uppercase();
    for tag in ["RTX ", "GTX "] {
        if let Some(i) = up.find(tag) {
            let d: String = up[i + 4..].chars().take_while(|c| c.is_ascii_digit()).collect();
            return match d.len() {
                4 => Some((d[..2].parse().ok()?, d[2..].parse().ok()?)),
                3 => Some((d[..1].parse().ok()?, d[1..].parse().ok()?)),
                _ => None,
            };
        }
    }
    None
}
fn amd_gpu_model(t: &str) -> Option<(u32, u32)> {
    let up = t.to_uppercase();
    let i = up.find("RX ")?;
    let d: String = up[i + 3..].chars().take_while(|c| c.is_ascii_digit()).collect();
    match d.len() {
        4 => Some((d[..1].parse().ok()?, d[1..3].parse().ok()?)), // 6700 -> (6, 70)
        3 => Some((0, d[..2].parse().ok()?)),                     // RX 580 -> older than any 4 digit
        _ => None,
    }
}

/// The part of a requirement naming the same make as yours ("NVIDIA ... or AMD ...").
fn same_make_part<'a>(need: &'a str, nvidia: bool) -> &'a str {
    // plain letters only: the capitals sit at the same places as in `need`
    let up = need.to_ascii_uppercase();
    let a = if nvidia { up.find("RTX").or_else(|| up.find("GTX")) } else { up.find("RX ") };
    match a {
        Some(i) => &need[i..],
        None => "",
    }
}

fn gpu_meets(mine: &str, vram: Option<f64>, need: &str) -> Option<bool> {
    let nvidia = mine.to_uppercase().contains("NVIDIA") || nv_model(mine).is_some();
    let part = same_make_part(need, nvidia);
    let (m, r) = if nvidia { (nv_model(mine)?, nv_model(part)?) } else { (amd_gpu_model(mine)?, amd_gpu_model(part)?) };
    let vram_ok = match (vram, gb_in(need)) { (Some(h), Some(w)) if need.to_lowercase().contains("vram") => h + 0.5 >= w, _ => true };
    // newer or the same generation, and the same tier or above
    if m.0 >= r.0 && m.1 >= r.1 {
        return Some(vram_ok);
    }
    // two or more generations newer, at most one tier down
    let step = if nvidia { 20 } else { 2 };
    if m.0 >= r.0 + step && m.1 + 10 >= r.1 {
        return Some(vram_ok);
    }
    if m.0 <= r.0 && m.1 < r.1 {
        return Some(false);
    }
    None
}

/// "Ryzen 7 9800X3D" -> (9, 7); "i7-8700K" -> (8, 7); "i5-12400" -> (12, 5).
fn cpu_model(t: &str, amd: bool) -> Option<(u32, u32)> {
    let up = t.to_uppercase();
    if amd {
        let i = up.find("RYZEN ")?;
        let rest = &up[i + 6..];
        let tier: u32 = rest.chars().next()?.to_digit(10)?;
        let num: String = rest[1..].trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
        if num.len() == 4 {
            return Some((num[..1].parse().ok()?, tier));
        }
        None
    } else {
        let i = up.find(" I3").or_else(|| up.find(" I5")).or_else(|| up.find(" I7")).or_else(|| up.find(" I9"))
            .or_else(|| if up.starts_with('I') { Some(0) } else { None })?;
        let rest = up[i..].trim_start();
        let tier: u32 = rest.chars().nth(1)?.to_digit(10)?;
        let num: String = rest[2..].trim_start_matches(['-', ' ']).chars().take_while(|c| c.is_ascii_digit()).collect();
        match num.len() {
            4 => Some((num[..1].parse().ok()?, tier)),
            5 => Some((num[..2].parse().ok()?, tier)),
            _ => None,
        }
    }
}

/// Where an Intel "i3" to "i9" stands as its own word in upper-case text
/// ("Core i5-4460", "i7 8700"), not inside another word or model name.
fn intel_at(up: &str) -> Option<usize> {
    let b = up.as_bytes();
    (0..b.len().saturating_sub(1)).find(|&i| {
        b[i] == b'I' && matches!(b[i + 1], b'3' | b'5' | b'7' | b'9')
            && (i == 0 || !b[i - 1].is_ascii_alphanumeric())
            && b.get(i + 2).map_or(true, |c| !c.is_ascii_alphabetic())
    })
}

fn cpu_meets(mine: &str, need: &str) -> Option<bool> {
    let amd = mine.to_uppercase().contains("AMD") || mine.to_uppercase().contains("RYZEN");
    // plain letters only: the capitals sit at the same places as in `need`
    let up = need.to_ascii_uppercase();
    // (an ASCII letter starts each find, so slicing there never splits a character)
    let part = if amd { up.find("RYZEN").map(|i| &need[i..]) } else { intel_at(&up).map(|i| &need[i..]) }?;
    let m = cpu_model(mine, amd)?;
    let r = cpu_model(&format!(" {part}"), amd).or_else(|| cpu_model(part, amd))?;
    if m.0 >= r.0 && m.1 >= r.1 {
        return Some(true);
    }
    if m.0 >= r.0 + 3 && m.1 + 2 >= r.1 {
        return Some(true);
    }
    if m.0 <= r.0 && m.1 < r.1 {
        return Some(false);
    }
    None
}

/// A game known only by its launcher number, not its exe (a Steam game not
/// played yet): profiles follow the exe, so it can't have one yet.
pub fn exe_unknown(key: &str) -> bool {
    ["steam ", "xbox ", "gog "].iter().any(|p| key.strip_prefix(p).map_or(false, |r| !r.is_empty() && !r.contains('.')
        && (r.chars().all(|c| c.is_ascii_digit()) || *p != "steam ")))
}

#[cfg(test)]
mod intel_tests {
    use super::*;

    #[test]
    fn intel_word_only() {
        assert_eq!(intel_at("INTEL CORE I5-4460"), Some(11));
        assert_eq!(intel_at("I7 8700"), Some(0));
        assert_eq!(intel_at("AI3 ENGINE"), None);
        assert_eq!(intel_at("HI5"), None);
        assert_eq!(intel_at("I5X"), None);
        // a letter that isn't plain English right before it: no crash, still found
        let need = "Intel製i5-4460";
        let up = need.to_ascii_uppercase();
        let i = intel_at(&up).unwrap();
        assert_eq!(&need[i..], "i5-4460");
        let _ = cpu_meets("AMD Ryzen 7 9800X3D", "インテルCore™i5");
        let _ = cpu_meets("Intel Core i7-12700K", "Core™i5-8400 / Ryzen 5 3600");
    }
}

#[cfg(test)]
mod launcher_tests {
    #[test]
    fn battlenet_paths() {
        let mut b: Vec<u8> = vec![0x0a, 0x12];
        b.extend_from_slice(b"C:/Program Files (x86)/Diablo IV");
        b.extend_from_slice(&[0x12, 0x05, 0x01]);
        b.extend_from_slice(b"C:/ProgramData/Battle.net/Agent");
        b.push(0);
        b.extend_from_slice(b"D:/Games/Overwatch/");
        let d = super::battlenet_dirs(&b);
        assert_eq!(d, vec!["C:\\Program Files (x86)\\Diablo IV".to_string(), "D:\\Games\\Overwatch".to_string()]);
    }
}
