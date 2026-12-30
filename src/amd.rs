// AMD Radeon readings from AMD's own driver library (ADL, atiadlxx.dll),
// the AMD counterpart of NVIDIA's NVML: read-only, part of the driver, and
// it never touches any game. Only opened when the main card is an AMD one.
//
// One call (ADL2_New_QueryPMLogData_Get) returns every sensor the card has:
// 256 entries, each "supported" and a value. The entry numbers are AMD's
// published ADL_PMLOG_ list. Values are checked for sense before use, and
// the buffer given to ADL is twice the size it needs, as a safety margin.

use std::ffi::c_void;

// ADL_PMLOG_ sensor numbers (AMD's published list)
const GFX_CLK: usize = 1;
const MEM_CLK: usize = 2;
const TEMP_EDGE: usize = 8;
const TEMP_MEM: usize = 9;
const FAN_PCT: usize = 15;
const ACTIVITY_GFX: usize = 19;
const ASIC_POWER: usize = 23;
const TEMP_HOTSPOT: usize = 27;

type Alloc = unsafe extern "C" fn(i32) -> *mut c_void;
type Create = unsafe extern "C" fn(Alloc, i32, *mut *mut c_void) -> i32;
type Count = unsafe extern "C" fn(*mut c_void, *mut i32) -> i32;
type Query = unsafe extern "C" fn(*mut c_void, i32, *mut i32) -> i32;

unsafe extern "C" fn alloc(size: i32) -> *mut c_void {
    // ADL asks for a little memory at start; it's kept for the app's life
    Box::leak(vec![0u8; size.max(0) as usize].into_boxed_slice()).as_mut_ptr() as *mut c_void
}

pub struct Adl {
    ctx: *mut c_void,
    query: Query,
    index: i32,
}

unsafe impl Send for Adl {}

/// The readings in AMD's units.
#[derive(Default, Clone, Copy, Debug)]
pub struct Now {
    pub util: Option<f64>,
    pub temp: Option<f64>,
    pub hot: Option<f64>,
    pub mem_t: Option<f64>,
    pub power: Option<f64>,
    pub clk: Option<f64>,
    pub mem_clk: Option<f64>,
    pub fan: Option<f64>,
}

impl Adl {
    pub fn open() -> Option<Adl> {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        unsafe {
            let w: Vec<u16> = "atiadlxx.dll".encode_utf16().chain(Some(0)).collect();
            let lib = LoadLibraryW(w.as_ptr());
            if lib.is_null() {
                return None;
            }
            let create: Create = std::mem::transmute(GetProcAddress(lib, b"ADL2_Main_Control_Create\0".as_ptr())?);
            let count: Count = std::mem::transmute(GetProcAddress(lib, b"ADL2_Adapter_NumberOfAdapters_Get\0".as_ptr())?);
            let query: Query = std::mem::transmute(GetProcAddress(lib, b"ADL2_New_QueryPMLogData_Get\0".as_ptr())?);
            let mut ctx: *mut c_void = std::ptr::null_mut();
            if create(alloc, 1, &mut ctx) != 0 || ctx.is_null() {
                return None;
            }
            let mut n = 0i32;
            if count(ctx, &mut n) != 0 {
                return None;
            }
            // the adapter that reports a GPU temperature and the most activity
            // (several ADL entries can be one card; a built-in Radeon may be one)
            let mut best: Option<(i32, f64)> = None;
            for i in 0..n.clamp(0, 32) {
                let a = Adl { ctx, query, index: i };
                let Some(s) = a.raw() else { continue };
                if s.temp.is_none() {
                    continue;
                }
                let score = s.power.unwrap_or(0.0) + s.clk.unwrap_or(0.0) / 1000.0;
                if best.map_or(true, |b| score > b.1) {
                    best = Some((i, score));
                }
            }
            let (index, _) = best?;
            crate::log(&format!("AMD driver library (ADL): reading adapter {index}"));
            Some(Adl { ctx, query, index })
        }
    }

    fn raw(&self) -> Option<Now> {
        // size, then 256 × (supported, value); twice that as a margin
        let mut buf = vec![0i32; (1 + 256 * 2) * 2];
        buf[0] = ((1 + 256 * 2) * 4) as i32;
        if unsafe { (self.query)(self.ctx, self.index, buf.as_mut_ptr()) } != 0 {
            return None;
        }
        let get = |j: usize| -> Option<f64> { (buf[1 + 2 * j] != 0).then(|| buf[2 + 2 * j] as f64) };
        let t = |v: Option<f64>| v.filter(|v| *v > 5.0 && *v < 130.0);
        Some(Now {
            util: get(ACTIVITY_GFX).filter(|v| (0.0..=100.0).contains(v)),
            temp: t(get(TEMP_EDGE)),
            hot: t(get(TEMP_HOTSPOT)),
            mem_t: t(get(TEMP_MEM)),
            power: get(ASIC_POWER).filter(|v| *v > 0.0 && *v < 1500.0),
            clk: get(GFX_CLK).filter(|v| *v > 0.0 && *v < 10000.0),
            mem_clk: get(MEM_CLK).filter(|v| *v > 0.0 && *v < 40000.0),
            fan: get(FAN_PCT).filter(|v| (0.0..=100.0).contains(v)),
        })
    }

    pub fn read(&self) -> Now {
        self.raw().unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// Driver Anti-Lag (the switch in AMD Software), from AMD's ADLX library
// (amdadlx64.dll, part of the driver). Only its "is it on" and "which level"
// questions are asked: nothing is ever set. ADLX is asked in a short-lived
// copy of FrameLens (--adlx-probe), so a driver problem can never take the
// app down; the answer is kept for a minute.

/// The driver's Anti-Lag: on, and whether it's the Anti-Lag Next level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriverAntiLag {
    pub on: bool,
    pub next: bool,
}

impl DriverAntiLag {
    pub fn text(&self) -> &'static str {
        match (self.on, self.next) {
            (false, _) => "Off",
            (true, false) => "Anti-Lag",
            (true, true) => "Anti-Lag Next",
        }
    }
}

// slots in ADLX's interface tables (from AMD's C headers, ADLX SDK 2.0)
const SYS_GET_GPUS: usize = 1;
const SYS_GET_3D: usize = 7;
const LIST_SIZE: usize = 3;
const LIST_AT: usize = 11;
const RELEASE: usize = 1;
const QUERY_IF: usize = 2;
const S3D_GET_ANTILAG: usize = 3;
const AL_SUPPORTED: usize = 3;
const AL_ENABLED: usize = 4;
const AL1_GET_LEVEL: usize = 6;
const GPU_VENDOR: usize = 3;

unsafe fn slot(obj: *mut c_void, i: usize) -> *const c_void {
    let vt = *(obj as *const *const *const c_void);
    *vt.add(i)
}

unsafe fn release(obj: *mut c_void) {
    if !obj.is_null() {
        let f: unsafe extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(slot(obj, RELEASE));
        f(obj);
    }
}

/// Run in the short-lived copy: asks ADLX and returns "on=1;next=0", or
/// "none" when there's no AMD card or no answer.
pub fn adlx_probe() -> String {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    type QueryVersion = unsafe extern "C" fn(*mut *const u8) -> i32;
    type Init = unsafe extern "C" fn(u64, *mut *mut c_void) -> i32;
    type Term = unsafe extern "C" fn() -> i32;
    type GetObj = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
    type GetAt = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
    type Size = unsafe extern "system" fn(*mut c_void) -> u32;
    type GetAl = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32;
    type Bool = unsafe extern "system" fn(*mut c_void, *mut u8) -> i32;
    type QueryIf = unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> i32;
    type Level = unsafe extern "system" fn(*mut c_void, *mut i32) -> i32;
    type Vendor = unsafe extern "system" fn(*mut c_void, *mut *const u8) -> i32;
    unsafe {
        let w: Vec<u16> = "amdadlx64.dll".encode_utf16().chain(Some(0)).collect();
        let lib = LoadLibraryW(w.as_ptr());
        if lib.is_null() {
            return "none".into();
        }
        let Some(qv) = GetProcAddress(lib, b"ADLXQueryVersion\0".as_ptr()) else { return "none".into() };
        let Some(init) = GetProcAddress(lib, b"ADLXInitialize\0".as_ptr()) else { return "none".into() };
        let term = GetProcAddress(lib, b"ADLXTerminate\0".as_ptr());
        let (qv, init): (QueryVersion, Init) = (std::mem::transmute(qv), std::mem::transmute(init));
        // ask for the driver's own ADLX version, so an older driver says yes
        let mut vs: *const u8 = std::ptr::null();
        if qv(&mut vs) != 0 || vs.is_null() {
            return "none".into();
        }
        let vtxt = std::ffi::CStr::from_ptr(vs as *const std::ffi::c_char).to_string_lossy().to_string();
        let n: Vec<u64> = vtxt.split('.').filter_map(|x| x.trim().parse().ok()).collect();
        if n.len() < 2 {
            return "none".into();
        }
        let full = (n[0] << 48) | (n[1] << 32) | (n.get(2).copied().unwrap_or(0) << 16) | n.get(3).copied().unwrap_or(0);
        let mut sys: *mut c_void = std::ptr::null_mut();
        if init(full, &mut sys) != 0 || sys.is_null() {
            return "none".into();
        }
        let mut out = "none".to_string();
        let mut gpus: *mut c_void = std::ptr::null_mut();
        let mut s3d: *mut c_void = std::ptr::null_mut();
        let get_gpus: GetObj = std::mem::transmute(slot(sys, SYS_GET_GPUS));
        let get_3d: GetObj = std::mem::transmute(slot(sys, SYS_GET_3D));
        if get_gpus(sys, &mut gpus) == 0 && !gpus.is_null() && get_3d(sys, &mut s3d) == 0 && !s3d.is_null() {
            let size: Size = std::mem::transmute(slot(gpus, LIST_SIZE));
            let at: GetAt = std::mem::transmute(slot(gpus, LIST_AT));
            for i in 0..size(gpus).min(8) {
                let mut gpu: *mut c_void = std::ptr::null_mut();
                if at(gpus, i, &mut gpu) != 0 || gpu.is_null() {
                    continue;
                }
                let vendor: Vendor = std::mem::transmute(slot(gpu, GPU_VENDOR));
                let mut vid: *const u8 = std::ptr::null();
                let amd = vendor(gpu, &mut vid) == 0 && !vid.is_null()
                    && std::ffi::CStr::from_ptr(vid as *const std::ffi::c_char).to_string_lossy().to_lowercase().contains("1002");
                let mut al: *mut c_void = std::ptr::null_mut();
                let get_al: GetAl = std::mem::transmute(slot(s3d, S3D_GET_ANTILAG));
                if amd && get_al(s3d, gpu, &mut al) == 0 && !al.is_null() {
                    let (sup, en): (Bool, Bool) = (std::mem::transmute(slot(al, AL_SUPPORTED)), std::mem::transmute(slot(al, AL_ENABLED)));
                    let (mut s, mut e) = (0u8, 0u8);
                    if sup(al, &mut s) == 0 && s != 0 && en(al, &mut e) == 0 {
                        // the level (Anti-Lag or Anti-Lag Next), on drivers that have it
                        let mut next = false;
                        let qi: QueryIf = std::mem::transmute(slot(al, QUERY_IF));
                        let id: Vec<u16> = "IADLX3DAntiLag1".encode_utf16().chain(Some(0)).collect();
                        let mut al1: *mut c_void = std::ptr::null_mut();
                        if qi(al, id.as_ptr(), &mut al1) == 0 && !al1.is_null() {
                            let lv: Level = std::mem::transmute(slot(al1, AL1_GET_LEVEL));
                            let mut l = 0i32;
                            if lv(al1, &mut l) == 0 {
                                next = l == 1;
                            }
                            release(al1);
                        }
                        out = format!("on={};next={}", (e != 0) as u8, next as u8);
                    }
                    release(al);
                }
                release(gpu);
                if out != "none" {
                    break;
                }
            }
        }
        release(s3d);
        release(gpus);
        if let Some(t) = term {
            let t: Term = std::mem::transmute(t);
            t();
        }
        out
    }
}

fn parse_probe(s: &str) -> Option<DriverAntiLag> {
    let s = s.trim();
    let on = s.split(';').find_map(|kv| kv.strip_prefix("on="))?;
    let next = s.split(';').find_map(|kv| kv.strip_prefix("next=")).unwrap_or("0");
    Some(DriverAntiLag { on: on == "1", next: on == "1" && next == "1" })
}

struct AlState {
    at: Option<std::time::Instant>,
    busy: bool,
    val: Option<DriverAntiLag>,
}

static AL: std::sync::Mutex<AlState> = std::sync::Mutex::new(AlState { at: None, busy: false, val: None });

/// The driver's Anti-Lag setting, on an AMD card (asked again each minute,
/// in the background). None when not known: no AMD card, or no answer.
pub fn driver_antilag() -> Option<DriverAntiLag> {
    // testing: FLFPS_FAKE_DAL=on=1;next=1
    if let Ok(f) = crate::testenv("FLFPS_FAKE_DAL") {
        return parse_probe(&f);
    }
    let amd = crate::winsens::main_adapter().map_or(false, |a| a.make() == "AMD");
    if !amd {
        return None;
    }
    let mut st = AL.lock().unwrap();
    let stale = st.at.map_or(true, |t| t.elapsed().as_secs() >= 60);
    if stale && !st.busy {
        st.busy = true;
        std::thread::spawn(|| {
            let v = ask_child();
            let mut st = AL.lock().unwrap();
            st.val = v;
            st.at = Some(std::time::Instant::now());
            st.busy = false;
        });
    }
    st.val
}

/// Starts the short-lived copy and reads its answer (5 seconds at most).
fn ask_child() -> Option<DriverAntiLag> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let exe = std::env::current_exe().ok()?;
    let mut child = Command::new(exe).arg("--adlx-probe").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null())
        .creation_flags(0x0800_0000).spawn().ok()?; // CREATE_NO_WINDOW
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed().as_secs() < 5 => std::thread::sleep(std::time::Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut s = String::new();
    child.stdout.take()?.read_to_string(&mut s).ok()?;
    parse_probe(&s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn probe_text() {
        assert_eq!(parse_probe("on=1;next=1\n"), Some(DriverAntiLag { on: true, next: true }));
        assert_eq!(parse_probe("on=0;next=1"), Some(DriverAntiLag { on: false, next: false }));
        assert_eq!(parse_probe("none"), None);
        assert_eq!(DriverAntiLag { on: true, next: false }.text(), "Anti-Lag");
    }
}
