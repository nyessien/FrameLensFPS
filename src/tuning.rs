//! Overclocks, undervolts and RAM tuning: what FrameLens can tell, read only.
//!
//! Nothing here touches the game or changes the hardware. It reads:
//! - the graphics driver's clock offsets and power limits (NVML, read only)
//! - the CPU's core clocks and voltage from HWiNFO64, against the chip's rated
//!   boost from AMD's and Intel's own spec pages (the table below)
//! - the memory modules' rated and running speeds from the PC's firmware
//!   tables (SMBIOS, the same list Windows shows)
//! Figures typed in App settings, Hardware ("yours") always win over read ones.

use std::sync::Mutex;

/// A CPU's stock figures, from AMD's and Intel's spec pages.
pub struct Chip {
    pub name: &'static str,
    pub boost: u32,   // rated max boost / max turbo, MHz
    pub base: u32,    // base clock (P-core base for Intel), MHz; 0 unknown
    pub tdp: u16,     // AMD default TDP / Intel base power, W; 0 unknown
    pub tdp_hi: u16,  // laptops: the top of the range the laptop maker can set
    pub turbo: u16,   // Intel maximum turbo power, W; 0 unknown (AMD lists none)
    pub laptop: bool,
}

pub const CHIPS: &[Chip] = &[
    Chip { name: "Ryzen 9 9950X3D2", boost: 5600, base: 4300, tdp: 200, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 9 9950X3D", boost: 5700, base: 4300, tdp: 170, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 9 9950X", boost: 5700, base: 4300, tdp: 170, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 9 9900X3D", boost: 5500, base: 4400, tdp: 120, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 9 9900X", boost: 5600, base: 4400, tdp: 120, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 7 9850X3D", boost: 5600, base: 4700, tdp: 120, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 7 9800X3D", boost: 5200, base: 4700, tdp: 120, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 7 9700X", boost: 5500, base: 3800, tdp: 65, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 5 9600X", boost: 5400, base: 3900, tdp: 65, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 5 9600", boost: 5200, base: 3800, tdp: 65, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 9 7950X3D", boost: 5700, base: 4200, tdp: 120, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 9 7950X", boost: 5700, base: 4500, tdp: 170, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 9 7900X3D", boost: 5600, base: 4400, tdp: 120, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 9 7900X", boost: 5600, base: 4700, tdp: 170, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 9 7900", boost: 5400, base: 3700, tdp: 65, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 7 7800X3D", boost: 5000, base: 4200, tdp: 120, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 7 7700X", boost: 5400, base: 4500, tdp: 105, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 7 7700", boost: 5300, base: 3800, tdp: 65, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 5 7600X3D", boost: 4700, base: 4100, tdp: 65, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 5 7600X", boost: 5300, base: 4700, tdp: 105, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 5 7600", boost: 5100, base: 3800, tdp: 65, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 9 5950X", boost: 4900, base: 3400, tdp: 105, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 9 5900XT", boost: 4800, base: 3300, tdp: 105, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 9 5900X", boost: 4800, base: 3700, tdp: 105, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 7 5800X3D", boost: 4500, base: 3400, tdp: 105, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 7 5800X", boost: 4700, base: 3800, tdp: 105, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 7 5700X3D", boost: 4100, base: 3000, tdp: 105, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 7 5700X", boost: 4600, base: 3400, tdp: 65, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 7 5700", boost: 4600, base: 3700, tdp: 65, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 5 5600X3D", boost: 4400, base: 3300, tdp: 105, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 5 5600XT", boost: 4700, base: 3700, tdp: 65, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 5 5600X", boost: 4600, base: 3700, tdp: 65, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Ryzen 5 5600", boost: 4400, base: 3500, tdp: 65, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Core Ultra 9 285K", boost: 5700, base: 3700, tdp: 125, tdp_hi: 0, turbo: 250, laptop: false },
    Chip { name: "Core Ultra 9 285", boost: 5600, base: 0, tdp: 0, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Core Ultra 7 265K", boost: 5500, base: 3900, tdp: 125, tdp_hi: 0, turbo: 250, laptop: false },
    Chip { name: "Core Ultra 7 265", boost: 5300, base: 0, tdp: 0, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Core Ultra 5 245K", boost: 5200, base: 4200, tdp: 125, tdp_hi: 0, turbo: 159, laptop: false },
    Chip { name: "Core i9-14900KS", boost: 6200, base: 3200, tdp: 150, tdp_hi: 0, turbo: 253, laptop: false },
    Chip { name: "Core i9-14900K", boost: 6000, base: 3200, tdp: 125, tdp_hi: 0, turbo: 253, laptop: false },
    Chip { name: "Core i9-14900", boost: 5800, base: 2000, tdp: 65, tdp_hi: 0, turbo: 219, laptop: false },
    Chip { name: "Core i7-14700K", boost: 5600, base: 3400, tdp: 125, tdp_hi: 0, turbo: 253, laptop: false },
    Chip { name: "Core i5-14600K", boost: 5300, base: 3500, tdp: 125, tdp_hi: 0, turbo: 181, laptop: false },
    Chip { name: "Core i9-13900KS", boost: 6000, base: 3200, tdp: 150, tdp_hi: 0, turbo: 253, laptop: false },
    Chip { name: "Core i9-13900K", boost: 5800, base: 3000, tdp: 125, tdp_hi: 0, turbo: 253, laptop: false },
    Chip { name: "Core i9-13900", boost: 5600, base: 2000, tdp: 65, tdp_hi: 0, turbo: 219, laptop: false },
    Chip { name: "Core i7-13700K", boost: 5400, base: 3400, tdp: 125, tdp_hi: 0, turbo: 253, laptop: false },
    Chip { name: "Core i5-13600K", boost: 5100, base: 3500, tdp: 0, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Core i9-12900K", boost: 5200, base: 3200, tdp: 125, tdp_hi: 0, turbo: 241, laptop: false },
    Chip { name: "Core i9-12900", boost: 5100, base: 2400, tdp: 65, tdp_hi: 0, turbo: 202, laptop: false },
    Chip { name: "Core i7-12700K", boost: 5000, base: 3600, tdp: 0, tdp_hi: 0, turbo: 0, laptop: false },
    Chip { name: "Core i5-12600K", boost: 4900, base: 3700, tdp: 125, tdp_hi: 0, turbo: 150, laptop: false },
    Chip { name: "Core i5-12400F", boost: 4400, base: 2500, tdp: 65, tdp_hi: 0, turbo: 117, laptop: false },
    Chip { name: "Ryzen 9 9955HX3D", boost: 5400, base: 2500, tdp: 55, tdp_hi: 75, turbo: 0, laptop: true },
    Chip { name: "Ryzen 9 9955HX", boost: 5400, base: 2500, tdp: 55, tdp_hi: 75, turbo: 0, laptop: true },
    Chip { name: "Ryzen 9 7945HX3D", boost: 5400, base: 2300, tdp: 55, tdp_hi: 75, turbo: 0, laptop: true },
    Chip { name: "Ryzen 9 7945HX", boost: 5400, base: 2500, tdp: 55, tdp_hi: 75, turbo: 0, laptop: true },
    Chip { name: "Ryzen 9 7940HS", boost: 5200, base: 4000, tdp: 35, tdp_hi: 54, turbo: 0, laptop: true },
    Chip { name: "Ryzen 7 7840HS", boost: 5100, base: 3800, tdp: 35, tdp_hi: 54, turbo: 0, laptop: true },
    Chip { name: "Ryzen 7 8845HS", boost: 5100, base: 3800, tdp: 35, tdp_hi: 54, turbo: 0, laptop: true },
    Chip { name: "Ryzen AI 9 HX 370", boost: 5100, base: 2000, tdp: 15, tdp_hi: 54, turbo: 0, laptop: true },
    Chip { name: "Ryzen AI 7 350", boost: 5000, base: 2000, tdp: 15, tdp_hi: 54, turbo: 0, laptop: true },
    Chip { name: "Core Ultra 9 275HX", boost: 5400, base: 0, tdp: 55, tdp_hi: 0, turbo: 160, laptop: true },
    Chip { name: "Core Ultra 7 255HX", boost: 5200, base: 2400, tdp: 55, tdp_hi: 0, turbo: 160, laptop: true },
    Chip { name: "Core Ultra 7 265HX", boost: 5300, base: 0, tdp: 55, tdp_hi: 0, turbo: 0, laptop: true },
    Chip { name: "Core Ultra 7 255H", boost: 5100, base: 0, tdp: 0, tdp_hi: 0, turbo: 0, laptop: true },
    Chip { name: "Core Ultra 9 288V", boost: 5100, base: 0, tdp: 0, tdp_hi: 0, turbo: 0, laptop: true },
    Chip { name: "Core Ultra 7 258V", boost: 4800, base: 0, tdp: 0, tdp_hi: 0, turbo: 0, laptop: true },
    Chip { name: "Core Ultra 9 185H", boost: 5100, base: 0, tdp: 45, tdp_hi: 0, turbo: 115, laptop: true },
    Chip { name: "Core i9-14900HX", boost: 5800, base: 0, tdp: 55, tdp_hi: 0, turbo: 0, laptop: true },
    Chip { name: "Core i7-14700HX", boost: 5500, base: 0, tdp: 55, tdp_hi: 0, turbo: 0, laptop: true },
    Chip { name: "Core i7-14650HX", boost: 5200, base: 0, tdp: 0, tdp_hi: 0, turbo: 0, laptop: true },
    Chip { name: "Core i9-13980HX", boost: 5600, base: 2200, tdp: 55, tdp_hi: 0, turbo: 157, laptop: true },
    Chip { name: "Core i7-13850HX", boost: 5300, base: 0, tdp: 0, tdp_hi: 0, turbo: 0, laptop: true },
    Chip { name: "Core i7-13700HX", boost: 5000, base: 0, tdp: 0, tdp_hi: 0, turbo: 0, laptop: true },
];

fn tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .replace("(tm)", " ").replace("(r)", " ")
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect()
}

/// This PC's chip in the table, from Windows' name for it ("AMD Ryzen 7
/// 9800X3D 8-Core Processor", "13th Gen Intel(R) Core(TM) i9-13900KF").
/// The KF and F models have the same clocks as the K.
pub fn chip_of(cpu: &str) -> Option<&'static Chip> {
    let have = tokens(cpu);
    if have.is_empty() {
        return None;
    }
    let amd = have.iter().any(|t| t == "ryzen");
    let has = |t: &str| have.iter().any(|h| h == t || (h.len() > t.len() && h.ends_with('f') && h[..h.len() - 1] == *t));
    CHIPS.iter()
        .filter(|c| c.name.starts_with("Ryzen") == amd)
        .filter(|c| tokens(c.name).iter().filter(|t| *t != "ryzen" && *t != "core").all(|t| has(t)))
        .max_by_key(|c| tokens(c.name).len())
}

/// A graphics card's rated boost clock, from NVIDIA's and AMD's spec pages
/// (their own reference cards). Reference only: NVIDIA cards run above it at
/// stock, and makers' cards often ship faster.
pub struct Gpu {
    pub name: &'static str,
    pub boost: u32,  // MHz (laptops: the top of the range)
    pub low: u32,    // laptops: the bottom of the range, MHz; 0 for desktop cards
    pub laptop: bool,
    pub amd: bool,
}

pub const GPUS: &[Gpu] = &[
    Gpu { name: "RTX 5090", boost: 2410, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 5080", boost: 2620, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 5070 Ti", boost: 2450, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 5070", boost: 2510, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 5060 Ti", boost: 2570, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 5060", boost: 2500, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 5050", boost: 2570, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 4090", boost: 2520, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 4080 SUPER", boost: 2550, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 4080", boost: 2510, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 4070 Ti SUPER", boost: 2610, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 4070 Ti", boost: 2610, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 4070 SUPER", boost: 2480, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 4070", boost: 2480, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 4060 Ti", boost: 2540, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 4060", boost: 2460, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 5090 Laptop", boost: 2160, low: 1597, laptop: true, amd: false },
    Gpu { name: "RTX 5080 Laptop", boost: 2287, low: 1500, laptop: true, amd: false },
    Gpu { name: "RTX 5070 Ti Laptop", boost: 2220, low: 1447, laptop: true, amd: false },
    Gpu { name: "RTX 5070 Laptop", boost: 2347, low: 1425, laptop: true, amd: false },
    Gpu { name: "RTX 5060 Laptop", boost: 2497, low: 1455, laptop: true, amd: false },
    Gpu { name: "RTX 5050 Laptop", boost: 2662, low: 1500, laptop: true, amd: false },
    Gpu { name: "RTX 4090 Laptop", boost: 2040, low: 1455, laptop: true, amd: false },
    Gpu { name: "RTX 4080 Laptop", boost: 2280, low: 1350, laptop: true, amd: false },
    Gpu { name: "RTX 4070 Laptop", boost: 2175, low: 1230, laptop: true, amd: false },
    Gpu { name: "RTX 4060 Laptop", boost: 2370, low: 1470, laptop: true, amd: false },
    Gpu { name: "RTX 4050 Laptop", boost: 2370, low: 1605, laptop: true, amd: false },
    Gpu { name: "RX 9070 XT", boost: 2970, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 9070", boost: 2520, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 9060 XT", boost: 3130, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 7900 XTX", boost: 2500, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 7900 XT", boost: 2400, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 7800 XT", boost: 2430, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 7600 XT", boost: 2755, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 7600", boost: 2655, low: 0, laptop: false, amd: true },
    Gpu { name: "RTX 3090 Ti", boost: 1860, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 3090", boost: 1700, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 3080 Ti", boost: 1670, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 3080", boost: 1710, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 3070 Ti", boost: 1770, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 3070", boost: 1730, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 3060 Ti", boost: 1670, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 3060", boost: 1780, low: 0, laptop: false, amd: false },
    Gpu { name: "RTX 3080 Ti Laptop", boost: 1590, low: 1125, laptop: true, amd: false },
    Gpu { name: "RTX 3080 Laptop", boost: 1710, low: 1245, laptop: true, amd: false },
    Gpu { name: "RTX 3070 Ti Laptop", boost: 1485, low: 1035, laptop: true, amd: false },
    Gpu { name: "RTX 3070 Laptop", boost: 1620, low: 1290, laptop: true, amd: false },
    Gpu { name: "RTX 3060 Laptop", boost: 1703, low: 1283, laptop: true, amd: false },
    Gpu { name: "RTX 3050 Ti Laptop", boost: 1695, low: 1035, laptop: true, amd: false },
    Gpu { name: "RTX 3050 Laptop", boost: 1740, low: 990, laptop: true, amd: false },
    Gpu { name: "RX 6950 XT", boost: 2310, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 6900 XT", boost: 2250, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 6800 XT", boost: 2250, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 6700 XT", boost: 2581, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 6700", boost: 2450, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 6600 XT", boost: 2589, low: 0, laptop: false, amd: true },
    Gpu { name: "RX 6600", boost: 2491, low: 0, laptop: false, amd: true },
];

/// This PC's graphics card in the table, from its name ("NVIDIA GeForce RTX
/// 5080", "NVIDIA GeForce RTX 4070 Laptop GPU", "AMD Radeon RX 7900 XTX").
pub fn gpu_of(name: &str) -> Option<&'static Gpu> {
    let have = tokens(name);
    let laptop = have.iter().any(|t| t == "laptop" || t == "mobile") || name.to_lowercase().contains("max-q");
    GPUS.iter()
        .filter(|g| g.laptop == laptop)
        .filter(|g| tokens(g.name).iter().filter(|t| *t != "laptop").all(|t| have.contains(t)))
        .max_by_key(|g| tokens(g.name).len())
}

// ---- the memory modules (SMBIOS type 17) ---------------------------------------

#[derive(Clone, Default, Debug)]
pub struct Ram {
    pub sticks: u32,
    pub gb_each: u32,
    pub ddr: u8,         // 4 or 5, 0 unknown
    pub speed: u32,      // the modules' own speed (without a profile on most PCs), MT/s
    pub running: u32,    // the speed set now, MT/s
    pub part: String,    // the first module's part number
    pub kit: u32,        // the rated (XMP / EXPO) speed in its part number, MT/s; 0 unknown
}

/// The rated speed in a module's part number: "F5-6000J3038F16G" 6000,
/// "CMK32GX5M2B6000C36" 6000, Kingston's "KF560C36BBE-16" 5600.
fn kit_speed(part: &str) -> u32 {
    let p = part.to_uppercase();
    let b = p.as_bytes();
    let mut best = 0;
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let j = (i..b.len()).find(|&k| !b[k].is_ascii_digit()).unwrap_or(b.len());
            let n: u32 = p[i..j].parse().unwrap_or(0);
            if j - i == 4 && (2133..=10000).contains(&n) {
                best = best.max(n);
            }
            // Kingston: KF / KVR then three digits, then C (the CAS latency)
            if j - i == 3 && i >= 2 && (&p[i - 2..i] == "KF" || (i >= 3 && &p[i - 3..i] == "KVR")) && b.get(j) == Some(&b'C') {
                best = best.max(n * 10);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    best
}

fn smbios() -> Ram {
    use windows_sys::Win32::System::SystemInformation::GetSystemFirmwareTable;
    let sig = u32::from_be_bytes(*b"RSMB");
    let n = unsafe { GetSystemFirmwareTable(sig, 0, std::ptr::null_mut(), 0) };
    if n < 8 || n > 4 * 1024 * 1024 {
        return Ram::default();
    }
    let mut buf = vec![0u8; n as usize];
    if unsafe { GetSystemFirmwareTable(sig, 0, buf.as_mut_ptr(), n) } != n {
        return Ram::default();
    }
    parse_smbios(&buf)
}

fn parse_smbios(buf: &[u8]) -> Ram {
    let mut ram = Ram::default();
    if buf.len() < 8 {
        return ram;
    }
    let len = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
    let t = &buf[8..(8 + len).min(buf.len())];
    let mut at = 0usize;
    while at + 4 <= t.len() {
        let (kind, flen) = (t[at], t[at + 1] as usize);
        if flen < 4 || at + flen > t.len() {
            break;
        }
        let f = &t[at..at + flen];
        // the strings after the formatted part, to a double zero
        let mut end = at + flen;
        let mut strings: Vec<String> = Vec::new();
        let mut s0 = end;
        while end + 1 < t.len() && !(t[end] == 0 && t[end + 1] == 0) {
            if t[end] == 0 {
                strings.push(String::from_utf8_lossy(&t[s0..end]).trim().to_string());
                s0 = end + 1;
            }
            end += 1;
        }
        if end > s0 {
            strings.push(String::from_utf8_lossy(&t[s0..end.min(t.len())]).trim().to_string());
        }
        let u16_at = |o: usize| if o + 2 <= f.len() { u16::from_le_bytes([f[o], f[o + 1]]) as u32 } else { 0 };
        let u32_at = |o: usize| if o + 4 <= f.len() { u32::from_le_bytes([f[o], f[o + 1], f[o + 2], f[o + 3]]) } else { 0 };
        let text = |o: usize| f.get(o).and_then(|&i| if i == 0 { None } else { strings.get(i as usize - 1).cloned() }).unwrap_or_default();
        if kind == 17 {
            let mut size = u16_at(0x0C);
            if size != 0 && size != 0xFFFF {
                // in MB, or KB with the top bit set; 0x7FFF: the extended size
                let mb = if size == 0x7FFF { u32_at(0x1C) } else if size & 0x8000 != 0 { size &= 0x7FFF; size / 1024 } else { size };
                ram.sticks += 1;
                ram.gb_each = (mb + 512) / 1024;
                ram.ddr = match f.get(0x12) { Some(0x1A) => 4, Some(0x22) | Some(0x23) => 5, _ => ram.ddr };
                let sp = match u16_at(0x15) { 0xFFFF => u32_at(0x54), v => v };
                let run = match u16_at(0x20) { 0xFFFF => u32_at(0x58), v => v };
                ram.speed = ram.speed.max(sp);
                ram.running = ram.running.max(run);
                if ram.part.is_empty() {
                    ram.part = text(0x1A);
                }
            }
        }
        if kind == 127 {
            break;
        }
        at = end + 2;
    }
    ram.kit = kit_speed(&ram.part);
    ram
}

pub fn ram() -> Ram {
    if crate::testenv("FLFPS_DEMO").is_ok() {
        return Ram { sticks: 2, gb_each: 16, ddr: 5, speed: 4800, running: 6200, part: "F5-6000J3038F16G".into(), kit: 6000 };
    }
    static R: std::sync::OnceLock<Ram> = std::sync::OnceLock::new();
    R.get_or_init(smbios).clone()
}

// ---- what's been seen while you play -------------------------------------------

struct Seen {
    cpu_prev: f64,
    cpu_peak: f64,            // the fastest core, held for two readings in a row
    cpu_v: (f64, f64),        // voltage while a core is flat out: sum, count
    cpu_pwr_peak: f64,
    gpu: Vec<(f64, f64, bool)>, // under load: clock, power, held back by heat or power
    gpu_v: Vec<f64>,          // the graphics chip's voltage under load, lately
    cpu_vc: Vec<(f64, f64)>,  // a core flat out: its clock and the voltage, lately
}

static SEEN: Mutex<Seen> = Mutex::new(Seen { cpu_prev: 0.0, cpu_peak: 0.0, cpu_v: (0.0, 0.0), cpu_pwr_peak: 0.0, gpu: Vec::new(), gpu_v: Vec::new(), cpu_vc: Vec::new() });

// ---- learning your stock figures while you play ------------------------------------

pub const LEARN_SECS: f64 = 300.0;

#[derive(Default)]
struct Learn {
    secs: f64,                 // counted so far
    last: Option<std::time::Instant>,
    game: String,
    gclk: Vec<f64>,
    gv: (f64, f64),
    gw: (f64, f64),
    cprev: f64,
    cpeak: f64,
    cv: (f64, f64),            // while a core is flat out
    cv_all: (f64, f64),        // while counting
    cw: (f64, f64),
    tim: String,
    wait: String,              // why it isn't counting now ("" while it counts)
}

static LEARN: Mutex<Option<Learn>> = Mutex::new(None);
// why LEARN MY STOCK didn't start (tuning that isn't stock)
static LEARN_NOTE: Mutex<String> = Mutex::new(String::new());

/// Tuning FrameLens can see that isn't stock, which would be learned as
/// stock: Afterburner's offsets or power limit, or the driver's offsets.
pub fn stock_blocker() -> Option<String> {
    if let Some(a) = afterburner() {
        let mut bits = Vec::new();
        if a.core != 0 { bits.push(format!("{:+} MHz core", a.core)); }
        if a.mem != 0 { bits.push(format!("{:+} MHz memory", a.mem)); }
        if let Some(p) = a.power.filter(|p| !(99..=101).contains(p)) { bits.push(format!("a {p}% power limit")); }
        if !bits.is_empty() {
            return Some(format!("MSI Afterburner has {} set. Reset it to default first", bits.join(", ")));
        }
    }
    let gt = gpu_tune();
    let (c, m) = (gt.core.unwrap_or(0), gt.mem.unwrap_or(0));
    if c != 0 || m != 0 {
        return Some(format!("the graphics driver reports {c:+} MHz core, {m:+} MHz memory. Reset the overclock first"));
    }
    None
}

/// Start a learning run (App settings, Hardware), unless tuning that isn't
/// stock can be seen: then nothing starts and the note says why.
pub fn learn_start() {
    if crate::testenv("FLFPS_DEMO").is_err() || crate::testenv("FLFPS_FAKE_AB").is_ok() {
        if let Some(why) = stock_blocker() {
            crate::log(&format!("tuning: learning not started: {why}"));
            *LEARN_NOTE.lock().unwrap() = why;
            return;
        }
    }
    LEARN_NOTE.lock().unwrap().clear();
    *LEARN.lock().unwrap() = Some(Learn::default());
}

/// Why the last LEARN MY STOCK didn't start ("" when it did).
pub fn learn_note() -> String {
    LEARN_NOTE.lock().unwrap().clone()
}

/// Why a learning run isn't counting right now ("" while it counts).
pub fn learn_wait() -> String {
    LEARN.lock().unwrap().as_ref().map_or(String::new(), |l| l.wait.clone())
}

pub fn learn_cancel() {
    *LEARN.lock().unwrap() = None;
    LEARN_NOTE.lock().unwrap().clear();
}

pub fn learn_clear() {
    crate::settings::update(|s| {
        s.learned = [0; 8];
        s.learned_tim.clear();
        s.learned_at = 0;
        s.learned_game.clear();
    });
}

/// A learning run under way: (seconds counted, the game, what's been seen so
/// far: GPU clock, GPU V, GPU W, CPU clock, CPU V, CPU W).
pub fn learning() -> Option<(f64, String, [f64; 6])> {
    let g = LEARN.lock().unwrap();
    let l = g.as_ref()?;
    Some((l.secs, l.game.clone(), learned_of(l)))
}

fn avg(a: (f64, f64)) -> f64 {
    if a.1 > 0.0 { a.0 / a.1 } else { 0.0 }
}

/// The steady top of a list of clocks: its busiest 5%, not one spike.
fn p95(v: &[f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut c = v.to_vec();
    c.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    c[(c.len() - 1) * 95 / 100]
}

fn learned_of(l: &Learn) -> [f64; 6] {
    let cv = if l.cv.1 >= 20.0 { avg(l.cv) } else { avg(l.cv_all) };
    [p95(&l.gclk), avg(l.gv), avg(l.gw), l.cpeak, cv, avg(l.cw)]
}

fn learn_step(r: &crate::sensors::Readings) {
    let demo = crate::testenv("FLFPS_DEMO").is_ok();
    let mut g = LEARN.lock().unwrap();
    let Some(l) = g.as_mut() else { return };
    let now = std::time::Instant::now();
    let dt = l.last.map_or(0.0, |t| now.duration_since(t).as_secs_f64().min(1.0));
    l.last = Some(now);
    // only while a game draws frames and the graphics card is busy, and
    // never with tuning on that isn't stock (checked every few seconds)
    let game = crate::frames::current(0.0).0;
    let busy = r.gpu_util.map_or(false, |u| u >= 90.0);
    if !(game.is_some() || demo) {
        l.wait = "Start a game: the count runs while it plays".into();
        return;
    }
    if !busy {
        l.wait = match r.gpu_util {
            Some(u) => format!("Waiting for a heavier scene: the graphics card is {u:.0}% busy (needs 90%). A frame cap or a CPU-heavy game can hold it lower"),
            None => "Waiting for the graphics card's load".into(),
        };
        return;
    }
    if !demo || crate::testenv("FLFPS_FAKE_AB").is_ok() {
        drop(g);
        let block = stock_blocker();
        g = LEARN.lock().unwrap();
        let Some(l2) = g.as_mut() else { return };
        if let Some(why) = block {
            l2.wait = format!("Paused: {why}");
            l2.last = Some(now);
            return;
        }
    }
    let Some(l) = g.as_mut() else { return };
    l.wait.clear();
    if l.game.is_empty() {
        l.game = match &game {
            Some(f) => crate::game_title(f.pid, &f.exe),
            None => "Demo".into(),
        };
    }
    // testing only: FLFPS_LEARN_FAST counts thirty times as fast
    l.secs += dt * if crate::testenv("FLFPS_LEARN_FAST").is_ok() { 30.0 } else { 1.0 };
    let add = |a: &mut (f64, f64), v: Option<f64>| if let Some(v) = v { a.0 += v; a.1 += 1.0; };
    if let Some(c) = r.gpu_clk {
        l.gclk.push(c);
    }
    add(&mut l.gv, r.gpu_v);
    add(&mut l.gw, r.gpu_power);
    if let Some(c) = r.cpu_clk {
        let held = c.min(l.cprev);
        l.cpeak = l.cpeak.max(held);
        l.cprev = c;
    }
    if r.cpu_max.map_or(false, |m| m >= 90.0) {
        add(&mut l.cv, r.cpu_v);
    }
    add(&mut l.cv_all, r.cpu_v);
    add(&mut l.cw, r.cpu_power);
    let t = crate::sensors::RAM_TIMINGS.lock().unwrap().clone();
    if !t.is_empty() {
        l.tim = t;
    } else if demo {
        l.tim = "30-38-38-96".into();
    }
    if l.secs >= LEARN_SECS {
        let v = learned_of(l);
        let (game, tim) = (l.game.clone(), l.tim.clone());
        *g = None;
        drop(g);
        let rm = ram();
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        crate::settings::update(|s| {
            s.learned = [v[0].round() as i32, (v[1] * 1000.0).round() as i32, v[2].round() as i32,
                         v[3].round() as i32, (v[4] * 1000.0).round() as i32, v[5].round() as i32, rm.running as i32,
                         gpu_tune().max_clk.unwrap_or(0) as i32];
            s.learned_tim = tim.clone();
            s.learned_at = at;
            s.learned_game = game.clone();
        });
        crate::log("tuning: stock figures learned");
    }
}

/// Called with each set of readings (twice a second).
pub fn observe(r: &crate::sensors::Readings) {
    learn_step(r);
    let mut s = SEEN.lock().unwrap();
    if let Some(c) = r.cpu_clk {
        let held = c.min(s.cpu_prev);
        if held > s.cpu_peak {
            s.cpu_peak = held;
        }
        s.cpu_prev = c;
    }
    if r.cpu_max.map_or(false, |m| m >= 90.0) {
        if let Some(v) = r.cpu_v {
            s.cpu_v.0 += v;
            s.cpu_v.1 += 1.0;
            if let Some(c) = r.cpu_clk {
                s.cpu_vc.push((c, v));
                if s.cpu_vc.len() > 240 {
                    s.cpu_vc.remove(0);
                }
            }
        }
    }
    if let Some(w) = r.cpu_power {
        s.cpu_pwr_peak = s.cpu_pwr_peak.max(w);
    }
    if let (Some(u), Some(c), Some(w)) = (r.gpu_util, r.gpu_clk, r.gpu_power) {
        if u >= 90.0 {
            let held = matches!(r.limit.as_deref(), Some("TEMP") | Some("POWER") | Some("SLOWDOWN"));
            s.gpu.push((c, w, held));
            if let Some(v) = r.gpu_v {
                s.gpu_v.push(v);
                if s.gpu_v.len() > 240 {
                    s.gpu_v.remove(0);
                }
            }
            if s.gpu.len() > 240 {
                s.gpu.remove(0);
            }
        }
    }
}

// ---- MSI Afterburner's own settings (its control shared memory, read only) ----------
//
// While Afterburner runs it shares what it has set: the core and memory clock
// offsets (kHz) and the power limit (%). Only read here, never written. The
// offsets are found by their shape (current between a negative minimum and a
// positive maximum), so a newer layout can't be misread: no match, no figure.

#[derive(Clone, Copy, Debug)]
pub struct AbTune {
    pub core: i32,          // MHz
    pub mem: i32,           // MHz
    pub power: Option<i32>, // % of the default
}

fn ab_read() -> (Option<AbTune>, String) {
    let Some(s) = ["MACMSharedMemory", "Global\\MACMSharedMemory"].iter().find_map(|n| crate::sensors::Shm::open(n)) else {
        return (None, "afterburner control memory not open".into());
    };
    if s.u32(0) != 0x4D41_434D {
        return (None, format!("afterburner control memory: signature {:08X}", s.u32(0)));
    }
    let (hdr, n, esz) = (s.u32(8) as usize, s.u32(12) as usize, s.u32(16) as usize);
    if !(16..=4096).contains(&hdr) || !(1..=16).contains(&n) || !(128..=65536).contains(&esz) {
        return (None, format!("afterburner control memory: header {hdr} entries {n} size {esz}"));
    }
    let base = hdr;
    let i = |o: usize| s.u32(base + o) as i32;
    let quad = |o: usize| (i(o), i(o + 4), i(o + 8), i(o + 12));
    // a clock offset: min < 0 < max, current and default inside, a range of
    // at least 100 MHz and no more than 5 GHz (all in kHz)
    let clock_ok = |q: (i32, i32, i32, i32)| {
        let (c, lo, hi, d) = q;
        lo < 0 && hi > 0 && lo <= c && c <= hi && lo <= d && d <= hi && hi - lo >= 100_000 && hi <= 5_000_000 && lo >= -5_000_000
    };
    let mut at = None;
    let mut o = 0;
    while o + 32 <= esz.min(2048) {
        if clock_ok(quad(o)) && clock_ok(quad(o + 16)) {
            at = Some(o);
            break;
        }
        o += 4;
    }
    let Some(o) = at else { return (None, format!("afterburner control memory: no clock offsets found (version {:08X})", s.u32(4))) };
    let (cc, _, _, cd) = quad(o);
    let (mc, _, _, md) = quad(o + 16);
    // the power limit sits just before: a percentage around 100
    let (pc, plo, phi, pd) = quad(o.saturating_sub(16));
    let power = (o >= 16 && plo > 0 && phi <= 200 && plo <= pc && pc <= phi && (50..=150).contains(&pd)).then_some(pc * 100 / pd.max(1));
    let t = AbTune { core: (cc - cd) / 1000, mem: (mc - md) / 1000, power };
    (Some(t), format!("afterburner control memory: offsets at {o}: core {:+} MHz, memory {:+} MHz, power {:?}%", t.core, t.mem, t.power))
}

/// Afterburner's offsets now (looked up at most every 2 seconds).
pub fn afterburner() -> Option<AbTune> {
    if crate::testenv("FLFPS_FAKE_AB").is_ok() {
        return Some(AbTune { core: 150, mem: 500, power: Some(110) });
    }
    static C: Mutex<Option<(std::time::Instant, Option<AbTune>)>> = Mutex::new(None);
    static LAST: Mutex<String> = Mutex::new(String::new());
    let mut g = C.lock().unwrap();
    if let Some((t, v)) = g.as_ref() {
        if t.elapsed().as_secs_f64() < 2.0 {
            return *v;
        }
    }
    let (v, why) = ab_read();
    let mut l = LAST.lock().unwrap();
    if *l != why {
        crate::log(&why);
        *l = why;
    }
    *g = Some((std::time::Instant::now(), v));
    v
}

// ---- what it adds up to ----------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Stock,
    Oc,
    Uv,
    Both,
    NotRead,
    Profile,    // RAM at its XMP / EXPO speed
    ProfileOff, // RAM slower than its modules can run
    Beyond,     // RAM faster than its profile
}

#[derive(Clone, Debug)]
pub struct Part {
    pub kind: Kind,
    pub sure: bool,      // read from the driver or proved; false: inferred ("LIKELY")
    pub now: String,     // what's set now, in a few words
    pub why: String,     // what it's compared with
}

impl Part {
    fn new(kind: Kind, sure: bool, now: String, why: String) -> Part {
        Part { kind, sure, now, why }
    }
    /// The chip's words: "OVERCLOCKED", "LIKELY UNDERVOLTED", "EXPO ON"
    pub fn label(&self, profile: &str) -> String {
        let w = match self.kind {
            Kind::Stock => "STOCK".to_string(),
            Kind::Oc => "OVERCLOCKED".into(),
            Kind::Uv => "UNDERVOLTED".into(),
            Kind::Both => "OVERCLOCKED + UNDERVOLTED".into(),
            Kind::NotRead => "NOT READ".into(),
            Kind::Profile => format!("{profile} ON"),
            Kind::ProfileOff => format!("{profile} OFF"),
            Kind::Beyond => format!("TUNED BEYOND {profile}"),
        };
        if self.sure || matches!(self.kind, Kind::Stock | Kind::NotRead) { w } else { format!("LIKELY {w}") }
    }
    pub fn colour(&self) -> u32 {
        match self.kind {
            Kind::Oc | Kind::Both | Kind::Beyond => 0xFF8A65,
            Kind::Uv => 0x4FC3F7,
            Kind::Profile => 0xC4A7FF,
            Kind::ProfileOff => 0xF2C14E,
            Kind::Stock => 0x8B98A5,
            Kind::NotRead => 0x5C6670,
        }
    }
    pub fn tuned(&self) -> bool {
        matches!(self.kind, Kind::Oc | Kind::Uv | Kind::Both | Kind::Beyond | Kind::ProfileOff)
    }
}

/// Where a stock figure comes from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Src {
    Auto,
    Yours,
    Learned,
    NotRead,
    Info, // shown, never typed
}

#[derive(Clone, Debug)]
pub struct Row {
    pub name: &'static str,
    pub value: String,
    pub src: Src,
    pub from: String,
    pub slot: Option<usize>, // which typed figure (Settings::stock) it is
}

#[derive(Clone, Debug)]
pub struct Tune {
    pub gpu: Part,
    pub cpu: Part,
    pub ram: Part,
    pub gpu_rows: Vec<Row>,
    pub cpu_rows: Vec<Row>,
    pub ram_rows: Vec<Row>,
    pub profile: &'static str, // "EXPO" (AMD) or "XMP" (Intel)
    pub laptop: bool,
    pub ram_name: String,
}

fn gpu_tune() -> crate::sensors::GpuTune {
    if crate::testenv("FLFPS_DEMO").is_ok() {
        return crate::sensors::GpuTune { read: true, core: Some(250), mem: Some(1000), limit_w: Some(400.0), default_w: Some(360.0), max_clk: Some(3165) };
    }
    crate::sensors::gpu_tune()
}

fn signed(v: i32) -> String {
    if v > 0 { format!("+{v}") } else if v < 0 { format!("\u{2212}{}", -v) } else { "0".into() }
}

/// The tuning picture, worked out at most once a second (or when a setting
/// changes, so a typed stock figure shows at once).
pub fn now() -> Tune {
    static C: Mutex<Option<(std::time::Instant, u32, Tune)>> = Mutex::new(None);
    let ed = crate::settings::EDITS.load(std::sync::atomic::Ordering::Relaxed);
    if let Some((t, e, v)) = C.lock().unwrap().as_ref() {
        if *e == ed && t.elapsed().as_secs_f64() < 1.0 {
            return v.clone();
        }
    }
    let v = work_out();
    *C.lock().unwrap() = Some((std::time::Instant::now(), ed, v.clone()));
    v
}

fn work_out() -> Tune {
    let st = crate::settings::get();
    let yours = |i: usize| (st.stock[i] > 0).then_some(st.stock[i]);
    // learned while you played at stock (App settings, Hardware, LEARN MY STOCK)
    let lrn = |i: usize| (st.learned[i] > 0).then_some(st.learned[i]);
    let learned_from = if st.learned_at > 0 {
        format!("learned {}", crate::history::short_day(st.learned_at))
    } else {
        "learned by itself at stock".to_string()
    };
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let demo = crate::testenv("FLFPS_DEMO").is_ok();
    let gpu_v_now = {
        let s = SEEN.lock().unwrap();
        (s.gpu_v.len() >= 20).then(|| s.gpu_v.iter().sum::<f64>() / s.gpu_v.len() as f64)
    };
    let (cpu_peak, cpu_v, cpu_pwr_peak, gpu_load, mut cpu_vc) = {
        let s = SEEN.lock().unwrap();
        let mut peak = s.cpu_peak;
        let mut v = (s.cpu_v.1 >= 10.0).then(|| s.cpu_v.0 / s.cpu_v.1);
        if demo {
            peak = 5250.0;
            v = Some(1.18);
        }
        (peak, v, s.cpu_pwr_peak, s.gpu.clone(), s.cpu_vc.clone())
    };
    if demo && cpu_vc.is_empty() {
        cpu_vc = vec![(5200.0, 1.18); 20];
    }
    let chip = chip_of(&hw.cpu_full);
    let laptop = chip.map_or(false, |c| c.laptop) || crate::sensors::battery().is_some();
    let amd = hw.cpu_full.to_lowercase().contains("amd") || hw.cpu_full.to_lowercase().contains("ryzen");
    let profile = if amd { "EXPO" } else { "XMP" };
    let clk_from = crate::sensors::found().lock().unwrap().from.iter().find(|(k, _)| *k == "cpu_clk").map(|(_, s)| *s).unwrap_or("");
    let real_clocks = demo || clk_from == "HWiNFO64";

    // ---- GPU ----
    let gt = gpu_tune();
    let mut gpu_rows = Vec::new();
    let drv = match (gt.core, gt.mem) {
        (None, None) => None,
        (c, m) => Some((c.unwrap_or(0), m.unwrap_or(0))),
    };
    // the driver reports no offset for a clock curve (Afterburner and the
    // NVIDIA app on newer cards): Afterburner's own settings, when it runs
    let ab = afterburner();
    let from_ab = ab.is_some() && drv.map_or(true, |(c, m)| c == 0 && m == 0);
    let offs = if from_ab { ab.map(|a| (a.core, a.mem)) } else { drv };
    gpu_rows.push(Row {
        name: "Clock offsets",
        value: offs.map_or("\u{2013}".into(), |(c, m)| format!("{} core, {} memory", signed(c), signed(m))),
        src: if offs.is_some() { Src::Info } else { Src::NotRead },
        from: if from_ab { "MSI Afterburner (stock is 0)".into() } else if offs.is_some() { "the driver (stock is 0)".into() } else { "only NVIDIA's driver or Afterburner says".into() },
        slot: None,
    });
    let def_w = yours(1).map(|v| v as f64).or(gt.default_w);
    gpu_rows.push(Row {
        name: "Power limit",
        value: def_w.map_or("type it".into(), |w| format!("{w:.0} W")),
        src: if yours(1).is_some() { Src::Yours } else if gt.default_w.is_some() { Src::Auto } else { Src::NotRead },
        from: if yours(1).is_some() { "typed by you".into() } else if gt.default_w.is_some() { "the driver's default limit".into() } else { "not readable here".into() },
        slot: Some(1),
    });
    let gpu_peak_stock = yours(0).or(lrn(0));
    // offsets that say something (not 0): then the stock clock isn't needed
    let offs_say = offs.map_or(false, |(c, m)| c != 0 || m != 0);
    gpu_rows.push(Row {
        name: "Max clock at stock",
        value: gpu_peak_stock.map_or(if offs_say { "not needed".into() } else { "type it".into() }, |v| format!("{v} MHz")),
        src: if yours(0).is_some() { Src::Yours } else if lrn(0).is_some() { Src::Learned } else if offs_say { Src::Info } else { Src::NotRead },
        from: if yours(0).is_some() { "typed by you".into() } else if lrn(0).is_some() { learned_from.clone() } else if offs_say { "the driver's offsets say it".into() } else { "LEARN MY STOCK, or type it".into() },
        slot: Some(0),
    });
    let gpu_stock_v = lrn(1).map(|mv| mv as f64 / 1000.0);
    if let Some(v) = gpu_stock_v {
        gpu_rows.push(Row { name: "Voltage under load", value: format!("{v:.3} V"), src: Src::Learned, from: learned_from.clone(), slot: None });
    }
    if let Some(w) = lrn(2) {
        gpu_rows.push(Row { name: "Power under load", value: format!("{w} W"), src: Src::Learned, from: learned_from.clone(), slot: None });
    }
    let gref = gpu_of(&hw.gpu_full);
    if let Some(g) = gref {
        let maker = if g.amd { "AMD" } else { "NVIDIA" };
        gpu_rows.push(Row {
            name: "Rated boost",
            value: if g.low > 0 { format!("{}\u{2013}{} MHz", g.low, g.boost) } else { format!("{} MHz", g.boost) },
            src: Src::Info,
            from: if g.low > 0 { "the laptop maker picks the point".into() }
                  else if g.amd { format!("{maker}'s reference card (reference only)") }
                  else { "reference only: cards run above it".into() },
            slot: None,
        });
    }
    let mut g_oc = Vec::new();
    let mut g_uv = Vec::new();
    let mut g_sure = true;
    if let Some((c, m)) = offs {
        if c > 0 || m > 0 {
            g_oc.push(format!("{} MHz core, {} memory", signed(c), signed(m)));
        } else if c < 0 {
            g_uv.push(format!("{} MHz core", signed(c)));
        }
    }
    if let Some(p) = ab.and_then(|a| a.power).filter(|_| from_ab) {
        if p > 102 {
            g_oc.push(format!("power limit {p}% in Afterburner"));
        } else if p < 98 {
            g_uv.push(format!("power limit {p}% in Afterburner"));
        }
    }
    if let (Some(lim), Some(def)) = (gt.limit_w, def_w) {
        if lim > def * 1.02 {
            g_oc.push(format!("{lim:.0} W limit (default {def:.0})"));
        } else if lim < def * 0.98 {
            g_uv.push(format!("{lim:.0} W limit (default {def:.0})"));
        }
    }
    let load_n = gpu_load.len();
    let gpu_peak_seen = gpu_load.iter().map(|g| g.0).fold(0.0f64, f64::max);
    // no offset reported (or all 0): a clock curve doesn't show as one, so the
    // clocks you run are compared with your own stock
    let no_offset = offs.map_or(true, |(c, m)| c == 0 && m == 0);
    if no_offset && g_oc.is_empty() {
        if let (Some(stock), true) = (gpu_peak_stock, load_n >= 20) {
            // the steady top under load against your own stock: well past it is
            // sure, a little past it only likely (boost moves with heat)
            let top = p95(&gpu_load.iter().map(|x| x.0).collect::<Vec<_>>());
            if top > stock as f64 * 1.03 {
                g_oc.push(format!("{top:.0} MHz under load, your stock {stock}"));
                g_sure = top > stock as f64 * 1.05;
            }
        } else if let Some(g) = gref.filter(|g| g.amd && !g.laptop) {
            // an AMD desktop card well past AMD's own reference boost, held
            // under load (not one spike): likely overclocked. Never more than
            // LIKELY: makers' own cards ship faster than the reference
            if load_n >= 20 {
                let mut c: Vec<f64> = gpu_load.iter().map(|x| x.0).collect();
                c.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let p95 = c[(c.len() - 1) * 95 / 100];
                if p95 > g.boost as f64 * 1.05 {
                    g_oc.push(format!("{p95:.0} MHz under load, AMD's reference boost {}", g.boost));
                    g_sure = false;
                }
            }
        }
    }
    // only for a card at or under its stock clock: an overclock curve is flat at
    // the top too, so never once an overclock is found
    let under_stock = gpu_peak_stock.map_or(true, |st| p95(&gpu_load.iter().map(|x| x.0).collect::<Vec<_>>()) <= st as f64 * 1.02);
    if g_oc.is_empty() && g_uv.is_empty() && load_n >= 40 && under_stock {
        // a flat clock under full load, well under the power limit and not held
        // back by heat or power: the shape a flattened voltage curve leaves
        let clks: Vec<f64> = gpu_load.iter().map(|g| g.0).collect();
        let lo = clks.iter().cloned().fold(f64::INFINITY, f64::min);
        let hi = clks.iter().cloned().fold(0.0, f64::max);
        let pw = gpu_load.iter().map(|g| g.1).sum::<f64>() / load_n as f64;
        let held = gpu_load.iter().filter(|g| g.2).count() * 3 > load_n;
        if let Some(lim) = gt.limit_w {
            if hi - lo <= 15.0 && pw < lim * 0.9 && !held && offs.is_some() {
                g_uv.push(format!("flat {hi:.0} MHz under load at {pw:.0} W"));
                g_sure = false;
            }
        }
    }
    // an undervolt: the chip's voltage under load well under your stock's
    // (only with the clock near or past your stock: a light scene runs lower
    // clocks at a lower voltage without any undervolt)
    let near_stock = gpu_peak_stock.map_or(true, |st| load_n >= 20 && p95(&gpu_load.iter().map(|x| x.0).collect::<Vec<_>>()) >= st as f64 * 0.97);
    if let (Some(sv), Some(v), true) = (gpu_stock_v, gpu_v_now, near_stock) {
        if v < sv - 0.025 {
            g_uv.push(format!("{v:.3} V under load, stock {sv:.3} V"));
        }
    }
    let gpu = if !g_oc.is_empty() || !g_uv.is_empty() {
        let kind = match (g_oc.is_empty(), g_uv.is_empty()) { (false, false) => Kind::Both, (false, true) => Kind::Oc, _ => Kind::Uv };
        let mut all = g_oc.clone();
        all.extend(g_uv.clone());
        Part::new(kind, g_sure, all.join(", "), "against the card's stock settings".into())
    } else if (offs.is_some() || gt.default_w.is_some()) && (from_ab || (gpu_peak_stock.is_some() && load_n >= 20)) {
        Part::new(Kind::Stock, true, "no offsets, default power limit".into(),
                  if from_ab { "MSI Afterburner and the graphics driver".into() } else { "and the clocks match your stock".into() })
    } else if (offs.is_some() || gt.default_w.is_some()) && gpu_peak_stock.is_some() {
        // a stock to compare with, but no clocks under load yet
        Part::new(Kind::Stock, false, "no offsets, default power limit".into(),
                  "run a game a while and its clocks are compared with your stock".into())
    } else if offs.is_some() || gt.default_w.is_some() {
        Part::new(Kind::Stock, false, "no offsets, default power limit".into(),
                  "a clock curve (NVIDIA app Automatic Tuning) only shows once your stock is learned".into())
    } else if gref.map_or(false, |g| g.amd && !g.laptop) && load_n >= 20 {
        Part::new(Kind::Stock, false, format!("{gpu_peak_seen:.0} MHz at most under load"),
                  "not past AMD's reference boost; learn or type your stock max clock to compare closely".into())
    } else {
        Part::new(Kind::NotRead, false, "learn or type your stock max clock above".into(), "NVIDIA's driver or MSI Afterburner report tuning".into())
    };

    // ---- CPU ----
    let maker = if amd { "AMD" } else { "Intel" };
    let rated = yours(2).or(lrn(3)).map(|v| v as f64).or(chip.map(|c| c.boost as f64));
    let mut cpu_rows = Vec::new();
    cpu_rows.push(Row {
        name: "Max boost",
        value: rated.map_or("type it".into(), |v| format!("{v:.0} MHz")),
        src: if yours(2).is_some() { Src::Yours } else if lrn(3).is_some() { Src::Learned } else if chip.is_some() { Src::Auto } else { Src::NotRead },
        from: if yours(2).is_some() { "typed by you".into() }
              else if lrn(3).is_some() { match chip { Some(c) => format!("{learned_from} ({maker}: {})", c.boost), None => learned_from.clone() } }
              else if chip.is_some() { format!("{maker}'s rated boost") } else { "not in FrameLens' list yet".into() },
        slot: Some(2),
    });
    if let Some(c) = chip.filter(|c| c.base > 0) {
        cpu_rows.push(Row { name: "Base clock", value: format!("{} MHz", c.base), src: Src::Info,
                            from: "what Windows reports".into(), slot: None });
    }
    let stock_v = yours(3).or(lrn(4)).map(|mv| mv as f64 / 1000.0);
    cpu_rows.push(Row {
        name: "Voltage under load",
        value: stock_v.map_or("type it".into(), |v| format!("{v:.3} V")),
        src: if yours(3).is_some() { Src::Yours } else if lrn(4).is_some() { Src::Learned } else { Src::NotRead },
        from: if yours(3).is_some() { match lrn(4) { Some(l) => format!("typed by you (learned {:.3})", l as f64 / 1000.0), None => "typed by you".into() } }
              else if lrn(4).is_some() { learned_from.clone() } else { "LEARN MY STOCK, or type it in mV".into() },
        slot: Some(3),
    });
    if let Some(w) = lrn(5) {
        cpu_rows.push(Row { name: "Power under load", value: format!("{w} W"), src: Src::Learned, from: learned_from.clone(), slot: None });
    }
    let chip_w = chip.map(|c| if !amd && c.turbo > 0 { (c.turbo as f64, "Intel's maximum turbo power") }
                          else if c.tdp_hi > 0 { (c.tdp_hi as f64, "the laptop maker sets it") }
                          else { (c.tdp as f64, if amd { "AMD lists TDP only" } else { "Intel's base power" }) })
        .filter(|w| w.0 > 0.0);
    let pw_limit = yours(4).map(|v| v as f64).or(chip_w.map(|w| w.0));
    cpu_rows.push(Row {
        name: if amd { "Power (TDP)" } else { "Power limit" },
        value: match (yours(4), chip) {
            (Some(v), _) => format!("{v} W"),
            (None, Some(c)) if c.tdp_hi > 0 => format!("{}\u{2013}{} W", c.tdp, c.tdp_hi),
            (None, _) => pw_limit.map_or("type it".into(), |w| format!("{w:.0} W")),
        },
        src: if yours(4).is_some() { Src::Yours } else if chip_w.is_some() { Src::Auto } else { Src::NotRead },
        from: if yours(4).is_some() { "typed by you".into() } else { chip_w.map_or("not readable here".into(), |w| w.1.to_string()) },
        slot: Some(4),
    });
    let mut c_oc = Vec::new();
    let mut c_uv = Vec::new();
    let mut c_sure = true;
    if let (Some(r), true) = (rated, real_clocks && cpu_peak > 0.0) {
        let over = cpu_peak - r;
        if over > (r * 0.015).max(50.0) {
            c_oc.push(format!("{cpu_peak:.0} MHz, rated {r:.0} ({:+.1}%)", over / r * 100.0));
            // laptops: Intel's Adaptive Boost may run past the rated clock
            if laptop && !amd {
                c_sure = false;
            }
        }
    }
    // power: only judged where the limit is a real one (Intel's, or typed)
    let judged_w = yours(4).map(|v| v as f64).or(chip.filter(|c| !amd && c.turbo > 0 && !c.laptop).map(|c| c.turbo as f64));
    if let Some(w) = judged_w {
        if cpu_pwr_peak > w * 1.1 {
            c_oc.push(format!("{cpu_pwr_peak:.0} W, limit {w:.0} W"));
        }
    }
    // the voltage only with a core near your stock clock: a light scene runs
    // a slower clock at a lower voltage without any undervolt
    let cpu_stock_clk = lrn(3).map(|v| v as f64).or(rated);
    let cpu_v_near = cpu_stock_clk.and_then(|sc| {
        let near: Vec<f64> = cpu_vc.iter().filter(|(c, _)| *c >= sc * 0.97).map(|x| x.1).collect();
        (near.len() >= 10).then(|| near.iter().sum::<f64>() / near.len() as f64)
    });
    if let (Some(sv), Some(v)) = (stock_v, cpu_v_near) {
        if v < sv - 0.03 {
            c_uv.push(format!("{v:.2} V under load, stock {sv:.2} V"));
        }
    }
    let cpu = if !c_oc.is_empty() || !c_uv.is_empty() {
        let kind = match (c_oc.is_empty(), c_uv.is_empty()) { (false, false) => Kind::Both, (false, true) => Kind::Oc, _ => Kind::Uv };
        let mut all = c_oc.clone();
        all.extend(c_uv.clone());
        Part::new(kind, c_sure, all.join(", "), "against the stock figures".into())
    } else if !real_clocks {
        Part::new(Kind::NotRead, false, "needs HWiNFO64 for real core clocks".into(), "Windows only knows the base clock".into())
    } else if rated.is_none() {
        Part::new(Kind::NotRead, false, "type its max boost above".into(), "this chip isn't in FrameLens' list yet".into())
    } else if cpu_peak < rated.unwrap_or(0.0) * 0.85 {
        Part::new(Kind::Stock, false, "not seen at full boost yet".into(), "run a game a while and it fills in".into())
    } else {
        let v = cpu_v.map_or(String::new(), |v| format!(" at {v:.2} V"));
        Part::new(Kind::Stock, true, format!("{cpu_peak:.0} MHz{v}"),
                  if stock_v.is_none() { "an undervolt (Curve Optimizer) only shows once your stock voltage is learned or typed".into() } else { "against the stock figures".into() })
    };

    // ---- RAM ----
    let rm = ram();
    let rated_ram = yours(5).map(|v| v as u32).or((rm.kit > 0).then_some(rm.kit)).or(lrn(6).map(|v| v as u32));
    let tim = crate::sensors::RAM_TIMINGS.lock().unwrap().clone();
    let tim = if demo { "28-36-36-80".to_string() } else { tim };
    let ram_rows = vec![
        Row { name: "Rated speed (XMP / EXPO)", value: rated_ram.map_or("type it".into(), |v| format!("{v} MT/s")),
              src: if yours(5).is_some() { Src::Yours } else if rm.kit > 0 { Src::Auto } else if lrn(6).is_some() { Src::Learned } else { Src::NotRead },
              from: if yours(5).is_some() { "typed by you".into() } else if rm.kit > 0 { "the modules' part number".into() }
                    else if lrn(6).is_some() { learned_from.clone() } else { "on the box or the modules' label".into() },
              slot: Some(5) },
        Row { name: "Speed without a profile", value: if rm.speed > 0 { format!("{} MT/s", rm.speed) } else { "\u{2013}".into() },
              src: if rm.speed > 0 { Src::Info } else { Src::NotRead }, from: "the modules (Windows)".into(), slot: None },
        Row { name: "Timings now", value: if tim.is_empty() { "\u{2013}".into() } else { tim.clone() },
              src: if tim.is_empty() { Src::NotRead } else { Src::Info }, from: if tim.is_empty() { "needs HWiNFO64".into() } else { "HWiNFO64".into() }, slot: None },
    ];
    let mut ram_rows = ram_rows;
    if !st.learned_tim.is_empty() {
        ram_rows.push(Row { name: "Timings at stock", value: st.learned_tim.clone(), src: Src::Learned, from: learned_from.clone(), slot: None });
    }
    // timings tighter than the ones learned at stock (the first, CAS, is enough)
    let cas = |t: &str| t.split('-').next().and_then(|v| v.parse::<u32>().ok());
    let tighter = matches!((cas(&tim), cas(&st.learned_tim)), (Some(a), Some(b)) if a < b);
    let run_txt = |t: &str| if t.is_empty() { format!("{} MT/s", rm.running) } else { format!("{} MT/s, {t}", rm.running) };
    let ram = if rm.running == 0 {
        Part::new(Kind::NotRead, false, "the firmware doesn't list the speed".into(), String::new())
    } else if let Some(r) = rated_ram {
        if rm.running > r + 50 {
            Part::new(Kind::Beyond, true, run_txt(&tim), format!("rated {r} MT/s"))
        } else if rm.running + 100 < r {
            Part::new(Kind::ProfileOff, true, run_txt(&tim), format!("the modules can run {r} MT/s: turn on {profile} in the BIOS"))
        } else if tighter {
            Part::new(Kind::Beyond, true, run_txt(&tim), format!("tighter than your stock {}", st.learned_tim))
        } else if rm.speed > 0 && r > rm.speed + 50 {
            Part::new(Kind::Profile, true, run_txt(&tim), format!("rated {r} MT/s"))
        } else {
            Part::new(Kind::Stock, true, run_txt(&tim), format!("rated {r} MT/s"))
        }
    } else if rm.speed > 0 && rm.running > rm.speed + 100 {
        Part::new(Kind::Profile, false, run_txt(&tim), format!("faster than the modules' own {} MT/s", rm.speed))
    } else {
        Part::new(Kind::Stock, rm.speed > 0, run_txt(&tim), "type the rated speed to compare".into())
    };
    let ram_name = if rm.sticks > 0 {
        format!("{} \u{d7} {} GB{}{}", rm.sticks, rm.gb_each, if rm.ddr > 0 { format!(" DDR{}", rm.ddr) } else { String::new() },
                if rm.part.is_empty() { String::new() } else { format!(" \u{b7} {}", rm.part) })
    } else {
        "Memory".into()
    };
    Tune { gpu, cpu, ram, gpu_rows, cpu_rows, ram_rows, profile, laptop, ram_name }
}

/// A run's tuning in a few words, kept with each benchmark run: "STOCK",
/// "GPU OC +250", "CPU UV, RAM 6200"...
pub fn tag(t: &Tune) -> String {
    let mut parts = Vec::new();
    let gt = gpu_tune();
    match t.gpu.kind {
        Kind::Oc | Kind::Both => parts.push(match gt.core { Some(c) if c != 0 => format!("GPU OC {}", signed(c)), _ => "GPU OC".into() }),
        Kind::Uv => parts.push("GPU UV".into()),
        _ => {}
    }
    if t.gpu.kind == Kind::Both {
        parts.push("GPU UV".into());
    }
    match t.cpu.kind {
        Kind::Oc => parts.push("CPU OC".into()),
        Kind::Uv => parts.push("CPU UV".into()),
        Kind::Both => parts.push("CPU OC + UV".into()),
        _ => {}
    }
    let rm = ram();
    match t.ram.kind {
        Kind::Beyond => parts.push(format!("RAM {}", rm.running)),
        Kind::ProfileOff => parts.push(format!("{} OFF", t.profile)),
        _ => {}
    }
    if parts.is_empty() { "STOCK".into() } else { parts.join(", ") }
}

/// The overlay's short tag after the GPU (1) or CPU (2) name: "OC", "UV".
pub fn short(g: usize) -> &'static str {
    let t = now();
    let p = if g == 1 { &t.gpu } else { &t.cpu };
    if !p.sure {
        return "";
    }
    match p.kind { Kind::Oc => "OC", Kind::Uv => "UV", Kind::Both => "OC UV", _ => "" }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_names() {
        assert_eq!(chip_of("AMD Ryzen 7 9800X3D 8-Core Processor").unwrap().boost, 5200);
        assert_eq!(chip_of("13th Gen Intel(R) Core(TM) i9-13900KF").unwrap().boost, 5800);
        assert_eq!(chip_of("Intel(R) Core(TM) Ultra 9 285K").unwrap().boost, 5700);
        assert_eq!(chip_of("AMD Ryzen 5 7600 6-Core Processor").unwrap().boost, 5100);
        assert_eq!(chip_of("AMD Ryzen AI 9 HX 370 w/ Radeon 890M").unwrap().boost, 5100);
        assert_eq!(chip_of("Intel(R) Core(TM) i7-14700HX").unwrap().boost, 5500);
        assert!(chip_of("Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz").is_none());
        assert_eq!(gpu_of("NVIDIA GeForce RTX 5080").unwrap().boost, 2620);
        assert_eq!(gpu_of("NVIDIA GeForce RTX 5070 Ti").unwrap().boost, 2450);
        assert_eq!(gpu_of("NVIDIA GeForce RTX 4070 Laptop GPU").unwrap().low, 1230);
        assert_eq!(gpu_of("AMD Radeon RX 7900 XTX").unwrap().boost, 2500);
        assert_eq!(gpu_of("AMD Radeon RX 7900 XT").unwrap().boost, 2400);
        assert_eq!(gpu_of("AMD Radeon RX 7600").unwrap().boost, 2655);
        assert!(gpu_of("NVIDIA GeForce GTX 1080").is_none());
        assert_eq!(kit_speed("F5-6000J3038F16G"), 6000);
        assert_eq!(kit_speed("CMK32GX5M2B6000C36"), 6000);
        assert_eq!(kit_speed("KF560C36BBE-16"), 5600);
    }
}
