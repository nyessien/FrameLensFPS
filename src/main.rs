// FrameLens FPS (Rust test): a small always on top overlay that shows the
// FPS of the game in front, from PresentMon.
//
// Safety rules (same as FrameLens): it never opens the game's process, never
// reads or writes its memory, injects nothing and uses no drivers. It only
// reads PresentMon's frame list (Windows' own ETW events) and asks Windows
// which window is in front.

#![windows_subsystem = "windows"]

mod alerts;
mod autostart;
mod fansrc;
mod polish;
mod draw;
mod frames;
mod history;
mod bench;
mod art;
mod clues;
mod apps;
mod patches;
mod games;
mod winsens;
mod amd;
mod intel;
mod hwchange;
mod hud;
mod overlay;
mod rtss;
mod sensors;
mod settings;
mod net;
mod gamesettings;
mod numbers;
mod selfuse;
mod screen;
mod tech;
mod upmode;
mod online;
mod nvdrs;
mod update;
mod tuning;

use std::collections::HashMap;
use std::ffi::c_void;
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::FromRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::Pipes::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const APP: &str = "FrameLens FPS";
pub const VERSION: &str = "1.0.6";

/// The process whose window is in front.
pub fn foreground_pid() -> u32 {
    unsafe {
        let mut pid = 0u32;
        let h = GetForegroundWindow();
        if !h.is_null() {
            GetWindowThreadProcessId(h, &mut pid);
        }
        pid
    }
}

/// A game's proper name: its main window's title (e.g. "Gears of War: E-Day"),
/// else its program name with the words split ("GearsofWarEDay").
pub fn game_title(pid: u32, exe: &str) -> String {
    static CACHE: OnceLock<Mutex<HashMap<u32, (String, Instant)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some((t, at)) = cache.lock().unwrap().get(&pid) {
        if at.elapsed() < Duration::from_secs(5) {
            return t.clone();
        }
    }
    struct Find {
        pid: u32,
        title: String,
    }
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        let f = &mut *(lp as *mut Find);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == f.pid && IsWindowVisible(h) != 0 && GetWindow(h, GW_OWNER).is_null() {
            let mut buf = [0u16; 256];
            // InternalGetWindowText reads the title Windows already has; GetWindowText
            // would ask the game's window, and a game busy loading can keep that
            // waiting (and the overlay with it)
            let n = windows_sys::Win32::UI::WindowsAndMessaging::InternalGetWindowText(h, buf.as_mut_ptr(), 256);
            if n > 0 {
                let t = String::from_utf16_lossy(&buf[..n as usize]);
                if t.len() > f.title.len() {
                    f.title = t;
                }
            }
        }
        1
    }
    let mut find = Find { pid, title: String::new() };
    unsafe { EnumWindows(Some(each), &mut find as *mut Find as LPARAM) };
    let mut title = find.title.trim().to_string();
    if title.is_empty() {
        // no window title yet (still loading): the launcher's name for the game
        let key = crate::history::key_of(exe);
        if let Some(g) = crate::games::list().iter().find(|g| !g.launcher.is_empty() && g.exes.iter().any(|e| *e == key)) {
            title = g.title.clone();
        }
    }
    if title.is_empty() {
        let stem = exe.trim_end_matches(".exe").trim_end_matches(".EXE");
        let mut out = String::new();
        let cs: Vec<char> = stem.chars().collect();
        for (i, c) in cs.iter().enumerate() {
            // "GearsofWarEDay" -> "Gearsof War E Day"; "CS2" stays
            let next_lower = cs.get(i + 1).map_or(false, |n| n.is_lowercase());
            if i > 0 && c.is_uppercase() && (cs[i - 1].is_lowercase() || (cs[i - 1].is_uppercase() && next_lower)) {
                out.push(' ');
            }
            out.push(if *c == '_' || *c == '-' { ' ' } else { *c });
        }
        title = out;
    }
    cache.lock().unwrap().insert(pid, (title.clone(), Instant::now()));
    title
}

/// The size of the game's main window (its drawing area), read from the
/// window itself: the game process is never opened.
pub fn game_window_size(pid: u32) -> Option<(i32, i32)> {
    struct Find {
        pid: u32,
        best: (i32, i32),
    }
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        let f = &mut *(lp as *mut Find);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == f.pid && IsWindowVisible(h) != 0 && GetWindow(h, GW_OWNER).is_null() {
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if GetClientRect(h, &mut r) != 0 {
                let (w, hh) = (r.right - r.left, r.bottom - r.top);
                if w * hh > f.best.0 * f.best.1 {
                    f.best = (w, hh);
                }
            }
        }
        1
    }
    let mut find = Find { pid, best: (0, 0) };
    unsafe { EnumWindows(Some(each), &mut find as *mut Find as LPARAM) };
    (find.best.0 >= 320 && find.best.1 >= 200).then_some(find.best)
}

// ---- frame data from PresentMon ---------------------------------------------

pub fn readings() -> &'static Mutex<sensors::Readings> {
    static R: OnceLock<Mutex<sensors::Readings>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(sensors::Readings::default()))
}

/// Sensors twice a second, on their own thread (never slows the overlay).
fn sensor_thread() {
    let mut s = sensors::Sampler::new();
    loop {
        let mut r = s.read();
        // testing only: FLFPS_DEMO fills in a typical gaming PC's readings,
        // for pictures of the window and overlay
        if crate::testenv("FLFPS_DEMO").is_ok() {
            let w = |b: f64, d: f64| b + d * ((std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |t| t.as_millis()) % 1000) as f64 / 1000.0);
            r.gpu_util = Some(w(96.0, 2.0)); r.gpu_temp = Some(64.0); r.gpu_hot = Some(73.0); r.gpu_mem_t = Some(70.0);
            r.vram_used = Some(11.2); r.vram_total = Some(16.0); r.gpu_power = Some(w(316.0, 6.0)); r.pin_v = Some(12.08);
            r.gpu_clk = Some(2752.0); r.mem_clk = Some(15002.0); r.gpu_fan = Some(41.0);
            r.cpu_util = Some(w(37.0, 3.0)); r.cpu_max = Some(w(81.0, 5.0)); r.cpu_temp = Some(71.0); r.cpu_power = Some(82.0);
            r.cpu_clk = Some(5250.0); r.cpu_clk_avg = Some(4980.0); r.cpu_v = Some(1.18); r.gpu_v = Some(1.05);
            r.ram_used = Some(18.6); r.ram_total = Some(32.0); r.ram_temp = Some(41.0); r.ram_read = Some(61.0); r.ram_write = Some(48.0);
            r.ssd_temp = Some(52.0); r.ssd_read = Some(120.0); r.ssd_write = Some(14.0); r.ssd_act = Some(3.0);
            r.sys_pwr = Some(462.0); r.ping = Some(18.0);
            let mut hw = sensors::hardware().lock().unwrap();
            hw.gpu_full = "NVIDIA GeForce RTX 5080".into();
            hw.gpu_vram_gb = Some(16.0);
            hw.gpu_power_limit = Some(360.0);
            hw.cpu_full = "AMD Ryzen 7 9800X3D".into();
            hw.cpu_cores = 8;
            hw.cpu_threads = 16;
        }
        tuning::observe(&r);
        *readings().lock().unwrap() = r;
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn set_status(s: &str) {
    frames::shared().lock().unwrap().status = s.to_string();
    log(s);
}

/// Write a file so a crash or power cut mid-save can't leave it empty or half
/// written: the new text goes to a side file first, then takes the old one's
/// place in one step (Windows replaces it whole).
pub fn write_safe(path: &std::path::Path, data: impl AsRef<[u8]>) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".new");
    let tmp = std::path::PathBuf::from(tmp);
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data.as_ref())?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

/// A diagnostics file: %APPDATA%\FrameLens FPS\debug.txt
pub fn log(msg: &str) {
    static START: OnceLock<Instant> = OnceLock::new();
    let t = START.get_or_init(Instant::now).elapsed().as_secs_f64();
    let Ok(a) = std::env::var("APPDATA") else { return };
    let dir = PathBuf::from(a).join("FrameLens FPS");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("debug.txt")) {
        let _ = writeln!(f, "{t:8.2}s  {msg}");
    }
}

/// Lines of text from PresentMon, whatever its encoding: PresentMon 2.6
/// writes UTF-16 (it starts with a byte order mark), older ones UTF-8.
struct Lines {
    src: File,
    utf16: Option<bool>, // None until the first bytes say which
    pend: Vec<u8>,
    text: String,
}

impl Lines {
    fn next_line(&mut self) -> Option<String> {
        loop {
            if let Some(i) = self.text.find('\n') {
                let line: String = self.text.drain(..=i).collect();
                return Some(line.trim_end_matches(['\r', '\n']).to_string());
            }
            let mut buf = [0u8; 65536];
            let n = self.src.read(&mut buf).ok()?;
            if n == 0 {
                return None; // PresentMon closed the pipe
            }
            self.pend.extend_from_slice(&buf[..n]);
            if self.utf16.is_none() {
                if self.pend.len() < 2 {
                    continue;
                }
                log(&format!("first bytes: {:?}", &self.pend[..self.pend.len().min(80)]));
                if self.pend.starts_with(&[0xFF, 0xFE]) {
                    self.utf16 = Some(true);
                    self.pend.drain(..2);
                } else {
                    self.utf16 = Some(false);
                    if self.pend.starts_with(&[0xEF, 0xBB, 0xBF]) {
                        self.pend.drain(..3);
                    }
                }
            }
            if self.utf16 == Some(true) {
                let mut even = self.pend.len() & !1;
                let mut units: Vec<u16> = self.pend[..even]
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                // keep half of a surrogate pair for the next read
                if let Some(&u) = units.last() {
                    if (0xD800..0xDC00).contains(&u) {
                        units.pop();
                        even -= 2;
                    }
                }
                self.text.push_str(&String::from_utf16_lossy(&units));
                self.pend.drain(..even);
            } else {
                // up to the last newline, so a split character waits for the rest
                if let Some(i) = self.pend.iter().rposition(|&b| b == b'\n') {
                    let chunk: Vec<u8> = self.pend.drain(..=i).collect();
                    self.text.push_str(&String::from_utf8_lossy(&chunk));
                }
            }
        }
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// PresentMon*.exe next to this app, or in FrameLens' own data folder.
fn find_presentmon() -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            dirs.push(d.to_path_buf());
        }
    }
    if let Ok(a) = std::env::var("APPDATA") {
        dirs.push(PathBuf::from(a).join("FrameLens"));
    }
    for d in dirs {
        let mut hits: Vec<PathBuf> = std::fs::read_dir(&d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
                n.starts_with("presentmon") && n.ends_with(".exe")
            })
            .collect();
        hits.sort();
        if let Some(p) = hits.pop() {
            // remove the "downloaded from the internet" mark so it starts quietly
            let mut zone = p.clone().into_os_string();
            zone.push(":Zone.Identifier");
            let _ = std::fs::remove_file(zone);
            return Some(p);
        }
    }
    None
}

/// A job that ends PresentMon when this app closes (even if it crashes).
fn kill_on_close_job() -> HANDLE {
    unsafe {
        let job = CreateJobObjectW(null(), null());
        if job.is_null() {
            return job;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        job
    }
}

fn reader_thread(exe: PathBuf) {
    let job = kill_on_close_job();
    // PC latency needs --track_pc_latency (PresentMon 2.3+). An older
    // PresentMon refuses the option and quits, and with some versions it
    // never gets going: then it runs without it (latency then comes from
    // PresentMon's display latency).
    // A single failed start (another tool tracking at the same time, the PC
    // waking up) no longer switches PC latency off for good: only two failed
    // starts in a row do, and even then it is tried again 10 minutes later.
    // Only PresentMon quitting by itself counts as a failed start: going quiet
    // on an idle desktop (nothing drawing) and being stopped by FrameLens don't.
    let mut pcl = true;
    let mut fails = 0u32;
    let mut dropped: Option<std::time::Instant> = None;
    loop {
        let (res, started) = run_presentmon(&exe, job, pcl);
        if let Err(e) = res {
            set_status(&e);
        }
        let stopped_by_us = PM_KILLED.swap(false, std::sync::atomic::Ordering::Relaxed);
        let reflex_only = settings::get().lat_from == 1;
        if started || stopped_by_us {
            if started {
                fails = 0;
            }
        } else if pcl {
            // twice in a row: this PresentMon can't track PC latency. Stop
            // asking; try again when a game starts or after 10 minutes
            fails += 1;
            if fails >= 2 {
                pcl = false;
                dropped = Some(std::time::Instant::now());
                log(if reflex_only {
                    "PresentMon quit twice when asked to track PC latency: running without it for now (latency set to REFLEX, so it shows -- until then)"
                } else {
                    "PresentMon quit twice when asked to track PC latency: running without it for now (latency from display latency)"
                });
            } else {
                log("PresentMon quit when asked to track PC latency: trying again with it");
            }
        }
        let asked = PM_TRY_PCL.swap(false, std::sync::atomic::Ordering::Relaxed);
        if !pcl && (asked || dropped.map_or(false, |t| t.elapsed() >= Duration::from_secs(600))) {
            pcl = true;
            fails = 0;
            log("trying PC latency tracking again");
        }
        std::thread::sleep(Duration::from_secs(3)); // PresentMon stopped: start it again
    }
}

/// Set when FrameLens itself ended PresentMon (the watchdog or a restart), so
/// the end isn't taken for PresentMon refusing PC latency tracking.
static PM_KILLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Start PresentMon with PC latency tracking now, if it's running without it.
pub fn need_pcl_now(why: &str) {
    if PM_NO_PCL_SINCE.load(std::sync::atomic::Ordering::Relaxed) > 0 {
        restart_presentmon(&format!("trying PC latency tracking again: {why}"));
    }
}

/// Set when PresentMon is restarted on purpose: the next start tries PC latency again.
static PM_TRY_PCL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// PresentMon's process id while it runs (0 when not running).
pub(crate) static PM_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// When PresentMon last started without PC latency tracking (seconds since
/// the app started, 0 if it is running with it).
static PM_NO_PCL_SINCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Ends the running PresentMon so the reader starts a fresh one (after the
/// PC wakes from sleep, or to try PC latency tracking again). Only ever
/// ends FrameLens' own PresentMon.
pub fn restart_presentmon(why: &str) {
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    let pid = PM_PID.load(std::sync::atomic::Ordering::Relaxed);
    if pid == 0 {
        return;
    }
    log(&format!("restarting PresentMon: {why}"));
    PM_TRY_PCL.store(true, std::sync::atomic::Ordering::Relaxed);
    PM_KILLED.store(true, std::sync::atomic::Ordering::Relaxed);
    unsafe {
        let p = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !p.is_null() {
            TerminateProcess(p, 0);
            CloseHandle(p);
        }
    }
}

/// Every minute: if PresentMon has been running without PC latency
/// tracking for 10 minutes and no game is in front, start it afresh so it
/// tries with PC latency again (never during a game).
/// Also tries again as soon as a new game starts (a second's gap at its start,
/// never in the middle of play).
fn pcl_retry_thread() {
    std::thread::spawn(|| {
        let mut last_game = String::new();
        let mut ticks = 0u32;
        loop {
            std::thread::sleep(Duration::from_secs(5));
            ticks += 1;
            let since = PM_NO_PCL_SINCE.load(std::sync::atomic::Ordering::Relaxed);
            let game = frames::current(0.0).0.map(|f| f.exe).unwrap_or_default();
            if !game.is_empty() && game != last_game && since > 0 {
                need_pcl_now(&format!("{game} started"));
            } else if ticks % 12 == 0 && since > 0 && uptime_secs().saturating_sub(since) >= 600 && game.is_empty() {
                restart_presentmon("trying PC latency tracking again while no game is running");
            }
            last_game = game;
        }
    });
}

fn uptime_secs() -> u64 {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_secs().max(1)
}

/// Ends PresentMon if it hasn't sent its column line within 30 s, and frees
/// the wait for it to open the pipe.
fn watchdog(proc_handle: usize, pipe_name: String, started: Arc<std::sync::atomic::AtomicBool>) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        if !started.load(std::sync::atomic::Ordering::Relaxed) {
            unsafe {
                // still running (just nothing drawing yet): ending it is FrameLens' doing
                if windows_sys::Win32::System::Threading::WaitForSingleObject(proc_handle as HANDLE, 0) == 0x102 {
                    PM_KILLED.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                windows_sys::Win32::System::Threading::TerminateProcess(proc_handle as HANDLE, 1);
                let h = CreateFileW(wide(&pipe_name).as_ptr(), 0x4000_0000, 0, null(), OPEN_EXISTING, 0,
                                    null_mut());
                if h != INVALID_HANDLE_VALUE {
                    CloseHandle(h);
                }
            }
        }
    });
}

fn run_presentmon(exe: &PathBuf, job: HANDLE, pcl: bool) -> (Result<(), String>, bool) {
    let started = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let r = run_presentmon_inner(exe, job, pcl, started.clone());
    PM_PID.store(0, std::sync::atomic::Ordering::Relaxed);
    (r, started.load(std::sync::atomic::Ordering::Relaxed))
}

fn run_presentmon_inner(exe: &PathBuf, job: HANDLE, pcl: bool,
                        started: Arc<std::sync::atomic::AtomicBool>) -> Result<(), String> {
    // PresentMon writes its CSV into a private named pipe (on some PCs it
    // writes nothing to standard output)
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let name = format!(r"\\.\pipe\FrameLensFPS-{}-{}", std::process::id(), stamp);
    let wname = wide(&name);
    let pipe = unsafe {
        CreateNamedPipeW(
            wname.as_ptr(),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            1,
            0,
            1 << 20,
            0,
            null::<SECURITY_ATTRIBUTES>(),
        )
    };
    if pipe == INVALID_HANDLE_VALUE {
        return Err("Could not open a pipe for PresentMon".into());
    }
    set_status("Starting PresentMon");
    log(&format!("starting {}{}", exe.display(), if pcl { " with PC latency" } else { "" }));
    let mut args = vec!["--output_file", &name, "--no_console_stats", "--stop_existing_session",
                        "--session_name", "FrameLensFPS", "--exclude", "dwm.exe"];
    if pcl {
        // Reflex PC latency, and Intel XeLL's own latency (PresentMon's app
        // timing): both only read from the event trace, never from the game.
        // Dropped together with PC latency if PresentMon refuses them
        args.push("--track_pc_latency");
        args.push("--track_app_timing");
    }
    let child = Command::new(exe)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            unsafe { CloseHandle(pipe) };
            return Err(format!("PresentMon did not start: {e}"));
        }
    };
    unsafe {
        use std::os::windows::io::AsRawHandle;
        AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE);
        PM_PID.store(child.id(), std::sync::atomic::Ordering::Relaxed);
        PM_NO_PCL_SINCE.store(if pcl { 0 } else { uptime_secs() }, std::sync::atomic::Ordering::Relaxed);
        watchdog(child.as_raw_handle() as usize, name.clone(), started.clone());
    }
    // wait for PresentMon to open the pipe
    let ok = unsafe { ConnectNamedPipe(pipe, null_mut()) };
    if ok == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
        unsafe { CloseHandle(pipe) };
        let _ = child.kill();
        return Err("PresentMon did not open its output".into());
    }
    set_status("Waiting for a game");
    let file = unsafe { File::from_raw_handle(pipe as *mut c_void) };
    let mut reader = Lines { src: file, utf16: None, pend: Vec::new(), text: String::new() };
    let mut cols: Option<(usize, usize, usize)> = None; // app, pid, ms
    let mut lat_from = settings::get().lat_from;
    let mut lat_at = std::time::Instant::now();
    let mut xell_col: Option<usize> = None;
    let (mut pcl_col, mut disp_col, mut shown_col, mut type_col, mut sim_col) = (None, None, None, None, None);
    let mut until_col: Option<usize> = None;
    let (mut gb_col, mut cb_col, mut anim_col) = (None, None, None);
    let (mut sync_col, mut tear_col, mut mode_col) = (None, None, None);
    let (mut time_col, mut time_scale) = (None, 1.0f64);
    let mut rows = 0u64;
    while let Some(line) = reader.next_line() {
        let f: Vec<&str> = line.split(',').map(|c| c.trim()).collect();
        match cols {
            None => {
                if f.contains(&"Application") {
                    let at = |names: &[&str]| f.iter().position(|c| names.contains(c));
                    let app = at(&["Application"]);
                    let pid = at(&["ProcessID"]);
                    let ms = at(&["MsBetweenPresents", "msBetweenPresents", "FrameTime"]);
                    log(&format!("columns: {line}"));
                    pcl_col = at(&["MsPCLatency", "PCLatency"]);
                    xell_col = at(&["MsInstrumentedLatency", "InstrumentedLatency"]);
                    disp_col = at(&["MsDisplayLatency", "DisplayLatency"]);
                    // PresentMon 2.x often has no display latency column: then it is
                    // the CPU's work on the frame plus the wait from Present() to display
                    until_col = at(&["MsUntilDisplayed"]);
                    shown_col = at(&["MsBetweenDisplayChange", "msBetweenDisplayChange", "DisplayedTime"]);
                    type_col = at(&["FrameType"]);
                    sim_col = at(&["MsBetweenSimulationStart"]);
                    gb_col = at(&["MsGPUBusy", "GPUBusy", "msGPUActive", "MsGPUActive"]);
                    cb_col = at(&["MsCPUBusy", "CPUBusy"]);
                    anim_col = at(&["MsAnimationError", "AnimationError"]);
                    // how each frame reached the screen: what the game asks for
                    // (V-Sync), whether tearing is allowed, and the present mode
                    sync_col = at(&["SyncInterval"]);
                    tear_col = at(&["AllowsTearing"]);
                    mode_col = at(&["PresentMode"]);
                    // PresentMon's own clock for each frame, so the graph is evenly spaced
                    if let Some(c) = at(&["TimeInMs", "CPUStartTimeInMs"]) {
                        time_col = Some(c);
                    } else if let Some(c) = at(&["TimeInSeconds", "CPUStartTime"]) {
                        time_col = Some(c);
                        time_scale = 1000.0;
                    }
                    if let (Some(a), Some(p), Some(m)) = (app, pid, ms) {
                        cols = Some((a, p, m));
                        started.store(true, std::sync::atomic::Ordering::Relaxed);
                    } else {
                        let _ = child.kill();
                        return Err("Unrecognised PresentMon columns".into());
                    }
                }
            }
            Some((a, p, m)) => {
                let (Some(app), Some(pid), Some(ms)) = (f.get(a), f.get(p), f.get(m)) else { continue };
                let (Ok(pid), Ok(ms)) = (pid.parse::<u32>(), ms.parse::<f64>()) else { continue };
                if !(ms > 0.0 && ms < 5000.0) {
                    continue;
                }
                rows += 1;
                if rows == 1 {
                    log(&format!("first frame: {app} (pid {pid}) {ms} ms"));
                }
                // latency: NVIDIA Reflex PC latency when the game reports it,
                // else the time from the frame's start until it was shown
                let num = |c: Option<usize>| c.and_then(|c| f.get(c)).and_then(|v| v.parse::<f64>().ok())
                    .filter(|v| *v > 0.0 && *v < 2000.0);
                // latency: PC latency (Reflex and similar games), else display latency,
                // else worked out from the CPU's work plus the wait until shown
                let disp_lat = num(disp_col).or_else(|| match (num(cb_col), num(until_col)) {
                    (Some(c), Some(u)) => Some(c + u),
                    _ => None,
                });
                if lat_at.elapsed() >= Duration::from_secs(1) {
                    lat_from = settings::get().lat_from;
                    lat_at = std::time::Instant::now();
                }
                // measured latency from the game: Reflex (1) or Intel XeLL (3)
                let measured = num(pcl_col).map(|p| (p, 1u8)).or_else(|| num(xell_col).filter(|x| *x < 1000.0).map(|x| (x, 3u8)));
                let (lat, lat_src) = match (lat_from, measured, disp_lat) {
                    // MEASURED only: nothing ("--") when the game sends no
                    // Reflex or XeLL markers
                    (1, Some((p, s)), _) => (p as f32, s),
                    (1, None, _) => (f32::NAN, 0u8),
                    // PRESENTMON only
                    (2, _, Some(d)) => (d as f32, 2u8),
                    (2, _, None) => (f32::NAN, 0u8),
                    // AUTO
                    (_, Some((p, s)), _) => (p as f32, s),
                    (_, None, Some(d)) => (d as f32, 2u8),
                    _ => (f32::NAN, 0u8),
                };
                // which frames the game made itself and which were generated
                let t = type_col.and_then(|c| f.get(c)).map(|v| v.to_lowercase()).unwrap_or_default();
                // each new frame type PresentMon reports goes in the debug log once
                {
                    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
                    let mut s = SEEN.lock().unwrap();
                    if s.len() < 20 && !s.contains(&t) {
                        s.push(t.clone());
                        log(&format!("frame type seen: \"{t}\" ({app})"));
                    }
                }
                let kind = if t == "application" {
                    1
                } else if t.is_empty() || ["notset", "unspecified", "repeated", "na"].contains(&t.as_str()) {
                    0
                } else if ["fg", "afmf", "gen", "interp", "xefg", "dlss", "smooth"].iter().any(|h| t.contains(h)) {
                    2
                } else {
                    1
                };
                let nan = |c: Option<usize>| c.and_then(|c| f.get(c)).and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| *v > 0.0).unwrap_or(f32::NAN);
                // animation error keeps its sign: + shown too soon, - too late
                let anim = anim_col.and_then(|c| f.get(c)).and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| v.is_finite() && v.abs() < 1000.0).unwrap_or(f32::NAN);
                let pm = time_col.and_then(|c| f.get(c)).and_then(|v| v.parse::<f64>().ok())
                    .filter(|v| v.is_finite() && *v >= 0.0).map(|v| v * time_scale).unwrap_or(f64::NAN);
                let sync = sync_col.and_then(|c| f.get(c)).and_then(|v| v.parse::<i32>().ok()).filter(|v| (0..=4).contains(v)).map_or(255, |v| v as u8);
                let tear = tear_col.and_then(|c| f.get(c)).and_then(|v| v.parse::<i32>().ok()).map_or(255, |v| (v != 0) as u8);
                let mode = mode_col.and_then(|c| f.get(c)).map_or(0, |v| frames::present_kind(v));
                frames::push(pid, app, frames::Frame { ms: ms as f32, disp: nan(shown_col), kind, sim: nan(sim_col),
                                                       lat, gpu_busy: nan(gb_col), cpu_busy: nan(cb_col), end: 0.0, pm, anim, lat_src,
                                                       sync, tear, mode },
                             if kind == 2 { &t } else { "" });
            }
        }
    }
    let code = child.try_wait().ok().flatten().map(|c| c.to_string()).unwrap_or("running".into());
    let _ = child.kill();
    Err(format!("PresentMon stopped ({code}, {rows} frames)"))
}

fn message(text: &str) {
    let t = wide(text);
    let c = wide(APP);
    unsafe { MessageBoxW(null_mut(), t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONINFORMATION) };
}

/// Only one FrameLens at a time: another copy still running (say an older
/// version left in the tray) is asked to close, and ended if it doesn't
/// within a few seconds. Only FrameLens's own windows are looked for.
fn close_other_copies() {
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, BOOL};
    use windows_sys::Win32::System::Threading::{GetCurrentProcessId, OpenProcess, TerminateProcess, WaitForSingleObject,
                                                PROCESS_TERMINATE, PROCESS_SYNCHRONIZE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowThreadProcessId, PostMessageW};
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        let mut buf = [0u16; 64];
        let n = GetClassNameW(h, buf.as_mut_ptr(), 64);
        if String::from_utf16_lossy(&buf[..n.max(0) as usize]) == "FrameLensFPSSettings" {
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            if pid != GetCurrentProcessId() {
                let v = &mut *(lp as *mut Vec<(HWND, u32)>);
                v.push((h, pid));
            }
        }
        1
    }
    let mut found: Vec<(HWND, u32)> = Vec::new();
    unsafe { EnumWindows(Some(each), &mut found as *mut _ as LPARAM) };
    for (h, pid) in found {
        unsafe {
            // newer copies close themselves tidily on this message
            PostMessageW(h, crate::hud::WM_EXIT_APP, 0, 0);
            let p = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
            if p.is_null() {
                continue;
            }
            // older copies don't know it: end them after 4 seconds
            if WaitForSingleObject(p, 4000) != 0 {
                TerminateProcess(p, 0);
                WaitForSingleObject(p, 3000);
                log(&format!("another copy of FrameLens was still running (pid {pid}): ended it"));
            } else {
                log(&format!("another copy of FrameLens was still running (pid {pid}): it closed"));
            }
            CloseHandle(p);
        }
    }
}

/// Test switches (FLFPS_ environment variables) are read only in test builds
/// (cargo --features testhooks); a release build never looks at them, and
/// the code behind them drops out.
#[cfg(feature = "testhooks")]
pub fn testenv(k: &str) -> Result<String, std::env::VarError> {
    std::env::var(k)
}
#[cfg(not(feature = "testhooks"))]
#[inline(always)]
pub fn testenv(_k: &str) -> Result<String, std::env::VarError> {
    Err(std::env::VarError::NotPresent)
}

fn main() {
    // the short-lived copy that asks AMD's driver about Anti-Lag (see amd.rs):
    // prints the answer and closes, before anything else starts
    if std::env::args().any(|a| a == "--adlx-probe") {
        use std::io::Write;
        let a = crate::amd::adlx_probe();
        let _ = std::io::stdout().write_all(a.as_bytes());
        let _ = std::io::stdout().flush();
        return;
    }
    // after an update: wait for the old version to close, and tidy it away
    crate::update::at_start();
    // testing only: print the automatic CPU limits for some names
    if let Ok(list) = crate::testenv("FLFPS_CPUTEST") {
        for n in list.split(';') {
            crate::log(&crate::alerts::test_cpu(n));
        }
    }
    // testing only: FLFPS_CYCLE=<file> applies "style horizontal place compact"
    // from that file whenever it changes, so a script can walk every style
    if let Ok(f) = crate::testenv("FLFPS_CYCLE") {
        std::thread::spawn(move || {
            let mut last = String::new();
            loop {
                std::thread::sleep(std::time::Duration::from_millis(250));
                let Ok(t) = std::fs::read_to_string(&f) else { continue };
                if t == last {
                    continue;
                }
                last = t.clone();
                let n: Vec<i32> = t.split_whitespace().filter_map(|v| v.parse().ok()).collect();
                if n.len() >= 4 {
                    settings::update(|s| {
                        s.style_all = n[0].clamp(0, settings::STYLES.len() as i32 - 1) as _;
                        s.horizontal = n[1] != 0;
                        s.place = n[2].clamp(0, 8) as _;
                        s.compact = n[3] != 0;
                    });
                    crate::overlay::refresh(true);
                    std::thread::sleep(std::time::Duration::from_millis(1300));
                    crate::log(&format!("RECTS {} :: {}", t.trim(), crate::overlay::test_rects()));
                }
            }
        });
    }
    // if anything goes wrong, say where in the debug log before closing
    std::panic::set_hook(Box::new(|info| {
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let th = std::thread::current().name().unwrap_or("?").to_string();
        log(&format!("CRASH in {th} at {at}: {what}"));
    }));
    unsafe {
        use windows_sys::Win32::System::Diagnostics::Debug::*;
        unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
            let rec = &*(*info).ExceptionRecord;
            let base = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) as usize;
            let at = rec.ExceptionAddress as usize;
            let off = if at >= base && at < base + 0x4000000 { format!("app+0x{:x}", at - base) } else { format!("0x{at:x} (outside the app)") };
            crate::log(&format!("CRASH (Windows) code 0x{:08x} at {off}", rec.ExceptionCode as u32));
            0
        }
        SetUnhandledExceptionFilter(Some(filter));
    }
    log(&format!("{APP} {VERSION} started"));
    close_other_copies();
    selfuse::start();
    // a heartbeat every 60 s: if the app vanishes, the last one says how it was doing
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
        unsafe {
            use windows_sys::Win32::System::ProcessStatus::*;
            use windows_sys::Win32::System::Threading::*;
            let p = GetCurrentProcess();
            let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            m.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            K32GetProcessMemoryInfo(p, &mut m, m.cb);
            log(&format!("alive: memory {} MB, GDI {}, USER {}", m.WorkingSetSize / 1048576,
                         GetGuiResources(p, GR_GDIOBJECTS), GetGuiResources(p, GR_USEROBJECTS)));
        }
    });
    match find_presentmon() {
        Some(pm) => {
            uptime_secs();
            pcl_retry_thread();
            std::thread::spawn(move || reader_thread(pm));
        }
        None => {
            set_status("PresentMon not found");
            message("PresentMon was not found, so FPS will show \"--\".\n\nPut PresentMon (for example \
                     PresentMon-2.6.1-x64.exe) in the same folder as this app, or keep it in FrameLens' \
                     folder in AppData, then start this app again.");
        }
    }
    std::thread::spawn(sensor_thread);
    // uninstalled games: checked a little after start, then every half hour
    // (a game must be missing on two checks 5 minutes apart, so the second
    // comes 5 minutes after the first)
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(20));
        settings::rescan();
        std::thread::sleep(Duration::from_secs(305));
        loop {
            settings::rescan();
            std::thread::sleep(Duration::from_secs(1800));
        }
    });
    numbers::startup_tidy();
    std::thread::spawn(history::run);
    clues::start();
    net::start();
    hwchange::start();
    unsafe {
        draw::load_fonts();
    }
    overlay::create();
    hud::run();
}
