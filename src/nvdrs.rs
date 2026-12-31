// NVIDIA Control Panel's V-Sync choice for a game, read only.
//
// Read through NVIDIA's own driver interface (nvapi64.dll), the same settings
// the Control Panel shows under "Manage 3D settings". FrameLens only loads
// and reads them: it never saves or changes anything, and the game is never
// opened or touched. Without an NVIDIA card this does nothing.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drv {
    App,       // "Use the 3D application setting"
    On,        // forced on
    Off,       // forced off
    Fast,      // Fast Sync
    Half,      // on, every second refresh or slower
}


/// The setting, mirrored for the overlay (set from the settings).
pub static NV_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

const VSYNCMODE_ID: u32 = 0x00A8_79CF;

type QueryIface = unsafe extern "C" fn(u32) -> *mut c_void;
type FnInit = unsafe extern "C" fn() -> i32;
type FnCreate = unsafe extern "C" fn(*mut *mut c_void) -> i32;
type FnSession = unsafe extern "C" fn(*mut c_void) -> i32;
type FnFindApp = unsafe extern "C" fn(*mut c_void, *const u16, *mut *mut c_void, *mut u8) -> i32;
type FnBase = unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32;
type FnGet = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut u8) -> i32;

struct Api {
    create: FnCreate,
    load: FnSession,
    destroy: FnSession,
    find_app: FnFindApp,
    base: FnBase,
    get: FnGet,
}

unsafe impl Send for Api {}

fn api() -> Option<&'static Api> {
    static A: OnceLock<Option<Api>> = OnceLock::new();
    A.get_or_init(|| unsafe {
        let name: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
        let lib = LoadLibraryW(name.as_ptr());
        if lib.is_null() {
            return None;
        }
        let q = GetProcAddress(lib, b"nvapi_QueryInterface\0".as_ptr())?;
        let q: QueryIface = std::mem::transmute(q);
        let get = |id: u32| -> Option<*mut c_void> {
            let p = q(id);
            if p.is_null() { None } else { Some(p) }
        };
        let init: FnInit = std::mem::transmute(get(0x0150_E828)?);
        if init() != 0 {
            return None;
        }
        Some(Api {
            create: std::mem::transmute(get(0x0694_D52E)?),
            load: std::mem::transmute(get(0x375D_BD6B)?),
            destroy: std::mem::transmute(get(0xDAD9_CFF8)?),
            find_app: std::mem::transmute(get(0xEEE5_66B2)?),
            base: std::mem::transmute(get(0xDA84_66A0)?),
            get: std::mem::transmute(get(0x73BF_8338)?),
        })
    }).as_ref()
}

// NVDRS_SETTING (version 1): version, name (2048 UTF-16), id, type, location,
// two flags, then the predefined and current values (4100 bytes each)
const SETTING_SIZE: usize = 4 + 4096 + 4 * 5 + 4100 + 4100;
const SETTING_CURRENT: usize = 4 + 4096 + 4 * 5 + 4100;
// NVDRS_APPLICATION (version 1): version, predefined flag, three 2048 UTF-16 names
const APP_SIZE: usize = 4 + 4 + 4096 * 3;

fn read(exe: &str) -> Option<Drv> {
    let a = api()?;
    unsafe {
        let mut s: *mut c_void = std::ptr::null_mut();
        if (a.create)(&mut s) != 0 || s.is_null() {
            return None;
        }
        let out = (|| {
            if (a.load)(s) != 0 {
                return None;
            }
            let mut name = [0u16; 2048];
            for (i, c) in exe.encode_utf16().take(2047).enumerate() {
                name[i] = c;
            }
            let mut setting = vec![0u8; SETTING_SIZE + 64];
            let ver = (SETTING_SIZE as u32) | (1 << 16);
            setting[..4].copy_from_slice(&ver.to_le_bytes());
            // the game's own profile first, then the global one
            let mut prof: *mut c_void = std::ptr::null_mut();
            let mut app = vec![0u8; APP_SIZE + 64];
            let aver = (APP_SIZE as u32) | (1 << 16);
            app[..4].copy_from_slice(&aver.to_le_bytes());
            let mut got = false;
            if (a.find_app)(s, name.as_ptr(), &mut prof, app.as_mut_ptr()) == 0 && !prof.is_null() {
                got = (a.get)(s, prof, VSYNCMODE_ID, setting.as_mut_ptr()) == 0;
            }
            if !got {
                let mut base: *mut c_void = std::ptr::null_mut();
                if (a.base)(s, &mut base) == 0 && !base.is_null() {
                    setting[..4].copy_from_slice(&ver.to_le_bytes());
                    got = (a.get)(s, base, VSYNCMODE_ID, setting.as_mut_ptr()) == 0;
                }
            }
            if !got {
                return Some(Drv::App); // never set anywhere: the default
            }
            let v = u32::from_le_bytes(setting.get(SETTING_CURRENT..SETTING_CURRENT + 4)?.try_into().ok()?);
            Some(match v {
                0x4781_4940 => Drv::On,
                0x0841_6747 => Drv::Off,
                0x1888_8888 => Drv::Fast,
                0x3261_0244 | 0x7127_1021 | 0x1324_5256 => Drv::Half,
                _ => Drv::App,
            })
        })();
        (a.destroy)(s);
        out
    }
}

// The NVIDIA app's DLSS override (Graphics > DLSS Override - Super Resolution),
// as NVIDIA's own NvApiDriverSettings.h names it:
//   NGX_DLSS_SR_MODE_ID 0x10AFB768: 0 Performance, 1 Balanced, 2 Quality,
//     3 snippet controlled (the default: the game decides), 4 DLAA,
//     5 Ultra Performance, 6 Custom
//   NGX_DLSS_SR_OVERRIDE_SCALING_RATIO_ID 0x10E41DF5: the Custom ratio, 33 to
//     100 (percent), 0 = not set
//   NGX_DLAA_OVERRIDE_ID 0x10E41DF4: 1 = every DLSS mode runs as DLAA
const DLSS_SR_MODE_ID: u32 = 0x10AF_B768;
const DLSS_SR_RATIO_ID: u32 = 0x10E4_1DF5;
const DLAA_OVERRIDE_ID: u32 = 0x10E4_1DF4;

/// Several settings of a game's profile (else the global one), each None when
/// set in neither.
fn read_ids(exe: &str, ids: &[u32]) -> Option<Vec<Option<u32>>> {
    let a = api()?;
    unsafe {
        let mut s: *mut c_void = std::ptr::null_mut();
        if (a.create)(&mut s) != 0 || s.is_null() {
            return None;
        }
        let out = (|| {
            if (a.load)(s) != 0 {
                return None;
            }
            let mut name = [0u16; 2048];
            for (i, c) in exe.encode_utf16().take(2047).enumerate() {
                name[i] = c;
            }
            let ver = (SETTING_SIZE as u32) | (1 << 16);
            let mut prof: *mut c_void = std::ptr::null_mut();
            let mut app = vec![0u8; APP_SIZE + 64];
            let aver = (APP_SIZE as u32) | (1 << 16);
            app[..4].copy_from_slice(&aver.to_le_bytes());
            let has_app = (a.find_app)(s, name.as_ptr(), &mut prof, app.as_mut_ptr()) == 0 && !prof.is_null();
            let mut base: *mut c_void = std::ptr::null_mut();
            let has_base = (a.base)(s, &mut base) == 0 && !base.is_null();
            let mut vals = Vec::new();
            for &id in ids {
                let mut setting = vec![0u8; SETTING_SIZE + 64];
                let mut got = false;
                for (ok, p) in [(has_app, prof), (has_base, base)] {
                    if ok && !got {
                        setting[..4].copy_from_slice(&ver.to_le_bytes());
                        got = (a.get)(s, p, id, setting.as_mut_ptr()) == 0;
                    }
                }
                vals.push(if got {
                    setting.get(SETTING_CURRENT..SETTING_CURRENT + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes)
                } else {
                    None
                });
            }
            Some(vals)
        })();
        (a.destroy)(s);
        out
    }
}

/// What a DLSS override amounts to: (share of each side rendered, its name).
/// None when the game decides (no override set).
pub fn dlss_override_of(mode: Option<u32>, ratio: Option<u32>, dlaa: Option<u32>) -> Option<(f64, String)> {
    if dlaa == Some(1) {
        return Some((1.0, "DLAA".into()));
    }
    Some(match mode? {
        0 => (0.5, "Performance".into()),
        1 => (0.58, "Balanced".into()),
        2 => (2.0 / 3.0, "Quality".into()),
        4 => (1.0, "DLAA".into()),
        5 => (1.0 / 3.0, "Ultra Performance".into()),
        6 => {
            let r = ratio.filter(|r| (33..=100).contains(r))?;
            (r as f64 / 100.0, format!("Custom {r}%"))
        }
        _ => return None,
    })
}

/// The NVIDIA app's DLSS override for a game, read like the V-Sync choice:
/// in the background, kept for 30 seconds. None without one (or a card).
pub fn dlss_override(exe: &str) -> Option<(f64, String)> {
    static C: OnceLock<Mutex<HashMap<String, (Instant, Option<(f64, String)>)>>> = OnceLock::new();
    static BUSY: Mutex<bool> = Mutex::new(false);
    if exe.is_empty() || !NV_ON.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let key = exe.to_lowercase();
    let c = C.get_or_init(|| Mutex::new(HashMap::new()));
    let hit = c.lock().unwrap().get(&key).cloned();
    if let Some((t, v)) = &hit {
        if t.elapsed() < Duration::from_secs(30) {
            return v.clone();
        }
    }
    let mut b = BUSY.lock().unwrap();
    if !*b {
        *b = true;
        let file = if key.ends_with(".exe") { key.clone() } else { format!("{key}.exe") };
        std::thread::spawn(move || {
            let v = read_ids(&file, &[DLSS_SR_MODE_ID, DLSS_SR_RATIO_ID, DLAA_OVERRIDE_ID])
                .and_then(|v| dlss_override_of(v[0], v[1], v[2]));
            C.get().map(|c| c.lock().unwrap().insert(key, (Instant::now(), v)));
            *BUSY.lock().unwrap() = false;
        });
    }
    hit.and_then(|h| h.1)
}

/// The Control Panel's V-Sync for a game (its profile, else the global one).
/// Looked up in the background and kept for 30 seconds; None until known, or
/// without an NVIDIA card.
pub fn vsync_for(exe: &str) -> Option<Drv> {
    static C: OnceLock<Mutex<HashMap<String, (Instant, Option<Drv>)>>> = OnceLock::new();
    static BUSY: Mutex<bool> = Mutex::new(false);
    if exe.is_empty() || !NV_ON.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let key = exe.to_lowercase();
    let c = C.get_or_init(|| Mutex::new(HashMap::new()));
    let hit = c.lock().unwrap().get(&key).cloned();
    if let Some((t, v)) = hit {
        if t.elapsed() < Duration::from_secs(30) {
            return v;
        }
    }
    let mut b = BUSY.lock().unwrap();
    if !*b {
        *b = true;
        let file = if key.ends_with(".exe") { key.clone() } else { format!("{key}.exe") };
        std::thread::spawn(move || {
            let v = read(&file);
            C.get().map(|c| c.lock().unwrap().insert(key, (Instant::now(), v)));
            *BUSY.lock().unwrap() = false;
        });
    }
    hit.and_then(|h| h.1)
}


// ---- the graphics card's clock offsets (P-states 2.0), read only ----------------------
//
// The same table the NVIDIA app and Afterburner change for a clock offset:
// each performance state's clocks and how far they've been moved. Only read.

type FnEnum = unsafe extern "C" fn(*mut *mut c_void, *mut u32) -> i32;
type FnPstates = unsafe extern "C" fn(*mut c_void, *mut u8) -> i32;

// NV_GPU_PERF_PSTATES20_INFO: version, flags, counts, then 16 P-states of
// (id, flags, 8 clocks of 44 bytes, 4 base voltages of 24 bytes); version 2
// and 3 add the over-voltage block (4 + 4 x 24)
const PS_CLOCK: usize = 44;
const PS_STATE: usize = 4 + 4 + 8 * PS_CLOCK + 4 * 24;
const PS_V1: usize = 20 + 16 * PS_STATE;
const PS_V2: usize = PS_V1 + 4 + 4 * 24;

/// (graphics clock offset MHz, memory clock offset MHz) for P0, and what the
/// driver answered, for the log.
pub fn pstate_offsets() -> (Option<(i32, i32)>, String) {
    unsafe {
        let name: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
        let lib = LoadLibraryW(name.as_ptr());
        if lib.is_null() {
            return (None, "nvapi not found".into());
        }
        let Some(q) = GetProcAddress(lib, b"nvapi_QueryInterface\0".as_ptr()) else { return (None, "no query".into()) };
        let q: QueryIface = std::mem::transmute(q);
        let (init, en, ps) = (q(0x0150_E828), q(0xE5AC_921F), q(0x6FF8_1213));
        if init.is_null() || en.is_null() || ps.is_null() {
            return (None, "pstates20 not offered".into());
        }
        let init: FnInit = std::mem::transmute(init);
        if init() != 0 {
            return (None, "nvapi init failed".into());
        }
        let en: FnEnum = std::mem::transmute(en);
        let ps: FnPstates = std::mem::transmute(ps);
        let mut gpus = [std::ptr::null_mut::<c_void>(); 64];
        let mut n = 0u32;
        let r = en(gpus.as_mut_ptr(), &mut n);
        if r != 0 || n == 0 {
            return (None, format!("enum gpus {r}"));
        }
        let mut tried = String::new();
        for (size, ver) in [(PS_V2, 3u32), (PS_V2, 2), (PS_V1, 1)] {
            let mut b = vec![0u8; size + 16];
            b[..4].copy_from_slice(&((size as u32) | (ver << 16)).to_le_bytes());
            let r = ps(gpus[0], b.as_mut_ptr());
            tried += &format!(" v{ver}={r}");
            if r != 0 {
                continue;
            }
            let u = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
            let i = |o: usize| i32::from_le_bytes(b[o..o + 4].try_into().unwrap());
            let (nps, ncl) = (u(8).min(16) as usize, u(12).min(8) as usize);
            for p in 0..nps {
                let base = 20 + p * PS_STATE;
                if u(base) != 0 {
                    continue; // P0 only
                }
                let (mut core, mut mem) = (0, 0);
                for c in 0..ncl {
                    let cb = base + 8 + c * PS_CLOCK;
                    let delta = i(cb + 12) / 1000; // kHz to MHz
                    match u(cb) {
                        0 => core = delta,
                        4 => mem = delta,
                        _ => {}
                    }
                }
                return (Some((core, mem)), format!("pstates20{tried}: P0 core {core:+} mem {mem:+}"));
            }
            return (None, format!("pstates20{tried}: no P0"));
        }
        (None, format!("pstates20{tried}"))
    }
}
