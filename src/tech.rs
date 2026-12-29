// Which upscalers and frame generation a game ships, with their versions:
// found by the files in the game's folder (nvngx_dlss.dll and the like) and
// read the way Explorer's Properties does. Read only: nothing is written to
// the game's folder or anywhere else in Windows, and the game itself is never
// opened. What's in use now (frame generation, Reflex) comes from the frames.
//
// Results are kept in memory, and in tech.txt in FrameLens's own folder so a
// big game isn't searched again until its folder or version changes.

use std::collections::BTreeMap as HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One thing the game ships: its name ("DLSS", "DLSS FG", "DLSS RR", "FSR",
/// "XeSS", "XeSS FG") and the file's version ("310.2.1").
pub type Tech = Vec<(String, String)>;

// the files that give each one away
const FILES: [(&str, &str); 8] = [
    ("nvngx_dlss.dll", "DLSS"),
    ("nvngx_dlssg.dll", "DLSS FG"),
    ("nvngx_dlssd.dll", "DLSS RR"),
    ("amd_fidelityfx_dx12.dll", "FSR"),
    ("amd_fidelityfx_vk.dll", "FSR"),
    ("ffx_fsr2_api_x64.dll", "FSR"),
    ("libxess.dll", "XeSS"),
    ("libxess_fg.dll", "XeSS FG"),
];

/// The order they're shown in.
fn rank(n: &str) -> usize {
    ["DLSS", "DLSS FG", "DLSS RR", "FSR", "XeSS", "XeSS FG"].iter().position(|x| *x == n).unwrap_or(9)
}

struct Store {
    loaded: bool,
    // folder (lower case) -> (what told us it changed, what it ships)
    by_dir: HashMap<String, (String, Tech)>,
    // exe (lower case) -> (folder, version), for the game being played
    by_exe: HashMap<String, (String, String)>,
    busy: Vec<String>,
    // exes seen running with Reflex (lower case)
    reflex: Vec<String>,
    // exes seen running with Intel XeLL (lower case)
    xell: Vec<String>,
}

static S: Mutex<Store> = Mutex::new(Store { loaded: false, by_dir: HashMap::new(), by_exe: HashMap::new(), busy: Vec::new(), reflex: Vec::new(), xell: Vec::new() });

fn file() -> Option<PathBuf> {
    crate::settings::path().and_then(|p| p.parent().map(|d| d.join("tech.txt")))
}

fn load(s: &mut Store) {
    if s.loaded {
        return;
    }
    s.loaded = true;
    let Some(t) = file().and_then(|p| fs::read_to_string(p).ok()) else { return };
    for line in t.lines() {
        let p: Vec<&str> = line.split('|').collect();
        if p.len() == 2 && p[0] == "reflex" {
            s.reflex = p[1].split(';').filter(|x| !x.is_empty()).map(|x| x.to_string()).collect();
            continue;
        }
        if p.len() == 2 && p[0] == "xell" {
            s.xell = p[1].split(';').filter(|x| !x.is_empty()).map(|x| x.to_string()).collect();
            continue;
        }
        if p.len() == 3 && p[0].starts_with('@') {
            s.by_exe.insert(p[0][1..].to_string(), (p[1].to_string(), p[2].to_string()));
            continue;
        }
        if p.len() < 3 {
            continue;
        }
        let tech: Tech = p[2].split(';').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        s.by_dir.insert(p[0].to_string(), (p[1].to_string(), tech));
    }
}

fn save(s: &Store) {
    let mut out = String::new();
    for (d, (stamp, t)) in &s.by_dir {
        let tt: Vec<String> = t.iter().map(|(k, v)| format!("{k}={v}")).collect();
        out += &format!("{d}|{stamp}|{}\n", tt.join(";"));
    }
    for (e, (d, st)) in &s.by_exe {
        out += &format!("@{e}|{d}|{st}\n");
    }
    if !s.reflex.is_empty() {
        out += &format!("reflex|{}\n", s.reflex.join(";"));
    }
    if !s.xell.is_empty() {
        out += &format!("xell|{}\n", s.xell.join(";"));
    }
    if let Some(f) = file() {
        let _ = crate::write_safe(&f, out);
    }
}

/// A version as people write it: "310.2.1.0" -> "310.2.1", "3.1.0.0" -> "3.1".
fn tidy(v: &str) -> String {
    let mut parts: Vec<&str> = v.split('.').collect();
    while parts.len() > 2 && parts.last() == Some(&"0") {
        parts.pop();
    }
    parts.join(".")
}

/// Search a game's folder (not too deep, not too many files).
fn scan(root: &Path) -> Tech {
    let mut found: HashMap<String, String> = HashMap::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut seen = 0usize;
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            seen += 1;
            if seen > 200_000 {
                break;
            }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if depth < 10 {
                    stack.push((e.path(), depth + 1));
                }
                continue;
            }
            let n = e.file_name().to_string_lossy().to_lowercase();
            if let Some((_, kind)) = FILES.iter().find(|(f, _)| *f == n) {
                let v = crate::patches::file_version(&e.path());
                // FSR 2's own library carries no useful version: it's FSR 2
                let v = if n == "ffx_fsr2_api_x64.dll" { "2".to_string() } else { tidy(&v) };
                // the newest copy, if a game ships more than one
                let keep = found.get(*kind).map_or(true, |old| ver_key(&v) > ver_key(old));
                if keep {
                    found.insert(kind.to_string(), v);
                }
            }
        }
    }
    let mut t: Tech = found.into_iter().collect();
    t.sort_by_key(|(k, _)| rank(k));
    t
}

fn ver_key(v: &str) -> Vec<u32> {
    v.split('.').map(|x| x.parse().unwrap_or(0)).collect()
}

/// What the game in this folder ships, as far as known now; looks (in the
/// background) when it hasn't been, or when `stamp` (its version) changed.
pub fn of_dir(dir: &str, stamp: &str) -> Option<Tech> {
    if dir.trim().is_empty() {
        return None;
    }
    let key = dir.trim_end_matches('\\').to_lowercase();
    let mut s = S.lock().unwrap();
    load(&mut s);
    let known = s.by_dir.get(&key).cloned();
    let fresh = known.as_ref().map_or(false, |(st, _)| st == stamp);
    // one folder at a time, so a big library isn't all searched at once
    if !fresh && s.busy.is_empty() {
        s.busy.push(key.clone());
        let (dir, stamp, k2) = (dir.to_string(), stamp.to_string(), key.clone());
        std::thread::spawn(move || {
            let t = scan(Path::new(&dir));
            let mut s = S.lock().unwrap();
            s.busy.retain(|b| *b != k2);
            s.by_dir.insert(k2, (stamp, t));
            save(&s);
        });
    }
    known.map(|(_, t)| t)
}

/// The game's folder from where its exe sits: up past Binaries\Win64 and the
/// like, to the folder the launcher made (never above Steam's "common" or a
/// drive's XboxGames).
pub fn root_of(exe_path: &Path) -> PathBuf {
    let mut d = exe_path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    for _ in 0..3 {
        let Some(up) = d.parent() else { break };
        let un = up.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if un == "common" || un == "xboxgames" || un.is_empty() || up.parent().is_none() {
            break;
        }
        let dn = d.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        // only climb out of the usual places games keep their exe
        if ["binaries", "win64", "x64", "bin", "bin64", "game", "content", "retail"].iter().any(|w| dn.starts_with(w)) {
            d = up.to_path_buf();
        } else {
            break;
        }
    }
    // Unreal games keep the exe in <Game>\<Project>\Binaries and DLSS in
    // <Game>\Engine\Plugins: the folder with "Engine" in it is the game's
    if !d.join("Engine").is_dir() {
        if let Some(up) = d.parent() {
            let un = up.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if up.join("Engine").is_dir() && un != "common" && un != "xboxgames" && up.parent().is_some() {
                d = up.to_path_buf();
            }
        }
    }
    d
}

/// Note the game being played (called when a session starts): its folder is
/// looked through in the background if it hasn't been.
pub fn note_exe(exe: &str) {
    let key = exe.to_lowercase();
    let gk = crate::history::key_of(exe);
    // the launcher's folder for it, when the Games list has one
    let listed = crate::games::list().iter()
        .find(|g| !g.folder.is_empty() && (g.key == gk || g.exes.contains(&gk)))
        .map(|g| (g.folder.clone(), g.version.clone()));
    let found = listed.or_else(|| {
        let (gv, path) = crate::patches::find_with_path(exe);
        let stamp = if gv.version.is_empty() { gv.exe_ver.clone() } else { gv.version.clone() };
        path.map(|p| (root_of(&p).to_string_lossy().to_string(), stamp))
    });
    if let Some((root, stamp)) = found {
        {
            let mut s = S.lock().unwrap();
            load(&mut s);
            if s.by_exe.get(&key) != Some(&(root.clone(), stamp.clone())) {
                s.by_exe.insert(key, (root.clone(), stamp.clone()));
                save(&s);
            }
        }
        let _ = of_dir(&root, &stamp);
    }
}

/// What the game with this exe ships (once its folder has been looked at).
pub fn of_exe(exe: &str) -> Option<Tech> {
    let (dir, stamp) = S.lock().unwrap().by_exe.get(&exe.to_lowercase())?.clone();
    of_dir(&dir, &stamp)
}

/// Which frame generation is in use, from what the game ships: "DLSS",
/// "FSR", "XeSS", or None when it can't be told (both, or neither).
pub fn fg_maker(exe: &str, nvidia_gpu: bool) -> Option<&'static str> {
    let t = of_exe(exe)?;
    let has = |k: &str| t.iter().any(|(n, _)| n == k);
    // FSR 3 and later carry frame generation in the same library
    let fsr_fg = t.iter().any(|(n, v)| n == "FSR" && ver_key(v).first().copied().unwrap_or(0) >= 3);
    let dlss_fg = has("DLSS FG");
    let xess_fg = has("XeSS FG");
    match (dlss_fg, fsr_fg, xess_fg) {
        (true, false, false) => Some("DLSS"),
        (false, true, false) => Some("FSR"),
        (false, false, true) => Some("XeSS"),
        // DLSS frame generation only runs on NVIDIA cards
        (true, true, _) | (true, _, true) if !nvidia_gpu => if fsr_fg { Some("FSR") } else { Some("XeSS") },
        _ => None,
    }
}

/// The game with this exe is running with Reflex (called with the readings;
/// cheap when already known).
pub fn note_reflex(exe: &str) {
    let key = exe.to_lowercase();
    let mut s = S.lock().unwrap();
    load(&mut s);
    if key.is_empty() || s.reflex.contains(&key) {
        return;
    }
    s.reflex.push(key);
    save(&s);
}

/// The game with this exe reports Intel XeLL latency (cheap when known).
pub fn note_xell(exe: &str) {
    let key = exe.to_lowercase();
    let mut s = S.lock().unwrap();
    load(&mut s);
    if key.is_empty() || s.xell.contains(&key) {
        return;
    }
    s.xell.push(key);
    save(&s);
}

/// Seen running with Intel XeLL: a game by its key and its exes (as keys).
pub fn had_xell(key: &str, exes: &[String]) -> bool {
    let mut s = S.lock().unwrap();
    load(&mut s);
    s.xell.iter().map(|r| crate::history::key_of(r)).any(|k| k == key || exes.contains(&k))
}

/// Seen running with Reflex: a game by its key and its exes (as keys).
pub fn had_reflex(key: &str, exes: &[String]) -> bool {
    let mut s = S.lock().unwrap();
    load(&mut s);
    s.reflex.iter().map(|r| crate::history::key_of(r)).any(|k| k == key || exes.contains(&k))
}

/// What a game ships, found from where its exe ran (for games known only
/// from play, with no launcher folder).
pub fn of_key(key: &str) -> Option<Tech> {
    let found = {
        let mut s = S.lock().unwrap();
        load(&mut s);
        s.by_exe.iter().find(|(e, _)| crate::history::key_of(e) == key).map(|(_, v)| v.clone())
    };
    let (dir, stamp) = found?;
    of_dir(&dir, &stamp)
}

/// A maker's colour for its chip.
pub fn colour(name: &str) -> u32 {
    if name.starts_with("DLSS") { 0x76B900 } else if name.starts_with("FSR") { 0xED1C24 }
    else if name.starts_with("XeSS") || name == "XeLL" { 0x0071C5 } else { 0x64D2FF }
}
