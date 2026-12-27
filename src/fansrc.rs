//! Fans from other sensor tools, when HWiNFO isn't running: AIDA64 (its shared
//! memory, when "Enable shared memory" is on) and LibreHardwareMonitor (its
//! web server on this PC, when "Remote web server" is on). Both are only read;
//! each fan keeps the name that tool shows. Graphics card fans are left out
//! (the GPU card has its own fan reading).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// (the tool's name, its fans as (name, RPM)), as last read.
static LAST: Mutex<Option<(&'static str, Vec<(String, f64)>, Instant)>> = Mutex::new(None);
/// Asked for lately (HWiNFO isn't there): the reader only runs while it is.
static WANTED: Mutex<Option<Instant>> = Mutex::new(None);
static STARTED: AtomicBool = AtomicBool::new(false);

/// The fans another tool reports now, and which tool: AIDA64 first, then
/// LibreHardwareMonitor. None when neither has any.
pub fn fans() -> Option<(&'static str, Vec<(String, f64)>)> {
    *WANTED.lock().unwrap() = Some(Instant::now());
    if !STARTED.swap(true, Ordering::Relaxed) {
        std::thread::spawn(reader);
    }
    LAST.lock().unwrap().as_ref().filter(|l| l.2.elapsed() < Duration::from_secs(6)).map(|l| (l.0, l.1.clone()))
}

fn reader() {
    loop {
        let wanted = WANTED.lock().unwrap().map_or(false, |t| t.elapsed() < Duration::from_secs(10));
        if wanted {
            let found = aida64().map(|f| ("AIDA64", f)).or_else(|| lhm().map(|f| ("LibreHardwareMonitor", f)));
            *LAST.lock().unwrap() = found.map(|(n, f)| (n, f, Instant::now()));
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// AIDA64's shared memory: "<fan><id>FCPU</id><label>CPU</label><value>1180</value></fan>"...
fn aida64() -> Option<Vec<(String, f64)>> {
    let s = crate::sensors::Shm::open("AIDA64_SensorValues")?;
    let text = s.all_text();
    let mut out = Vec::new();
    for part in text.split("<fan>").skip(1) {
        let tag = |t: &str| part.split(&format!("<{t}>")).nth(1).and_then(|x| x.split(&format!("</{t}>")).next()).map(|x| x.trim().to_string());
        let (Some(id), Some(label), Some(val)) = (tag("id"), tag("label"), tag("value")) else { continue };
        // the graphics card's fans ("FGPU1") have their own reading
        if id.to_uppercase().starts_with("FGPU") || label.is_empty() {
            continue;
        }
        if let Ok(v) = val.replace(',', ".").parse::<f64>() {
            out.push((label, v));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// LibreHardwareMonitor's web server (http://localhost:8085/data.json): every
/// sensor that's a fan ("/fan/" in its id, or under a "Fans" group), except
/// those of a graphics card.
fn lhm() -> Option<Vec<(String, f64)>> {
    let body = local_get(8085, "/data.json")?;
    let json = Json::parse(&body)?;
    let mut out = Vec::new();
    walk(&json, &mut Vec::new(), &mut out);
    (!out.is_empty()).then_some(out)
}

fn walk(n: &Json, path: &mut Vec<String>, out: &mut Vec<(String, f64)>) {
    let text = n.get("Text").and_then(|t| t.str()).unwrap_or("").to_string();
    let id = n.get("SensorId").and_then(|t| t.str()).unwrap_or("").to_lowercase();
    let value = n.get("Value").and_then(|t| t.str()).unwrap_or("");
    if value.ends_with("RPM") {
        let under_fans = path.last().map_or(false, |p| p.eq_ignore_ascii_case("fans"));
        let gpu = id.starts_with("/gpu") || path.iter().any(|p| {
            let l = p.to_lowercase();
            l.contains("nvidia") || l.contains("geforce") || l.contains("radeon") || l.contains("arc ")
        });
        if (id.contains("/fan/") || under_fans) && !gpu && !text.is_empty() {
            let v = value.trim_end_matches("RPM").trim().replace(',', ".");
            if let Ok(v) = v.parse::<f64>() {
                out.push((text.clone(), v));
            }
        }
    }
    if let Some(Json::Arr(kids)) = n.get("Children") {
        path.push(text);
        for k in kids {
            walk(k, path, out);
        }
        path.pop();
    }
}

/// A plain GET to a tool on this PC (no proxy, short waits).
fn local_get(port: u16, path: &str) -> Option<String> {
    use windows_sys::Win32::Networking::WinHttp::*;
    let w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    unsafe {
        let s = WinHttpOpen(w("FrameLens FPS").as_ptr(), WINHTTP_ACCESS_TYPE_NO_PROXY, std::ptr::null(), std::ptr::null(), 0);
        if s.is_null() {
            return None;
        }
        WinHttpSetTimeouts(s, 400, 400, 800, 800);
        let c = WinHttpConnect(s, w("localhost").as_ptr(), port, 0);
        let mut body = None;
        if !c.is_null() {
            let r = WinHttpOpenRequest(c, w("GET").as_ptr(), w(path).as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0);
            if !r.is_null() {
                if WinHttpSendRequest(r, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) != 0 && WinHttpReceiveResponse(r, std::ptr::null_mut()) != 0 {
                    let mut out: Vec<u8> = Vec::new();
                    loop {
                        let mut n = 0u32;
                        if WinHttpQueryDataAvailable(r, &mut n) == 0 || n == 0 || out.len() > 4_000_000 {
                            break;
                        }
                        let mut buf = vec![0u8; n as usize];
                        let mut got = 0u32;
                        if WinHttpReadData(r, buf.as_mut_ptr() as *mut _, n, &mut got) == 0 || got == 0 {
                            break;
                        }
                        out.extend_from_slice(&buf[..got as usize]);
                    }
                    body = Some(String::from_utf8_lossy(&out).to_string());
                }
                WinHttpCloseHandle(r);
            }
            WinHttpCloseHandle(c);
        }
        WinHttpCloseHandle(s);
        body
    }
}

/// Just enough JSON for LibreHardwareMonitor's tree.
enum Json {
    Obj(Vec<(String, Json)>),
    Arr(Vec<Json>),
    Str(String),
    Other,
}

impl Json {
    fn parse(s: &str) -> Option<Json> {
        let b = s.as_bytes();
        let mut i = 0;
        let v = Self::value(b, &mut i, 0)?;
        Some(v)
    }
    fn get(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.iter().find(|(a, _)| a == k).map(|(_, v)| v),
            _ => None,
        }
    }
    fn str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    fn ws(b: &[u8], i: &mut usize) {
        while *i < b.len() && (b[*i] as char).is_ascii_whitespace() {
            *i += 1;
        }
    }
    fn value(b: &[u8], i: &mut usize, depth: u32) -> Option<Json> {
        if depth > 64 {
            return None;
        }
        Self::ws(b, i);
        match *b.get(*i)? {
            b'{' => {
                *i += 1;
                let mut m = Vec::new();
                loop {
                    Self::ws(b, i);
                    if *b.get(*i)? == b'}' {
                        *i += 1;
                        break;
                    }
                    let Json::Str(k) = Self::value(b, i, depth + 1)? else { return None };
                    Self::ws(b, i);
                    if *b.get(*i)? != b':' {
                        return None;
                    }
                    *i += 1;
                    let v = Self::value(b, i, depth + 1)?;
                    m.push((k, v));
                    Self::ws(b, i);
                    match *b.get(*i)? {
                        b',' => *i += 1,
                        b'}' => {
                            *i += 1;
                            break;
                        }
                        _ => return None,
                    }
                }
                Some(Json::Obj(m))
            }
            b'[' => {
                *i += 1;
                let mut a = Vec::new();
                loop {
                    Self::ws(b, i);
                    if *b.get(*i)? == b']' {
                        *i += 1;
                        break;
                    }
                    a.push(Self::value(b, i, depth + 1)?);
                    Self::ws(b, i);
                    match *b.get(*i)? {
                        b',' => *i += 1,
                        b']' => {
                            *i += 1;
                            break;
                        }
                        _ => return None,
                    }
                }
                Some(Json::Arr(a))
            }
            b'"' => {
                *i += 1;
                let mut out = Vec::new();
                while *i < b.len() && b[*i] != b'"' {
                    if b[*i] == b'\\' && *i + 1 < b.len() {
                        *i += 1;
                        match b[*i] {
                            b'n' => out.push(b'\n'),
                            b't' => out.push(b'\t'),
                            b'u' if *i + 4 < b.len() => {
                                let hex = std::str::from_utf8(&b[*i + 1..*i + 5]).ok()?;
                                let c = char::from_u32(u32::from_str_radix(hex, 16).ok()?).unwrap_or('?');
                                let mut tmp = [0u8; 4];
                                out.extend_from_slice(c.encode_utf8(&mut tmp).as_bytes());
                                *i += 4;
                            }
                            c => out.push(c),
                        }
                    } else {
                        out.push(b[*i]);
                    }
                    *i += 1;
                }
                *i += 1;
                Some(Json::Str(String::from_utf8_lossy(&out).to_string()))
            }
            _ => {
                while *i < b.len() && !matches!(b[*i], b',' | b'}' | b']') {
                    *i += 1;
                }
                Some(Json::Other)
            }
        }
    }
}
