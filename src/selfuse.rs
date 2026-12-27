//! What FrameLens itself uses: memory and CPU, for FrameLens and the
//! PresentMon it starts. Read from Windows once a second, for these two
//! processes only, never the game.

use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct Use {
    pub fl_mb: f64,
    pub pm_mb: Option<f64>,
    pub fl_cpu: f64, // % of the whole processor
    pub pm_cpu: Option<f64>,
    pub mem: Vec<f32>, // the last 60 seconds, both together
    pub cpu: Vec<f32>,
    pub peak_mb: f64,
    pub fl_gpu: Option<f64>, // % of the GPU's busiest engine (None: Windows doesn't say)
    pub pm_gpu: Option<f64>,
    pub gpu: Vec<f32>,
}

impl Use {
    pub fn mb(&self) -> f64 {
        self.fl_mb + self.pm_mb.unwrap_or(0.0)
    }
    pub fn cpu_pct(&self) -> f64 {
        self.fl_cpu + self.pm_cpu.unwrap_or(0.0)
    }
    pub fn gpu_pct(&self) -> Option<f64> {
        self.fl_gpu.map(|g| g + self.pm_gpu.unwrap_or(0.0))
    }
}

static NOW: Mutex<Option<Use>> = Mutex::new(None);

pub fn now() -> Option<Use> {
    NOW.lock().unwrap().clone()
}

/// Memory (working set, MB) and total CPU time (100 ns units) of a process.
unsafe fn sample(h: windows_sys::Win32::Foundation::HANDLE) -> Option<(f64, u64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::ProcessStatus::*;
    use windows_sys::Win32::System::Threading::*;
    let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
    m.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    if K32GetProcessMemoryInfo(h, &mut m, m.cb) == 0 {
        return None;
    }
    let (mut a, mut b, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) = std::mem::zeroed();
    if GetProcessTimes(h, &mut a, &mut b, &mut k, &mut u) == 0 {
        return None;
    }
    let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    Some((m.WorkingSetSize as f64 / 1048576.0, t(k) + t(u)))
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::*;
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
        let me = GetCurrentProcess();
        let (mut last_me, mut last_pm, mut last_t): (Option<u64>, Option<(u32, u64)>, Instant) = (None, None, Instant::now());
        let mut cur = Use::default();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let dt = last_t.elapsed().as_secs_f64().max(0.001);
            last_t = Instant::now();
            let pct = |d: u64| d as f64 / (dt * 1e7 * cores) * 100.0;
            if let Some((mb, t)) = sample(me) {
                cur.fl_mb = mb;
                cur.fl_cpu = last_me.map_or(0.0, |l| pct(t.saturating_sub(l)));
                last_me = Some(t);
            }
            // PresentMon: FrameLens's own helper, so its share counts too
            let pid = crate::PM_PID.load(std::sync::atomic::Ordering::Relaxed);
            let h = if pid != 0 { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) } else { std::ptr::null_mut() };
            if !h.is_null() {
                if let Some((mb, t)) = sample(h) {
                    cur.pm_mb = Some(mb);
                    cur.pm_cpu = Some(match last_pm { Some((p, l)) if p == pid => pct(t.saturating_sub(l)), _ => 0.0 });
                    last_pm = Some((pid, t));
                }
                CloseHandle(h);
            } else {
                cur.pm_mb = None;
                cur.pm_cpu = None;
                last_pm = None;
            }
            // GPU: Windows' per app counters, read with the GPU's other readings
            let (g, pg) = crate::winsens::own_gpu();
            cur.fl_gpu = g;
            cur.pm_gpu = pg;
            cur.peak_mb = cur.peak_mb.max(cur.mb());
            cur.mem.push(cur.mb() as f32);
            cur.cpu.push(cur.cpu_pct() as f32);
            cur.gpu.push(cur.gpu_pct().unwrap_or(0.0) as f32);
            if cur.mem.len() > 60 {
                cur.mem.remove(0);
                cur.cpu.remove(0);
            }
            if cur.gpu.len() > 60 {
                cur.gpu.remove(0);
            }
            *NOW.lock().unwrap() = Some(cur.clone());
        }
    });
}

/// Put text on the clipboard.
pub fn copy(text: &str) -> bool {
    unsafe {
        use windows_sys::Win32::System::DataExchange::*;
        use windows_sys::Win32::System::Memory::*;
        let w: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let h = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
        if h.is_null() {
            CloseClipboard();
            return false;
        }
        let p = GlobalLock(h) as *mut u16;
        if p.is_null() {
            windows_sys::Win32::Foundation::GlobalFree(h);
            CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
        GlobalUnlock(h);
        // CF_UNICODETEXT; once taken, the memory is Windows' own, else it's ours to free
        let ok = SetClipboardData(13, h as _) != std::ptr::null_mut();
        if !ok {
            windows_sys::Win32::Foundation::GlobalFree(h);
        }
        CloseClipboard();
        ok
    }
}
