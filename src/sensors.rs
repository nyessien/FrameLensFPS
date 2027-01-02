// Hardware sensors for the overlay. All read only, nothing touches a game:
//   NVIDIA's driver library (nvml.dll): GPU utilisation, core temperature, VRAM
//   HWiNFO's shared memory (needs HWiNFO with "Shared Memory Support" on),
//     else GPU-Z's, else MSI Afterburner's: GPU hotspot, GPU memory and CPU
//     temperatures (GPU-Z also stands in for NVML if that isn't available)
//   Windows: CPU utilisation (GetSystemTimes) and RAM (GlobalMemoryStatusEx)
//   The system drive (C:): temperature (the drive's own sensor, a storage
//     query) and read / write / activity (Windows' disk counters). The drive
//     is opened with no read or write access, for these queries only.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetSystemTimes;

#[derive(Clone, Default)]
pub struct Readings {
    pub gpu_util: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub gpu_hot: Option<f64>,
    pub gpu_mem_t: Option<f64>,
    pub vram_used: Option<f64>, // GB
    pub cpu_util: Option<f64>,
    pub cpu_temp: Option<f64>,
    pub ram_used: Option<f64>, // GB
    pub ssd_temp: Option<f64>,
    pub ssd_read: Option<f64>,  // MB/s
    pub ssd_write: Option<f64>, // MB/s
    pub ssd_act: Option<f64>,   // percent of time busy
    pub gpu_power: Option<f64>,  // W
    pub cpu_power: Option<f64>,  // W
    pub vram_total: Option<f64>, // GB
    pub ram_total: Option<f64>,  // GB
    pub gpu_clk: Option<f64>,    // MHz
    pub mem_clk: Option<f64>,    // MHz
    pub gpu_fan: Option<f64>,    // percent
    pub limit: Option<String>,   // why the GPU isn't boosting higher
    pub pin_w: Option<f64>,      // the card's power cables, all plugs together, W
    pub pin_v: Option<f64>,      // the card's power cables, the lowest plug's voltage, V
    pub cpu_max: Option<f64>,    // the busiest single core, percent
    pub threads: Vec<f64>,       // each logical processor (thread), percent busy
    pub cpu_clk: Option<f64>,    // MHz, the fastest core right now
    pub cpu_clk_avg: Option<f64>, // MHz, the cores' average (while awake)
    pub cpu_v: Option<f64>,      // V, the CPU cores' voltage (HWiNFO64)
    pub gpu_v: Option<f64>,      // V, the graphics chip's voltage (HWiNFO64)
    pub sys_pwr: Option<f64>,    // the whole PC at the wall, W (estimated)
    /// Each spinning motherboard fan, in HWiNFO's order, under HWiNFO's own
    /// name (fan_name): RPM
    pub fans: [Option<f64>; FAN_SLOTS],
    pub free_gb: Option<f64>,    // free space on the system drive
    pub disk_gb: Option<f64>,
    pub ram_temp: Option<f64>,   // the hottest memory stick, from HWiNFO
    pub ram_read: Option<f64>,   // memory read bandwidth, in HWiNFO's unit
    pub ram_write: Option<f64>,  // memory write bandwidth, in HWiNFO's unit
    pub battery: Option<f64>,    // percent left (laptops and handhelds)
    pub ping: Option<f64>,       // ms, to the game server (or 1.1.1.1)
    pub jitter: Option<f64>,     // ms
    pub loss: Option<f64>,       // percent of pings with no answer
}

// ---- battery (laptops and handhelds) -----------------------------------------------
//
// Windows' own battery report (CallNtPowerInformation, SystemBatteryState):
// the charge left, whether it's plugged in, and how fast it's draining.

/// (percent left, watts drawn from the battery while unplugged, plugged in)
#[derive(Clone, Copy, Default)]
pub struct Battery {
    pub pct: f64,
    pub watts: Option<f64>,
    pub plugged: bool,
    pub charging: bool,
}

#[repr(C)]
#[derive(Default)]
struct BatteryState {
    ac: u8,
    present: u8,
    charging: u8,
    discharging: u8,
    spare: [u8; 3],
    tag: u8,
    max: u32,
    left: u32,
    rate: i32, // mW, below 0 while draining
    est: u32,
    alert1: u32,
    alert2: u32,
}

/// The battery right now, or None on a PC without one.
pub fn battery() -> Option<Battery> {
    type Call = unsafe extern "system" fn(i32, *const std::ffi::c_void, u32, *mut std::ffi::c_void, u32) -> i32;
    static F: std::sync::OnceLock<Option<Call>> = std::sync::OnceLock::new();
    let f = (*F.get_or_init(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let lib = LoadLibraryW(wide("powrprof.dll").as_ptr());
        if lib.is_null() {
            return None;
        }
        GetProcAddress(lib, b"CallNtPowerInformation\0".as_ptr()).map(|p| std::mem::transmute::<_, Call>(p))
    }))?;
    let mut b = BatteryState::default();
    let ok = unsafe { f(5, std::ptr::null(), 0, &mut b as *mut _ as *mut _, std::mem::size_of::<BatteryState>() as u32) };
    if ok != 0 || b.present == 0 || b.max == 0 {
        return None;
    }
    let pct = (b.left as f64 / b.max as f64 * 100.0).clamp(0.0, 100.0);
    let watts = (b.rate < 0 && b.rate > -500_000).then(|| -b.rate as f64 / 1000.0);
    Some(Battery { pct, watts, plugged: b.ac != 0, charging: b.charging != 0 })
}

/// Whether this PC runs on a battery at all (looked up once).
pub fn has_battery() -> bool {
    static H: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *H.get_or_init(|| battery().is_some())
}

/// What goes after the battery's percentage: the drain while unplugged, or
/// a plug sign while charging.
pub fn battery_extra() -> String {
    match battery() {
        Some(b) if b.plugged => if b.charging { " \u{2191}".into() } else { String::new() },
        Some(Battery { watts: Some(w), .. }) => format!(" {w:.0} W"),
        _ => String::new(),
    }
}

/// The unit HWiNFO gives the memory bandwidth in ("Gbps" or "GB/s"), shown as it is
/// so the figure matches HWiNFO's own window.
static RAM_BW_UNIT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn ram_bw_unit() -> String {
    let u = RAM_BW_UNIT.lock().unwrap().clone();
    if u.is_empty() { "GB/s".into() } else { u }
}

/// What the PC is, for the app's hardware cards and the alert limits.
#[derive(Clone, Default)]
pub struct Hardware {
    pub gpu_full: String,        // "NVIDIA GeForce RTX 5080"
    pub gpu_vram_gb: Option<f64>,
    pub gpu_power_limit: Option<f64>, // W
    pub cpu_full: String,        // "AMD Ryzen 7 9800X3D"
    pub cpu_cores: u32,
    pub cpu_threads: u32,
    pub ssd_name: String,        // "Addlink A93"
    pub ssd_size_tb: Option<f64>,
    pub ssd_drive: String,       // "C:"
    pub ssd_warn: Option<f64>,   // the drive's own limits, °C
    pub ssd_crit: Option<f64>,
    pub ram_gb: Option<f64>,
    pub refresh_hz: u32,
    pub driver: String,          // NVIDIA driver version, "591.59"
}

/// How the graphics card is tuned, from its driver (read only, NVIDIA cards).
#[derive(Clone, Default, Debug)]
pub struct GpuTune {
    pub read: bool,           // the driver was asked
    pub core: Option<i32>,    // core clock offset, MHz
    pub mem: Option<i32>,     // memory clock offset, MHz
    pub limit_w: Option<f64>, // the power limit in force
    pub default_w: Option<f64>, // the card's default power limit
    pub max_clk: Option<u32>, // the highest core clock the card allows, MHz
}

pub fn gpu_tune() -> GpuTune {
    GPU_TUNE.lock().unwrap().clone()
}
static GPU_TUNE: std::sync::Mutex<GpuTune> = std::sync::Mutex::new(GpuTune {
    read: false, core: None, mem: None, limit_w: None, default_w: None, max_clk: None,
});
/// The memory timings HWiNFO64 reports ("30-38-38-96"), empty when it doesn't.
pub static RAM_TIMINGS: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn hardware() -> &'static std::sync::Mutex<Hardware> {
    static H: std::sync::OnceLock<std::sync::Mutex<Hardware>> = std::sync::OnceLock::new();
    H.get_or_init(|| std::sync::Mutex::new(Hardware::default()))
}

/// Which sources were found at the last check (for the Sources tab).
#[derive(Clone, Default)]
pub struct Found {
    pub nvml: bool,
    pub hwinfo: bool,
    pub gpuz: bool,
    pub afterburner: bool,
    pub drive: bool,
    // where each reading came from: key -> source name
    pub from: Vec<(&'static str, &'static str)>,
}

pub fn found() -> &'static std::sync::Mutex<Found> {
    static F: std::sync::OnceLock<std::sync::Mutex<Found>> = std::sync::OnceLock::new();
    F.get_or_init(|| std::sync::Mutex::new(Found::default()))
}

// ---- the system drive ------------------------------------------------------------

struct Drive {
    h: HANDLE,
    prev: Option<(i64, i64, i64, i64)>, // bytes read, written, idle time, query time
    temp: Option<f64>,
    temp_t: Option<Instant>,
}

const IOCTL_STORAGE_GET_DEVICE_NUMBER: u32 = 0x2D1080;
const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x2D1400;
const IOCTL_DISK_PERFORMANCE: u32 = 0x70020;

fn open_none(path: &str) -> HANDLE {
    use windows_sys::Win32::Storage::FileSystem::*;
    unsafe {
        CreateFileW(wide(path).as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(),
                    OPEN_EXISTING, 0, std::ptr::null_mut())
    }
}

fn ioctl(h: HANDLE, code: u32, inp: &[u8], out: &mut [u8]) -> Option<usize> {
    let mut got = 0u32;
    let ok = unsafe {
        windows_sys::Win32::System::IO::DeviceIoControl(
            h, code,
            if inp.is_empty() { std::ptr::null() } else { inp.as_ptr() as *const c_void },
            inp.len() as u32, out.as_mut_ptr() as *mut c_void, out.len() as u32, &mut got,
            std::ptr::null_mut())
    };
    (ok != 0).then_some(got as usize)
}

impl Drive {
    fn open() -> Option<Drive> {
        let sys = std::env::var("SystemDrive").unwrap_or("C:".into());
        let v = open_none(&format!(r"\\.\{sys}"));
        if v == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut num = [0u8; 12];
        let ok = ioctl(v, IOCTL_STORAGE_GET_DEVICE_NUMBER, &[], &mut num);
        unsafe { CloseHandle(v) };
        ok?;
        let n = u32::from_le_bytes([num[4], num[5], num[6], num[7]]);
        let h = open_none(&format!(r"\\.\PhysicalDrive{n}"));
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        Some(Drive { h, prev: None, temp: None, temp_t: None })
    }

    /// Model, size and the drive's own temperature limits, once.
    fn describe(&self, hw: &mut Hardware) {
        // StorageDeviceProperty (0): vendor and product names
        let q = [0u8; 12];
        let mut out = vec![0u8; 1024];
        if let Some(n) = ioctl(self.h, IOCTL_STORAGE_QUERY_PROPERTY, &q, &mut out) {
            let n = n.min(out.len());
            let at = |o: usize| u32::from_le_bytes(out[o..o + 4].try_into().unwrap()) as usize;
            let text = |off: usize| -> String {
                if off == 0 || off >= n {
                    return String::new();
                }
                let end = out[off..n].iter().position(|&c| c == 0).map_or(n, |e| off + e);
                String::from_utf8_lossy(&out[off..end]).trim().to_string()
            };
            let (v, p) = (text(at(12)), text(at(16)));
            hw.ssd_name = if v.is_empty() || p.to_lowercase().starts_with(&v.to_lowercase()) { p } else { format!("{v} {p}") };
        }
        // size: IOCTL_DISK_GET_DRIVE_GEOMETRY_EX (no read access needed)
        let mut g = [0u8; 256];
        if ioctl(self.h, 0x700A0, &[], &mut g).is_some() {
            let size = u64::from_le_bytes(g[24..32].try_into().unwrap()) as f64;
            if size > 0.0 {
                hw.ssd_size_tb = Some(size / 1e12);
            }
        }
        hw.ssd_drive = std::env::var("SystemDrive").unwrap_or("C:".into());
        // the drive's own warning and critical temperatures
        let mut q = [0u8; 12];
        q[0] = 52;
        let mut t = [0u8; 512];
        if let Some(n) = ioctl(self.h, IOCTL_STORAGE_QUERY_PROPERTY, &q, &mut t) {
            if n >= 12 {
                let crit = i16::from_le_bytes([t[8], t[9]]) as f64;
                let warn = i16::from_le_bytes([t[10], t[11]]) as f64;
                hw.ssd_crit = (crit > 30.0 && crit < 150.0).then_some(crit);
                hw.ssd_warn = (warn > 30.0 && warn < 150.0).then_some(warn);
            }
        }
    }

    fn read(&mut self, r: &mut Readings) {
        // temperature: StorageDeviceTemperatureProperty (52), every 2 s
        if self.temp_t.map_or(true, |t| t.elapsed() > Duration::from_secs(2)) {
            self.temp_t = Some(Instant::now());
            let mut q = [0u8; 12];
            q[0] = 52;
            let mut out = [0u8; 512];
            self.temp = match ioctl(self.h, IOCTL_STORAGE_QUERY_PROPERTY, &q, &mut out) {
                Some(n) if n >= 28 && u16::from_le_bytes([out[12], out[13]]) > 0 => {
                    temp(i16::from_le_bytes([out[26], out[27]]) as f64)
                }
                _ => None,
            };
        }
        r.ssd_temp = self.temp;
        // read / write / busy: Windows' disk counters, as rates since last time
        let mut p = [0u8; 88];
        if ioctl(self.h, IOCTL_DISK_PERFORMANCE, &[], &mut p).is_some() {
            let q = |o: usize| i64::from_le_bytes(p[o..o + 8].try_into().unwrap());
            let now = (q(0), q(8), q(32), q(56));
            if let Some(prev) = self.prev {
                let dt = (now.3 - prev.3) as f64 / 1e7; // 100 ns units
                if dt > 0.05 {
                    let mb = 1024.0 * 1024.0;
                    r.ssd_read = Some(((now.0 - prev.0).max(0) as f64 / mb / dt).max(0.0));
                    r.ssd_write = Some(((now.1 - prev.1).max(0) as f64 / mb / dt).max(0.0));
                    let idle = (now.2 - prev.2) as f64 / 1e7;
                    r.ssd_act = Some((100.0 * (1.0 - idle / dt)).clamp(0.0, 100.0));
                }
            }
            self.prev = Some(now);
        }
    }
}

impl Drop for Drive {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.h) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ---- NVML ---------------------------------------------------------------------

type Dev = *mut c_void;
#[repr(C)]
struct Util {
    gpu: u32,
    memory: u32,
}
#[repr(C)]
struct Mem {
    total: u64,
    free: u64,
    used: u64,
}

struct Nvml {
    dev: Dev,
    power: Option<unsafe extern "C" fn(Dev, *mut u32) -> i32>,
    limit: Option<unsafe extern "C" fn(Dev, *mut u32) -> i32>,
    name: Option<unsafe extern "C" fn(Dev, *mut u8, u32) -> i32>,
    clock: Option<unsafe extern "C" fn(Dev, u32, *mut u32) -> i32>,
    fan: Option<unsafe extern "C" fn(Dev, *mut u32) -> i32>,
    reasons: Option<unsafe extern "C" fn(Dev, *mut u64) -> i32>,
    drv: Option<unsafe extern "C" fn(*mut u8, u32) -> i32>,
    // tuning, all read only: the clock offsets set in Afterburner or the NVIDIA
    // app, the default power limit, the highest clock the card allows
    gpc_off: Option<unsafe extern "C" fn(Dev, *mut i32) -> i32>,
    mem_off: Option<unsafe extern "C" fn(Dev, *mut i32) -> i32>,
    def_limit: Option<unsafe extern "C" fn(Dev, *mut u32) -> i32>,
    max_clk: Option<unsafe extern "C" fn(Dev, u32, *mut u32) -> i32>,
    clk_offsets: Option<unsafe extern "C" fn(Dev, *mut u8) -> i32>,
    cust_boost: Option<unsafe extern "C" fn(Dev, u32, *mut u32) -> i32>,
    util: unsafe extern "C" fn(Dev, *mut Util) -> i32,
    temp: unsafe extern "C" fn(Dev, u32, *mut u32) -> i32,
    mem: unsafe extern "C" fn(Dev, *mut Mem) -> i32,
}

impl Nvml {
    /// The card's full name and power limit, once.
    fn describe(&self, hw: &mut Hardware) {
        unsafe {
            if let Some(nm) = self.name {
                let mut buf = [0u8; 96];
                if nm(self.dev, buf.as_mut_ptr(), 96) == 0 {
                    let end = buf.iter().position(|&c| c == 0).unwrap_or(96);
                    hw.gpu_full = String::from_utf8_lossy(&buf[..end]).to_string();
                }
            }
            if let Some(d) = self.drv {
                let mut buf = [0u8; 96];
                if d(buf.as_mut_ptr(), 96) == 0 {
                    let end = buf.iter().position(|&c| c == 0).unwrap_or(96);
                    hw.driver = String::from_utf8_lossy(&buf[..end]).trim().to_string();
                }
            }
            let mut mw = 0u32;
            if let Some(l) = self.limit {
                if l(self.dev, &mut mw) == 0 && mw > 0 {
                    hw.gpu_power_limit = Some(mw as f64 / 1000.0);
                }
            }
            let mut m = Mem { total: 0, free: 0, used: 0 };
            if (self.mem)(self.dev, &mut m) == 0 && m.total > 0 {
                hw.gpu_vram_gb = Some((m.total as f64 / 1024f64.powi(3)).round());
            }
        }
    }

    fn open() -> Option<Nvml> {
        unsafe {
            let mut lib = LoadLibraryW(wide("nvml.dll").as_ptr());
            if lib.is_null() {
                lib = LoadLibraryW(
                    wide(r"C:\Program Files\NVIDIA Corporation\NVSMI\nvml.dll").as_ptr(),
                );
            }
            if lib.is_null() {
                return None;
            }
            let f = |n: &str| GetProcAddress(lib, format!("{n}\0").as_ptr());
            let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(f("nvmlInit_v2")?);
            let by_index: unsafe extern "C" fn(u32, *mut Dev) -> i32 =
                std::mem::transmute(f("nvmlDeviceGetHandleByIndex_v2")?);
            let opt = |n: &str| f(n).map(|p| std::mem::transmute::<_, unsafe extern "C" fn(Dev, *mut u32) -> i32>(p));
            let n = Nvml {
                dev: null_dev(),
                power: opt("nvmlDeviceGetPowerUsage"),
                limit: opt("nvmlDeviceGetEnforcedPowerLimit"),
                name: f("nvmlDeviceGetName").map(|p| std::mem::transmute::<_, unsafe extern "C" fn(Dev, *mut u8, u32) -> i32>(p)),
                clock: f("nvmlDeviceGetClockInfo").map(|p| std::mem::transmute::<_, unsafe extern "C" fn(Dev, u32, *mut u32) -> i32>(p)),
                fan: opt("nvmlDeviceGetFanSpeed"),
                reasons: f("nvmlDeviceGetCurrentClocksEventReasons").or_else(|| f("nvmlDeviceGetCurrentClocksThrottleReasons"))
                    .map(|p| std::mem::transmute::<_, unsafe extern "C" fn(Dev, *mut u64) -> i32>(p)),
                drv: f("nvmlSystemGetDriverVersion").map(|p| std::mem::transmute::<_, unsafe extern "C" fn(*mut u8, u32) -> i32>(p)),
                gpc_off: f("nvmlDeviceGetGpcClkVfOffset").map(|p| std::mem::transmute::<_, unsafe extern "C" fn(Dev, *mut i32) -> i32>(p)),
                mem_off: f("nvmlDeviceGetMemClkVfOffset").map(|p| std::mem::transmute::<_, unsafe extern "C" fn(Dev, *mut i32) -> i32>(p)),
                def_limit: opt("nvmlDeviceGetPowerManagementDefaultLimit"),
                max_clk: f("nvmlDeviceGetMaxClockInfo").map(|p| std::mem::transmute::<_, unsafe extern "C" fn(Dev, u32, *mut u32) -> i32>(p)),
                clk_offsets: f("nvmlDeviceGetClockOffsets").map(|p| std::mem::transmute::<_, unsafe extern "C" fn(Dev, *mut u8) -> i32>(p)),
                cust_boost: f("nvmlDeviceGetMaxCustomerBoostClock").map(|p| std::mem::transmute::<_, unsafe extern "C" fn(Dev, u32, *mut u32) -> i32>(p)),
                util: std::mem::transmute(f("nvmlDeviceGetUtilizationRates")?),
                temp: std::mem::transmute(f("nvmlDeviceGetTemperature")?),
                mem: std::mem::transmute(f("nvmlDeviceGetMemoryInfo")?),
            };
            if init() != 0 {
                return None;
            }
            let mut dev = null_dev();
            if by_index(0, &mut dev) != 0 {
                return None;
            }
            Some(Nvml { dev, ..n })
        }
    }

    /// How the card is tuned, as the driver reports it (read only).
    fn tune(&self) -> GpuTune {
        let mut t = GpuTune::default();
        let mut diag = Vec::new();
        unsafe {
            let mut v = 0i32;
            if let Some(g) = self.gpc_off {
                let r = g(self.dev, &mut v);
                diag.push(format!("vf core {r}:{v}"));
                if r == 0 && v.abs() < 3000 {
                    t.core = Some(v);
                }
            } else {
                diag.push("vf core missing".into());
            }
            if let Some(g) = self.mem_off {
                let r = g(self.dev, &mut v);
                diag.push(format!("vf mem {r}:{v}"));
                if r == 0 && v.abs() < 10000 {
                    t.mem = Some(v);
                }
            }
            // the newer way (nvmlClockOffset_v1: version, type, P-state, offset, min, max)
            if let Some(g) = self.clk_offsets {
                for (ty, core) in [(0u32, true), (2u32, false)] {
                    let mut b = [0u8; 24];
                    b[..4].copy_from_slice(&(24u32 | (1 << 24)).to_le_bytes());
                    b[4..8].copy_from_slice(&ty.to_le_bytes());
                    let r = g(self.dev, b.as_mut_ptr());
                    let off = i32::from_le_bytes(b[12..16].try_into().unwrap());
                    diag.push(format!("offsets {} {r}:{off}", if core { "core" } else { "mem" }));
                    if r == 0 && off != 0 && off.abs() < 10000 {
                        if core { t.core = Some(off) } else { t.mem = Some(off) }
                    }
                }
            } else {
                diag.push("offsets missing".into());
            }
            // the NVIDIA app's and Afterburner's own table (P-states 2.0)
            let (ps, pd) = crate::nvdrs::pstate_offsets();
            diag.push(pd);
            if let Some((c, m)) = ps {
                if c != 0 && t.core.unwrap_or(0) == 0 {
                    t.core = Some(c);
                }
                if m != 0 && t.mem.unwrap_or(0) == 0 {
                    t.mem = Some(m);
                }
                t.core.get_or_insert(c);
                t.mem.get_or_insert(m);
            }
            let mut mw = 0u32;
            if let Some(l) = self.limit {
                if l(self.dev, &mut mw) == 0 && mw > 0 {
                    t.limit_w = Some(mw as f64 / 1000.0);
                }
            }
            if let Some(l) = self.def_limit {
                if l(self.dev, &mut mw) == 0 && mw > 0 {
                    t.default_w = Some(mw as f64 / 1000.0);
                }
            }
            let mut mhz = 0u32;
            if let Some(m) = self.max_clk {
                if m(self.dev, 0, &mut mhz) == 0 && mhz > 0 {
                    t.max_clk = Some(mhz);
                }
            }
            diag.push(format!("max clock {:?}", t.max_clk));
            if let Some(cb) = self.cust_boost {
                let mut c = 0u32;
                let r = cb(self.dev, 0, &mut c);
                diag.push(format!("customer boost {r}:{c}"));
            }
            diag.push(format!("limit {:?} default {:?}", t.limit_w, t.default_w));
        }
        // what the driver said, in debug.txt, whenever it changes
        static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
        let d = diag.join(" | ");
        let mut l = LAST.lock().unwrap();
        if *l != d {
            crate::log(&format!("gpu tuning read: {d}"));
            *l = d;
        }
        t.read = true;
        t
    }

    fn read(&self, r: &mut Readings) {
        unsafe {
            let mut u = Util { gpu: 0, memory: 0 };
            if (self.util)(self.dev, &mut u) == 0 {
                r.gpu_util = Some(u.gpu as f64);
            }
            let mut t = 0u32;
            if (self.temp)(self.dev, 0, &mut t) == 0 && t > 0 && t < 150 {
                r.gpu_temp = Some(t as f64);
            }
            let mut m = Mem { total: 0, free: 0, used: 0 };
            if (self.mem)(self.dev, &mut m) == 0 && m.total > 0 {
                r.vram_used = Some(m.used as f64 / 1024f64.powi(3));
                r.vram_total = Some(m.total as f64 / 1024f64.powi(3));
            }
            let mut mw = 0u32;
            if let Some(pw) = self.power {
                if pw(self.dev, &mut mw) == 0 && mw > 0 {
                    r.gpu_power = Some(mw as f64 / 1000.0);
                }
            }
            if let Some(c) = self.clock {
                let mut mhz = 0u32;
                if c(self.dev, 0, &mut mhz) == 0 && mhz > 0 {
                    r.gpu_clk = Some(mhz as f64);
                }
                if c(self.dev, 2, &mut mhz) == 0 && mhz > 0 {
                    r.mem_clk = Some(mhz as f64);
                }
            }
            if let Some(fan) = self.fan {
                let mut pct = 0u32;
                if fan(self.dev, &mut pct) == 0 && pct <= 100 {
                    r.gpu_fan = Some(pct as f64);
                }
            }
            if let Some(rs) = self.reasons {
                let mut b = 0u64;
                if rs(self.dev, &mut b) == 0 {
                    // most telling first: heat, then power, then the rest
                    r.limit = Some(if b & (0x40 | 0x80) != 0 {
                        "TEMP"
                    } else if b & (0x4 | 0x100) != 0 {
                        "POWER"
                    } else if b & 0x8 != 0 {
                        "SLOWDOWN"
                    } else if b & 0x1 != 0 {
                        "IDLE"
                    } else if b & (0x2 | 0x200 | 0x20) != 0 {
                        "SETTING"
                    } else {
                        "NONE"
                    }.to_string());
                }
            }
        }
    }
}

fn null_dev() -> Dev {
    std::ptr::null_mut()
}

// ---- shared memory (read only) ----------------------------------------------

pub(crate) struct Shm {
    h: HANDLE,
    base: *const u8,
    size: usize,
}

// the view is only ever read, and each user keeps it behind a lock
unsafe impl Send for Shm {}

impl Shm {
    pub(crate) fn open(name: &str) -> Option<Shm> {
        unsafe {
            let h = OpenFileMappingW(FILE_MAP_READ, 0, wide(name).as_ptr());
            if h.is_null() {
                return None;
            }
            let v = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0);
            if v.Value.is_null() {
                CloseHandle(h);
                return None;
            }
            let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            VirtualQuery(v.Value, &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>());
            Some(Shm { h, base: v.Value as *const u8, size: mbi.RegionSize })
        }
    }
    fn ok(&self, off: usize, n: usize) -> bool {
        off + n <= self.size
    }
    pub(crate) fn u32(&self, off: usize) -> u32 {
        if !self.ok(off, 4) {
            return 0;
        }
        unsafe { std::ptr::read_unaligned(self.base.add(off) as *const u32) }
    }
    fn f64(&self, off: usize) -> f64 {
        if !self.ok(off, 8) {
            return f64::NAN;
        }
        unsafe { std::ptr::read_unaligned(self.base.add(off) as *const f64) }
    }
    fn f32(&self, off: usize) -> f64 {
        if !self.ok(off, 4) {
            return f64::NAN;
        }
        unsafe { std::ptr::read_unaligned(self.base.add(off) as *const f32) as f64 }
    }
    /// UTF-16 text up to its NUL (what follows the NUL is left over memory)
    fn wtext(&self, off: usize, max_bytes: usize) -> String {
        if !self.ok(off, max_bytes) {
            return String::new();
        }
        let mut u = Vec::new();
        for i in 0..max_bytes / 2 {
            let c = unsafe { std::ptr::read_unaligned(self.base.add(off + 2 * i) as *const u16) };
            if c == 0 {
                break;
            }
            u.push(c);
        }
        String::from_utf16_lossy(&u)
    }
    /// The whole block as text, up to its first zero (AIDA64's readings).
    pub(crate) fn all_text(&self) -> String {
        let n = self.size.min(2_000_000);
        let bytes = unsafe { std::slice::from_raw_parts(self.base, n) };
        let end = bytes.iter().position(|b| *b == 0).unwrap_or(n);
        String::from_utf8_lossy(&bytes[..end]).to_string()
    }

    fn text(&self, off: usize, max: usize) -> String {
        if !self.ok(off, max) {
            return String::new();
        }
        let b = unsafe { std::slice::from_raw_parts(self.base.add(off), max) };
        let end = b.iter().position(|&c| c == 0).unwrap_or(max);
        // HWiNFO writes in the older Windows encoding ("°C" as one byte), so
        // text that isn't valid UTF-8 is read byte by byte instead
        match std::str::from_utf8(&b[..end]) {
            Ok(t) => t.trim().to_string(),
            Err(_) => b[..end].iter().map(|&c| c as char).collect::<String>().trim().to_string(),
        }
    }
}

impl Drop for Shm {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.base as *mut c_void });
            CloseHandle(self.h);
        }
    }
}

/// One power cable plug on the graphics card, as HWiNFO64 names it.
#[derive(Clone, Copy)]
struct Plug {
    pins: u8, // 16 (12V-2x6 / 12VHPWR), 8 or 6
    n: u8,    // which plug of that kind (#1, #2...)
    v: Option<usize>,
    w: Option<usize>,
}

/// The card's power cables, worked out from what it reports: what to call
/// them ("16-pin", "2 x 8-pin", "8-pin + 6-pin") and what they're rated for
/// together, W (16-pin 600, 8-pin 150, 6-pin 75; the slot's 75 not included).
#[derive(Clone, Debug, PartialEq)]
pub struct Cables {
    pub name: String,
    pub short: String,
    pub rated: f64,
}

static CABLES: std::sync::Mutex<Option<Cables>> = std::sync::Mutex::new(None);

/// The card's power cables, once its readings have been seen.
pub fn cables() -> Option<Cables> {
    CABLES.lock().unwrap().clone()
}

/// A graphics chip with no power cable at all: built into the processor, or
/// a laptop's (it takes its power from the board).
pub fn no_cables() -> bool {
    crate::winsens::main_adapter().map_or(false, |a| {
        let n = a.name.to_lowercase();
        n.contains("laptop") || n.contains("mobile") || n.contains("max-q")
            || (a.vendor != 0x10DE && a.vram < 512 * 1024 * 1024)
            || n.contains("radeon(tm) graphics") || n.contains("radeon graphics") || n.contains("uhd graphics")
            || n.contains("iris") || n.contains("780m") || n.contains("880m") || n.contains("890m")
    })
}

/// A power reading's plug, from its label: "GPU 16-pin HVPWR Power",
/// "GPU 8-pin #2 Input Voltage", "PCIe 6-pin Power"... (the slot's +12V is not a cable).
fn plug_of(label: &str) -> Option<(u8, u8)> {
    if label.contains("pcie +12v") || label.contains("slot") {
        return None;
    }
    let pins = if label.contains("16-pin") || label.contains("16 pin") || label.contains("12vhpwr") || label.contains("12v-2x6") || label.contains("hvpwr") {
        16
    } else if label.contains("8-pin") || label.contains("8 pin") {
        8
    } else if label.contains("6-pin") || label.contains("6 pin") {
        6
    } else {
        return None;
    };
    let n = label.find('#').and_then(|i| label[i + 1..].chars().next()).and_then(|c| c.to_digit(10)).unwrap_or(1) as u8;
    Some((pins, n))
}

fn cables_of(plugs: &[Plug]) -> Option<Cables> {
    let mut kinds: Vec<(u8, usize)> = Vec::new();
    for pins in [16u8, 8, 6] {
        let mut ns: Vec<u8> = plugs.iter().filter(|p| p.pins == pins).map(|p| p.n).collect();
        ns.sort();
        ns.dedup();
        if !ns.is_empty() {
            kinds.push((pins, ns.len()));
        }
    }
    if kinds.is_empty() {
        return None;
    }
    let part = |(pins, k): &(u8, usize)| if *k > 1 { format!("{k} \u{d7} {pins}-pin") } else { format!("{pins}-pin") };
    let name = kinds.iter().map(part).collect::<Vec<_>>().join(" + ");
    let short = if kinds.len() == 1 { format!("{}-pin", kinds[0].0) } else { "Cables".to_string() };
    let rated = kinds.iter().map(|(p, k)| *k as f64 * match p { 16 => 600.0, 8 => 150.0, _ => 75.0 }).sum();
    Some(Cables { name, short, rated })
}

/// Where each temperature sits in a shared memory block (found by its label).
#[derive(Default)]
struct Offs {
    pin_v: Option<usize>,
    pin_w: Option<usize>,
    plugs: Vec<Plug>,             // each power cable plug on the card
    cpu_clk: Vec<usize>,          // each core's clock
    cpu_clk_avg: Option<usize>,   // "Core Clocks (avg)"
    fans: Vec<(String, String, usize)>,   // every fan but the graphics card's: (HWiNFO's name, its device, where)
    cpu_pwr: Option<usize>,
    cpu: Option<usize>,
    hot: Option<usize>,
    mem: Option<usize>,
    // the NVIDIA card, from HWiNFO
    gpu_t: Option<usize>,
    gpu_load: Option<usize>,
    vram_mb: Option<usize>,
    gpu_pwr: Option<usize>,
    gpu_clk: Option<usize>,
    mem_clk: Option<usize>,
    gpu_fan: Option<usize>,
    // the memory sticks (DDR5 sticks report their own temperature) and the
    // memory controller's read and write bandwidth
    ram_t: Vec<usize>,
    ram_rd: Option<usize>,
    cpu_v: Option<usize>,
    gpu_v: Option<usize>,
    tim: [Option<usize>; 4],      // tCAS, tRCD, tRP, tRAS
    ram_wr: Option<usize>,
}

const CPU_TEMP_LABELS: [&str; 6] = ["cpu (tctl/tdie)", "cpu package", "cpu die (average)",
                                    "core temperatures (avg)", "cpu ccd1 (tdie)", "cpu"];
const MEM_LABELS: [&str; 6] = ["gpu memory junction temperature", "gpu memory temperature",
                               "memory junction temperature", "gpu memory junction temperature (max)",
                               "gpu memory temperature (max)", "memory temperature"];

fn hwinfo_scan(s: &Shm) -> Offs {
    let (so, ss, sn) = (s.u32(20) as usize, s.u32(24) as usize, (s.u32(28) as usize).min(512));
    let (ro, rs, rn) = (s.u32(32) as usize, s.u32(36) as usize, (s.u32(40) as usize).min(8192));
    let sensors: Vec<String> = (0..sn).map(|i| s.text(so + i * ss + 8, 128)).collect();
    // the main card's sensor: the one named like the card Windows calls the
    // main one, else a dedicated card (built-in graphics may be listed first)
    let main = crate::winsens::main_adapter().map(|a| short_name(&a.name).to_lowercase()).unwrap_or_default();
    let gpu = sensors
        .iter()
        .filter(|n| n.to_uppercase().starts_with("GPU ["))
        .max_by_key(|n| {
            let l = n.to_lowercase();
            let named = !main.is_empty() && l.contains(&main);
            let dedicated = l.contains("nvidia") || l.contains("geforce") || l.contains("rtx") || l.contains(" rx ")
                || l.contains("radeon rx") || l.contains("arc(tm) a") || l.contains("arc(tm) b") || l.contains("arc a") || l.contains("arc b");
            (named as u8) * 2 + dedicated as u8
        })
        .cloned()
        .unwrap_or_default();
    let mut o = Offs::default();
    let (mut cpu_rank, mut hot_rank, mut mem_rank, mut pwr_rank) = (99usize, 99usize, 99usize, 99usize);
    let mut gpu_pwr_rank = 99usize;
    for i in 0..rn {
        let b = ro + i * rs;
        let kind = s.u32(b);
        {
            let sensor = sensors.get(s.u32(b + 4) as usize).cloned().unwrap_or_default();
            let ls = sensor.to_lowercase();
            let label = s.text(b + 12, 128).to_lowercase();
            let is_gpu = ls.contains("nvidia") || ls.contains("geforce") || ls.contains("rtx") || ls.starts_with("gpu [")
                || ls.contains("radeon") || ls.contains("arc");
            // the card's power cable plugs, whatever kind it has (16-pin, 8-pin,
            // 6-pin, several): each plug's voltage and power
            if is_gpu && (kind == 2 || kind == 5) {
                if let Some((pins, n)) = plug_of(&label) {
                    let at = match o.plugs.iter().position(|p| p.pins == pins && p.n == n) {
                        Some(i) => i,
                        None => {
                            o.plugs.push(Plug { pins, n, v: None, w: None });
                            o.plugs.len() - 1
                        }
                    };
                    let p = &mut o.plugs[at];
                    if kind == 2 {
                        p.v.get_or_insert(b + 284);
                    } else {
                        p.w.get_or_insert(b + 284);
                    }
                }
            }
            // the NVIDIA card's own readings
            if !gpu.is_empty() && sensor == gpu {
                let v = b + 284;
                match (kind, label.as_str()) {
                    // NVIDIA, AMD and Intel name some readings differently
                    (1, "gpu temperature" | "gpu core temperature") => { o.gpu_t.get_or_insert(v); }
                    (7, "gpu core load" | "gpu utilization" | "gpu usage" | "gpu d3d usage" | "gpu load") => { o.gpu_load.get_or_insert(v); }
                    (_, "gpu memory allocated") => o.vram_mb = Some(v),
                    (_, "gpu d3d memory dedicated" | "gpu memory usage" | "gpu memory used") => { o.vram_mb.get_or_insert(v); }
                    (5, "gpu power" | "total board power (tbp)" | "total board power" | "gpu asic power" | "gpu ppt"
                        | "total graphics power" | "gpu total power" | "gpu package power") => {
                        // the whole card first, the chip alone after
                        let r = match label.as_str() {
                            "gpu power" | "total board power (tbp)" | "total board power" | "total graphics power" | "gpu total power" => 0,
                            _ => 1,
                        };
                        if o.gpu_pwr.is_none() || r < gpu_pwr_rank {
                            o.gpu_pwr = Some(v);
                            gpu_pwr_rank = r;
                        }
                    }
                    (6, "gpu clock" | "gpu core clock" | "gpu gfx clock") => { o.gpu_clk.get_or_insert(v); }
                    (6, "gpu memory clock") => { o.mem_clk.get_or_insert(v); }
                    (2, "gpu core voltage" | "gpu core voltage (vddc)" | "gpu voltage" | "gpu core (vddcr_gfx) voltage") => { o.gpu_v.get_or_insert(v); }
                    (7 | 8, l) if l.starts_with("gpu fan") => { o.gpu_fan.get_or_insert(v); }
                    _ => {}
                }
            }
            // memory sticks: "SPD Hub Temperature" under each DIMM, or a DIMM temperature
            let dimm = ls.contains("dimm") || ls.contains("ddr5") || ls.contains("ddr4") || ls.contains("spd");
            if kind == 1 && !is_gpu && !label.contains("gpu")
                && (label.contains("spd hub") || label.starts_with("dimm") || (dimm && label.contains("temperature"))) {
                o.ram_t.push(b + 284);
            }
            // memory bandwidth: "DRAM Read Bandwidth", "DRAM Write Bandwidth"
            if !is_gpu && label.contains("bandwidth") && (label.contains("dram") || label.contains("memory"))
                && !label.contains("vram") && !label.contains("gpu") {
                let unit = s.text(b + 268, 16);
                if label.contains("read") && o.ram_rd.is_none() {
                    o.ram_rd = Some(b + 284);
                    *RAM_BW_UNIT.lock().unwrap() = unit;
                } else if label.contains("write") && o.ram_wr.is_none() {
                    o.ram_wr = Some(b + 284);
                }
            }
            // the CPU cores' voltage (the reading HWiNFO names for the cores),
            // and the memory timings
            if kind == 2 && !is_gpu && o.cpu_v.is_none()
                && ["core voltage (svi3 tfn)", "cpu core voltage (svi2 tfn)", "vddcr_cpu voltage (svi3 tfn)", "cpu core voltage",
                    "core vids (avg)", "vcore", "cpu vcore", "core voltage"].contains(&label.as_str()) {
                o.cpu_v = Some(b + 284);
            }
            if let Some(k) = ["tcas", "trcd", "trp", "tras"].iter().position(|t| *t == label) {
                if !is_gpu {
                    o.tim[k].get_or_insert(b + 284);
                }
            }
            // the CPU's clocks: each core ("Core 3 Clock (perf #2/2)") and their
            // average; effective clocks (which count sleeping time) are left out
            if kind == 6 && sensor.to_uppercase().starts_with("CPU") && !label.contains("effective") {
                if label.starts_with("core clocks") {
                    o.cpu_clk_avg.get_or_insert(b + 284);
                } else if label.starts_with("core ") && label.contains(" clock") && !label.contains("ratio") {
                    o.cpu_clk.push(b + 284);
                }
            }
            // every fan HWiNFO lists (the graphics card's has its own reading),
            // under the name HWiNFO shows: yours, if you renamed it there
            if kind == 3 && !is_gpu {
                let shown = s.text(b + 140, 128);
                let name = if shown.trim().is_empty() { s.text(b + 12, 128) } else { shown };
                let name = name.trim().to_string();
                if !name.is_empty() {
                    o.fans.push((name, sensor.clone(), b + 284));
                }
            }
        }
        if kind == 5 {
            // power: the processor package (AMD "CPU PPT" as a fallback)
            let sensor = sensors.get(s.u32(b + 4) as usize).cloned().unwrap_or_default();
            let label = s.text(b + 12, 128).to_lowercase();
            if sensor.to_uppercase().starts_with("CPU") {
                let r = ["cpu package power", "package power", "cpu ppt"].iter().position(|w| *w == label);
                if let Some(r) = r {
                    if r < pwr_rank {
                        pwr_rank = r;
                        o.cpu_pwr = Some(b + 284);
                    }
                }
            }
            continue;
        }
        if kind != 1 {
            continue; // temperatures only
        }
        let sidx = s.u32(b + 4) as usize;
        let sensor = sensors.get(sidx).cloned().unwrap_or_default();
        let label = s.text(b + 12, 128).to_lowercase();
        let val = b + 284;
        if sensor.to_uppercase().starts_with("CPU") {
            if let Some(r) = CPU_TEMP_LABELS.iter().position(|w| *w == label) {
                if r < cpu_rank {
                    cpu_rank = r;
                    o.cpu = Some(val);
                }
            }
        }
        let on_card = !gpu.is_empty() && sensor == gpu;
        let nv_sensor = {
            let l = sensor.to_lowercase();
            l.contains("nvidia") || l.contains("geforce") || l.contains("rtx")
        };
        if on_card || nv_sensor {
            if label.contains("hot spot") || label.contains("hotspot") {
                let r = if label == "gpu hot spot temperature" {
                    0
                } else if !label.contains("mem") && !label.contains("vr") {
                    if on_card { 1 } else { 2 }
                } else {
                    99
                };
                if r < hot_rank {
                    hot_rank = r;
                    o.hot = Some(val);
                }
            }
            if let Some(r) = MEM_LABELS.iter().position(|w| *w == label) {
                if r < mem_rank {
                    mem_rank = r;
                    o.mem = Some(val);
                }
            }
        }
    }
    o
}

fn afterburner_scan(s: &Shm) -> Offs {
    let (hs, n, es) = (s.u32(8) as usize, (s.u32(12) as usize).min(512), s.u32(16) as usize);
    let mut o = Offs::default();
    for i in 0..n {
        let b = hs + i * es;
        let name = s.text(b, 260).to_lowercase();
        let val = b + 1300;
        if (name.contains("hot spot") || name.contains("hotspot")) && !name.contains("memory") {
            o.hot.get_or_insert(val);
        }
        if ["memory temperature", "memory junction temperature", "gpu memory temperature",
            "memory temperature (max)", "gpu1 memory temperature"].contains(&name.as_str()) {
            o.mem.get_or_insert(val);
        }
        if name == "cpu temperature" {
            o.cpu = Some(val);
        }
        if name == "cpu power" {
            o.cpu_pwr = Some(val);
        }
    }
    o
}

/// GPU-Z (GPUZShMem): after a 12 byte header and 128 KB of card details come
/// the sensors, each a name (512 bytes UTF-16), a unit and a value (a double
/// at the end of the record). The record size differs between versions, so
/// it is found by checking which one gives sensible names.
#[derive(Default)]
struct GpuZ {
    base: usize,
    stride: usize,
    hot: Option<usize>,
    mem: Option<usize>,
    cpu: Option<usize>,
    gpu_t: Option<usize>,
    load: Option<usize>,
    vram_mb: Option<usize>,
}

fn gpuz_scan(s: &Shm) -> Option<GpuZ> {
    let data_end = 12 + 128 * 1024;
    // GPU-Z's sensor names are plain English: a wrong record size lands on the
    // middle of a value and gives odd characters instead
    let sane = |n: &str| !n.is_empty() && n.len() < 80
        && n.chars().all(|c| c.is_ascii() && !c.is_ascii_control());
    let mut g = None;
    'find: for base in [data_end, data_end + 4] {
        for stride in [540usize, 544] {
            if (0..3).all(|i| sane(&s.wtext(base + i * stride, 512))) {
                g = Some(GpuZ { base, stride, ..Default::default() });
                break 'find;
            }
        }
    }
    let mut g = g?;
    for i in 0..128 {
        let b = g.base + i * g.stride;
        if !s.ok(b, g.stride) {
            break;
        }
        let name = s.wtext(b, 512).to_lowercase();
        if name.is_empty() {
            break;
        }
        let val = b + g.stride - 8;
        if (name.contains("hot spot") || name.contains("hotspot")) && !name.contains("memory") {
            g.hot.get_or_insert(val);
        } else if name.starts_with("gpu temperature") {
            g.gpu_t.get_or_insert(val);
        } else if name.starts_with("memory temperature") {
            g.mem.get_or_insert(val);
        } else if name.starts_with("cpu temperature") {
            g.cpu.get_or_insert(val);
        } else if name.starts_with("gpu load") {
            g.load.get_or_insert(val);
        } else if name.starts_with("memory used") && !name.contains("dynamic") {
            g.vram_mb.get_or_insert(val);
        }
    }
    Some(g)
}

const HWINFO_SIG: u32 = 0x5369_5748; // 'HWiS'
const MAHM_SIG: u32 = 0x4D41_484D; // 'MAHM'

fn temp(v: f64) -> Option<f64> {
    (v.is_finite() && v > 0.0 && v < 150.0).then_some(v)
}

/// A temperature in °C from an app that may be set to Fahrenheit: its unit
/// text says which (HWiNFO, GPU-Z and Afterburner can all be switched).
fn temp_in(v: f64, unit: &str) -> Option<f64> {
    let f = unit.to_uppercase().contains('F');
    temp(if f { (v - 32.0) * 5.0 / 9.0 } else { v })
}

// ---- the sampler -----------------------------------------------------------------

pub struct Sampler {
    nvml: Option<Nvml>,
    nvml_tried: Option<Instant>,
    tuned: Option<Instant>,
    card: String, // the graphics card the readings were last described for
    adl: Option<crate::amd::Adl>,
    adl_tried: Option<Instant>,
    igcl: Option<crate::intel::Igcl>,
    igcl_tried: Option<Instant>,
    hw: Option<(Shm, Offs)>,
    ab: Option<(Shm, Offs)>,
    gz: Option<(Shm, GpuZ)>,
    drive: Option<Drive>,
    drive_tried: bool,
    cores_prev: Vec<(i64, i64)>, // per core (idle, total)
    threads_now: Vec<f64>,       // each thread's use over the last interval
    disk: Option<(f64, f64)>,
    disk_t: Option<Instant>,
    logged: Option<String>,
    scanned: Option<Instant>,
    cpu_prev: Option<(u64, u64)>, // (idle, total)
}

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

/// Each CPU thread's use, checked four times a second on a thread of its own
/// so the overlay's thread bars can move like Steam's: percent busy, one per
/// logical processor. Uses Windows' per processor counters only.
pub fn thread_loads() -> Vec<f64> {
    static S: std::sync::OnceLock<std::sync::Mutex<Vec<f64>>> = std::sync::OnceLock::new();
    let m = S.get_or_init(|| {
        std::thread::spawn(|| {
            let mut prev: Vec<(i64, i64)> = Vec::new();
            loop {
                if let Some(now) = cpu_times() {
                    if prev.len() == now.len() {
                        let v: Vec<f64> = prev.iter().zip(&now).map(|(a, b)| {
                            let (di, dt) = (b.0 - a.0, b.1 - a.1);
                            if dt > 0 { (100.0 * (1.0 - di as f64 / dt as f64)).clamp(0.0, 100.0) } else { 0.0 }
                        }).collect();
                        if let Some(s) = S.get() {
                            *s.lock().unwrap() = v;
                        }
                    }
                    prev = now;
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        });
        std::sync::Mutex::new(Vec::new())
    });
    let v = m.lock().unwrap().clone();
    // for testing the layout on a PC with fewer threads
    if let Some(n) = crate::testenv("FLFPS_FAKE_THREADS").ok().and_then(|n| n.parse::<usize>().ok()) {
        if !v.is_empty() {
            return (0..n).map(|i| v[i % v.len()] * (((i * 37) % 11) as f64 / 10.0)).collect();
        }
    }
    v
}

/// Each logical processor's (idle, total) time so far. PCs with more than
/// 64 threads split them into processor groups, so each group is asked for
/// in turn (NtQuerySystemInformationEx); one group, the plain way.
fn cpu_times() -> Option<Vec<(i64, i64)>> {
    type Query = unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32;
    type QueryEx = unsafe extern "system" fn(u32, *mut c_void, u32, *mut c_void, u32, *mut u32) -> i32;
    static Q: std::sync::OnceLock<(Option<usize>, Option<usize>)> = std::sync::OnceLock::new();
    let (q, qx) = *Q.get_or_init(|| unsafe {
        let lib = LoadLibraryW(wide("ntdll.dll").as_ptr());
        (GetProcAddress(lib, b"NtQuerySystemInformation\0".as_ptr()).map(|p| p as usize),
         GetProcAddress(lib, b"NtQuerySystemInformationEx\0".as_ptr()).map(|p| p as usize))
    });
    let groups = unsafe { windows_sys::Win32::System::Threading::GetActiveProcessorGroupCount() }.max(1);
    let mut buf = vec![0u8; 48 * 256];
    let rd = |b: &[u8], o: usize| i64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    let mut out = Vec::new();
    if groups > 1 {
        if let Some(qx) = qx {
            let qx: QueryEx = unsafe { std::mem::transmute(qx) };
            let mut ok = true;
            for g in 0..groups {
                let mut grp: u16 = g;
                let mut got = 0u32;
                if unsafe { qx(8, &mut grp as *mut u16 as *mut c_void, 2, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut got) } != 0 {
                    ok = false;
                    break;
                }
                let n = (got as usize).min(buf.len()) / 48;
                out.extend((0..n).map(|i| (rd(&buf, i * 48), rd(&buf, i * 48 + 8) + rd(&buf, i * 48 + 16))));
            }
            if ok {
                return Some(out);
            }
            // (a group that can't be read: the plain way, for the first group)
            out.clear();
        }
    }
    let q: Query = unsafe { std::mem::transmute(q?) };
    let mut got = 0u32;
    if unsafe { q(8, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut got) } != 0 {
        return None;
    }
    let n = (got as usize).min(buf.len()) / 48;
    out.extend((0..n).map(|i| (rd(&buf, i * 48), rd(&buf, i * 48 + 8) + rd(&buf, i * 48 + 16))));
    Some(out)
}

impl Sampler {
    /// The busiest single core since the last reading, from Windows' own
    /// per-processor times (NtQuerySystemInformation, class 8).
    fn busiest_core(&mut self) -> Option<f64> {
        let now = cpu_times()?;
        let mut best: Option<f64> = None;
        self.threads_now.clear();
        if self.cores_prev.len() == now.len() {
            for (a, b) in self.cores_prev.iter().zip(&now) {
                let (di, dt) = (b.0 - a.0, b.1 - a.1);
                let u = if dt > 0 { (100.0 * (1.0 - di as f64 / dt as f64)).clamp(0.0, 100.0) } else { 0.0 };
                if dt > 0 {
                    best = Some(best.map_or(u, |x: f64| x.max(u)));
                }
                self.threads_now.push(u);
            }
        }
        self.cores_prev = now;
        best
    }

    pub fn new() -> Sampler {
        Sampler { nvml: None, nvml_tried: None, tuned: None, card: String::new(), adl: None, adl_tried: None, igcl: None, igcl_tried: None, hw: None, ab: None, gz: None, drive: None, drive_tried: false, cores_prev: Vec::new(), threads_now: Vec::new(), disk: None, disk_t: None, logged: None, scanned: None, cpu_prev: None }
    }

    pub fn read(&mut self) -> Readings {
        let mut r = Readings::default();
        // NVML (tried again every 30 s if the driver library wasn't there)
        if self.nvml.is_none()
            && self.nvml_tried.map_or(true, |t| t.elapsed() > Duration::from_secs(30))
        {
            self.nvml_tried = Some(Instant::now());
            self.nvml = Nvml::open();
        }
        let mut rn = Readings::default();
        // NVIDIA's library only for an NVIDIA card in use: on a laptop whose
        // game runs on the built-in graphics, asking would wake the sleeping
        // NVIDIA chip (and drain the battery)
        let main = crate::winsens::main_adapter();
        let make = main.as_ref().map(|a| a.make()).unwrap_or("");
        let use_nvml = make == "NVIDIA" || make.is_empty();
        if let (Some(n), true) = (&self.nvml, use_nvml) {
            n.read(&mut rn);
            if self.tuned.map_or(true, |t| t.elapsed() > Duration::from_secs(10)) {
                self.tuned = Some(Instant::now());
                *GPU_TUNE.lock().unwrap() = n.tune();
            }
        }
        // the card changed (the game moved to the other GPU of a laptop):
        // its name, memory and driver for the headings
        if let Some(a) = &main {
            if self.card != a.name && !self.card.is_empty() {
                let mut hw = hardware().lock().unwrap();
                hw.gpu_full = a.name.clone();
                hw.driver = a.driver.clone();
                hw.gpu_vram_gb = (a.vram > 0).then(|| (a.vram as f64 / 1024f64.powi(3)).round());
                hw.gpu_power_limit = None;
                if let (Some(n), true) = (&self.nvml, use_nvml) {
                    n.describe(&mut hw);
                }
            }
            self.card = a.name.clone();
        }
        // an AMD card: AMD's own driver library, the counterpart of NVML
        if main.as_ref().map_or(false, |a| a.make() == "AMD") {
            if self.adl.is_none() && self.adl_tried.map_or(true, |t| t.elapsed() > Duration::from_secs(60)) {
                self.adl_tried = Some(Instant::now());
                self.adl = crate::amd::Adl::open();
            }
            if let Some(a) = &self.adl {
                let v = a.read();
                rn.gpu_util = rn.gpu_util.or(v.util);
                rn.gpu_temp = rn.gpu_temp.or(v.temp);
                rn.gpu_hot = rn.gpu_hot.or(v.hot);
                rn.gpu_mem_t = rn.gpu_mem_t.or(v.mem_t);
                rn.gpu_power = rn.gpu_power.or(v.power);
                rn.gpu_clk = rn.gpu_clk.or(v.clk);
                rn.mem_clk = rn.mem_clk.or(v.mem_clk);
                rn.gpu_fan = rn.gpu_fan.or(v.fan);
            }
        }
        // an Intel card: Intel's own driver library (IGCL), the counterpart of NVML
        if let Some(a) = main.as_ref().filter(|a| a.make() == "Intel") {
            if self.igcl.is_none() && self.igcl_tried.map_or(true, |t| t.elapsed() > Duration::from_secs(60)) {
                self.igcl_tried = Some(Instant::now());
                self.igcl = crate::intel::Igcl::open(a.luid());
            }
            if let Some(g) = &self.igcl {
                let v = g.read();
                rn.gpu_util = rn.gpu_util.or(v.util);
                rn.gpu_temp = rn.gpu_temp.or(v.temp);
                rn.gpu_mem_t = rn.gpu_mem_t.or(v.mem_t);
                rn.gpu_power = rn.gpu_power.or(v.power);
                rn.gpu_clk = rn.gpu_clk.or(v.clk);
                rn.mem_clk = rn.mem_clk.or(v.mem_clk);
                rn.gpu_fan = rn.gpu_fan.or(v.fan);
                rn.gpu_v = rn.gpu_v.or(v.volt);
            }
        }
        // Windows' own readouts, any make: the last resort for each reading
        let mut rw = Readings::default();
        {
            let w = crate::winsens::read();
            rw.gpu_util = w.util;
            rw.gpu_temp = w.temp;
            rw.vram_used = w.vram_used;
            rw.mem_clk = w.mem_clk;
            rw.vram_total = w.vram_total;
        }
        // HWiNFO / Afterburner: opened and scanned every 10 s (so a sensor tool
        // started or closed later is noticed), read every time
        if self.scanned.map_or(true, |t| t.elapsed() > Duration::from_secs(10)) {
            self.scanned = Some(Instant::now());
            self.hw = None;
            self.ab = None;
            self.gz = None;
            for name in ["Global\\HWiNFO_SENS_SM2", "HWiNFO_SENS_SM2"] {
                if let Some(s) = Shm::open(name) {
                    if s.u32(0) == HWINFO_SIG {
                        let o = hwinfo_scan(&s);
                        self.hw = Some((s, o));
                        break;
                    }
                }
            }
            for name in ["GPUZShMem", "Global\\GPUZShMem"] {
                if let Some(s) = Shm::open(name) {
                    if let Some(g) = gpuz_scan(&s) {
                        self.gz = Some((s, g));
                        break;
                    }
                }
            }
            let first = self.logged.is_none();
            let found = format!("sources: NVML {}, AMD ADL {}, Intel IGCL {}, HWiNFO {}, GPU-Z {}",
                                if self.nvml.is_some() { "yes" } else { "no" },
                                if self.adl.is_some() { "yes" } else { "no" },
                                if self.igcl.is_some() { "yes" } else { "no" },
                                if self.hw.is_some() { "yes" } else { "no" },
                                match &self.gz {
                                    Some((_, g)) => format!("yes (records of {} bytes, hotspot {}, memory temp {})",
                                                            g.stride, g.hot.is_some(), g.mem.is_some()),
                                    None => "no".into(),
                                });
            if let Some(s) = Shm::open("MAHMSharedMemory") {
                if s.u32(0) == MAHM_SIG {
                    let o = afterburner_scan(&s);
                    self.ab = Some((s, o));
                }
            }
            let found = format!("{found}, Afterburner {}", if self.ab.is_some() { "yes" } else { "no" });
            if first || self.logged.as_deref() != Some(found.as_str()) {
                crate::log(&found);
                self.logged = Some(found);
            }
        }
        let mut from: Vec<(&'static str, &'static str)> = Vec::new();
        // each source's readings on their own; the first in the user's order wins
        let mut rh = Readings::default();
        if let Some((s, o)) = &self.hw {
            let rd = |o: Option<usize>| o.map(|v| s.f64(v)).filter(|v| v.is_finite() && *v > 0.0);
            // HWiNFO's unit text sits just before each value ("°C" or "°F")
            let ht = |v: usize| temp_in(s.f64(v), &s.text(v - 16, 16));
            rh.cpu_temp = o.cpu.and_then(ht);
            rh.gpu_hot = o.hot.and_then(ht);
            rh.gpu_mem_t = o.mem.and_then(ht);
            rh.gpu_temp = o.gpu_t.and_then(ht);
            rh.cpu_power = rd(o.cpu_pwr).filter(|v| *v < 1000.0);
            rh.gpu_util = o.gpu_load.map(|v| s.f64(v)).filter(|v| (0.0..=100.0).contains(v));
            rh.vram_used = o.vram_mb.map(|v| s.f64(v) / 1024.0).filter(|v| v.is_finite() && *v >= 0.0 && *v < 256.0);
            rh.gpu_power = rd(o.gpu_pwr).filter(|v| *v < 2000.0);
            rh.gpu_clk = rd(o.gpu_clk).filter(|v| *v < 10000.0);
            rh.mem_clk = rd(o.mem_clk).filter(|v| *v < 40000.0);
            rh.gpu_fan = o.gpu_fan.map(|v| s.f64(v)).filter(|v| (0.0..=100.0).contains(v));
            // the cables: the lowest plug's voltage (the one sagging matters),
            // and all plugs' power together
            let _ = (o.pin_v, o.pin_w);
            let vs: Vec<f64> = o.plugs.iter().filter_map(|p| rd(p.v)).filter(|v| *v > 5.0 && *v < 15.0).collect();
            rh.pin_v = vs.iter().cloned().fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.min(v))));
            let ws: Vec<f64> = o.plugs.iter().filter_map(|p| rd(p.w)).filter(|v| *v < 1000.0).collect();
            rh.pin_w = (!ws.is_empty()).then(|| ws.iter().sum());
            let c = cables_of(&o.plugs);
            let mut g = CABLES.lock().unwrap();
            if *g != c && c.is_some() {
                crate::log(&format!("power cables: {}", c.as_ref().map_or("", |c| c.name.as_str())));
                *g = c;
            }
            let cores: Vec<f64> = o.cpu_clk.iter().map(|v| s.f64(*v)).filter(|v| v.is_finite() && *v > 100.0 && *v < 8000.0).collect();
            rh.cpu_clk = cores.iter().cloned().fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
            rh.cpu_clk_avg = rd(o.cpu_clk_avg).filter(|v| *v > 100.0 && *v < 8000.0)
                .or_else(|| (!cores.is_empty()).then(|| cores.iter().sum::<f64>() / cores.len() as f64));
            // two devices with the same fan name ("Fan #1" on the board and on a
            // fan hub) each say which device, as HWiNFO groups them
            let named: Vec<(String, f64)> = o.fans.iter().map(|(n, dev, off)| {
                let twice = o.fans.iter().filter(|f| f.0 == *n).count() > 1;
                let dev = dev.split(" (").next().unwrap_or(dev).trim();
                (if twice && !dev.is_empty() { format!("{n} ({dev})") } else { n.clone() }, s.f64(*off))
            }).collect();
            rh.fans = fans_of(&named);
            // the hottest stick
            rh.ram_temp = o.ram_t.iter().filter_map(|v| ht(*v)).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
            let bw = |o: Option<usize>| o.map(|v| s.f64(v)).filter(|v| v.is_finite() && *v >= 0.0 && *v < 100000.0);
            rh.ram_read = bw(o.ram_rd);
            rh.ram_write = bw(o.ram_wr);
            rh.cpu_v = rd(o.cpu_v).filter(|v| *v > 0.4 && *v < 2.0);
            rh.gpu_v = rd(o.gpu_v).filter(|v| *v > 0.4 && *v < 2.0);
            let t: Vec<u32> = o.tim.iter().filter_map(|x| rd(*x)).map(|v| v.round() as u32).filter(|v| *v > 0 && *v < 400).collect();
            *RAM_TIMINGS.lock().unwrap() = if t.len() == 4 { t.iter().map(|v| v.to_string()).collect::<Vec<_>>().join("-") } else { String::new() };
        }
        let mut rg = Readings::default();
        if let Some((s, g)) = &self.gz {
            // GPU-Z's unit follows each sensor's name (256 wide characters)
            let t = |o: Option<usize>| o.and_then(|v| { let b = v + 8 - g.stride; temp_in(s.f64(v), &s.wtext(b + 512, 16)) });
            rg.cpu_temp = t(g.cpu);
            rg.gpu_hot = t(g.hot);
            rg.gpu_mem_t = t(g.mem);
            rg.gpu_temp = t(g.gpu_t);
            rg.gpu_util = g.load.map(|v| s.f64(v)).filter(|v| (0.0..=100.0).contains(v));
            rg.vram_used = g.vram_mb.map(|v| s.f64(v) / 1024.0).filter(|v| v.is_finite() && *v >= 0.0);
        }
        let mut ra = Readings::default();
        if let Some((s, o)) = &self.ab {
            // Afterburner's unit follows each entry's 260-byte name
            let at = |v: usize| temp_in(s.f32(v), &s.text(v - 1300 + 260, 260));
            ra.cpu_temp = o.cpu.and_then(at);
            ra.gpu_hot = o.hot.and_then(at);
            ra.gpu_mem_t = o.mem.and_then(at);
            ra.cpu_power = o.cpu_pwr.map(|v| s.f32(v)).filter(|v| v.is_finite() && *v > 0.0 && *v < 1000.0);
        }
        let order = crate::settings::get().src_order;
        let mut srcs: Vec<(&Readings, &'static str)> = Vec::new();
        for o in &order {
            match o.as_str() {
                "hwinfo" => srcs.push((&rh, "HWiNFO64")),
                "nvidia" => srcs.push((&rn, "GPU driver")),
                "gpuz" => srcs.push((&rg, "GPU-Z")),
                "afterburner" => srcs.push((&ra, "Afterburner")),
                _ => {}
            }
        }
        srcs.push((&rw, "Windows"));
        // (key, how to read the field from a source)
        let pick = |get: &dyn Fn(&Readings) -> Option<f64>| -> Option<(f64, &'static str)> {
            srcs.iter().find_map(|(rr, name)| get(rr).map(|v| (v, *name)))
        };
        macro_rules! take {
            ($key:expr, $field:ident) => {
                if let Some((v, name)) = pick(&|x: &Readings| x.$field) {
                    r.$field = Some(v);
                    if !$key.is_empty() {
                        from.push(($key, name));
                    }
                }
            };
        }
        take!("gpu", gpu_util);
        take!("gpu_t", gpu_temp);
        take!("gpu_hot", gpu_hot);
        take!("gpu_mem", gpu_mem_t);
        take!("vram", vram_used);
        take!("gpu_pwr", gpu_power);
        take!("cpu_t", cpu_temp);
        take!("cpu_pwr", cpu_power);
        take!("gpu_clk", gpu_clk);
        take!("mem_clk", mem_clk);
        take!("gpu_fan", gpu_fan);
        // the fans: HWiNFO's, else another tool's (AIDA64, LibreHardwareMonitor),
        // each under that tool's own name; none when nothing reports them
        let fan_src: &'static str = if self.hw.is_some() {
            r.fans = rh.fans;
            "HWiNFO64"
        } else if let Some((tool, list)) = crate::fansrc::fans() {
            r.fans = fans_of(&list);
            tool
        } else {
            r.fans = fans_of(&[]);
            ""
        };
        *FAN_SRC.lock().unwrap() = fan_src;
        for (k, key) in FAN_KEYS.iter().enumerate() {
            if r.fans[k].is_some() {
                from.push((key, fan_src));
            }
        }
        // testing only: FLFPS_FAKE_GPU=1 swings the GPU readings between long
        // figures for 2 s and short ones for 8 s
        if crate::testenv("FLFPS_FAKE_GPU").is_ok() {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let hi = t % 10 < 2;
            r.gpu_util = Some(if hi { 100.0 } else { 5.0 });
            r.gpu_temp = Some(if hi { 101.0 } else { 9.0 });
            r.gpu_hot = Some(if hi { 108.0 } else { 40.0 });
            r.vram_used = Some(if hi { 15.9 } else { 1.5 });
            r.vram_total = Some(16.0);
            r.gpu_power = Some(if hi { 360.0 } else { 9.0 });
            r.gpu_clk = Some(if hi { 2950.0 } else { 210.0 });
            r.gpu_fan = Some(if hi { 100.0 } else { 0.0 });
        }
        take!("", pin_w);
        take!("pin16v", pin_v);
        take!("cpu_clk", cpu_clk);
        take!("", cpu_clk_avg);
        take!("ram_t", ram_temp);
        take!("", cpu_v);
        take!("", gpu_v);
        take!("ram_rd", ram_read);
        take!("ram_wr", ram_write);
        r.vram_total = rn.vram_total.or(rw.vram_total);
        if !self.drive_tried {
            self.drive_tried = true;
            self.drive = Drive::open();
            crate::log(&format!("system drive: {}", if self.drive.is_some() { "found" } else { "not readable" }));
            // what this PC is, once
            let mut hw = hardware().lock().unwrap();
            if let (Some(n), true) = (&self.nvml, use_nvml) {
                n.describe(&mut hw);
            }
            if hw.gpu_full.is_empty() {
                hw.gpu_full = full_gpu_name().unwrap_or("GPU".into());
            }
            // any make: the driver version and video memory from Windows
            if let Some(a) = crate::winsens::main_adapter() {
                if hw.driver.is_empty() && !a.driver.is_empty() {
                    hw.driver = a.driver.clone();
                }
                if hw.gpu_vram_gb.is_none() && a.vram > 0 {
                    hw.gpu_vram_gb = Some((a.vram as f64 / 1024f64.powi(3)).round());
                }
            }
            hw.cpu_full = cpu_full_name().unwrap_or("CPU".into());
            let (c, t) = cpu_counts();
            hw.cpu_cores = c;
            hw.cpu_threads = t;
            if let Some(d) = &self.drive {
                d.describe(&mut hw);
            }
            unsafe {
                let mut m: MEMORYSTATUSEX = std::mem::zeroed();
                m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
                if GlobalMemoryStatusEx(&mut m) != 0 {
                    hw.ram_gb = Some((m.ullTotalPhys as f64 / 1024f64.powi(3)).round());
                }
                use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, VREFRESH};
                let dc = GetDC(std::ptr::null_mut());
                // 0 and 1 mean "the hardware's default": not a rate we know
                let v = GetDeviceCaps(dc, VREFRESH as i32);
                hw.refresh_hz = if v > 1 { v as u32 } else { 0 };
                ReleaseDC(std::ptr::null_mut(), dc);
            }
        }
        if let Some(d) = &mut self.drive {
            d.read(&mut r);
        }
        for k in ["cpu", "ram", "ssd_r", "ssd_w", "ssd_act"] {
            from.push((k, "Windows"));
        }
        if r.ssd_temp.is_some() {
            from.push(("ssd_t", "the drive itself"));
        }
        {
            let mut fd = found().lock().unwrap();
            *fd = Found { nvml: self.nvml.is_some() || self.adl.is_some() || self.igcl.is_some(), hwinfo: self.hw.is_some(), gpuz: self.gz.is_some(),
                          afterburner: self.ab.is_some(), drive: self.drive.is_some(), from: from.clone() };
        }
        // CPU utilisation: share of time not idle since the last reading
        unsafe {
            let (mut i, mut k, mut u) = (std::mem::zeroed(), std::mem::zeroed(), std::mem::zeroed());
            if GetSystemTimes(&mut i, &mut k, &mut u) != 0 {
                let (idle, total) = (ft(i), ft(k) + ft(u)); // kernel time includes idle
                if let Some((pi, pt)) = self.cpu_prev {
                    let (di, dt) = (idle.saturating_sub(pi), total.saturating_sub(pt));
                    if dt > 0 {
                        r.cpu_util = Some((100.0 * (1.0 - di as f64 / dt as f64)).clamp(0.0, 100.0));
                    }
                }
                self.cpu_prev = Some((idle, total));
            }
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut m) != 0 {
                r.ram_used = Some((m.ullTotalPhys - m.ullAvailPhys) as f64 / 1024f64.powi(3));
                r.ram_total = Some(m.ullTotalPhys as f64 / 1024f64.powi(3));
            }
        }
        r.cpu_max = self.busiest_core();
        r.threads = self.threads_now.clone();
        // free space on the system drive, every 10 s
        if self.disk_t.map_or(true, |t| t.elapsed() > Duration::from_secs(10)) {
            self.disk_t = Some(Instant::now());
            let sys = std::env::var("SystemDrive").unwrap_or("C:".into());
            let (mut free, mut total, mut tfree) = (0u64, 0u64, 0u64);
            let ok = unsafe {
                windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                    wide(&format!("{sys}\\")).as_ptr(), &mut free, &mut total, &mut tfree)
            };
            // in the units Windows Explorer uses (1024 × 1024 × 1024 bytes a GB)
            self.disk = (ok != 0 && total > 0).then(|| (free as f64 / 1073741824.0, total as f64 / 1073741824.0));
        }
        if let Some((f, t)) = self.disk {
            r.free_gb = Some(f);
            r.disk_gb = Some(t);
        }
        learn_idle(&r);
        r.sys_pwr = system_power(r.gpu_power, r.cpu_power);
        if let Some(b) = battery() {
            r.battery = Some(b.pct);
            from.push(("battery", "Windows"));
        }
        // ping: hidden while the game isn't online (if set so)
        let n = crate::net::now();
        if n.online || !crate::settings::get_normal().ping_online {
            r.ping = n.ping;
            r.jitter = n.jitter;
            r.loss = n.loss;
        }
        if r.sys_pwr.is_some() {
            from.push(("sys_pwr", if crate::settings::get_normal().pc_idle_w > 0 { "your idle + live CPU and GPU" } else { "estimate" }));
        }
        for k in ["cpu_max", "ssd_free", "clock", "self"] {
            from.push((k, "Windows"));
        }
        found().lock().unwrap().from = from;
        r
    }
}

// ---- names of the installed GPU and CPU (for the overlay's headings) --------------

/// "NVIDIA GeForce RTX 5080" -> "RTX 5080";
/// "AMD Ryzen 7 9800X3D 8-Core Processor" -> "Ryzen 7 9800X3D"
fn short_name(s: &str) -> String {
    let mut t = s.replace("(R)", "").replace("(TM)", "").replace("(tm)", "").replace(" Laptop GPU", " Laptop");
    if let Some(i) = t.find(" @ ") {
        t.truncate(i); // "... CPU @ 3.60GHz"
    }
    let drop = ["NVIDIA", "GeForce", "AMD", "Intel", "Radeon(TM)", "Processor", "Graphics", "CPU",
                "Core", "with"];
    t.split_whitespace()
        .filter(|w| !drop.contains(w) && !w.ends_with("-Core") && !w.ends_with("-core"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A separate graphics card by its name, any make: NVIDIA, Radeon RX or Pro,
/// Intel Arc (not the processor's own "Radeon Graphics" or "UHD / Iris").
fn discrete_name(l: &str) -> bool {
    l.contains("nvidia") || l.contains("geforce") || l.contains("rtx") || l.contains("radeon rx")
        || l.contains("radeon pro") || ["arc(tm) a", "arc(tm) b", "arc a", "arc b"].iter().any(|x| l.contains(x))
}

/// The GPU being read is the processor's own (Intel UHD / Iris, AMD Radeon
/// Graphics): it has no hotspot, memory temperature, fan or power cables.
pub fn gpu_builtin() -> bool {
    match crate::winsens::main_adapter() {
        Some(a) if !a.name.is_empty() => !discrete_name(&a.name.to_lowercase()),
        _ => false,
    }
}

fn gpu_name() -> Option<String> {
    if let Some(a) = crate::winsens::main_adapter() {
        if !a.name.is_empty() {
            return Some(short_name(&a.name));
        }
    }
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
    let mut found: Vec<String> = Vec::new();
    for i in 0..16 {
        let mut dd: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut dd, 0) } == 0 {
            break;
        }
        let end = dd.DeviceString.iter().position(|&c| c == 0).unwrap_or(dd.DeviceString.len());
        let name = String::from_utf16_lossy(&dd.DeviceString[..end]);
        if !name.is_empty() && !found.contains(&name) {
            found.push(name);
        }
    }
    // a separate card first (the processor's own graphics may be listed too)
    found.sort_by_key(|n| {
        let l = n.to_lowercase();
        !discrete_name(&l)
    });
    found.into_iter().find(|n| !n.to_lowercase().contains("basic")).map(|n| short_name(&n))
}

fn cpu_name() -> Option<String> {
    cpu_brand().map(|b| short_name(&b)).filter(|n| !n.is_empty())
}

/// The processor's full name as Windows keeps it ("AMD Ryzen 7 9800X3D
/// 8-Core Processor"): some games' settings files name it too.
pub fn cpu_brand() -> Option<String> {
    if crate::testenv("FLFPS_DEMO").is_ok() {
        return Some("AMD Ryzen 7 9800X3D 8-Core Processor".into());
    }
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let mut buf = [0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    let ok = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE,
                     wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0").as_ptr(),
                     wide("ProcessorNameString").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(),
                     buf.as_mut_ptr() as *mut c_void, &mut size)
    };
    if ok != 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let b = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    (!b.is_empty()).then_some(b)
}

/// (GPU name, CPU name), worked out once
pub fn names() -> &'static (String, String) {
    // testing only: the demo PC's names (see FLFPS_DEMO)
    if crate::testenv("FLFPS_DEMO").is_ok() {
        static D: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
        return D.get_or_init(|| ("RTX 5080".into(), "Ryzen 7 9800X3D".into()));
    }
    // looked up once, and again when the readings move to another graphics
    // card (a laptop game on its other GPU); the old pair is kept, it's tiny
    static N: std::sync::Mutex<Option<(String, &'static (String, String))>> = std::sync::Mutex::new(None);
    let card = crate::winsens::main_adapter().map(|a| a.name).unwrap_or_default();
    let mut g = N.lock().unwrap();
    if let Some((c, v)) = g.as_ref() {
        if *c == card {
            return v;
        }
    }
    let gn = gpu_name().filter(|n| !n.is_empty()).unwrap_or("GPU".into());
    let cn = cpu_name().unwrap_or("CPU".into());
    crate::log(&format!("names: GPU {gn}, CPU {cn}"));
    let v: &'static (String, String) = Box::leak(Box::new((gn, cn)));
    *g = Some((card, v));
    v
}


fn full_gpu_name() -> Option<String> {
    if let Some(a) = crate::winsens::main_adapter() {
        if !a.name.is_empty() {
            return Some(a.name.clone());
        }
    }
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
    let mut found: Vec<String> = Vec::new();
    for i in 0..16 {
        let mut dd: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut dd, 0) } == 0 {
            break;
        }
        let end = dd.DeviceString.iter().position(|&c| c == 0).unwrap_or(dd.DeviceString.len());
        let name = String::from_utf16_lossy(&dd.DeviceString[..end]);
        if !name.is_empty() && !found.contains(&name) {
            found.push(name);
        }
    }
    found.sort_by_key(|n| {
        let l = n.to_lowercase();
        !discrete_name(&l)
    });
    found.into_iter().find(|n| !n.to_lowercase().contains("basic"))
}

/// "AMD Ryzen 7 9800X3D 8-Core Processor" -> "AMD Ryzen 7 9800X3D"
fn cpu_full_name() -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let mut buf = [0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    let ok = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0").as_ptr(),
                     wide("ProcessorNameString").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(),
                     buf.as_mut_ptr() as *mut c_void, &mut size)
    };
    if ok != 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let mut t = String::from_utf16_lossy(&buf[..end]).replace("(R)", "").replace("(TM)", "");
    if let Some(i) = t.find(" @ ") {
        t.truncate(i);
    }
    let words: Vec<&str> = t.split_whitespace()
        .filter(|w| !w.ends_with("-Core") && !w.ends_with("-core") && *w != "Processor" && *w != "CPU")
        .collect();
    Some(words.join(" "))
}

/// (cores, threads)
fn cpu_counts() -> (u32, u32) {
    use windows_sys::Win32::System::SystemInformation::{GetLogicalProcessorInformation, SYSTEM_LOGICAL_PROCESSOR_INFORMATION};
    unsafe {
        let mut len = 0u32;
        GetLogicalProcessorInformation(std::ptr::null_mut(), &mut len);
        let n = len as usize / std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
        if n == 0 {
            return (0, 0);
        }
        let mut v: Vec<SYSTEM_LOGICAL_PROCESSOR_INFORMATION> = vec![std::mem::zeroed(); n];
        if GetLogicalProcessorInformation(v.as_mut_ptr(), &mut len) == 0 {
            return (0, 0);
        }
        let (mut cores, mut threads) = (0u32, 0u32);
        for e in &v {
            if e.Relationship == 0 {
                cores += 1;
                threads += e.ProcessorMask.count_ones();
            }
        }
        (cores, threads)
    }
}


// ---- the whole PC's power at the wall (an estimate, as in FrameLens) --------------
// Nothing in a PC measures its total draw, so it is worked out: the graphics
// card's measured power + the CPU's package power (plus what the board's power
// stages lose feeding it) + the rest of the PC, then the PSU's own loss.
// Calibrated on this PC (Ryzen 7 9800X3D, RTX 5080, ASUS TUF Gaming 850 W Gold,
// UK 230 V): 113.8 W at idle, about 439 W in Gears of War: E-Day.
const PSU_W: f64 = 850.0;
const CPU_VRM_LOSS: f64 = 1.10;
const PSU_GOLD_230: [(f64, f64); 6] = [(0.0, 0.70), (0.05, 0.83), (0.10, 0.885), (0.20, 0.91), (0.50, 0.92), (1.0, 0.89)];
const SYS_REST: [(f64, f64); 2] = [(57.6, 39.0), (332.0, 47.3)];

fn psu_eff(dc: f64) -> f64 {
    let x = (dc / PSU_W).max(0.0);
    for w in PSU_GOLD_230.windows(2) {
        let ((x0, e0), (x1, e1)) = (w[0], w[1]);
        if x <= x1 {
            return e0 + (e1 - e0) * (x - x0) / (x1 - x0);
        }
    }
    PSU_GOLD_230[5].1
}

/// What the CPU and GPU draw with the PC idle (on the desktop, both near
/// unused), learned as it runs: DC watts, CPU with its regulator loss.
static IDLE_CG: std::sync::Mutex<f64> = std::sync::Mutex::new(0.0);

fn learn_idle(r: &Readings) {
    let (Some(g), Some(c)) = (r.gpu_power, r.cpu_power) else { return };
    let quiet = r.gpu_util.map_or(false, |u| u < 8.0) && r.cpu_util.map_or(false, |u| u < 12.0);
    if !quiet || crate::frames::current(0.0).0.is_some() {
        return;
    }
    let x = g + c * CPU_VRM_LOSS;
    let mut m = IDLE_CG.lock().unwrap();
    // follows the lowest quickly and drifts up slowly, so one quiet moment
    // doesn't stick for good
    *m = if *m <= 0.0 || x < *m { x } else { *m + (x - *m) * 0.01 };
}

/// CPU and GPU draw now, if the PC is idle enough to count (for when the user
/// types their idle watts): DC watts, or None in a game or under load.
pub fn idle_cg_now() -> Option<f64> {
    let r = crate::readings().lock().unwrap().clone();
    let (g, c) = (r.gpu_power?, r.cpu_power?);
    let quiet = r.gpu_util.map_or(false, |u| u < 15.0) && r.cpu_util.map_or(false, |u| u < 20.0);
    (quiet && crate::frames::current(0.0).0.is_none()).then_some(g + c * CPU_VRM_LOSS)
}

pub fn system_power(gpu: Option<f64>, cpu: Option<f64>) -> Option<f64> {
    let (g, c) = (gpu?, cpu?);
    let ((x0, y0), (x1, y1)) = (SYS_REST[0], SYS_REST[1]);
    let k = ((y1 - y0) / (x1 - x0)).clamp(0.0, 0.15);
    let idle_w = crate::settings::get_normal().pc_idle_w as f64;
    if idle_w > 0.0 {
        // the user's own idle figure (at the wall): the rest of the PC (board,
        // RAM, fans, drives) is that, less the power supply's loss and what
        // the CPU and GPU drew at idle; the live CPU and GPU go on top
        let st = crate::settings::get_normal();
        let learned = *IDLE_CG.lock().unwrap();
        let base = if st.pc_idle_cg > 0.0 { st.pc_idle_cg } else if learned > 0.0 { learned } else { 35.0 };
        let mut dc_idle = idle_w * 0.85;
        for _ in 0..5 {
            dc_idle = idle_w * psu_eff(dc_idle);
        }
        let rest0 = (dc_idle - base).max(5.0);
        let live = g + c * CPU_VRM_LOSS;
        let dc = live + rest0 + k * (live - base).max(0.0);
        return Some(dc / psu_eff(dc));
    }
    let rest = (y0 + k * (g + c - x0)).max(5.0);
    let dc = g + c * CPU_VRM_LOSS + rest;
    Some(dc / psu_eff(dc))
}

/// Everything FrameLens can see about this PC's sensors, as text, so someone
/// with a different PC (an AMD or Intel card, say) can send it in when a
/// reading looks wrong. Names and values only: nothing personal.
pub fn sensor_list() -> String {
    let mut out = format!("FrameLens FPS {} sensor list\n\n", crate::VERSION);
    let hw = hardware().lock().unwrap().clone();
    out += &format!("CPU: {} ({} cores, {} threads)\nRAM: {:?} GB\n", hw.cpu_full, hw.cpu_cores, hw.cpu_threads, hw.ram_gb);
    out += &format!("GPU: {} | VRAM {:?} GB | driver {}\n\n", hw.gpu_full, hw.gpu_vram_gb, hw.driver);
    out += "GRAPHICS ADAPTERS (Windows)\n";
    out += &crate::winsens::describe();
    let fd = found().lock().unwrap().clone();
    out += &format!("\nSOURCES: GPU driver library {}, HWiNFO {}, GPU-Z {}, Afterburner {}\n",
                    if fd.nvml { "yes" } else { "no" }, if fd.hwinfo { "yes" } else { "no" },
                    if fd.gpuz { "yes" } else { "no" }, if fd.afterburner { "yes" } else { "no" });
    out += "\nWHERE EACH READING COMES FROM\n";
    for (k, s) in &fd.from {
        out += &format!("  {k}: {s}\n");
    }
    if crate::winsens::main_adapter().map_or(false, |a| a.make() == "AMD") {
        if let Some(a) = crate::amd::Adl::open() {
            out += &format!("\nAMD ADL NOW: {:?}\n", a.read());
        } else {
            out += "\nAMD ADL: not available\n";
        }
    }
    out += "\nHWiNFO READINGS (sensor | reading | value unit)\n";
    let mut any = false;
    for name in ["Global\\HWiNFO_SENS_SM2", "HWiNFO_SENS_SM2"] {
        let Some(s) = Shm::open(name) else { continue };
        if s.u32(0) != HWINFO_SIG {
            continue;
        }
        any = true;
        let (so, ss, sn) = (s.u32(20) as usize, s.u32(24) as usize, (s.u32(28) as usize).min(512));
        let (ro, rs, rn) = (s.u32(32) as usize, s.u32(36) as usize, (s.u32(40) as usize).min(8192));
        let sensors: Vec<String> = (0..sn).map(|i| s.text(so + i * ss + 8, 128)).collect();
        for i in 0..rn {
            let b = ro + i * rs;
            let sensor = sensors.get(s.u32(b + 4) as usize).cloned().unwrap_or_default();
            out += &format!("  {} | {} | {:.2} {}\n", sensor, s.text(b + 12, 128), s.f64(b + 284), s.text(b + 268, 16));
        }
        break;
    }
    if !any {
        out += "  HWiNFO isn't running (or Shared Memory Support is off)\n";
    }
    out
}


/// How many fans the overlay can show, one reading each.
pub const FAN_SLOTS: usize = 8;
const FAN_KEYS: [&str; FAN_SLOTS] = ["fan1", "fan2", "fan3", "fan4", "fan5", "fan6", "fan7", "fan8"];
/// Which tool the fans come from now ("" when none reports them).
static FAN_SRC: std::sync::Mutex<&'static str> = std::sync::Mutex::new("");

/// The fans that have spun this session (by name) and the names in each slot.
static FANS_SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static FAN_NAMES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The slots from HWiNFO's fans: a fan gets one once it has spun (an empty
/// header reads 0 RPM and never does), and keeps it if it stops later
/// (zero-RPM modes), so readings don't jump between slots.
fn fans_of(fans: &[(String, f64)]) -> [Option<f64>; FAN_SLOTS] {
    let mut seen = FANS_SEEN.lock().unwrap();
    // fans seen spinning before (FrameLens's own fans.txt), so a fan resting in
    // a zero-RPM mode when FrameLens starts still shows, at 0 RPM
    static LOADED: std::sync::Once = std::sync::Once::new();
    LOADED.call_once(|| {
        if let Some(t) = fans_file().and_then(|p| std::fs::read_to_string(p).ok()) {
            seen.extend(t.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('#')));
        }
    });
    let mut vals: Vec<(String, f64)> = fans.to_vec();
    // testing only: the demo PC's fans (see FLFPS_DEMO)
    if vals.is_empty() && crate::testenv("FLFPS_DEMO").is_ok() {
        vals = vec![("CPU Fan".into(), 1180.0), ("Pump".into(), 2650.0), ("Front Fan 1".into(), 910.0),
                    ("Front Fan 2".into(), 905.0), ("Rear Fan".into(), 870.0), ("GPU Fan".into(), 1420.0)];
        for (n, _) in &vals {
            if !seen.contains(n) {
                seen.push(n.clone());
            }
        }
    }
    let mut added = false;
    for (n, v) in &vals {
        if v.is_finite() && *v > 100.0 && *v < 10000.0 && !seen.contains(n) {
            seen.push(n.clone());
            added = true;
        }
    }
    if added {
        if let Some(p) = fans_file() {
            let _ = std::fs::write(p, format!("# fans seen spinning on this PC (names as HWiNFO, AIDA64 or LibreHardwareMonitor show them)\n{}\n", seen.join("\n")));
        }
    }
    let mut out = [None; FAN_SLOTS];
    let mut names = Vec::new();
    for (n, v) in vals.iter().filter(|(n, _)| seen.contains(n)).take(FAN_SLOTS) {
        out[names.len()] = Some(if v.is_finite() && *v >= 0.0 && *v < 10000.0 { *v } else { 0.0 });
        names.push(n.clone());
    }
    *FAN_NAMES.lock().unwrap() = names;
    out
}

/// Where FrameLens remembers the fans it has seen spin (its own folder).
fn fans_file() -> Option<std::path::PathBuf> {
    std::env::var("APPDATA").ok().map(|a| std::path::PathBuf::from(a).join("FrameLens FPS").join("fans.txt"))
}

/// The name of the fan in a slot, as its tool shows it ("CPU", "System 2"), if one is there.
pub fn fan_name(slot: usize) -> Option<String> {
    FAN_NAMES.lock().unwrap().get(slot).cloned()
}
