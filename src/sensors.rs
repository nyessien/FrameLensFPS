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
    pub pin_w: Option<f64>,      // 16-pin connector power, W
    pub pin_v: Option<f64>,      // 16-pin connector voltage, V
    pub cpu_max: Option<f64>,    // the busiest single core, percent
    pub cpu_clk: Option<f64>,    // MHz, the fastest core right now
    pub cpu_clk_avg: Option<f64>, // MHz, the cores' average (while awake)
    pub sys_pwr: Option<f64>,    // the whole PC at the wall, W (estimated)
    pub pump: Option<f64>,       // RPM
    pub rad_fans: Option<f64>,   // RPM
    pub case_fans: Option<f64>,  // RPM, average
    pub free_gb: Option<f64>,    // free space on the system drive
    pub disk_gb: Option<f64>,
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

struct Shm {
    h: HANDLE,
    base: *const u8,
    size: usize,
}

impl Shm {
    fn open(name: &str) -> Option<Shm> {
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
    fn u32(&self, off: usize) -> u32 {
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
    fn text(&self, off: usize, max: usize) -> String {
        if !self.ok(off, max) {
            return String::new();
        }
        let b = unsafe { std::slice::from_raw_parts(self.base.add(off), max) };
        let end = b.iter().position(|&c| c == 0).unwrap_or(max);
        String::from_utf8_lossy(&b[..end]).trim().to_string()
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

/// Where each temperature sits in a shared memory block (found by its label).
#[derive(Default)]
struct Offs {
    pin_v: Option<usize>,
    pin_w: Option<usize>,
    cpu_clk: Vec<usize>,          // each core's clock
    cpu_clk_avg: Option<usize>,   // "Core Clocks (avg)"
    pump: Option<usize>,
    rad: Option<usize>,
    case: Vec<usize>,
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
    // the NVIDIA card's sensor (an integrated Radeon may be listed first)
    let gpu = sensors
        .iter()
        .filter(|n| n.to_uppercase().starts_with("GPU ["))
        .max_by_key(|n| {
            let l = n.to_lowercase();
            (l.contains("nvidia") || l.contains("geforce") || l.contains("rtx")) as u8
        })
        .cloned()
        .unwrap_or_default();
    let mut o = Offs::default();
    let (mut cpu_rank, mut hot_rank, mut mem_rank, mut pwr_rank) = (99usize, 99usize, 99usize, 99usize);
    for i in 0..rn {
        let b = ro + i * rs;
        let kind = s.u32(b);
        {
            let sensor = sensors.get(s.u32(b + 4) as usize).cloned().unwrap_or_default();
            let ls = sensor.to_lowercase();
            let label = s.text(b + 12, 128).to_lowercase();
            let is_gpu = ls.contains("nvidia") || ls.contains("geforce") || ls.contains("rtx") || ls.starts_with("gpu [");
            let pin = label.contains("16-pin") || label.contains("16 pin") || label.contains("12vhpwr") || label.contains("12v-2x6");
            // 16-pin (12V-2x6) connector of the NVIDIA card: voltage and power
            if is_gpu && pin && kind == 2 && o.pin_v.is_none() {
                o.pin_v = Some(b + 284);
            }
            if is_gpu && pin && kind == 5 && o.pin_w.is_none() {
                o.pin_w = Some(b + 284);
            }
            // the NVIDIA card's own readings
            if !gpu.is_empty() && sensor == gpu {
                let v = b + 284;
                match (kind, label.as_str()) {
                    (1, "gpu temperature") => { o.gpu_t.get_or_insert(v); }
                    (7, "gpu core load") => { o.gpu_load.get_or_insert(v); }
                    (_, "gpu memory allocated") => o.vram_mb = Some(v),
                    (_, "gpu d3d memory dedicated") => { o.vram_mb.get_or_insert(v); }
                    (5, "gpu power") => { o.gpu_pwr.get_or_insert(v); }
                    (6, "gpu clock") => { o.gpu_clk.get_or_insert(v); }
                    (6, "gpu memory clock") => { o.mem_clk.get_or_insert(v); }
                    (7 | 8, l) if l.starts_with("gpu fan") => { o.gpu_fan.get_or_insert(v); }
                    _ => {}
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
            // fans on the motherboard: the AIO pump, the radiator fans, the case fans
            if kind == 3 && !is_gpu {
                if label.contains("pump") || label.contains("aio") || label.contains("opt") {
                    o.pump.get_or_insert(b + 284);
                } else if label == "cpu" || label.starts_with("cpu fan") || label.starts_with("cpu_fan") {
                    o.rad.get_or_insert(b + 284);
                } else if label.starts_with("sys") || label.starts_with("system") || label.starts_with("chassis")
                    || label.starts_with("case") || label.starts_with("cha") {
                    o.case.push(b + 284);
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

// ---- the sampler -----------------------------------------------------------------

pub struct Sampler {
    nvml: Option<Nvml>,
    nvml_tried: Option<Instant>,
    hw: Option<(Shm, Offs)>,
    ab: Option<(Shm, Offs)>,
    gz: Option<(Shm, GpuZ)>,
    drive: Option<Drive>,
    drive_tried: bool,
    cores_prev: Vec<(i64, i64)>, // per core (idle, total)
    disk: Option<(f64, f64)>,
    disk_t: Option<Instant>,
    logged: Option<String>,
    scanned: Option<Instant>,
    cpu_prev: Option<(u64, u64)>, // (idle, total)
}

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

impl Sampler {
    /// The busiest single core since the last reading, from Windows' own
    /// per-processor times (NtQuerySystemInformation, class 8).
    fn busiest_core(&mut self) -> Option<f64> {
        type Query = unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32;
        static Q: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
        let q = (*Q.get_or_init(|| unsafe {
            let lib = LoadLibraryW(wide("ntdll.dll").as_ptr());
            GetProcAddress(lib, b"NtQuerySystemInformation\0".as_ptr()).map(|p| p as usize)
        }))?;
        let q: Query = unsafe { std::mem::transmute(q) };
        let mut buf = vec![0u8; 48 * 256];
        let mut got = 0u32;
        if unsafe { q(8, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut got) } != 0 {
            return None;
        }
        let n = got as usize / 48;
        let rd = |o: usize| i64::from_le_bytes(buf[o..o + 8].try_into().unwrap());
        let now: Vec<(i64, i64)> = (0..n).map(|i| (rd(i * 48), rd(i * 48 + 8) + rd(i * 48 + 16))).collect();
        let mut best: Option<f64> = None;
        if self.cores_prev.len() == now.len() {
            for (a, b) in self.cores_prev.iter().zip(&now) {
                let (di, dt) = (b.0 - a.0, b.1 - a.1);
                if dt > 0 {
                    let u = (100.0 * (1.0 - di as f64 / dt as f64)).clamp(0.0, 100.0);
                    best = Some(best.map_or(u, |x: f64| x.max(u)));
                }
            }
        }
        self.cores_prev = now;
        best
    }

    pub fn new() -> Sampler {
        Sampler { nvml: None, nvml_tried: None, hw: None, ab: None, gz: None, drive: None, drive_tried: false, cores_prev: Vec::new(), disk: None, disk_t: None, logged: None, scanned: None, cpu_prev: None }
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
        if let Some(n) = &self.nvml {
            n.read(&mut rn);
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
            let found = format!("sources: NVML {}, HWiNFO {}, GPU-Z {}",
                                if self.nvml.is_some() { "yes" } else { "no" },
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
            rh.cpu_temp = o.cpu.and_then(|v| temp(s.f64(v)));
            rh.gpu_hot = o.hot.and_then(|v| temp(s.f64(v)));
            rh.gpu_mem_t = o.mem.and_then(|v| temp(s.f64(v)));
            rh.gpu_temp = o.gpu_t.and_then(|v| temp(s.f64(v)));
            rh.cpu_power = rd(o.cpu_pwr).filter(|v| *v < 1000.0);
            rh.gpu_util = o.gpu_load.map(|v| s.f64(v)).filter(|v| (0.0..=100.0).contains(v));
            rh.vram_used = o.vram_mb.map(|v| s.f64(v) / 1024.0).filter(|v| v.is_finite() && *v >= 0.0 && *v < 256.0);
            rh.gpu_power = rd(o.gpu_pwr).filter(|v| *v < 2000.0);
            rh.gpu_clk = rd(o.gpu_clk).filter(|v| *v < 10000.0);
            rh.mem_clk = rd(o.mem_clk).filter(|v| *v < 40000.0);
            rh.gpu_fan = o.gpu_fan.map(|v| s.f64(v)).filter(|v| (0.0..=100.0).contains(v));
            rh.pin_v = rd(o.pin_v).filter(|v| *v > 5.0 && *v < 15.0);
            rh.pin_w = rd(o.pin_w).filter(|v| *v < 1000.0);
            let cores: Vec<f64> = o.cpu_clk.iter().map(|v| s.f64(*v)).filter(|v| v.is_finite() && *v > 100.0 && *v < 8000.0).collect();
            rh.cpu_clk = cores.iter().cloned().fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
            rh.cpu_clk_avg = rd(o.cpu_clk_avg).filter(|v| *v > 100.0 && *v < 8000.0)
                .or_else(|| (!cores.is_empty()).then(|| cores.iter().sum::<f64>() / cores.len() as f64));
            rh.pump = rd(o.pump).filter(|v| *v < 10000.0).or_else(|| o.pump.map(|_| 0.0));
            rh.rad_fans = rd(o.rad).filter(|v| *v < 10000.0);
            let cases: Vec<f64> = o.case.iter().map(|v| s.f64(*v)).filter(|v| v.is_finite() && *v > 100.0 && *v < 10000.0).collect();
            rh.case_fans = (!cases.is_empty()).then(|| cases.iter().sum::<f64>() / cases.len() as f64);
        }
        let mut rg = Readings::default();
        if let Some((s, g)) = &self.gz {
            let t = |o: Option<usize>| o.and_then(|v| temp(s.f64(v)));
            rg.cpu_temp = t(g.cpu);
            rg.gpu_hot = t(g.hot);
            rg.gpu_mem_t = t(g.mem);
            rg.gpu_temp = t(g.gpu_t);
            rg.gpu_util = g.load.map(|v| s.f64(v)).filter(|v| (0.0..=100.0).contains(v));
            rg.vram_used = g.vram_mb.map(|v| s.f64(v) / 1024.0).filter(|v| v.is_finite() && *v >= 0.0);
        }
        let mut ra = Readings::default();
        if let Some((s, o)) = &self.ab {
            ra.cpu_temp = o.cpu.and_then(|v| temp(s.f32(v)));
            ra.gpu_hot = o.hot.and_then(|v| temp(s.f32(v)));
            ra.gpu_mem_t = o.mem.and_then(|v| temp(s.f32(v)));
            ra.cpu_power = o.cpu_pwr.map(|v| s.f32(v)).filter(|v| v.is_finite() && *v > 0.0 && *v < 1000.0);
        }
        let order = crate::settings::get().src_order;
        let mut srcs: Vec<(&Readings, &'static str)> = Vec::new();
        for o in &order {
            match o.as_str() {
                "hwinfo" => srcs.push((&rh, "HWiNFO64")),
                "nvidia" => srcs.push((&rn, "NVIDIA driver")),
                "gpuz" => srcs.push((&rg, "GPU-Z")),
                "afterburner" => srcs.push((&ra, "Afterburner")),
                _ => {}
            }
        }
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
        take!("", pin_w);
        take!("pin16v", pin_v);
        take!("cpu_clk", cpu_clk);
        take!("", cpu_clk_avg);
        take!("pump", pump);
        take!("rad_fans", rad_fans);
        take!("case_fans", case_fans);
        r.vram_total = rn.vram_total;
        if !self.drive_tried {
            self.drive_tried = true;
            self.drive = Drive::open();
            crate::log(&format!("system drive: {}", if self.drive.is_some() { "found" } else { "not readable" }));
            // what this PC is, once
            let mut hw = hardware().lock().unwrap();
            if let Some(n) = &self.nvml {
                n.describe(&mut hw);
            }
            if hw.gpu_full.is_empty() {
                hw.gpu_full = full_gpu_name().unwrap_or("GPU".into());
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
                hw.refresh_hz = GetDeviceCaps(dc, VREFRESH as i32).max(0) as u32;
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
            *fd = Found { nvml: self.nvml.is_some(), hwinfo: self.hw.is_some(), gpuz: self.gz.is_some(),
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
        // free space on the system drive, every 10 s
        if self.disk_t.map_or(true, |t| t.elapsed() > Duration::from_secs(10)) {
            self.disk_t = Some(Instant::now());
            let sys = std::env::var("SystemDrive").unwrap_or("C:".into());
            let (mut free, mut total, mut tfree) = (0u64, 0u64, 0u64);
            let ok = unsafe {
                windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                    wide(&format!("{sys}\\")).as_ptr(), &mut free, &mut total, &mut tfree)
            };
            self.disk = (ok != 0 && total > 0).then(|| (free as f64 / 1e9, total as f64 / 1e9));
        }
        if let Some((f, t)) = self.disk {
            r.free_gb = Some(f);
            r.disk_gb = Some(t);
        }
        r.sys_pwr = system_power(r.gpu_power, r.cpu_power);
        if r.sys_pwr.is_some() {
            from.push(("sys_pwr", "estimate"));
        }
        for k in ["cpu_max", "ssd_free", "clock"] {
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
    let mut t = s.replace("(R)", "").replace("(TM)", "").replace("(tm)", "");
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

fn gpu_name() -> Option<String> {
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
    // the NVIDIA card first (an integrated Radeon may be listed too)
    found.sort_by_key(|n| {
        let l = n.to_lowercase();
        !(l.contains("nvidia") || l.contains("geforce") || l.contains("rtx"))
    });
    found.into_iter().find(|n| !n.to_lowercase().contains("basic")).map(|n| short_name(&n))
}

fn cpu_name() -> Option<String> {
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
    let n = short_name(&String::from_utf16_lossy(&buf[..end]));
    (!n.is_empty()).then_some(n)
}

/// (GPU name, CPU name), worked out once
pub fn names() -> &'static (String, String) {
    static N: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
    N.get_or_init(|| {
        let g = gpu_name().filter(|n| !n.is_empty()).unwrap_or("GPU".into());
        let c = cpu_name().unwrap_or("CPU".into());
        crate::log(&format!("names: GPU {g}, CPU {c}"));
        (g, c)
    })
}


fn full_gpu_name() -> Option<String> {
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
        !(l.contains("nvidia") || l.contains("geforce") || l.contains("rtx"))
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

pub fn system_power(gpu: Option<f64>, cpu: Option<f64>) -> Option<f64> {
    let (g, c) = (gpu?, cpu?);
    let ((x0, y0), (x1, y1)) = (SYS_REST[0], SYS_REST[1]);
    let k = ((y1 - y0) / (x1 - x0)).clamp(0.0, 0.15);
    let rest = (y0 + k * (g + c - x0)).max(5.0);
    let dc = g + c * CPU_VRM_LOSS + rest;
    Some(dc / psu_eff(dc))
}
