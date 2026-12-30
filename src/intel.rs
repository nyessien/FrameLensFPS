// Intel Arc and Intel graphics readings from Intel's own driver library
// (IGCL, ControlLib.dll, installed with the driver): the Intel counterpart of
// NVIDIA's NVML and AMD's ADL. Read only, it never touches any game, and it's
// only opened when the main card is an Intel one.
//
// One call (ctlPowerTelemetryGet) returns the card's telemetry: temperatures,
// clocks, fan, and running counters for energy and busy time, which give power
// and load when two readings are compared. The structure sizes and positions
// below come from Intel's igcl_api.h (checked with a compiler), and every
// value is checked for sense before use.

use std::ffi::c_void;

// ctl_power_telemetry_t (version 0, 1024 bytes): where each item starts.
// Each item is 24 bytes: supported (1 byte), units (4), type (4), value (8).
const TEL_SIZE: usize = 1024;
const T_TIME: usize = 8;
const T_ENERGY: usize = 32;
const T_VOLT: usize = 56;
const T_CLK: usize = 80;
const T_TEMP: usize = 104;
const T_BUSY: usize = 128;
const T_POWER_LIM: usize = 200; // plain flags, one byte each
const T_TEMP_LIM: usize = 201;
const T_CURRENT_LIM: usize = 202;
const T_MEM_CLK: usize = 256;
const T_MEM_TEMP: usize = 352;
const T_FAN: usize = 688; // 5 items

// ctl_device_adapter_properties_t (320 bytes)
const PROPS_SIZE: usize = 320;
const P_ID: usize = 8;
const P_ID_SIZE: usize = 16;
const P_TYPE: usize = 20;
const P_VENDOR: usize = 64;

type Init = unsafe extern "C" fn(*mut u8, *mut *mut c_void) -> i32;
type Enum = unsafe extern "C" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32;
type Props = unsafe extern "C" fn(*mut c_void, *mut u8) -> i32;
type Tel = unsafe extern "C" fn(*mut c_void, *mut u8) -> i32;

pub struct Igcl {
    dev: *mut c_void,
    tel: Tel,
    prev: std::sync::Mutex<Option<(f64, f64, f64)>>, // time, energy, busy (seconds, joules, seconds)
}

unsafe impl Send for Igcl {}

/// The readings, in FrameLens's units.
#[derive(Default, Clone, Debug)]
pub struct Now {
    pub util: Option<f64>,
    pub temp: Option<f64>,
    pub mem_t: Option<f64>,
    pub power: Option<f64>,
    pub clk: Option<f64>,
    pub mem_clk: Option<f64>,
    pub fan: Option<f64>, // percent
    pub volt: Option<f64>,
    pub limit: Option<String>,
}

/// One telemetry item's value, when the driver says it has one.
fn item(b: &[u8], at: usize) -> Option<f64> {
    if b.get(at).copied().unwrap_or(0) == 0 {
        return None;
    }
    let ty = u32::from_le_bytes(b[at + 8..at + 12].try_into().ok()?);
    let v = &b[at + 16..at + 24];
    let x = match ty {
        0 => v[0] as i8 as f64,
        1 => v[0] as f64,
        2 => i16::from_le_bytes([v[0], v[1]]) as f64,
        3 => u16::from_le_bytes([v[0], v[1]]) as f64,
        4 => i32::from_le_bytes(v[..4].try_into().ok()?) as f64,
        5 => u32::from_le_bytes(v[..4].try_into().ok()?) as f64,
        6 => i64::from_le_bytes(v.try_into().ok()?) as f64,
        7 => u64::from_le_bytes(v.try_into().ok()?) as f64,
        8 => f32::from_le_bytes(v[..4].try_into().ok()?) as f64,
        9 => f64::from_le_bytes(v.try_into().ok()?),
        _ => return None,
    };
    x.is_finite().then_some(x)
}

impl Igcl {
    /// Opens Intel's library and finds the main card (by Windows' adapter id).
    pub fn open(luid: (u32, i32)) -> Option<Igcl> {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        unsafe {
            let w: Vec<u16> = "ControlLib.dll".encode_utf16().chain(Some(0)).collect();
            let lib = LoadLibraryW(w.as_ptr());
            if lib.is_null() {
                return None;
            }
            let init: Init = std::mem::transmute(GetProcAddress(lib, b"ctlInit\0".as_ptr())?);
            let en: Enum = std::mem::transmute(GetProcAddress(lib, b"ctlEnumerateDevices\0".as_ptr())?);
            let props: Props = std::mem::transmute(GetProcAddress(lib, b"ctlGetDeviceProperties\0".as_ptr())?);
            let tel: Tel = std::mem::transmute(GetProcAddress(lib, b"ctlPowerTelemetryGet\0".as_ptr())?);
            // ctl_init_args_t: size 36, version 0, app version 1.1, no flags
            let mut args = [0u8; 64];
            args[0..4].copy_from_slice(&36u32.to_le_bytes());
            args[8..12].copy_from_slice(&0x0001_0001u32.to_le_bytes());
            let mut api: *mut c_void = std::ptr::null_mut();
            if init(args.as_mut_ptr(), &mut api) != 0 || api.is_null() {
                return None;
            }
            let mut n = 0u32;
            if en(api, &mut n, std::ptr::null_mut()) != 0 || n == 0 {
                return None;
            }
            let n = n.min(16);
            let mut devs = vec![std::ptr::null_mut::<c_void>(); n as usize];
            let mut got = n;
            if en(api, &mut got, devs.as_mut_ptr()) != 0 {
                return None;
            }
            let mut pick: Option<*mut c_void> = None;
            let mut first_intel: Option<*mut c_void> = None;
            for &d in devs.iter().take(got.min(n) as usize) {
                if d.is_null() {
                    continue;
                }
                let mut p = vec![0u8; PROPS_SIZE * 2];
                let mut id = [0u8; 16];
                p[0..4].copy_from_slice(&(PROPS_SIZE as u32).to_le_bytes());
                p[P_ID..P_ID + 8].copy_from_slice(&(id.as_mut_ptr() as usize as u64).to_le_bytes());
                p[P_ID_SIZE..P_ID_SIZE + 4].copy_from_slice(&8u32.to_le_bytes()); // a LUID
                if props(d, p.as_mut_ptr()) != 0 {
                    continue;
                }
                let ty = u32::from_le_bytes(p[P_TYPE..P_TYPE + 4].try_into().unwrap());
                let vendor = u32::from_le_bytes(p[P_VENDOR..P_VENDOR + 4].try_into().unwrap());
                if ty != 1 || vendor != 0x8086 {
                    continue;
                }
                first_intel.get_or_insert(d);
                let low = u32::from_le_bytes(id[0..4].try_into().unwrap());
                let high = i32::from_le_bytes(id[4..8].try_into().unwrap());
                if (low, high) == luid {
                    pick = Some(d);
                    break;
                }
            }
            let dev = pick.or(first_intel)?;
            let me = Igcl { dev, tel, prev: std::sync::Mutex::new(None) };
            // only keep it if it actually answers
            me.raw()?;
            Some(me)
        }
    }

    fn raw(&self) -> Option<Vec<u8>> {
        let mut b = vec![0u8; TEL_SIZE * 2];
        b[0..4].copy_from_slice(&(TEL_SIZE as u32).to_le_bytes());
        let r = unsafe { (self.tel)(self.dev, b.as_mut_ptr()) };
        (r == 0).then_some(b)
    }

    fn fans(b: &[u8]) -> Option<f64> {
        (0..5).map(|i| T_FAN + i * 24)
            .filter(|at| b[at + 4..at + 8] == 11u32.to_le_bytes())
            .filter_map(|at| item(b, at).filter(|x| (0.0..=100.0).contains(x))).reduce(f64::max)
    }

    pub fn read(&self) -> Now {
        let Some(b) = self.raw() else { return Now::default() };
        let mut n = Now::default();
        let sane = |v: Option<f64>, lo: f64, hi: f64| v.filter(|x| *x > lo && *x < hi);
        n.temp = sane(item(&b, T_TEMP), 0.0, 150.0);
        n.mem_t = sane(item(&b, T_MEM_TEMP), 0.0, 150.0);
        n.clk = sane(item(&b, T_CLK), 0.0, 10_000.0);
        n.mem_clk = sane(item(&b, T_MEM_CLK), 0.0, 40_000.0);
        n.volt = sane(item(&b, T_VOLT), 0.0, 2.0);
        // fans: only when given as a percentage (units 11), like the other cards
        n.fan = Igcl::fans(&b);
        // power and load: change in the energy and busy counters over time
        if let (Some(t), Some(e)) = (item(&b, T_TIME), item(&b, T_ENERGY)) {
            let busy = item(&b, T_BUSY).unwrap_or(f64::NAN);
            let mut prev = self.prev.lock().unwrap();
            if let Some((pt, pe, pb)) = *prev {
                let dt = t - pt;
                if dt > 0.05 && dt < 60.0 {
                    n.power = sane(Some((e - pe) / dt), 0.0, 1000.0);
                    if busy.is_finite() && pb.is_finite() {
                        n.util = Some(((busy - pb) / dt * 100.0).clamp(0.0, 100.0));
                    }
                }
            }
            *prev = Some((t, e, busy));
        }
        // why the clock is held back: heat first, then power
        n.limit = if b[T_TEMP_LIM] != 0 {
            Some("TEMP".into())
        } else if b[T_POWER_LIM] != 0 || b[T_CURRENT_LIM] != 0 {
            Some("POWER".into())
        } else {
            None
        };
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn items() {
        let mut b = vec![0u8; TEL_SIZE];
        // a double, supported
        b[T_TEMP] = 1;
        b[T_TEMP + 8..T_TEMP + 12].copy_from_slice(&9u32.to_le_bytes());
        b[T_TEMP + 16..T_TEMP + 24].copy_from_slice(&64.5f64.to_le_bytes());
        assert_eq!(item(&b, T_TEMP), Some(64.5));
        // not supported
        b[T_CLK + 8..T_CLK + 12].copy_from_slice(&9u32.to_le_bytes());
        b[T_CLK + 16..T_CLK + 24].copy_from_slice(&2400f64.to_le_bytes());
        assert_eq!(item(&b, T_CLK), None);
        // a u32
        b[T_FAN] = 1;
        b[T_FAN + 8..T_FAN + 12].copy_from_slice(&5u32.to_le_bytes());
        b[T_FAN + 16..T_FAN + 20].copy_from_slice(&1450u32.to_le_bytes());
        assert_eq!(item(&b, T_FAN), Some(1450.0));
        assert_eq!(Igcl::fans(&b), None); // in RPM: not shown
        b[T_FAN + 4..T_FAN + 8].copy_from_slice(&11u32.to_le_bytes());
        b[T_FAN + 16..T_FAN + 20].copy_from_slice(&40u32.to_le_bytes());
        assert_eq!(Igcl::fans(&b), Some(40.0));
    }
}

#[cfg(test)]
mod fake_dll {
    // runs against a stand-in ControlLib.dll built from Intel's own header,
    // put beside the test program (skipped when it isn't there)
    #[test]
    fn with_stand_in() {
        let here = std::env::current_exe().unwrap().with_file_name("ControlLib.dll");
        if !here.exists() {
            return;
        }
        let g = super::Igcl::open((7, 0)).expect("opens");
        let a = g.read();
        assert_eq!(a.temp, Some(67.0));
        assert_eq!(a.mem_t, Some(74.0));
        assert_eq!(a.clk, Some(2850.0));
        assert_eq!(a.mem_clk, Some(2375.0));
        assert_eq!(a.volt, Some(1.02));
        assert_eq!(a.fan, Some(45.0));
        assert_eq!(a.limit.as_deref(), Some("POWER"));
        let b = g.read();
        assert_eq!(b.power, Some(150.0));
        assert!((b.util.unwrap() - 80.0).abs() < 0.01);
    }
}
