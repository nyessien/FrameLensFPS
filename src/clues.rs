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

// Causes keep their numbers, so stutters saved in History and benchmark runs
// keep meaning the same. 0 (loading or shader compiling, before 1.0.5) is now
// split into 6 (shaders) and 7 (streaming); new stutters never get 0.
pub const N_CAUSES: usize = 10;
pub const CAUSES: [&str; N_CAUSES] = ["Loading or shader compiling", "Another app busy", "VRAM full or spilling",
                                      "GPU slowing down", "CPU limited", "Unknown",
                                      "Shader compiling", "Streaming the world", "Engine clean-up", "Windows or a driver"];
/// The same, as short tags (the frame pacing panel's stutter marks).
pub const CAUSE_TAGS: [&str; N_CAUSES] = ["LOADING", "OTHER APP", "VRAM SPILL", "GPU SLOWING", "CPU", "UNKNOWN",
                                          "SHADERS", "STREAMING", "CLEAN-UP", "SYSTEM"];
pub const CAUSE_RGB: [u32; N_CAUSES] = [0xCE93D8, 0xFFB74D, 0xFF8A65, 0xFF5252, 0x4FC3F7, 0x8B98A5,
                                        0xCE93D8, 0x81C784, 0xFFF176, 0xF48FB1];

/// A saved cause number, made safe to look up (anything unknown is Unknown).
pub fn cause_ix(c: u8) -> usize {
    if (c as usize) < N_CAUSES { c as usize } else { 5 }
}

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
        6 => "Usually fades as the game builds its shader cache: common in the first minutes or after a driver update".into(),
        7 => "The game setting up the area ahead: it keeps happening as you move; a fast SSD helps, settings rarely do".into(),
        8 => "The game clearing out unused objects on a timer: built into the game, nothing to change on your PC".into(),
        9 => "Windows or a driver held the game up: if it keeps happening, check audio, network or USB drivers".into(),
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
    ram_used: Option<f64>,      // GB
    shared: Option<f64>,        // the card's shared (overflow) memory in use, GB
}

/// What the clues remember about the game in front: when it started, its
/// lowest shared memory use (its normal level) and when its recent stutters
/// with the GPU idle came, to spot a regular rhythm.
#[derive(Default)]
struct GameState {
    pid: u32,
    since: Option<Instant>,
    shared_base: Option<f64>,
    idle_stutters: VecDeque<Instant>,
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
    let mut gs = GameState::default();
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
                ram_used: r.ram_used,
                shared: crate::winsens::shared_gb(),
            };
            // a new game starts its clock again; a moment with no game found
            // (a loading screen, the window behind another) keeps it
            if game != 0 && game != gs.pid {
                gs = GameState { pid: game, since: Some(Instant::now()), ..Default::default() };
            }
            if let Some(sh) = s.shared {
                gs.shared_base = Some(gs.shared_base.map_or(sh, |b| b.min(sh)));
            }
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
            let (cause, evidence) = if on { decide(&e, &ring, &mut gs, Instant::now()) } else { (5, String::new()) };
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

/// How long after a game starts a stutter with the GPU idle and the disk
/// quiet counts as shader compiling (after that, new objects being set up).
const SHADER_WINDOW: Duration = Duration::from_secs(15 * 60);

/// A regular rhythm: the last three stutters with the GPU idle came at gaps of
/// 8 to 120 s that differ by no more than 10% (an engine's timed clean-up).
fn rhythm(times: &VecDeque<Instant>) -> Option<f64> {
    if times.len() < 3 {
        return None;
    }
    let n = times.len();
    let g1 = times[n - 2].duration_since(times[n - 3]).as_secs_f64();
    let g2 = times[n - 1].duration_since(times[n - 2]).as_secs_f64();
    let ok = |g: f64| (8.0..=120.0).contains(&g);
    (ok(g1) && ok(g2) && (g1 - g2).abs() <= 0.10 * g1.max(g2)).then(|| (g1 + g2) / 2.0)
}

/// The most likely cause, in order: the game's own work with the GPU idle
/// (shaders, streaming or clean-up), another app, VRAM, the GPU slowing down,
/// Windows or a driver, the CPU, unknown.
fn decide(e: &crate::frames::StutterEvent, ring: &VecDeque<Sample>, gs: &mut GameState, now_t: Instant) -> (u8, String) {
    let now = ring.back().cloned().unwrap_or_default();
    let ms = e.ms;
    let (cb, gb) = (e.cpu_busy, e.gpu_busy);
    // the GPU had almost nothing to do while the CPU was stuck on that frame
    let gpu_idle = gb.is_finite() && gb < 0.3 * ms;
    let cpu_stuck = cb.is_finite() && cb >= 0.7 * ms;
    // the disk busy now or a second ago
    let disk = ring.iter().rev().take(2).filter_map(|s| s.disk_read).fold(0.0f64, f64::max);
    let gpu_low = now.gpu_util.map_or(false, |u| u < 50.0);
    // (the GPU's use only counts when PresentMon didn't give the CPU's time)
    if gpu_idle && (cpu_stuck || disk >= 40.0 || (!cb.is_finite() && gpu_low)) {
        let mut ev = format!("GPU busy {gb:.0} of {ms:.0} ms");
        gs.idle_stutters.push_back(now_t);
        while gs.idle_stutters.len() > 3 {
            gs.idle_stutters.pop_front();
        }
        // streaming: the disk reading, or memory use climbing over the last seconds
        let ram: Vec<f64> = ring.iter().filter_map(|s| s.ram_used).collect();
        let ram_up = match (ram.first(), ram.last()) { (Some(a), Some(b)) if ram.len() >= 2 => b - a, _ => 0.0 };
        if disk >= 40.0 || ram_up >= 0.25 {
            if disk >= 40.0 {
                ev += &format!(", disk read {disk:.0} MB/s");
            }
            if ram_up >= 0.25 {
                ev += &format!(", RAM up {ram_up:.1} GB");
            }
            return (7, ev);
        }
        if let Some(g) = rhythm(&gs.idle_stutters) {
            return (8, format!("every {g:.0} s (3 in a row), {ev}, disk quiet"));
        }
        let early = gs.since.map_or(true, |t| now_t.duration_since(t) < SHADER_WINDOW);
        if early {
            let mins = gs.since.map_or(0, |t| now_t.duration_since(t).as_secs() / 60);
            return (6, format!("{ev}, disk quiet, {} into the session", if mins == 0 { "under a minute".to_string() } else { format!("{mins} min") }));
        }
        return (7, format!("{ev}, disk quiet, late in the session: likely new objects being set up"));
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
        // spilling: nearly full, and the card borrowing system memory well
        // past its normal level this session
        if let (Some(sh), Some(base)) = (now.shared, gs.shared_base) {
            if t > 0.0 && u / t >= 0.90 && sh - base >= 0.5 {
                return (2, format!("VRAM {u:.1} of {t:.0} GB, shared memory up {:.1} GB", sh - base));
            }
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
    // neither the CPU nor the GPU was working for most of that frame: the
    // game was held up from outside
    if cb.is_finite() && gb.is_finite() && cb < 0.3 * ms && gb < 0.3 * ms {
        return (9, format!("CPU busy {cb:.0} ms, GPU busy {gb:.0} ms of {ms:.0} ms: the game was held up"));
    }
    if cb.is_finite() && gb.is_finite() && cb > gb * 1.2 {
        return (4, format!("CPU busy {cb:.1} ms, GPU busy {gb:.1} ms"));
    }
    (5, "none of the clues matched".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(ms: f32, cb: f32, gb: f32) -> crate::frames::StutterEvent {
        crate::frames::StutterEvent { pid: 1, unix_ms: 0, ms, cpu_busy: cb, gpu_busy: gb }
    }
    fn ring(disk: f64, ram: [f64; 2], vram: (f64, f64), shared: f64) -> VecDeque<Sample> {
        let mut r = VecDeque::new();
        for k in 0..2 {
            r.push_back(Sample { gpu_util: Some(95.0), vram: Some(vram), disk_read: Some(disk), ram_used: Some(ram[k]), shared: Some(shared), ..Default::default() });
        }
        r
    }

    #[test]
    fn causes() {
        let t0 = Instant::now();
        let mut gs = GameState { pid: 1, since: Some(t0), shared_base: Some(0.2), ..Default::default() };
        let quiet = ring(2.0, [10.0, 10.0], (8.0, 16.0), 0.2);
        // GPU idle, CPU stuck, disk quiet, early: shaders
        assert_eq!(decide(&ev(60.0, 55.0, 3.0), &quiet, &mut gs, t0 + Duration::from_secs(30)).0, 6);
        // the disk busy: streaming
        assert_eq!(decide(&ev(60.0, 55.0, 3.0), &ring(180.0, [10.0, 10.0], (8.0, 16.0), 0.2), &mut gs, t0 + Duration::from_secs(300)).0, 7);
        // RAM climbing: streaming
        assert_eq!(decide(&ev(60.0, 55.0, 3.0), &ring(2.0, [10.0, 10.5], (8.0, 16.0), 0.2), &mut gs, t0 + Duration::from_secs(400)).0, 7);
        // a regular rhythm: three at 30 s gaps (late, disk quiet)
        let mut g2 = GameState { pid: 1, since: Some(t0), ..Default::default() };
        let late = t0 + Duration::from_secs(1800);
        decide(&ev(30.0, 28.0, 2.0), &quiet, &mut g2, late);
        decide(&ev(30.0, 28.0, 2.0), &quiet, &mut g2, late + Duration::from_secs(30));
        assert_eq!(decide(&ev(30.0, 28.0, 2.0), &quiet, &mut g2, late + Duration::from_secs(61)).0, 8);
        // the same but irregular and late: streaming (objects being set up)
        let mut g3 = GameState { pid: 1, since: Some(t0), ..Default::default() };
        decide(&ev(30.0, 28.0, 2.0), &quiet, &mut g3, late);
        decide(&ev(30.0, 28.0, 2.0), &quiet, &mut g3, late + Duration::from_secs(12));
        assert_eq!(decide(&ev(30.0, 28.0, 2.0), &quiet, &mut g3, late + Duration::from_secs(61)).0, 7);
        // both short: held up from outside
        assert_eq!(decide(&ev(40.0, 4.0, 5.0), &ring(0.0, [10.0, 10.0], (8.0, 16.0), 0.2), &mut gs, t0).0, 9);
        // VRAM spilling: 91% full and shared memory 0.8 GB over its normal level
        assert_eq!(decide(&ev(40.0, 10.0, 30.0), &ring(0.0, [10.0, 10.0], (14.6, 16.0), 1.0), &mut gs, t0).0, 2);
        // CPU limited
        assert_eq!(decide(&ev(40.0, 30.0, 20.0), &ring(0.0, [10.0, 10.0], (8.0, 16.0), 0.2), &mut gs, t0).0, 4);
        // GPU busy the whole frame, nothing else: unknown
        assert_eq!(decide(&ev(40.0, 20.0, 38.0), &ring(0.0, [10.0, 10.0], (8.0, 16.0), 0.2), &mut gs, t0).0, 5);
        assert_eq!(cause_ix(42), 5);
    }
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
