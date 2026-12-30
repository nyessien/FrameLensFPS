// Game pictures: covers, banners, wide backgrounds, logos and icons.
//
// Nothing here touches the game. Pictures come, in order, from:
//   1. Steam's own saved copies on disk (Steam\appcache\librarycache),
//   2. Steam's public image server, asked only for the game's Steam number,
//   3. the images an Xbox / Game Pass game installs next to itself,
//   4. the icon inside the game's exe file, read from disk like Explorer does.
// Each picture is shrunk once and kept in %APPDATA%\FrameLens FPS\art, so the
// app stays light. Game pictures belong to their publishers: they are only
// ever shown from the user's own PC, never shipped with the app.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Cover,  // tall box art, 2:3
    Banner, // the store header, about 2.1:1
    Hero,   // the wide background
    Logo,   // the game's name, see-through
    Icon,   // square
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Cover => "cover",
            Kind::Banner => "banner",
            Kind::Hero => "hero",
            Kind::Logo => "logo",
            Kind::Icon => "icon",
        }
    }
    /// The largest size kept (the picture is shrunk to fit).
    fn max(self) -> (u32, u32) {
        match self {
            Kind::Cover => (240, 360),
            Kind::Banner => (460, 215),
            Kind::Hero => (1600, 520),
            Kind::Logo => (640, 360),
            Kind::Icon => (128, 128),
        }
    }
}

pub struct Img {
    pub w: i32,
    pub h: i32,
    pub rgba: Vec<u8>,
}

enum Slot {
    Waiting,
    Done(Option<Arc<Img>>),
}

struct State {
    slots: HashMap<(String, Kind), Slot>,
    queue: VecDeque<(String, Kind)>,
    exes: HashMap<String, String>, // key -> exe, for games without a history yet
    worker: bool,
}

fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(State { slots: HashMap::new(), queue: VecDeque::new(), exes: HashMap::new(), worker: false }))
}

fn dir() -> Option<PathBuf> {
    std::env::var("APPDATA").ok().map(|a| PathBuf::from(a).join("FrameLens FPS").join("art"))
}

/// Tell the art finder which exe a game key belongs to.
pub fn note_exe(exe: &str) {
    if exe.is_empty() {
        return;
    }
    let key = crate::history::key_of(exe);
    state().lock().unwrap().exes.entry(key).or_insert_with(|| exe.to_string());
}

/// A game's picture of this kind, if there is one. The first ask starts the
/// search in the background and returns None; the settings window redraws
/// every half second, so the picture appears as soon as it's found.
pub fn get(key: &str, kind: Kind) -> Option<Arc<Img>> {
    if key.is_empty() || crate::settings::get().game_art == 0 {
        return None;
    }
    let mut st = state().lock().unwrap();
    let k = (key.to_string(), kind);
    match st.slots.get(&k) {
        Some(Slot::Done(i)) => return i.clone(),
        Some(Slot::Waiting) => return None,
        None => {}
    }
    st.slots.insert(k.clone(), Slot::Waiting);
    st.queue.push_back(k);
    if !st.worker {
        st.worker = true;
        std::thread::spawn(worker);
    }
    None
}

/// The first of these kinds that has a picture.
pub fn first(key: &str, kinds: &[Kind]) -> Option<(Kind, Arc<Img>)> {
    let mut out = None;
    for k in kinds {
        if let Some(i) = get(key, *k) {
            if out.is_none() {
                out = Some((*k, i));
            }
        }
    }
    out
}

/// Look again for one game's pictures (a store match was found or answered);
/// `wipe` also drops the pictures already kept, so the letters tile returns.
pub fn refresh(key: &str, wipe: bool) {
    let kinds = [Kind::Cover, Kind::Banner, Kind::Hero, Kind::Logo, Kind::Icon];
    {
        let mut st = state().lock().unwrap();
        st.slots.retain(|(k, _), _| k != key);
        st.queue.retain(|(k, _)| k != key);
    }
    for kind in kinds {
        if let Some(f) = file_of(key, kind, "none") {
            let _ = fs::remove_file(f);
        }
        if wipe && kind != Kind::Icon {
            if let Some(f) = file_of(key, kind, "img") {
                let _ = fs::remove_file(f);
            }
        }
    }
}

/// Forget pictures (after the setting changes, or Refresh pictures).
pub fn reset(delete_files: bool) {
    let mut st = state().lock().unwrap();
    st.slots.clear();
    st.queue.clear();
    if delete_files {
        if let Some(d) = dir() {
            let _ = fs::remove_dir_all(d);
        }
    }
}

fn worker() {
    loop {
        let next = state().lock().unwrap().queue.pop_front();
        let Some((key, kind)) = next else {
            std::thread::sleep(Duration::from_millis(150));
            continue;
        };
        let img = load(&key, kind).map(Arc::new);
        state().lock().unwrap().slots.insert((key, kind), Slot::Done(img));
    }
}

// ---- finding a picture ---------------------------------------------------------------------

fn file_of(key: &str, kind: Kind, ext: &str) -> Option<PathBuf> {
    let safe: String = key.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '-' }).collect();
    dir().map(|d| d.join(format!("{safe} {}.{ext}", kind.name())))
}

fn load(key: &str, kind: Kind) -> Option<Img> {
    // kept from before
    if let Some(f) = file_of(key, kind, "img") {
        if let Some(i) = read_img(&f) {
            return Some(i);
        }
    }
    // searched before and nothing found: try again after a week
    let none = file_of(key, kind, "none")?;
    if let Ok(m) = fs::metadata(&none).and_then(|m| m.modified()) {
        if SystemTime::now().duration_since(m).map_or(true, |d| d < Duration::from_secs(7 * 86400)) {
            return None;
        }
    }
    let found = search(key, kind).map(|i| shrink(i, kind.max()));
    let _ = fs::create_dir_all(dir()?);
    match &found {
        Some(i) => {
            write_img(&file_of(key, kind, "img")?, i);
            let _ = fs::remove_file(&none);
        }
        None => {
            let _ = fs::write(&none, b"");
        }
    }
    found
}

fn search(key: &str, kind: Kind) -> Option<Img> {
    // the game's exe and Steam number: from its history, or the game in front
    let ss = crate::history::load(key);
    let mut exe = ss.iter().rev().map(|s| s.exe.clone()).find(|e| !e.is_empty()).unwrap_or_default();
    if exe.is_empty() {
        exe = state().lock().unwrap().exes.get(key).cloned().unwrap_or_default();
    }
    let mut appid = ss.iter().rev().map(|s| s.appid.clone()).find(|a| !a.is_empty()).unwrap_or_default();
    // an installed Steam game never played with FrameLens: "steam 1234"
    if appid.is_empty() {
        if let Some(id) = key.strip_prefix("steam ") {
            appid = id.to_string();
        }
    }
    let (gv, path) = if exe.is_empty() { (Default::default(), None) } else { crate::patches::find_with_path(&exe) };
    if appid.is_empty() {
        appid = gv.appid.clone();
    }
    // Epic, Xbox and GOG games: the store's own picture, then the Steam match
    let online = crate::settings::get().game_art >= 2;
    if appid.is_empty() && kind != Kind::Icon && online {
        for u in crate::online::picture_urls(key, kind) {
            if let Some(i) = url_img(&u) {
                return Some(i);
            }
        }
        if let Some(a) = crate::online::steam_appid(key) {
            appid = a;
        }
    }
    if !appid.is_empty() && kind != Kind::Icon {
        if let Some(i) = steam_disk(&appid, kind) {
            return Some(i);
        }
        if crate::settings::get().game_art >= 2 {
            if let Some(i) = steam_web(&appid, kind) {
                return Some(i);
            }
        }
    }
    if let Some(p) = &path {
        if kind != Kind::Cover {
            if let Some(i) = xbox_assets(p, kind) {
                return Some(i);
            }
        }
        if kind == Kind::Icon {
            return exe_icon(p);
        }
    }
    None
}

/// The file names Steam uses for each kind.
fn steam_names(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Cover => &["library_600x900_2x.jpg", "library_600x900.jpg"],
        Kind::Banner => &["header.jpg", "library_header.jpg"],
        Kind::Hero => &["library_hero.jpg"],
        Kind::Logo => &["logo.png"],
        Kind::Icon => &[],
    }
}

fn steam_disk(appid: &str, kind: Kind) -> Option<Img> {
    let cache = crate::patches::steam_root().join("appcache").join("librarycache");
    for n in steam_names(kind) {
        // older Steam: librarycache\<appid>_header.jpg
        if let Some(i) = decode_file(&cache.join(format!("{appid}_{n}"))) {
            return Some(i);
        }
        // newer Steam: librarycache\<appid>\header.jpg, sometimes one folder deeper
        let d = cache.join(appid);
        if let Some(i) = decode_file(&d.join(n)) {
            return Some(i);
        }
        if let Ok(rd) = fs::read_dir(&d) {
            for e in rd.flatten() {
                if e.file_type().map_or(false, |t| t.is_dir()) {
                    if let Some(i) = decode_file(&e.path().join(n)) {
                        return Some(i);
                    }
                }
            }
        }
    }
    None
}

fn steam_web(appid: &str, kind: Kind) -> Option<Img> {
    if !appid.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    for n in steam_names(kind) {
        if n.contains("_2x") || n.starts_with("library_header") {
            continue;
        }
        if let Some(b) = crate::patches::https_bytes("cdn.cloudflare.steamstatic.com", &format!("/steam/apps/{appid}/{n}"), true) {
            if let Some(i) = decode(&b) {
                return Some(i);
            }
        }
    }
    // newer games keep their header under another address: the store says where
    if kind == Kind::Banner {
        let j = crate::patches::https_bytes("store.steampowered.com", &format!("/api/appdetails?appids={appid}&filters=basic"), true)?;
        let url = crate::patches::json_str(&String::from_utf8_lossy(&j), "header_image")?;
        let rest = url.strip_prefix("https://")?;
        let (host, path) = rest.split_once('/')?;
        if host.ends_with("steamstatic.com") || host.ends_with("steampowered.com") || host.ends_with("akamaihd.net") {
            return decode(&crate::patches::https_bytes(host, &format!("/{path}"), true)?);
        }
    }
    None
}

/// A picture from a store's image server (https only, known stores only).
fn url_img(u: &str) -> Option<Img> {
    let rest = u.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    let ok = ["epicgames.com", "unrealengine.com", "gog-statics.com", "gog.com", "s-microsoft.com", "steamstatic.com"];
    if !ok.iter().any(|h| host == *h || host.ends_with(&format!(".{h}"))) {
        return None;
    }
    decode(&crate::patches::https_bytes(host, &format!("/{path}"), true)?)
}

/// Xbox / Game Pass games list their tiles in appxmanifest.xml.
fn xbox_assets(exe_path: &Path, kind: Kind) -> Option<Img> {
    let mut d = exe_path.parent();
    let mut manifest = None;
    for _ in 0..6 {
        let Some(dd) = d else { break };
        if dd.join("appxmanifest.xml").exists() {
            manifest = Some(dd.to_path_buf());
            break;
        }
        d = dd.parent();
    }
    let root = manifest?;
    let t = fs::read_to_string(root.join("appxmanifest.xml")).ok()?;
    let attrs: &[&str] = match kind {
        Kind::Icon => &["Square150x150Logo=\"", "Square44x44Logo=\""],
        Kind::Banner => &["Wide310x150Logo=\""],
        Kind::Hero => &["<uap:SplashScreen Image=\"", "SplashScreen Image=\""],
        Kind::Logo => &["<Logo>"],
        Kind::Cover => &[],
    };
    for a in attrs {
        let Some(i) = t.find(a) else { continue };
        let rest = &t[i + a.len()..];
        let rel = rest.split(['"', '<']).next()?.replace('/', "\\");
        if let Some(img) = asset(&root, &rel) {
            return Some(img);
        }
    }
    None
}

/// An appx asset: the file itself, or its largest ".scale-200" style copy.
fn asset(root: &Path, rel: &str) -> Option<Img> {
    let p = root.join(rel);
    if let Some(i) = decode_file(&p) {
        return Some(i);
    }
    let stem = p.file_stem()?.to_string_lossy().to_lowercase();
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut best: Option<(u64, PathBuf)> = None;
    for e in fs::read_dir(p.parent()?).ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if n.starts_with(&format!("{stem}.")) && n.ends_with(&ext) && !n.contains("contrast") {
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            if best.as_ref().map_or(true, |b| size > b.0) {
                best = Some((size, e.path()));
            }
        }
    }
    decode_file(&best?.1)
}

/// The big icon inside an exe file.
fn exe_icon(p: &Path) -> Option<Img> {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let w: Vec<u16> = p.to_string_lossy().encode_utf16().chain(Some(0)).collect();
    let mut path = [0u16; 260];
    let n = w.len().min(259);
    path[..n].copy_from_slice(&w[..n]);
    unsafe {
        let mut icon: HICON = std::ptr::null_mut();
        let mut id = 0u32;
        let size = 128;
        if PrivateExtractIconsW(path.as_ptr(), 0, size, size, &mut icon, &mut id, 1, 0) == 0 || icon.is_null() {
            return None;
        }
        let mut info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(icon, &mut info) == 0 {
            DestroyIcon(icon);
            return None;
        }
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let read = |bmp: HBITMAP| -> Option<(i32, i32, Vec<u8>)> {
            if bmp.is_null() {
                return None;
            }
            let mut bm: BITMAP = std::mem::zeroed();
            GetObjectW(bmp, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _);
            let (bw, bh) = (bm.bmWidth, bm.bmHeight);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = bw;
            bi.bmiHeader.biHeight = -bh;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let mut px = vec![0u8; (bw * bh * 4) as usize];
            if GetDIBits(dc, bmp, 0, bh as u32, px.as_mut_ptr() as *mut _, &mut bi, DIB_RGB_COLORS) == 0 {
                return None;
            }
            Some((bw, bh, px))
        };
        let color = read(info.hbmColor);
        let mask = read(info.hbmMask);
        DeleteDC(dc);
        if !info.hbmColor.is_null() {
            DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_null() {
            DeleteObject(info.hbmMask);
        }
        DestroyIcon(icon);
        let (bw, bh, mut px) = color?;
        let has_alpha = px.chunks(4).any(|c| c[3] != 0);
        for (i, c) in px.chunks_mut(4).enumerate() {
            c.swap(0, 2); // BGRA to RGBA
            if !has_alpha {
                // old icons: the mask says what's see-through
                let opaque = mask.as_ref().map_or(true, |(_, _, m)| m.get(i * 4).map_or(true, |v| *v == 0));
                c[3] = if opaque { 255 } else { 0 };
            }
        }
        Some(Img { w: bw, h: bh, rgba: px })
    }
}

// ---- pictures ---------------------------------------------------------------------------

fn decode_file(p: &Path) -> Option<Img> {
    let b = fs::read(p).ok()?;
    decode(&b)
}

fn decode(b: &[u8]) -> Option<Img> {
    let i = image::load_from_memory(b).ok()?.to_rgba8();
    let (w, h) = i.dimensions();
    if w < 8 || h < 8 {
        return None;
    }
    Some(Img { w: w as i32, h: h as i32, rgba: i.into_raw() })
}

/// Shrink to fit inside (mw, mh), averaging pixels.
fn shrink(i: Img, (mw, mh): (u32, u32)) -> Img {
    let f = (mw as f64 / i.w as f64).min(mh as f64 / i.h as f64);
    if f >= 1.0 {
        return i;
    }
    let (nw, nh) = (((i.w as f64 * f).round() as i32).max(1), ((i.h as f64 * f).round() as i32).max(1));
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    for y in 0..nh {
        let (y0, y1) = (y * i.h / nh, ((y + 1) * i.h / nh).max(y * i.h / nh + 1).min(i.h));
        for x in 0..nw {
            let (x0, x1) = (x * i.w / nw, ((x + 1) * i.w / nw).max(x * i.w / nw + 1).min(i.w));
            let mut s = [0f32; 4];
            let mut n = 0f32;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let k = ((sy * i.w + sx) * 4) as usize;
                    let a = i.rgba[k + 3] as f32 / 255.0;
                    s[0] += i.rgba[k] as f32 * a;
                    s[1] += i.rgba[k + 1] as f32 * a;
                    s[2] += i.rgba[k + 2] as f32 * a;
                    s[3] += a;
                    n += 1.0;
                }
            }
            let o = ((y * nw + x) * 4) as usize;
            if s[3] > 0.0 {
                out[o] = (s[0] / s[3]).round() as u8;
                out[o + 1] = (s[1] / s[3]).round() as u8;
                out[o + 2] = (s[2] / s[3]).round() as u8;
                out[o + 3] = (s[3] / n * 255.0).round() as u8;
            }
        }
    }
    Img { w: nw, h: nh, rgba: out }
}

fn write_img(p: &Path, i: &Img) {
    let mut b = Vec::with_capacity(8 + i.rgba.len());
    b.extend_from_slice(&(i.w as u32).to_le_bytes());
    b.extend_from_slice(&(i.h as u32).to_le_bytes());
    b.extend_from_slice(&i.rgba);
    let _ = fs::write(p, b);
}

fn read_img(p: &Path) -> Option<Img> {
    let b = fs::read(p).ok()?;
    if b.len() < 8 {
        return None;
    }
    let w = u32::from_le_bytes(b[0..4].try_into().ok()?) as i32;
    let h = u32::from_le_bytes(b[4..8].try_into().ok()?) as i32;
    if w <= 0 || h <= 0 || b.len() != 8 + (w * h * 4) as usize {
        return None;
    }
    Some(Img { w, h, rgba: b[8..].to_vec() })
}

/// Forgets every picture (found again as games are shown).
pub fn clear() {
    {
        let mut st = state().lock().unwrap();
        st.slots.clear();
        st.queue.clear();
    }
    if let Some(d) = dir() {
        let _ = fs::remove_dir_all(d);
    }
}
