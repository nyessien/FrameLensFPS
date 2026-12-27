// Online fallback: pictures and system requirements for games that Steam
// doesn't list for us (Epic, Xbox, GOG, and games only seen played).
//
// Nothing here touches any game. Only web lookups, in this order:
//   1. the store the game came from, by its store number: Epic's own catalog
//      copy on disk (read only), GOG's public games service, the Microsoft
//      Store catalog. Exact, so no guessing.
//   2. Steam's store search, by the game's name. An exact name counts; a close
//      one (an edition, a subtitle) is shown as a question for the user.
// Only the game's name or store number is ever sent. Results are kept in
// %APPDATA%\FrameLens FPS\games, so each game is looked up once.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::games::{Details, Game};

#[derive(Clone, Default)]
struct Info {
    launcher: String,
    store_id: String,
    title: String,
    folder: String,
    exe: String,
}

/// A game's Steam match.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Off,                          // switched off, or a Steam game anyway
    Waiting,                      // being looked up
    Nothing,                      // not on Steam (looked again after a week)
    Close(String, String),        // (appid, Steam's name): asks the user
    Found(String, String, bool),  // (appid, Steam's name, exact name)
    Rejected,                     // the user said it isn't this game
}

impl Look {
    /// The Steam number to use for requirements and pictures.
    pub fn appid(&self) -> Option<String> {
        match self {
            Look::Found(a, _, _) => Some(a.clone()),
            _ => None,
        }
    }
}

#[derive(Clone)]
struct M {
    state: char, // f found, c close, a accepted, r rejected, n nothing, o offline (not saved)
    appid: String,
    name: String,
    at: u64,
}

struct State {
    noted: HashMap<String, Info>,
    matches: HashMap<String, M>,
    loaded: bool,
    queue: VecDeque<String>,
    busy: Vec<String>,
    worker: bool,
    own: HashMap<String, Option<Arc<Details>>>, // GOG's own requirements
}

fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(State {
        noted: HashMap::new(), matches: HashMap::new(), loaded: false, queue: VecDeque::new(),
        busy: Vec::new(), worker: false, own: HashMap::new(),
    }))
}

fn dir() -> Option<PathBuf> {
    std::env::var("APPDATA").ok().map(|a| PathBuf::from(a).join("FrameLens FPS").join("games"))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

const WEEK: u64 = 7 * 86400;

fn on() -> bool {
    crate::settings::get().online_look
}

/// Tell the fallback which launcher and store number a game key has.
pub fn note(g: &Game) {
    if g.key.is_empty() {
        return;
    }
    state().lock().unwrap().noted.insert(g.key.clone(), Info {
        launcher: g.launcher.clone(), store_id: g.store_id.clone(), title: g.title.clone(), folder: g.folder.clone(),
        exe: g.exes.first().cloned().unwrap_or_else(|| g.key.clone()),
    });
}

fn wanted(i: &Info) -> bool {
    i.launcher != "Steam" && !i.title.trim().is_empty()
}

// ---- the saved matches -----------------------------------------------------------------------

fn load(st: &mut State) {
    if st.loaded {
        return;
    }
    st.loaded = true;
    let Some(f) = dir().map(|d| d.join("matches.txt")) else { return };
    let Ok(t) = fs::read_to_string(f) else { return };
    // 2.27's "not found" answers are asked again (matching has improved)
    let fresh = t.starts_with("#2");
    for line in t.lines() {
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() < 5 {
            continue;
        }
        let Some(c) = p[1].chars().next() else { continue };
        if c == 'n' && !fresh {
            continue;
        }
        st.matches.insert(p[0].to_string(), M { state: c, appid: p[2].to_string(), name: p[3].to_string(), at: p[4].parse().unwrap_or(0) });
    }
}

fn save(st: &State) {
    let Some(d) = dir() else { return };
    let _ = fs::create_dir_all(&d);
    let mut keys: Vec<&String> = st.matches.keys().collect();
    keys.sort();
    let mut out = String::from("#2\n");
    for k in keys {
        let m = &st.matches[k];
        if m.state == 'o' {
            continue;
        }
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        out.push_str(&format!("{}\t{}\t{}\t{}\t{}\n", clean(k), m.state, m.appid, clean(&m.name), m.at));
    }
    let _ = crate::write_safe(&d.join("matches.txt"), &out);
}

/// A game's Steam match; asks for it in the background the first time.
pub fn lookup(g: &Game) -> Look {
    if !on() || g.launcher == "Steam" || !g.appid.is_empty() || g.title.trim().is_empty() {
        return Look::Off;
    }
    note(g);
    look_key(&g.key, true)
}

fn look_key(key: &str, ask: bool) -> Look {
    let mut st = state().lock().unwrap();
    load(&mut st);
    if let Some(m) = st.matches.get(key).cloned() {
        match m.state {
            'f' => return Look::Found(m.appid, m.name, true),
            'a' => return Look::Found(m.appid, m.name, false),
            'c' => return Look::Close(m.appid, m.name),
            'r' => return Look::Rejected,
            'o' if now().saturating_sub(m.at) < 600 => return Look::Nothing,
            'n' if now().saturating_sub(m.at) < WEEK => return Look::Nothing,
            _ => {}
        }
    }
    if st.busy.iter().any(|b| b == key) {
        return Look::Waiting;
    }
    if !ask {
        return Look::Waiting;
    }
    st.busy.push(key.to_string());
    st.queue.push_back(key.to_string());
    if !st.worker {
        st.worker = true;
        std::thread::spawn(worker);
    }
    Look::Waiting
}

/// The Steam number for a game key (found or accepted), for pictures.
pub fn steam_appid(key: &str) -> Option<String> {
    if !on() {
        return None;
    }
    let i = state().lock().unwrap().noted.get(key).cloned()?;
    if !wanted(&i) {
        return None;
    }
    look_key(key, true).appid()
}

/// The user's answer about a close match (yes), or about any match (no).
pub fn answer(key: &str, yes: bool) {
    {
        let mut st = state().lock().unwrap();
        load(&mut st);
        if let Some(m) = st.matches.get_mut(key) {
            m.state = if yes { 'a' } else { 'r' };
            m.at = now();
        } else if !yes {
            st.matches.insert(key.to_string(), M { state: 'r', appid: String::new(), name: String::new(), at: now() });
        }
        save(&st);
    }
    crate::art::refresh(key, !yes);
}

/// Forget every match and looked up picture (App settings, Backup).
pub fn clear() {
    let keys: Vec<String> = {
        let mut st = state().lock().unwrap();
        load(&mut st);
        let k: Vec<String> = st.matches.keys().cloned().collect();
        st.matches.clear();
        st.own.clear();
        save(&st);
        k
    };
    if let Some(d) = dir() {
        if let Ok(rd) = fs::read_dir(&d) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.starts_with("gog ") || n.starts_with("xbox ") {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
    }
    for k in keys {
        crate::art::refresh(&k, true);
    }
}

/// How many games have a saved match (for the App settings card).
pub fn count() -> usize {
    let mut st = state().lock().unwrap();
    load(&mut st);
    st.matches.values().filter(|m| matches!(m.state, 'f' | 'a')).count()
}

fn worker() {
    loop {
        let next = state().lock().unwrap().queue.pop_front();
        let Some(key) = next else {
            std::thread::sleep(Duration::from_millis(300));
            continue;
        };
        let info = state().lock().unwrap().noted.get(&key).cloned().unwrap_or_default();
        // GOG's own requirements first
        if info.launcher == "GOG" && is_num(&info.store_id) {
            let d = gog_json(&info.store_id).and_then(|t| gog_details(&t)).map(Arc::new);
            state().lock().unwrap().own.insert(key.clone(), d);
        }
        // installed from Steam after all (a game seen played): its Steam folder
        // gives the exact number, so no name matching is needed
        let from_disk = steam_folder_app(&info.folder).or_else(|| {
            let exe = if info.exe.to_lowercase().ends_with(".exe") { info.exe.clone() } else { format!("{}.exe", info.exe) };
            crate::patches::find_with_path(&exe).1.and_then(|p| steam_folder_app(&p.to_string_lossy()))
        });
        let m = match from_disk.map(|(a, n)| Some(Some(('f', a, n)))).unwrap_or_else(|| steam_search(&info.title)) {
            Some(Some((c, appid, name))) => M { state: c, appid, name, at: now() },
            Some(None) => M { state: 'n', appid: String::new(), name: String::new(), at: now() },
            // offline: try again in a while, and don't keep it
            None => M { state: 'o', appid: String::new(), name: String::new(), at: now() },
        };
        let found = matches!(m.state, 'f' | 'c');
        {
            let mut st = state().lock().unwrap();
            // the user may have answered while this was running
            if !st.matches.get(&key).map_or(false, |o| matches!(o.state, 'a' | 'r')) {
                st.matches.insert(key.clone(), m);
                save(&st);
            }
            st.busy.retain(|b| b != &key);
        }
        if found {
            // pictures searched before the match was known can be found now
            crate::art::refresh(&key, false);
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
}

/// GOG's own requirements for a game, if it lists them.
pub fn own_details(g: &Game) -> Option<Arc<Details>> {
    if !on() || g.launcher != "GOG" {
        return None;
    }
    state().lock().unwrap().own.get(&g.key).cloned().flatten()
}

// ---- matching by name --------------------------------------------------------------------------

fn is_num(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

/// Lower case, letters and digits only, single spaces.
pub fn norm(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if c == '&' {
            out.push_str(" and ");
        } else if c == '\'' || c == '\u{2019}' || c == '\u{2122}' || c == '\u{ae}' || c == '\u{a9}' {
            // "Assassin's" and "Assassins" are the same; marks are dropped
        } else {
            out.push(' ');
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

const EDITION: [&str; 16] = ["definitive", "deluxe", "goty", "complete", "enhanced", "remastered", "ultimate", "standard", "edition",
    "directors", "cut", "gold", "premium", "anniversary", "pc", "windows"];

/// The name without edition words ("Game of the Year" included).
pub fn core(s: &str) -> String {
    let n = format!(" {} ", norm(s)).replace(" game of the year ", " ");
    n.split_whitespace().filter(|w| !EDITION.contains(w)).collect::<Vec<_>>().join(" ")
}

fn not_a_game(n: &str, title: &str) -> bool {
    const BAD: [&str; 10] = ["soundtrack", "demo", "dlc", "season pass", "artbook", "art book", "playtest", "bonus content", "upgrade", "expansion pass"];
    BAD.iter().any(|b| format!(" {n} ").contains(&format!(" {b} ")) && !format!(" {} ", norm(title)).contains(&format!(" {b} ")))
}

/// A game folder inside a Steam library: (appid, name) from Steam's own
/// appmanifest file for it, read like Notepad.
pub fn steam_folder_app(folder: &str) -> Option<(String, String)> {
    if folder.is_empty() {
        return None;
    }
    let p = std::path::Path::new(folder);
    let comps: Vec<String> = p.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
    let i = comps.iter().position(|c| c.eq_ignore_ascii_case("steamapps"))?;
    if !comps.get(i + 1)?.eq_ignore_ascii_case("common") {
        return None;
    }
    let dir = comps.get(i + 2)?.clone();
    let lib: PathBuf = comps[..=i].iter().collect();
    for e in fs::read_dir(&lib).ok()?.flatten().take(5000) {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
            continue;
        }
        let Ok(t) = fs::read_to_string(e.path()) else { continue };
        let val = |k: &str| t.lines().find_map(|l| {
            let mut q = l.split('"').skip(1).step_by(2);
            if q.next()?.eq_ignore_ascii_case(k) { q.next().map(|s| s.to_string()) } else { None }
        });
        if val("installdir").map_or(false, |d| d.eq_ignore_ascii_case(&dir)) {
            let id = val("appid")?;
            if is_num(&id) {
                return Some((id, val("name").unwrap_or_default()));
            }
        }
    }
    None
}

/// How a Steam name matches the launcher's: Some('f') exact, Some('c') close.
pub fn how_close(title: &str, steam: &str) -> Option<char> {
    let (a, b) = (norm(title), norm(steam));
    if a.is_empty() || b.is_empty() || not_a_game(&b, title) {
        return None;
    }
    if a == b {
        return Some('f');
    }
    let (ca, cb) = (core(title), core(steam));
    if ca.len() >= 3 && ca == cb {
        return Some('c');
    }
    // the launcher's name is the game's subtitle or its short name:
    // "Zau" for "Tales of Kenzera: ZAU", "Kenzera" for "Kenzera: Zau"
    let parts: Vec<String> = steam.split([':', '\u{2013}', '\u{2014}']).map(norm).filter(|s| !s.is_empty()).collect();
    if a.len() >= 3 && parts.len() >= 2 && parts.iter().any(|p| *p == a || core(p) == ca) {
        return Some('c');
    }
    None
}

/// Pick from Steam's search results: (state, appid, name).
pub fn pick(title: &str, results: &str) -> Option<(char, String, String)> {
    let items = array_after(results, "items")?;
    let mut close = None;
    for o in objects(items) {
        if crate::patches::json_str(o, "type").map_or(false, |t| t != "app") {
            continue;
        }
        let Some(name) = crate::patches::json_str(o, "name") else { continue };
        let Some(id) = json_int(o, "id") else { continue };
        match how_close(title, &name) {
            Some('f') => return Some(('f', id, name)),
            Some(_) if close.is_none() => close = Some(('c', id, name)),
            _ => {}
        }
    }
    close
}

/// None when Steam couldn't be reached; Some(None) when it has no match.
fn steam_search(title: &str) -> Option<Option<(char, String, String)>> {
    let term: String = norm(title).bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else if b == b' ' { "+".into() } else { format!("%{b:02X}") }).collect();
    if term.is_empty() {
        return Some(None);
    }
    let b = crate::patches::https_bytes("store.steampowered.com", &format!("/api/storesearch/?term={term}&l=english&cc=GB"), true)?;
    let t = String::from_utf8_lossy(&b);
    if !t.contains("\"items\"") {
        return None; // not a search answer (busy, or a sign-in page): try later
    }
    Some(pick(title, &t))
}

// ---- the stores' own pictures ------------------------------------------------------------------

/// Picture addresses for a game from the store it came from, best first.
pub fn picture_urls(key: &str, kind: crate::art::Kind) -> Vec<String> {
    use crate::art::Kind;
    if !on() {
        return Vec::new();
    }
    let Some(i) = state().lock().unwrap().noted.get(key).cloned() else { return Vec::new() };
    if i.store_id.is_empty() {
        return Vec::new();
    }
    match i.launcher.as_str() {
        "Epic" => {
            let want: &[&str] = match kind {
                Kind::Cover => &["DieselGameBoxTall", "OfferImageTall"],
                Kind::Hero | Kind::Banner => &["DieselGameBox", "OfferImageWide"],
                Kind::Logo => &["DieselGameBoxLogo"],
                Kind::Icon => &[],
            };
            epic_images(&i.store_id).into_iter().filter(|(t, _)| want.contains(&t.as_str()))
                .map(|(t, u)| (want.iter().position(|w| *w == t).unwrap_or(9), u)).collect::<std::collections::BTreeMap<_, _>>()
                .into_values().collect()
        }
        "GOG" if is_num(&i.store_id) => {
            let want: &[&str] = match kind {
                Kind::Cover => &["boxArtImage", "verticalCover"],
                Kind::Hero | Kind::Banner => &["galaxyBackgroundImage", "backgroundImage"],
                Kind::Logo => &["logo"],
                Kind::Icon => &[],
            };
            let Some(t) = gog_json(&i.store_id) else { return Vec::new() };
            want.iter().filter_map(|w| link_href(&t, w)).map(|u| gog_plain(&u)).collect()
        }
        "Xbox" => {
            let want: &[&str] = match kind {
                Kind::Cover => &["Poster", "BoxArt"],
                Kind::Hero | Kind::Banner => &["SuperHeroArt", "TitledHeroArt"],
                Kind::Logo => &["Logo"],
                Kind::Icon => &[],
            };
            let Some(t) = xbox_json(&i.store_id) else { return Vec::new() };
            xbox_images(&t, want)
        }
        _ => Vec::new(),
    }
}

/// A saved copy of a store's answer, fresh for a week.
fn cached(name: &str, fetch: impl FnOnce() -> Option<String>, good: impl Fn(&str) -> bool) -> Option<String> {
    let f = dir()?.join(name);
    let fresh = fs::metadata(&f).and_then(|m| m.modified()).ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok()).map_or(false, |d| d.as_secs() < WEEK);
    if fresh {
        if let Ok(t) = fs::read_to_string(&f) {
            return if t.is_empty() { None } else { Some(t) };
        }
    }
    match fetch() {
        Some(t) if good(&t) => {
            let _ = fs::create_dir_all(dir()?);
            let _ = crate::write_safe(&f, &t);
            Some(t)
        }
        Some(_) => {
            // the store has nothing for it: don't ask again for a week
            let _ = fs::create_dir_all(dir()?);
            let _ = crate::write_safe(&f, "");
            None
        }
        None => fs::read_to_string(&f).ok().filter(|t| !t.is_empty()), // offline
    }
}

fn gog_json(id: &str) -> Option<String> {
    if !is_num(id) {
        return None;
    }
    cached(&format!("gog {id}.json"),
           || crate::patches::https_bytes("api.gog.com", &format!("/v2/games/{id}?locale=en-US"), false).map(|b| String::from_utf8_lossy(&b).to_string()),
           |t| t.contains("\"_links\""))
}

fn xbox_json(id: &str) -> Option<String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    cached(&format!("xbox {id}.json"),
           || crate::patches::https_bytes("displaycatalog.mp.microsoft.com", &format!("/v7.0/products?bigIds={id}&market=GB&languages=en-GB"), false)
               .map(|b| String::from_utf8_lossy(&b).to_string()),
           |t| t.contains("\"Images\""))
}

/// `"name":{"href":"..."}` anywhere in GOG's answer.
pub fn link_href(t: &str, name: &str) -> Option<String> {
    let k = format!("\"{name}\"");
    let i = t.find(&k)? + k.len();
    let rest = t.get(i..)?.trim_start().strip_prefix(':')?.trim_start();
    let body = rest.strip_prefix('{')?;
    let end = close_of(body, b'{', b'}')?;
    let u = top_str(&format!("{{{}}}", body.get(..end)?), "href")?;
    if u.starts_with("https://") { Some(u) } else { None }
}

/// GOG's picture addresses can carry a size template, and some are WebP,
/// which FrameLens doesn't read: ask for the plain picture as JPEG.
pub fn gog_plain(u: &str) -> String {
    let u = u.replace("_{formatter}", "").replace("{formatter}", "");
    match u.strip_suffix(".webp") {
        Some(s) => format!("{s}.jpg"),
        None => u,
    }
}

pub fn xbox_images(t: &str, want: &[&str]) -> Vec<String> {
    let Some(arr) = array_after(t, "Images") else { return Vec::new() };
    let mut found: Vec<(usize, String)> = Vec::new();
    for o in objects(arr) {
        let Some(p) = crate::patches::json_str(o, "ImagePurpose") else { continue };
        let Some(pos) = want.iter().position(|w| w.eq_ignore_ascii_case(&p)) else { continue };
        let Some(u) = crate::patches::json_str(o, "Uri") else { continue };
        let u = if let Some(r) = u.strip_prefix("//") { format!("https://{r}") } else { u };
        if u.starts_with("https://") && !found.iter().any(|f| f.0 == pos) {
            found.push((pos, u));
        }
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).collect()
}

/// The images Epic's launcher keeps for a game in its own catalog copy
/// (ProgramData\Epic\EpicGamesLauncher\Data\Catalog\catcache.bin), read only.
fn epic_images(catalog_id: &str) -> Vec<(String, String)> {
    static CACHE: OnceLock<Mutex<Option<HashMap<String, Vec<(String, String)>>>>> = OnceLock::new();
    let c = CACHE.get_or_init(|| Mutex::new(None));
    let mut g = c.lock().unwrap();
    if g.is_none() {
        let raw = fs::read(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Catalog\catcache.bin").unwrap_or_default();
        let text = String::from_utf8_lossy(&base64(&raw)).to_string();
        *g = Some(epic_parse(&text));
    }
    g.as_ref().and_then(|m| m.get(catalog_id).cloned()).unwrap_or_default()
}

/// Each catalog item's id and its key images (type, address).
pub fn epic_parse(text: &str) -> HashMap<String, Vec<(String, String)>> {
    let mut out = HashMap::new();
    let t = text.trim_start();
    let Some(inner) = t.strip_prefix('[') else { return out };
    for o in objects(inner) {
        let Some(id) = top_str(o, "id") else { continue };
        let Some(arr) = array_after(o, "keyImages") else { continue };
        let imgs: Vec<(String, String)> = objects(arr).into_iter()
            .filter_map(|i| Some((crate::patches::json_str(i, "type")?, crate::patches::json_str(i, "url")?)))
            .filter(|(_, u)| u.starts_with("https://"))
            .collect();
        if !imgs.is_empty() {
            out.insert(id, imgs);
        }
    }
    out
}

pub fn base64(b: &[u8]) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a') as u32 + 26),
            b'0'..=b'9' => Some((c - b'0') as u32 + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(b.len() * 3 / 4);
    let (mut acc, mut n) = (0u32, 0);
    for &c in b {
        let Some(v) = val(c) else { continue };
        acc = (acc << 6) | v;
        n += 1;
        if n == 4 {
            out.extend_from_slice(&[(acc >> 16) as u8, (acc >> 8) as u8, acc as u8]);
            acc = 0;
            n = 0;
        }
    }
    if n == 3 {
        out.extend_from_slice(&[(acc >> 10) as u8, (acc >> 2) as u8]);
    } else if n == 2 {
        out.push((acc >> 4) as u8);
    }
    out
}

// ---- GOG's requirements ------------------------------------------------------------------------

/// GOG's minimum and recommended lists for Windows, as label and text rows.
pub fn gog_details(t: &str) -> Option<Details> {
    // Windows' block (GOG lists Windows first, but look for it by name)
    let start = t.find("\"name\":\"windows\"").unwrap_or(0);
    let arr = t.get(start..).and_then(|s| array_after(s, "systemRequirements")).or_else(|| array_after(t, "systemRequirements"))?;
    let mut d = Details::default();
    for o in objects(arr) {
        let kind = crate::patches::json_str(o, "type").unwrap_or_default().to_lowercase();
        let Some(reqs) = array_after(o, "requirements") else { continue };
        let rows: Vec<(String, String)> = objects(reqs).into_iter().filter_map(|r| {
            let name = crate::patches::json_str(r, "name")?;
            let text = crate::patches::json_str(r, "description")?;
            let text = strip_tags(&text);
            if text.trim().is_empty() {
                return None;
            }
            Some((crate::games::label(name.trim().trim_end_matches(':').trim()), text.trim().to_string()))
        }).collect();
        if kind == "minimum" {
            d.min = rows;
        } else if kind == "recommended" {
            d.rec = rows;
        }
    }
    if d.min.is_empty() && d.rec.is_empty() { None } else { Some(d) }
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' => { tag = false; out.push(' ') }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---- small JSON helpers ------------------------------------------------------------------------

/// A string value at an object's own level (not inside its children).
pub fn top_str(o: &str, key: &str) -> Option<String> {
    let b = o.as_bytes();
    let (mut depth, mut i) = (0i32, 0usize);
    while i < b.len() {
        match b[i] {
            b'"' => {
                let rest = o.get(i + 1..)?;
                let (s, len) = crate::patches::unescape(rest);
                let after = i + 1 + len;
                if depth == 1 && s == key {
                    let v = o.get(after..)?.trim_start();
                    if let Some(v) = v.strip_prefix(':') {
                        let v = v.trim_start();
                        return v.strip_prefix('"').map(|r| crate::patches::unescape(r).0);
                    }
                }
                i = after;
                continue;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    None
}

fn json_int(t: &str, key: &str) -> Option<String> {
    let k = format!("\"{key}\"");
    let i = t.find(&k)? + k.len();
    let rest = t.get(i..)?.trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"').unwrap_or(rest);
    let n: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if n.is_empty() { None } else { Some(n) }
}

/// The inside of the array after `"key":` (without its brackets).
pub fn array_after<'a>(t: &'a str, key: &str) -> Option<&'a str> {
    let k = format!("\"{key}\"");
    let i = t.find(&k)? + k.len();
    let rest = t.get(i..)?.trim_start().strip_prefix(':')?.trim_start();
    let body = rest.strip_prefix('[')?;
    let end = close_of(body, b'[', b']')?;
    body.get(..end)
}

/// Where the bracket opened just before `s` closes, minding strings.
fn close_of(s: &str, open: u8, close: u8) -> Option<usize> {
    let (mut depth, mut in_str, mut esc) = (1i32, false, false);
    for (i, &c) in s.as_bytes().iter().enumerate() {
        if in_str {
            if esc { esc = false } else if c == b'\\' { esc = true } else if c == b'"' { in_str = false }
            continue;
        }
        if c == b'"' {
            in_str = true;
        } else if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

/// The objects at the top level of an array's inside, each with its braces.
pub fn objects(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    let (mut in_str, mut esc) = (false, false);
    let mut depth = 0i32;
    let mut start = 0;
    while i < b.len() {
        let c = b[i];
        if in_str {
            if esc { esc = false } else if c == b'\\' { esc = true } else if c == b'"' { in_str = false }
        } else if c == b'"' {
            in_str = true;
        } else if c == b'{' || c == b'[' {
            if depth == 0 && c == b'{' {
                start = i;
            }
            depth += 1;
        } else if c == b'}' || c == b']' {
            depth -= 1;
            if depth == 0 && c == b'}' {
                if let Some(o) = s.get(start..=i) {
                    out.push(o);
                }
            }
            if depth < 0 {
                break;
            }
        }
        i += 1;
    }
    out
}
