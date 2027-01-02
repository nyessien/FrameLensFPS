// The graphics card as Windows itself sees it, for any make (NVIDIA, AMD,
// Intel): the same readouts Task Manager uses.
//
//  - Which card is the main one: the adapter with the most dedicated video
//    memory (so a processor's built-in graphics is never taken for it).
//  - Its name, maker, video memory and driver version.
//  - Its temperature and memory clock (Windows 10 1803 and later, when the
//    driver reports them).
//  - Its utilisation and video memory in use, from Windows' performance
//    counters ("GPU Engine" and "GPU Adapter Memory").
//
// Nothing here touches any game: these are Windows' own read-only queries
// about the graphics adapter (gdi32 D3DKMT calls and pdh counters).

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Luid {
    low: u32,
    high: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AdapterInfo {
    h: u32,
    luid: Luid,
    sources: u32,
    precise: i32,
}

#[repr(C)]
struct EnumAdapters2 {
    n: u32,
    list: *mut AdapterInfo,
}

#[repr(C)]
struct QueryInfo {
    h: u32,
    kind: i32,
    data: *mut c_void,
    size: u32,
}

#[repr(C)]
#[derive(Default)]
struct PerfData {
    phys: u32,
    mem_freq: u64,
    mem_freq_max: u64,
    mem_freq_oc: u64,
    mem_bw: u64,
    pcie_bw: u64,
    fan_rpm: u32,
    power: u32,
    temp: u32,
    on: u8,
}

// KMTQUERYADAPTERINFOTYPE values (from Microsoft's own windows-sys bindings)
const QAI_GETSEGMENTSIZE: i32 = 3;
const QAI_ADAPTERREGISTRYINFO: i32 = 8;
const QAI_UMD_DRIVER_VERSION: i32 = 18;
const QAI_PHYSICALADAPTERDEVICEIDS: i32 = 31;
const QAI_ADAPTERPERFDATA: i32 = 62;

type EnumFn = unsafe extern "system" fn(*mut EnumAdapters2) -> i32;
type QueryFn = unsafe extern "system" fn(*mut QueryInfo) -> i32;

struct Kmt {
    enum2: EnumFn,
    query: QueryFn,
}

fn kmt() -> Option<&'static Kmt> {
    static K: OnceLock<Option<Kmt>> = OnceLock::new();
    K.get_or_init(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let w: Vec<u16> = "gdi32.dll".encode_utf16().chain(Some(0)).collect();
        let lib = LoadLibraryW(w.as_ptr());
        if lib.is_null() {
            return None;
        }
        let e = GetProcAddress(lib, b"D3DKMTEnumAdapters2\0".as_ptr())?;
        let q = GetProcAddress(lib, b"D3DKMTQueryAdapterInfo\0".as_ptr())?;
        Some(Kmt { enum2: std::mem::transmute(e), query: std::mem::transmute(q) })
    })
    .as_ref()
}

fn query<T>(h: u32, kind: i32, out: &mut T) -> bool {
    let Some(k) = kmt() else { return false };
    let mut q = QueryInfo { h, kind, data: out as *mut T as *mut c_void, size: std::mem::size_of::<T>() as u32 };
    unsafe { (k.query)(&mut q) == 0 }
}

/// The main graphics card.
#[derive(Clone, Default, Debug)]
pub struct Adapter {
    pub name: String,
    pub vendor: u32, // PCI vendor: 0x10DE NVIDIA, 0x1002 AMD, 0x8086 Intel
    pub device: u32, // PCI device id (0x2C02): a game's settings file may name it
    pub vram: u64,   // dedicated video memory, bytes
    pub driver: String,
    h: u32,
    luid: (u32, i32),
}

impl Adapter {
    pub fn make(&self) -> &'static str {
        match self.vendor {
            0x10DE => "NVIDIA",
            0x1002 | 0x1022 => "AMD",
            0x8086 => "Intel",
            _ => "",
        }
    }
    /// Windows' id for this card (low, high).
    pub fn luid(&self) -> (u32, i32) {
        self.luid
    }
    /// How Windows' performance counters name this card: "luid_0x00000000_0x0000D1F2".
    fn pdh_id(&self) -> String {
        format!("luid_0x{:08x}_0x{:08x}", self.luid.1 as u32, self.luid.0)
    }
}

/// Every graphics adapter Windows knows (the Basic Render Driver included).
pub fn adapters() -> Vec<Adapter> {
    let Some(k) = kmt() else { return Vec::new() };
    let mut list = vec![AdapterInfo::default(); 16];
    let mut e = EnumAdapters2 { n: list.len() as u32, list: list.as_mut_ptr() };
    if unsafe { (k.enum2)(&mut e) } != 0 {
        return Vec::new();
    }
    let n = (e.n as usize).min(list.len());
    let mut out = Vec::new();
    for a in &list[..n] {
        let mut reg = [0u16; 260 * 4];
        let name = if query(a.h, QAI_ADAPTERREGISTRYINFO, &mut reg) {
            let end = reg[..260].iter().position(|&c| c == 0).unwrap_or(260);
            String::from_utf16_lossy(&reg[..end]).trim().to_string()
        } else {
            String::new()
        };
        let mut seg = [0u64; 3];
        let vram = if query(a.h, QAI_GETSEGMENTSIZE, &mut seg) { seg[0] } else { 0 };
        let mut ids = [0u32; 7]; // physical index, then vendor, device, subvendor, subsystem, revision, bus
        let (vendor, device) = if query(a.h, QAI_PHYSICALADAPTERDEVICEIDS, &mut ids) { (ids[1], ids[2]) } else { (0, 0) };
        let mut ver = 0i64;
        let driver = if query(a.h, QAI_UMD_DRIVER_VERSION, &mut ver) && ver > 0 {
            let v = ver as u64;
            format!("{}.{}.{}.{}", v >> 48, (v >> 32) & 0xFFFF, (v >> 16) & 0xFFFF, v & 0xFFFF)
        } else {
            String::new()
        };
        out.push(Adapter { name, vendor, device, vram, driver, h: a.h, luid: (a.luid.low, a.luid.high) });
    }
    out
}

/// The graphics card being read: the one the game draws on while a game
/// runs (a laptop with a built-in and a separate GPU can use either), else
/// the usual card.
pub fn main_adapter() -> Option<Adapter> {
    // testing: FLFPS_FAKE_INTEL=1 makes the card an Intel Arc (Windows id 7)
    if crate::testenv("FLFPS_FAKE_INTEL").is_ok() {
        return Some(Adapter { name: "Intel(R) Arc(TM) B580 Graphics".into(), vendor: 0x8086, device: 0xE20B, vram: 12 << 30, driver: "32.0.101.6299".into(), h: 0, luid: (7, 0) });
    }
    if let Some(a) = ACTIVE.lock().unwrap().clone() {
        return Some(a);
    }
    usual_adapter()
}

/// The card the game moved to, when it isn't the usual one.
static ACTIVE: Mutex<Option<Adapter>> = Mutex::new(None);

/// Whether this PC has more than one real graphics card (a gaming laptop, or
/// a desktop using its processor's graphics too).
pub fn hybrid() -> bool {
    static H: OnceLock<bool> = OnceLock::new();
    *H.get_or_init(|| real_adapters().len() > 1)
}

fn real_adapters() -> Vec<Adapter> {
    static L: OnceLock<Vec<Adapter>> = OnceLock::new();
    L.get_or_init(|| {
        adapters().into_iter().filter(|a| {
            let n = a.name.to_lowercase();
            !n.contains("basic render") && !n.contains("basic display") && !n.contains("indirect") && !n.contains("virtual")
        }).collect()
    }).clone()
}

/// Follows the game to the card it draws on, from Windows' own per process
/// GPU counters (the same ones Task Manager shows; nothing touches the game).
/// Called with each reading; a switch needs the game's 3D work to be clearly
/// on the other card for 3 readings in a row.
fn follow_game(engine_items: &[(String, f64)]) {
    static STREAK: Mutex<(String, u32)> = Mutex::new((String::new(), 0));
    if !hybrid() {
        return;
    }
    let pid = crate::frames::GAME_PID.load(std::sync::atomic::Ordering::Relaxed);
    let mut act = ACTIVE.lock().unwrap();
    if pid == 0 {
        // no game: back to the usual card
        if act.is_some() {
            crate::log("GPU readings: back to the usual card");
        }
        *act = None;
        return;
    }
    let tag = format!("pid_{pid}_");
    let mut per: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    for (n, v) in engine_items {
        let l = n.to_lowercase();
        if l.starts_with(&tag) && l.contains("engtype_3d") {
            if let Some(i) = l.find("luid_") {
                *per.entry(l[i..].chars().take(26).collect()).or_default() += v; // "luid_0x…_0x…"
            }
        }
    }
    let Some((id, use_)) = per.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)) else { return };
    if use_ < 3.0 {
        return;
    }
    let now_id = act.clone().or_else(usual_adapter).map(|a| a.pdh_id()).unwrap_or_default();
    let mut s = STREAK.lock().unwrap();
    if id == now_id {
        *s = (String::new(), 0);
        return;
    }
    if s.0 == id {
        s.1 += 1;
    } else {
        *s = (id.clone(), 1);
    }
    if s.1 >= 3 {
        if let Some(a) = real_adapters().into_iter().find(|a| a.pdh_id() == id) {
            crate::log(&format!("GPU readings: the game draws on {} ({})", a.name, a.make()));
            *act = Some(a);
        }
        *s = (String::new(), 0);
    }
}

/// The usual card: on a PC with a separate graphics card, that card (the one
/// with the most dedicated video memory; looked up once).
pub fn usual_adapter() -> Option<Adapter> {
    static M: OnceLock<Option<Adapter>> = OnceLock::new();
    M.get_or_init(|| {
        let a = adapters().into_iter().filter(|a| !a.name.to_lowercase().contains("basic render"))
            .max_by_key(|a| a.vram)?;
        crate::log(&format!("main GPU (Windows): {} ({}), {:.0} GB, driver {}", a.name,
                            if a.make().is_empty() { format!("vendor {:04x}", a.vendor) } else { a.make().to_string() },
                            a.vram as f64 / 1073741824.0, if a.driver.is_empty() { "?" } else { &a.driver }));
        Some(a)
    }).clone()
}

/// What Windows reports about the main card right now.
#[derive(Default, Clone, Copy)]
pub struct Now {
    pub temp: Option<f64>,    // °C
    pub mem_clk: Option<f64>, // MHz
    pub util: Option<f64>,    // percent
    pub vram_used: Option<f64>, // GB
    pub vram_total: Option<f64>, // GB
}

pub fn read() -> Now {
    let mut n = Now::default();
    let Some(a) = main_adapter() else { return n };
    let mut p = PerfData::default();
    if query(a.h, QAI_ADAPTERPERFDATA, &mut p) {
        let t = p.temp as f64 / 10.0;
        if t > 5.0 && t < 130.0 {
            n.temp = Some(t);
        }
        let f = p.mem_freq as f64 / 1e6;
        if f > 50.0 && f < 40000.0 {
            n.mem_clk = Some(f);
        }
    }
    if a.vram > 0 {
        n.vram_total = Some(a.vram as f64 / 1073741824.0);
    }
    let (u, m) = counters(&a);
    n.util = u;
    n.vram_used = m.map(|b| b / 1073741824.0);
    n
}

// ---- performance counters ------------------------------------------------------------------

struct Pdh {
    q: isize,
    engine: isize,
    memory: isize,
    shared: isize,
}

unsafe impl Send for Pdh {}

fn pdh() -> &'static Mutex<Option<Pdh>> {
    static P: OnceLock<Mutex<Option<Pdh>>> = OnceLock::new();
    P.get_or_init(|| {
        use windows_sys::Win32::System::Performance::*;
        let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
        unsafe {
            let mut q = 0isize;
            if PdhOpenQueryW(std::ptr::null(), 0, &mut q) != 0 {
                return Mutex::new(None);
            }
            let (mut e, mut m) = (0isize, 0isize);
            let a = PdhAddEnglishCounterW(q, w(r"\GPU Engine(*)\Utilization Percentage").as_ptr(), 0, &mut e);
            let b = PdhAddEnglishCounterW(q, w(r"\GPU Adapter Memory(*)\Dedicated Usage").as_ptr(), 0, &mut m);
            if a != 0 && b != 0 {
                PdhCloseQuery(q);
                return Mutex::new(None);
            }
            // system memory the card is using as overflow (Task Manager's "Shared GPU memory")
            let mut sh = 0isize;
            let c = PdhAddEnglishCounterW(q, w(r"\GPU Adapter Memory(*)\Shared Usage").as_ptr(), 0, &mut sh);
            PdhCollectQueryData(q);
            Mutex::new(Some(Pdh { q, engine: if a == 0 { e } else { 0 }, memory: if b == 0 { m } else { 0 }, shared: if c == 0 { sh } else { 0 } }))
        }
    })
}

/// Every instance of a counter as (name, value).
fn items(c: isize) -> Vec<(String, f64)> {
    use windows_sys::Win32::System::Performance::*;
    if c == 0 {
        return Vec::new();
    }
    unsafe {
        let (mut size, mut count) = (0u32, 0u32);
        PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, std::ptr::null_mut());
        if size == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u8; size as usize + 64];
        let p = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, p) != 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for i in 0..count as usize {
            let it = &*p.add(i);
            let mut len = 0;
            while *it.szName.add(len) != 0 && len < 512 {
                len += 1;
            }
            let name = String::from_utf16_lossy(std::slice::from_raw_parts(it.szName, len));
            if it.FmtValue.CStatus == 0 {
                out.push((name, it.FmtValue.Anonymous.doubleValue));
            }
        }
        out
    }
}

/// FrameLens's own GPU use and PresentMon's (%, the busiest engine each uses,
/// as Task Manager shows per app), from the same Windows counters.
static OWN_GPU: Mutex<(Option<f64>, Option<f64>)> = Mutex::new((None, None));

fn note_own_gpu(all: &[(String, f64)]) {
    let busiest = |pid: u32| -> Option<f64> {
        if pid == 0 {
            return None;
        }
        let tag = format!("pid_{pid}_");
        all.iter().filter(|(n, _)| n.to_lowercase().starts_with(&tag)).map(|(_, v)| *v).fold(None, |a: Option<f64>, v| Some(a.map_or(v, |x| x.max(v))))
    };
    let own = busiest(std::process::id()).or(Some(0.0));
    let pm = busiest(crate::PM_PID.load(std::sync::atomic::Ordering::Relaxed));
    *OWN_GPU.lock().unwrap() = (own, pm);
}

/// (FrameLens, PresentMon) GPU use in %; None before the counters are read.
pub fn own_gpu() -> (Option<f64>, Option<f64>) {
    if pdh().lock().unwrap().is_none() {
        return (None, None);
    }
    *OWN_GPU.lock().unwrap()
}

/// (3D engine utilisation, dedicated memory in use in bytes) for the card.
fn counters(a: &Adapter) -> (Option<f64>, Option<f64>) {
    use windows_sys::Win32::System::Performance::PdhCollectQueryData;
    let g = pdh().lock().unwrap();
    let Some(p) = g.as_ref() else { return (None, None) };
    unsafe { PdhCollectQueryData(p.q) };
    let id = a.pdh_id();
    // each process's share of each engine: added up per engine, the busiest
    // 3D engine is the card's utilisation (as Task Manager shows it)
    let mut engines: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    let all = items(p.engine);
    follow_game(&all);
    note_own_gpu(&all);
    for (n, v) in all {
        let l = n.to_lowercase();
        if !l.contains(&id) || !l.contains("engtype_3d") {
            continue;
        }
        let eng = l.split("_eng_").nth(1).map(|s| s.split('_').next().unwrap_or("").to_string()).unwrap_or_default();
        *engines.entry(eng).or_default() += v;
    }
    let util = engines.values().cloned().fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v)))).map(|v| v.clamp(0.0, 100.0));
    let mem = items(p.memory).into_iter().filter(|(n, _)| n.to_lowercase().contains(&id)).map(|(_, v)| v)
        .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
    let shared = items(p.shared).into_iter().filter(|(n, _)| n.to_lowercase().contains(&id)).map(|(_, v)| v)
        .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
    *SHARED.lock().unwrap() = shared.map(|b| b / 1073741824.0);
    (util, mem)
}

/// The main card's shared memory in use (GB): system memory it borrows when
/// its own VRAM runs short, as Task Manager shows it. None until read.
static SHARED: Mutex<Option<f64>> = Mutex::new(None);

pub fn shared_gb() -> Option<f64> {
    *SHARED.lock().unwrap()
}

/// Every adapter, for the sensor list.
pub fn describe() -> String {
    let mut out = String::new();
    for a in adapters() {
        out += &format!("  {} | maker {} (vendor {:04x}) | {:.1} GB dedicated | driver {}\n", a.name,
                        if a.make().is_empty() { "?" } else { a.make() }, a.vendor, a.vram as f64 / 1073741824.0,
                        if a.driver.is_empty() { "?" } else { &a.driver });
    }
    if let Some(m) = main_adapter() {
        out += &format!("  main: {}\n", m.name);
        let n = read();
        out += &format!("  now: temp {:?} C, memory clock {:?} MHz, utilisation {:?} %, VRAM {:?} / {:?} GB\n",
                        n.temp, n.mem_clk, n.util, n.vram_used, n.vram_total);
    }
    out
}

// ---- each CPU thread's clock and use (Windows' own counters) ----------------------
//
// "% Processor Performance" is how fast a logical processor ran while busy, as a
// share of its base speed ("Processor Frequency"), so base x share is its clock.
// "% Processor Time" is how busy it was. Both are read once a second, for every
// logical processor, by a thread that only runs while the thread panel is on.

/// One logical processor: (clock in MHz, use in %).
pub type ThreadReading = (f64, f64);

static THREADS_NOW: Mutex<Vec<ThreadReading>> = Mutex::new(Vec::new());
static THREADS_WANTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The latest reading of every logical processor, in order (CPU 0, CPU 1, ...).
/// Asking keeps the reader running; it stops 10 seconds after the last ask.
pub fn cpu_threads() -> Vec<ThreadReading> {
    // test builds only: made-up readings when FLFPS_FAKE_THREADS is set
    if let Some(n) = crate::testenv("FLFPS_FAKE_THREADS").ok().and_then(|v| v.parse::<usize>().ok()) {
        return (0..n).map(|i| (5200.0 - (i % 5) as f64 * 75.0, ((i * 37) % 95) as f64 + 3.0)).collect();
    }
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    THREADS_WANTED.store(now_secs(), std::sync::atomic::Ordering::Relaxed);
    // when Windows' counters couldn't be opened, try again once a minute
    static FAILED_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let failed = FAILED_AT.load(std::sync::atomic::Ordering::Relaxed);
    if (failed == 0 || now_secs().saturating_sub(failed) >= 60) && !STARTED.swap(true, std::sync::atomic::Ordering::AcqRel) {
        std::thread::spawn(|| {
            let ok = threads_reader();
            FAILED_AT.store(if ok { 0 } else { now_secs() }, std::sync::atomic::Ordering::Relaxed);
            STARTED.store(false, std::sync::atomic::Ordering::Release);
        });
    }
    THREADS_NOW.lock().unwrap().clone()
}

/// "0,12" (group 0, processor 12) as a number to sort by; None for totals.
fn proc_index(name: &str) -> Option<u32> {
    let (g, n) = name.split_once(',')?;
    Some(g.trim().parse::<u32>().ok()? * 64 + n.trim().parse::<u32>().ok()?)
}

/// Reads until the panel is switched off; false if the counters couldn't be opened.
fn threads_reader() -> bool {
    static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    use windows_sys::Win32::System::Performance::*;
    let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    unsafe {
        let mut q = 0isize;
        if PdhOpenQueryW(std::ptr::null(), 0, &mut q) != 0 {
            if !TOLD.swap(true, std::sync::atomic::Ordering::Relaxed) {
                crate::log("thread panel: Windows' processor counters could not be opened");
            }
            return false;
        }
        let (mut perf, mut base, mut busy) = (0isize, 0isize, 0isize);
        let a = PdhAddEnglishCounterW(q, w(r"\Processor Information(*)\% Processor Performance").as_ptr(), 0, &mut perf);
        let b = PdhAddEnglishCounterW(q, w(r"\Processor Information(*)\Processor Frequency").as_ptr(), 0, &mut base);
        let c = PdhAddEnglishCounterW(q, w(r"\Processor Information(*)\% Processor Time").as_ptr(), 0, &mut busy);
        if c != 0 {
            if !TOLD.swap(true, std::sync::atomic::Ordering::Relaxed) {
                crate::log(&format!("thread panel: counters missing (performance {a:#x}, frequency {b:#x}, time {c:#x})"));
            }
            PdhCloseQuery(q);
            return false;
        }
        PdhCollectQueryData(q);
        let mut logged = false;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(1000));
            if now_secs().saturating_sub(THREADS_WANTED.load(std::sync::atomic::Ordering::Relaxed)) > 10 {
                break;
            }
            if PdhCollectQueryData(q) != 0 {
                continue;
            }
            let by = |c: isize| -> Vec<(u32, f64)> {
                if c == 0 {
                    return Vec::new();
                }
                let mut v: Vec<(u32, f64)> = items(c).into_iter().filter_map(|(n, x)| proc_index(&n).map(|i| (i, x))).collect();
                v.sort_by_key(|(i, _)| *i);
                v
            };
            let (pf, bs, bz) = (by(if a == 0 { perf } else { 0 }), by(if b == 0 { base } else { 0 }), by(busy));
            let out: Vec<ThreadReading> = bz.iter().map(|(i, u)| {
                let p = pf.iter().find(|(j, _)| j == i).map(|x| x.1);
                let f = bs.iter().find(|(j, _)| j == i).map(|x| x.1);
                let clk = match (p, f) {
                    (Some(p), Some(f)) if f > 0.0 && p > 0.0 => f * p / 100.0,
                    _ => f64::NAN,
                };
                (clk, u.clamp(0.0, 100.0))
            }).collect();
            if !logged && !out.is_empty() {
                logged = true;
                crate::log(&format!("thread panel: {} threads from Windows, CPU 0 at {:.0} MHz, {:.0}% busy", out.len(), out[0].0, out[0].1));
            }
            *THREADS_NOW.lock().unwrap() = out;
        }
        PdhCloseQuery(q);
        THREADS_NOW.lock().unwrap().clear();
        true
    }
}

// ---- performance and efficiency cores (Intel 12th gen and later, some AMD) ----------

/// For each logical processor, whether it is an efficiency core: empty on a
/// processor whose cores are all alike (looked up once, from Windows).
pub fn e_cores() -> &'static Vec<bool> {
    static E: OnceLock<Vec<bool>> = OnceLock::new();
    E.get_or_init(|| {
        use windows_sys::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, RelationProcessorCore,
                                                            SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX};
        let mut len = 0u32;
        unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut len) };
        if len == 0 || len > 1 << 20 {
            return Vec::new();
        }
        let mut buf = vec![0u64; len as usize / 8 + 1];
        if unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, buf.as_mut_ptr() as *mut _, &mut len) } == 0 {
            return Vec::new();
        }
        // (efficiency class, logical processors in group 0)
        let mut cores: Vec<(u8, u64)> = Vec::new();
        let base = buf.as_ptr() as *const u8;
        let mut off = 0usize;
        while off + 8 <= len as usize {
            let it = unsafe { &*(base.add(off) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX) };
            if it.Size == 0 {
                break;
            }
            let p = unsafe { &it.Anonymous.Processor };
            if p.GroupCount >= 1 && p.GroupMask[0].Group == 0 {
                cores.push((p.EfficiencyClass, p.GroupMask[0].Mask as u64));
            }
            off += it.Size as usize;
        }
        let top = cores.iter().map(|c| c.0).max().unwrap_or(0);
        if cores.iter().all(|c| c.0 == top) {
            return Vec::new();
        }
        let n = cores.iter().map(|c| 64 - c.1.leading_zeros() as usize).max().unwrap_or(0);
        let mut out = vec![false; n];
        for (class, mask) in cores {
            for i in 0..n {
                if mask >> i & 1 == 1 {
                    out[i] = class < top;
                }
            }
        }
        crate::log(&format!("CPU: {} performance and {} efficiency threads",
                            out.iter().filter(|e| !**e).count(), out.iter().filter(|e| **e).count()));
        out
    })
}
