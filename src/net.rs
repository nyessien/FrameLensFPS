// Ping, jitter and lost packets, for multiplayer games.
//
// Nothing here touches the game. Windows' own connection list (the one
// netstat and Resource Monitor show) says which servers the game is
// connected to; FrameLens then sends its own small Windows pings to that
// address, exactly like the ping command. The game's traffic is never read,
// captured or changed.
//
// Many games talk over UDP, where Windows doesn't show the far end, and some
// servers ignore pings: then it pings 1.1.1.1 instead (your connection's
// quality) and says so.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What the Sensors tab and the overlay read.
#[derive(Clone, Default)]
pub struct Net {
    pub ping: Option<f64>,
    pub jitter: Option<f64>,
    pub loss: Option<f64>,
    /// Where the pings go, in words ("game server 185.40.64.69").
    #[allow(dead_code)]
    pub to: String,
    /// The game looks connected online (best guess from its connections).
    pub online: bool,
}

static NOW: Mutex<Option<Net>> = Mutex::new(None);

pub fn now() -> Net {
    NOW.lock().unwrap().clone().unwrap_or_default()
}

pub fn start() {
    std::thread::spawn(run);
}

const CLOUDFLARE: u32 = u32::from_le_bytes([1, 1, 1, 1]);

fn ip_text(a: u32) -> String {
    let b = a.to_le_bytes();
    format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3])
}

/// Not a home, office or special address.
fn public(a: u32) -> bool {
    let b = a.to_le_bytes();
    !(b[0] == 0 || b[0] == 10 || b[0] == 127 || b[0] >= 224
      || (b[0] == 172 && (16..=31).contains(&b[1]))
      || (b[0] == 192 && b[1] == 168)
      || (b[0] == 169 && b[1] == 254)
      || (b[0] == 100 && (64..=127).contains(&b[1])))
}

type SendEcho = unsafe extern "system" fn(isize, u32, *const u8, u16, *const u8, *mut u8, u32, u32) -> u32;
type CreateFile = unsafe extern "system" fn() -> isize;
type TcpTable = unsafe extern "system" fn(*mut u8, *mut u32, i32, u32, i32, u32) -> u32;
type BestRoute = unsafe extern "system" fn(u32, u32, *mut u8) -> u32;

struct Api {
    send: SendEcho,
    handle: isize,
    tcp: TcpTable,
    udp: TcpTable,
    route: BestRoute,
}

fn api() -> Option<Api> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    unsafe {
        let w: Vec<u16> = "iphlpapi.dll".encode_utf16().chain(Some(0)).collect();
        let lib = LoadLibraryW(w.as_ptr());
        if lib.is_null() {
            return None;
        }
        let f = |n: &[u8]| GetProcAddress(lib, n.as_ptr());
        let create: CreateFile = std::mem::transmute(f(b"IcmpCreateFile\0")?);
        let send: SendEcho = std::mem::transmute(f(b"IcmpSendEcho\0")?);
        let tcp: TcpTable = std::mem::transmute(f(b"GetExtendedTcpTable\0")?);
        let udp: TcpTable = std::mem::transmute(f(b"GetExtendedUdpTable\0")?);
        let route: BestRoute = std::mem::transmute(f(b"GetBestRoute\0")?);
        let handle = create();
        if handle == -1 || handle == 0 {
            return None;
        }
        Some(Api { send, handle, tcp, udp, route })
    }
}

/// One Windows ping: the round trip in ms, or None if no answer in a second.
fn ping(a: &Api, to: u32) -> Option<f64> {
    let data = [0x46u8; 32];
    let mut reply = [0u8; 256];
    let n = unsafe { (a.send)(a.handle, to, data.as_ptr(), data.len() as u16, std::ptr::null(), reply.as_mut_ptr(), reply.len() as u32, 1000) };
    if n == 0 {
        return None;
    }
    // ICMP_ECHO_REPLY: Address, Status, RoundTripTime
    let status = u32::from_le_bytes([reply[4], reply[5], reply[6], reply[7]]);
    let rtt = u32::from_le_bytes([reply[8], reply[9], reply[10], reply[11]]);
    (status == 0).then_some(rtt as f64)
}

/// The game's connections from Windows' list: (its game server if one shows,
/// whether it looks online).
fn game_server(a: &Api, pid: u32) -> (Option<u32>, bool) {
    if pid == 0 {
        return (None, false);
    }
    let table = |f: TcpTable, class: i32| -> Vec<u32> {
        let mut size = 0u32;
        unsafe { f(std::ptr::null_mut(), &mut size, 0, 2, class, 0) };
        if size == 0 || size > 1 << 24 {
            return Vec::new();
        }
        let mut buf = vec![0u32; size as usize / 4 + 1];
        if unsafe { f(buf.as_mut_ptr() as *mut u8, &mut size, 0, 2, class, 0) } != 0 {
            return Vec::new();
        }
        buf
    };
    // TCP (every connection with its program): state, local, local port, remote, remote port, pid
    let t = table(a.tcp, 5);
    let mut servers: Vec<(u32, u32)> = Vec::new(); // (address, count)
    let mut web = false;
    if let Some(&n) = t.first() {
        for i in 0..(n as usize).min((t.len() - 1) / 6) {
            let r = &t[1 + i * 6..1 + i * 6 + 6];
            if r[5] != pid || r[0] != 5 || !public(r[3]) {
                continue;
            }
            let port = ((r[4] & 0xFF) << 8) | ((r[4] >> 8) & 0xFF);
            // web services (logins, shops, telemetry) aren't the game server
            if port == 443 || port == 80 {
                web = true;
                continue;
            }
            match servers.iter_mut().find(|s| s.0 == r[3]) {
                Some(s) => s.1 += 1,
                None => servers.push((r[3], 1)),
            }
        }
    }
    // UDP (where most games talk): only the game's own end shows
    let u = table(a.udp, 1);
    let udp = u.first().map_or(0, |&n| (0..(n as usize).min((u.len() - 1) / 3)).filter(|&i| u[1 + i * 3 + 2] == pid).count());
    let best = servers.iter().max_by_key(|s| s.1).map(|s| s.0);
    let online = best.is_some() || (udp > 0 && web);
    (best, online)
}

/// The router: the next stop on the way to the internet.
fn router(a: &Api) -> Option<u32> {
    let mut row = [0u8; 64];
    if unsafe { (a.route)(CLOUDFLARE, 0, row.as_mut_ptr()) } != 0 {
        return None;
    }
    let hop = u32::from_le_bytes([row[12], row[13], row[14], row[15]]);
    (hop != 0).then_some(hop)
}

fn run() {
    let Some(a) = api() else {
        crate::log("ping: Windows' ping isn't available");
        return;
    };
    let mut target: Option<(u32, String)> = None;
    let mut online = false;
    let mut looked: Option<Instant> = None;
    let mut rtts: VecDeque<Option<f64>> = VecDeque::new();
    // a game server that ignored our pings: left alone until the game moves on
    let mut ignores: Option<(u32, u32)> = None; // (game pid, server)
    loop {
        let st = crate::settings::get_normal();
        let on = |k: &str| st.on[crate::settings::metric(k)];
        let alert = crate::settings::ALERTS.iter().zip(&st.limits).any(|(d, l)| d.key == "ping" && l.on);
        if !(on("ping") || on("jitter") || on("loss") || alert) {
            *NOW.lock().unwrap() = None;
            target = None;
            ignores = None;
            // look up where to ping as soon as it's turned on again
            looked = None;
            rtts.clear();
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        let t0 = Instant::now();
        // where to ping, looked up every 5 s
        if looked.map_or(true, |t| t.elapsed() >= Duration::from_secs(5)) {
            looked = Some(Instant::now());
            let pid = crate::frames::GAME_PID.load(std::sync::atomic::Ordering::Relaxed);
            let (server, on_line) = game_server(&a, pid);
            online = on_line;
            let ignored = st.ping_to == 0 && server.is_some() && ignores == Some((pid, server.unwrap_or(0)));
            let pick = match st.ping_to {
                1 => router(&a).map(|r| (r, format!("your router {}", ip_text(r)))),
                2 => None,
                _ if ignored => None,
                _ => server.map(|s| (s, format!("game server {}", ip_text(s)))),
            };
            let pick = pick.unwrap_or((CLOUDFLARE, match st.ping_to {
                0 if ignored => "1.1.1.1 (the server ignores pings)".to_string(),
                0 if pid != 0 => "1.1.1.1 (game server not shown)".to_string(),
                1 => "1.1.1.1 (router not found)".to_string(),
                _ => "1.1.1.1".to_string(),
            }));
            if target.as_ref().map(|t| t.0) != Some(pick.0) {
                rtts.clear();
                crate::log(&format!("ping: to {}", pick.1));
            }
            target = Some(pick);
        }
        let Some((addr, label)) = target.clone() else {
            looked = None;
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        let r = ping(&a, addr);
        // a game server that never answers: fall back to 1.1.1.1
        rtts.push_back(r);
        while rtts.len() > 40 {
            rtts.pop_front();
        }
        if rtts.len() >= 6 && rtts.iter().all(|v| v.is_none()) && addr != CLOUDFLARE {
            if st.ping_to == 0 {
                ignores = Some((crate::frames::GAME_PID.load(std::sync::atomic::Ordering::Relaxed), addr));
            }
            target = Some((CLOUDFLARE, "1.1.1.1 (the server ignores pings)".into()));
            rtts.clear();
        }
        let ok: Vec<f64> = rtts.iter().flatten().cloned().collect();
        let recent: Vec<f64> = ok.iter().rev().take(4).cloned().collect();
        let ping_ms = (!recent.is_empty()).then(|| recent.iter().sum::<f64>() / recent.len() as f64);
        let jit: Vec<f64> = ok.iter().rev().take(20).cloned().collect();
        let jitter = (jit.len() >= 3).then(|| jit.windows(2).map(|w| (w[0] - w[1]).abs()).sum::<f64>() / (jit.len() - 1) as f64);
        let loss = (rtts.len() >= 10).then(|| rtts.iter().filter(|v| v.is_none()).count() as f64 / rtts.len() as f64 * 100.0);
        *NOW.lock().unwrap() = Some(Net { ping: ping_ms, jitter, loss, to: label, online });
        // twice a second
        let spent = t0.elapsed();
        if spent < Duration::from_millis(500) {
            std::thread::sleep(Duration::from_millis(500) - spent);
        }
    }
}
