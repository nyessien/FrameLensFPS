// Why did it stutter? Once a second FrameLens notes a few clues about the
// whole PC; when a stutter happens it names the most likely cause from the
// clues of that moment.
//
// Clues come from the readings the app already has (NVIDIA's NVML or HWiNFO:
// GPU load, VRAM, clock and why it's slowing; Windows: disk reads), the
// stutter frame's own CPU and GPU work from PresentMon, and Windows' list of
// running programs with their CPU time (one call, by name only: no program is
// opened, the game least of all). Nothing touches the game.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const CAUSES: [&str; 6] = ["Loading or shader compiling", "Another app busy", "VRAM nearly full",
                               "GPU slowing down", "CPU limited", "Unknown"];
/// The same, as short tags (the frame pacing panel's stutter marks).
pub const CAUSE_TAGS: [&str; 6] = ["LOADING", "OTHER APP", "VRAM", "GPU SLOWING", "CPU", "UNKNOWN"];
pub const CAUSE_RGB: [u32; 6] = [0xCE93D8, 0xFFB74D, 0xFF8A65, 0xFF5252, 0x4FC3F7, 0x8B98A5];

/// What a cause usually means, as a short tip.
pub fn tip(cause: u8, evidence: &str) -> String {
    match cause {
        0 => "Normal at the start of a level or a new area".into(),
        1 => {
            let app = evidence.split(' ').next().unwrap_or("that app");
            format!("{app} was busy at the same time: it may explain the drops")
        }
        2 => "Lower texture quality one step".into(),
        3 => "Check the case airflow or the GPU's power limit".into(),
        4 => "A busy scene: lower crowd or physics settings if it keeps happening".into(),
        _ => String::new(),
    }
}

#[derive(Clone, Default)]
struct Sample {
    gpu_util: Option<f64>,
    vram: Option<(f64, f64)>,
    gpu_clk: Option<f64>,
    limit: Option<String>,
    disk_read: Option<f64>,
    top: Option<(String, f64)>, // the busiest other program, percent of all the CPU
}

/// A stutter with its likely cause.
#[derive(Clone, Debug)]
pub struct Cause {
    pub pid: u32,
    pub unix_ms: i64,
    pub ms: f32,
    pub cause: u8,
    pub evidence: String,
    pub at: Instant,
}

fn found() -> &'static Mutex<Vec<Cause>> {
    static F: OnceLock<Mutex<Vec<Cause>>> = OnceLock::new();
    F.get_or_init(|| Mutex::new(Vec::new()))
}

fn last() -> &'static Mutex<Option<Cause>> {
    static L: OnceLock<Mutex<Option<Cause>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(None))
}

/// Stutters given a cause since the last call (for History).
pub fn take() -> Vec<Cause> {
    std::mem::take(&mut *found().lock().unwrap())
}

/// The last few dozen stutters with their causes, oldest first, for anything
/// that looks now and then (a benchmark run) without taking them from History.
fn recent() -> &'static Mutex<VecDeque<Cause>> {
    static R: OnceLock<Mutex<VecDeque<Cause>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// Stutters given a cause after a time (Unix ms), oldest first.
pub fn since(unix_ms: i64) -> Vec<Cause> {
    recent().lock().unwrap().iter().filter(|c| c.unix_ms > unix_ms).cloned().collect()
}

/// The latest stutter with its cause (for the note beside the overlay).
pub fn latest() -> Option<Cause> {
    last().lock().unwrap().clone()
}

pub fn start() {
    std::thread::spawn(run);
}

fn run() {
    let mut ring: VecDeque<Sample> = VecDeque::new();
    let mut procs = ProcTimes::default();
    let mut sampled = Instant::now() - Duration::from_secs(5);
    loop {
        std::thread::sleep(Duration::from_millis(200));
        let st = crate::settings::get();
        let on = st.stutter_mode > 0 && st.stutter_why;
        if on && sampled.elapsed() >= Duration::from_secs(1) {
            sampled = Instant::now();
            let game = crate::frames::current(0.0).0.map(|f| f.pid).unwrap_or(0);
            let r = crate::readings().lock().unwrap().clone();
            let s = Sample {
                gpu_util: r.gpu_util,
                vram: r.vram_used.zip(r.vram_total),
                gpu_clk: r.gpu_clk,
                limit: r.limit.clone(),
                disk_read: r.ssd_read,
                top: procs.busiest(game),
            };
            if ring.len() >= 5 {
                ring.pop_front();
            }
            ring.push_back(s);
        }
        let evs = crate::frames::take_stutters();
        if evs.is_empty() {
            continue;
        }
        let game = crate::frames::current(0.0).0.map(|f| f.pid).unwrap_or(0);
        for e in evs {
            // only the game in front: a stutter in a window behind it isn't yours to see
            if e.pid != game {
                continue;
            }
            let (cause, evidence) = if on { decide(&e, &ring) } else { (5, String::new()) };
            let c = Cause { pid: e.pid, unix_ms: e.unix_ms, ms: e.ms, cause, evidence, at: Instant::now() };
            if st.stutter_sound && st.stutter_mode > 0 {
                unsafe { windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(0) };
            }
            let mut f = found().lock().unwrap();
            if f.len() < 500 {
                f.push(c.clone());
            }
            {
                let mut r = recent().lock().unwrap();
                if r.len() >= 64 {
                    r.pop_front();
                }
                r.push_back(c.clone());
            }
            *last().lock().unwrap() = Some(c);
        }
    }
}

/// The most likely cause, in order: loading or shader compiling, another app,
/// VRAM, the GPU slowing down, the CPU, unknown.
fn decide(e: &crate::frames::StutterEvent, ring: &VecDeque<Sample>) -> (u8, String) {
    let now = ring.back().cloned().unwrap_or_default();
    let ms = e.ms;
    let (cb, gb) = (e.cpu_busy, e.gpu_busy);
    // the GPU had almost nothing to do while the CPU was stuck on that frame
    let gpu_idle = gb.is_finite() && gb < 0.3 * ms;
    let cpu_stuck = cb.is_finite() && cb >= 0.7 * ms;
    let disk = now.disk_read.unwrap_or(0.0);
    let gpu_low = now.gpu_util.map_or(false, |u| u < 50.0);
    if gpu_idle && (cpu_stuck || disk >= 40.0 || gpu_low) {
        let mut ev = format!("GPU busy {gb:.0} of {ms:.0} ms");
        if disk >= 40.0 {
            ev += &format!(", disk read {disk:.0} MB/s");
        }
        return (0, ev);
    }
    if let Some((name, pct)) = &now.top {
        if *pct >= 8.0 {
            return (1, format!("{name} {pct:.0}% CPU"));
        }
    }
    if let Some((u, t)) = now.vram {
        if t > 0.0 && u / t >= 0.95 {
            return (2, format!("VRAM {u:.1} of {t:.0} GB"));
        }
    }
    if let Some(l) = &now.limit {
        let before = ring.iter().rev().skip(1).filter_map(|s| s.gpu_clk).fold(0.0f64, f64::max);
        let dropped = match now.gpu_clk {
            Some(c) if before > 0.0 => c < before * 0.92,
            _ => false,
        };
        if l == "TEMP" || l == "SLOWDOWN" || (l == "POWER" && dropped) {
            let why = match l.as_str() { "TEMP" => "heat", "POWER" => "power limit", _ => "slow-down" };
            let ev = match now.gpu_clk {
                Some(c) if before > 0.0 => format!("GPU clock {before:.0} to {c:.0} MHz, {why}"),
                _ => format!("GPU slowing down: {why}"),
            };
            return (3, ev);
        }
    }
    if cb.is_finite() && gb.is_finite() && cb > gb * 1.2 {
        return (4, format!("CPU busy {cb:.1} ms, GPU busy {gb:.1} ms"));
    }
    (5, "none of the clues matched".into())
}

// ---- other programs' CPU use ------------------------------------------------------------

/// Windows' list of running programs and their CPU time, read in one call
/// (NtQuerySystemInformation). No program is opened.
#[derive(Default)]
struct ProcTimes {
    prev: HashMap<u32, (String, i64)>,
    at: Option<Instant>,
}

type NtQsi = unsafe extern "system" fn(u32, *mut core::ffi::c_void, u32, *mut u32) -> i32;

fn ntqsi() -> Option<NtQsi> {
    static F: OnceLock<Option<usize>> = OnceLock::new();
    let a = *F.get_or_init(|| unsafe {
        let ntdll: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
        let m = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(ntdll.as_ptr());
        if m.is_null() {
            return None;
        }
        windows_sys::Win32::System::LibraryLoader::GetProcAddress(m, b"NtQuerySystemInformation\0".as_ptr())
            .map(|f| f as usize)
    });
    a.map(|p| unsafe { std::mem::transmute::<usize, NtQsi>(p) })
}

impl ProcTimes {
    /// The program (not the game, not FrameLens, not Windows' own idle and
    /// system entries) that used the most CPU since last time, as a percent
    /// of the whole CPU.
    fn busiest(&mut self, game: u32) -> Option<(String, f64)> {
        let f = ntqsi()?;
        let mut buf: Vec<u8> = vec![0; 512 * 1024];
        let mut len = 0u32;
        let mut tries = 0;
        loop {
            let st = unsafe { f(5, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut len) };
            if st == 0 {
                break;
            }
            tries += 1;
            if st as u32 != 0xC000_0004 || tries > 4 {
                return None;
            }
            buf = vec![0; (len as usize).max(buf.len() * 2) + 65536];
        }
        let own = std::process::id();
        let mut cur: HashMap<u32, (String, i64)> = HashMap::new();
        let mut off = 0usize;
        loop {
            if off + 88 > buf.len() {
                break;
            }
            let rd32 = |o: usize| u32::from_le_bytes(buf[off + o..off + o + 4].try_into().unwrap());
            let rd64 = |o: usize| i64::from_le_bytes(buf[off + o..off + o + 8].try_into().unwrap());
            let next = rd32(0) as usize;
            let user = rd64(40);
            let kernel = rd64(48);
            let name_len = u16::from_le_bytes(buf[off + 56..off + 58].try_into().unwrap()) as usize;
            let name_ptr = rd64(64) as usize;
            let pid = rd64(80) as u32;
            // the name sits inside the same buffer: read it only if it does
            let (lo, hi) = (buf.as_ptr() as usize, buf.as_ptr() as usize + buf.len());
            let name = if name_ptr != 0 && name_len > 0 && name_len < 1024 && name_ptr >= lo && name_ptr + name_len <= hi {
                let w = unsafe { std::slice::from_raw_parts(name_ptr as *const u16, name_len / 2) };
                String::from_utf16_lossy(w)
            } else {
                String::new()
            };
            if pid != 0 && !name.is_empty() {
                cur.insert(pid, (name, user + kernel));
            }
            if next == 0 {
                break;
            }
            off += next;
        }
        let elapsed = self.at.map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0);
        let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
        let mut best: Option<(String, f64)> = None;
        if elapsed > 0.2 {
            for (pid, (name, t)) in &cur {
                if *pid == game || *pid == own || *pid == 4 {
                    continue;
                }
                let lower = name.to_lowercase();
                if ["system", "registry", "memory compression", "secure system", "idle"].contains(&lower.as_str())
                    || lower.starts_with("presentmon") {
                    continue;
                }
                let Some((_, pt)) = self.prev.get(pid) else { continue };
                // CPU time is in 100 ns steps
                let pct = ((t - pt).max(0) as f64 / 1e7) / (elapsed * cpus) * 100.0;
                if best.as_ref().map_or(true, |b| pct > b.1) {
                    best = Some((name.clone(), pct));
                }
            }
        }
        self.prev = cur;
        self.at = Some(Instant::now());
        best
    }
}
