// RivaTuner Statistics Server: the frame times it publishes for other apps.
//
// RTSS shares what it measures in a named block of memory, "RTSSSharedMemoryV2",
// the same way HWiNFO shares its sensors. FrameLens only opens that block to
// read it: it never touches RTSS or the game. RTSS has to be running, with the
// game showing in it, for there to be anything to read.
//
// Layout from RTSSSharedMemory.h (RTSS SDK). Each app RTSS is watching has an
// entry; from format 2.5 on, each entry keeps the last 1024 frame times (in
// microseconds) in a ring, with the position of the next one to be written.

use crate::sensors::Shm;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const SIGNATURE: u32 = 0x5254_5353; // 'RTSS'
// header
const O_VERSION: usize = 4;
const O_ENTRY_SIZE: usize = 8;
const O_ARR_OFFSET: usize = 12;
const O_ARR_SIZE: usize = 16;
// app entry
const E_PID: usize = 0;
const E_FRAMES: usize = 276;
const E_FRAME_TIME: usize = 280; // microseconds, the newest frame
const E_BUF: usize = 924; // [u32; 1024] microseconds
const E_BUF_POS: usize = 5020;
const E_MIN_SIZE: usize = 5028;
const RING: usize = 1024;

/// Why there are no RTSS frame times.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Ok,
    NotRunning,
    NoGame, // running, but not showing this game
}

struct Rd {
    shm: Option<Shm>,
    tried: Option<Instant>,
    // fallback for RTSS versions without the ring: the newest frame time, taken each look
    pid: u32,
    last_frames: u32,
    samples: std::collections::VecDeque<f32>,
}

static RD: Mutex<Rd> = Mutex::new(Rd { shm: None, tried: None, pid: 0, last_frames: 0, samples: std::collections::VecDeque::new() });

/// The newest `n` frame times (ms, oldest first) RTSS has for the game `pid`.
pub fn frame_times(pid: u32, n: usize) -> (Status, Vec<f32>) {
    // testing only: made up frame times (FLFPS_DEMO_FT=1 even, 2 frame generation)
    #[cfg(feature = "testhooks")]
    if let Ok(k) = crate::testenv("FLFPS_DEMO_FT") {
        let mut v = Vec::with_capacity(n);
        let mut seed = 7u32;
        for i in 0..n {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            let r = (seed >> 16) as f32 / 65536.0;
            let ms = if k == "2" || (k == "3" && i >= n / 2) { if i % 2 == 0 { 1.0 + r * 1.5 } else { 15.5 + r * 5.0 } }
                     else if k == "3" { 15.0 + r * 1.2 } else { 8.4 + r * 1.2 };
            v.push(match n - i { 40 => 34.0, 120 => 19.0, _ => ms });
        }
        let _ = pid;
        return (Status::Ok, v);
    }
    let mut rd = RD.lock().unwrap();
    // open the block (again) when needed, at most every two seconds
    let alive = rd.shm.as_ref().map_or(false, |m| m.u32(0) == SIGNATURE);
    if !alive {
        rd.shm = None;
        if rd.tried.map_or(true, |t| t.elapsed() > Duration::from_secs(2)) {
            rd.tried = Some(Instant::now());
            rd.shm = Shm::open("RTSSSharedMemoryV2").filter(|m| m.u32(0) == SIGNATURE);
        }
    }
    let Some(m) = rd.shm.as_ref() else { return (Status::NotRunning, Vec::new()) };
    let ver = m.u32(O_VERSION);
    let esize = m.u32(O_ENTRY_SIZE) as usize;
    let aoff = m.u32(O_ARR_OFFSET) as usize;
    let count = (m.u32(O_ARR_SIZE) as usize).min(1024);
    if esize < E_FRAMES + 8 || pid == 0 {
        return (Status::NoGame, Vec::new());
    }
    let Some(e) = (0..count).map(|i| aoff + i * esize).find(|&e| m.u32(e + E_PID) == pid) else {
        return (Status::NoGame, Vec::new());
    };
    let n = n.min(RING - 1);
    if ver >= 0x0002_0005 && esize >= E_MIN_SIZE {
        let pos = m.u32(e + E_BUF_POS) as usize;
        let mut v: Vec<f32> = (1..=n)
            .map(|i| m.u32(e + E_BUF + ((pos + RING * 4 - i) % RING) * 4))
            .take_while(|&us| us > 0)
            .map(|us| us as f32 / 1000.0)
            .filter(|ms| *ms < 5000.0)
            .collect();
        if v.len() >= 2 {
            v.reverse();
            return (Status::Ok, v);
        }
    }
    // no ring (older RTSS): collect the newest frame time each time we look
    let frames = m.u32(e + E_FRAMES);
    let ft = m.u32(e + E_FRAME_TIME) as f32 / 1000.0;
    if rd.pid != pid {
        rd.pid = pid;
        rd.samples.clear();
    }
    if frames != rd.last_frames && ft > 0.0 && ft < 5000.0 {
        rd.last_frames = frames;
        rd.samples.push_back(ft);
        while rd.samples.len() > n {
            rd.samples.pop_front();
        }
    }
    if rd.samples.len() < 2 {
        return (Status::NoGame, Vec::new());
    }
    (Status::Ok, rd.samples.iter().cloned().collect())
}

/// Whether RTSS is running (its shared memory is there).
pub fn running() -> bool {
    !matches!(frame_times(0, 2).0, Status::NotRunning)
}
