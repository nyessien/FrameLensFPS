// Screen recording, instant replay and benchmark video.
//
// How it works, and why it can't get anyone banned: nothing here goes near
// the game. The picture comes from Windows' Desktop Duplication (the screen
// as Windows shows it, the way OBS's display capture works), the sound from
// Windows' own loopback of what the speakers play, and the encoding is done by
// the graphics card's own video encoder (NVENC, AMD AMF or Intel Quick Sync)
// through Windows' Media Foundation. No hooks, no injection, no game memory.
//
//   capture: Desktop Duplication -> a copy of the latest screen picture
//   scale:   the GPU's video processor (resize, crop, colour to NV12)
//   encode:  Media Foundation sink writer with the hardware encoder -> .mp4
//   sound:   WASAPI loopback -> 48 kHz stereo -> AAC
//
// Instant replay records into 10 second pieces in the temp folder and keeps
// the last few; saving joins the pieces into one file without re-encoding.
// The same joining (a "remux") cuts clips out of benchmark videos.

#![allow(non_snake_case)]

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, RECT};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};

/// Time in 100 ns units (Media Foundation's unit), from the same clock Windows
/// stamps sound with (QueryPerformanceCounter).
fn now_hns() -> i64 {
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    static F: OnceLock<i64> = OnceLock::new();
    let f = *F.get_or_init(|| {
        let mut f = 0i64;
        unsafe { let _ = QueryPerformanceFrequency(&mut f); }
        f.max(1)
    });
    let mut c = 0i64;
    unsafe { let _ = QueryPerformanceCounter(&mut c); }
    (c as i128 * 10_000_000 / f as i128) as i64
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// An error in words, or its code when Windows has no words for it.
fn msg(e: &windows::core::Error) -> String {
    let m = e.message().trim().to_string();
    if m.is_empty() { format!("error 0x{:08X}", e.code().0 as u32) } else { m }
}

fn log(s: &str) {
    crate::log(&format!("recording: {s}"));
}

// ---- what the rest of the app sees ----------------------------------------------------

/// The recorder right now, for the settings window and the overlay.
#[derive(Clone, Default)]
pub struct State {
    /// A recording you started (hotkey or button): since when, and its file.
    pub rec: Option<(Instant, PathBuf)>,
    /// The instant replay is keeping the last few seconds.
    pub replay: bool,
    /// A benchmark run is being filmed.
    pub bench: bool,
    /// Why the last start failed, if it did.
    pub error: String,
    /// The last file saved, and when.
    pub saved: Option<(PathBuf, Instant)>,
    /// The codec and size in use ("H.264 2560 x 1080").
    pub using: String,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

pub fn state() -> State {
    STATE.lock().unwrap().clone().unwrap_or_default()
}

fn set_state(f: impl FnOnce(&mut State)) {
    let mut g = STATE.lock().unwrap();
    f(g.get_or_insert_with(State::default));
}

enum Cmd {
    Toggle,
    SaveReplay,
    BenchStart(PathBuf, i64),
    BenchStop(bool),
}

static CMDS: Mutex<Vec<Cmd>> = Mutex::new(Vec::new());
static RUNNING: AtomicBool = AtomicBool::new(false);

fn send(c: Cmd) {
    CMDS.lock().unwrap().push(c);
    tick();
}

/// The record hotkey or button: start, or stop and save.
pub fn toggle() {
    send(Cmd::Toggle);
}

/// The replay hotkey or button: save the last few seconds.
pub fn save_replay() {
    if !crate::settings::get_normal().replay_on {
        set_state(|s| s.error = "Instant replay is off: turn it on in App settings, Recording.".into());
        return;
    }
    send(Cmd::SaveReplay);
}

/// A benchmark run starts: film it into `path` (its time 0 is now).
pub fn bench_start(path: PathBuf) {
    send(Cmd::BenchStart(path, now_hns()));
}

/// The run ended: keep the film (or throw it away if the run wasn't saved).
pub fn bench_stop(keep: bool) {
    send(Cmd::BenchStop(keep));
}

/// Called often (the overlay's clock): starts the recorder when something
/// needs it (instant replay turned on, a command waiting).
pub fn tick() {
    let st = crate::settings::get_normal();
    let wanted = st.replay_on || !CMDS.lock().unwrap().is_empty();
    if wanted && !RUNNING.swap(true, Ordering::SeqCst) {
        std::thread::spawn(|| {
            let r = std::panic::catch_unwind(run);
            if r.is_err() {
                log("stopped after a fault");
                set_state(|s| s.error = "The recorder stopped after a fault (see the log).".into());
            }
            set_state(|s| {
                s.rec = None;
                s.replay = false;
                s.bench = false;
            });
            RUNNING.store(false, Ordering::SeqCst);
        });
    }
}

/// Whether the overlay should keep out of videos right now.
pub fn hide_overlay() -> bool {
    let st = crate::settings::get_normal();
    !st.rec_overlay && RUNNING.load(Ordering::Relaxed)
}

/// Keeps the overlay's windows in or out of the capture (Windows' own
/// "exclude from capture" flag on our own windows), called by the overlay.
pub fn sync_overlay(wins: &[usize]) {
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};
    static NOW: AtomicBool = AtomicBool::new(false);
    let hide = hide_overlay();
    if NOW.swap(hide, Ordering::Relaxed) == hide {
        return;
    }
    for &w in wins {
        if w != 0 {
            unsafe {
                let _ = SetWindowDisplayAffinity(HWND(w as *mut _), if hide { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
            }
        }
    }
}

/// Where videos go: the folder set in App settings, else Videos\FrameLens FPS.
pub fn folder() -> PathBuf {
    let st = crate::settings::get_normal();
    if !st.rec_folder.trim().is_empty() {
        return PathBuf::from(st.rec_folder.trim());
    }
    let base = std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("C:\\"));
    base.join("Videos").join("FrameLens FPS")
}


/// The video's size for a screen of `sw` x `sh`, and the part of the screen
/// it shows (a centred 16:9 crop for the 16:9 choice).
pub fn out_size(sw: u32, sh: u32, size: i32) -> (u32, u32, RECT) {
    let full = RECT { left: 0, top: 0, right: sw as i32, bottom: sh as i32 };
    let even = |v: f64| ((v / 2.0).round() as u32 * 2).max(16);
    match size {
        1 if sh > 1440 => (even(sw as f64 * 1440.0 / sh as f64), 1440, full),
        2 if sh > 1080 => (even(sw as f64 * 1080.0 / sh as f64), 1080, full),
        3 => {
            // the middle 16:9 of a wide screen (or the whole of a 16:9 one)
            let cw = ((sh as f64 * 16.0 / 9.0).round() as u32).min(sw);
            let ch = ((cw as f64 * 9.0 / 16.0).round() as u32).min(sh);
            let x = (sw - cw) / 2;
            let y = (sh - ch) / 2;
            let (w, h) = if ch > 1080 { (1920, 1080) } else { (even(cw as f64), even(ch as f64)) };
            (w, h, RECT { left: x as i32, top: y as i32, right: (x + cw) as i32, bottom: (y + ch) as i32 })
        }
        _ => (even(sw as f64), even(sh as f64), full),
    }
}

/// Which codecs this PC's graphics hardware can encode: (AV1, HEVC, H.264).
/// Looked up once (on a helper thread, as COM needs its own setup).
pub fn hw_codecs() -> [bool; 3] {
    static C: OnceLock<[bool; 3]> = OnceLock::new();
    *C.get_or_init(|| {
        std::thread::spawn(|| unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let _ = MFStartup(MF_VERSION, MFSTARTUP_FULL);
            let has = |sub: windows::core::GUID| -> bool {
                let info = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: sub };
                let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
                let mut n = 0u32;
                let ok = MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG(MFT_ENUM_FLAG_HARDWARE.0 | MFT_ENUM_FLAG_SORTANDFILTER.0),
                                   None, Some(&info), &mut list, &mut n).is_ok();
                if !list.is_null() {
                    for i in 0..n as usize {
                        std::ptr::drop_in_place(list.add(i));
                    }
                    CoTaskMemFree(Some(list as *const _));
                }
                ok && n > 0
            };
            let c = [has(MFVideoFormat_AV1), has(MFVideoFormat_HEVC), has(MFVideoFormat_H264)];
            log(&format!("hardware encoders: AV1 {}, HEVC {}, H.264 {}", c[0], c[1], c[2]));
            c
        }).join().unwrap_or([false, false, true])
    })
}

fn codec_guid(i: usize) -> windows::core::GUID {
    [MFVideoFormat_AV1, MFVideoFormat_HEVC, MFVideoFormat_H264][i.min(2)]
}

fn codec_name(i: usize) -> &'static str {
    ["AV1", "HEVC", "H.264"][i.min(2)]
}

/// The codecs to try, best first: the one chosen, then H.264 as the fallback.
/// AUTO is H.264: it plays everywhere, the benchmark player included.
fn codec_order(setting: i32) -> Vec<usize> {
    let hw = hw_codecs();
    let mut v = Vec::new();
    match setting {
        1 => v.push(0),
        2 => v.push(1),
        _ => {}
    }
    v.push(2);
    v.retain(|c| hw[*c] || *c == 2);
    v.dedup();
    v
}

/// Bits a second for the size, rate, codec and quality.
fn bitrate(w: u32, h: u32, fps: u32, codec: usize, quality: i32) -> u32 {
    let bpp = [0.08, 0.12, 0.18][quality.clamp(0, 2) as usize] * if codec == 2 { 1.0 } else { 0.6 };
    ((w as f64 * h as f64 * fps as f64 * bpp) as u64).clamp(2_000_000, 150_000_000) as u32
}

// ---- sound: what the speakers play ---------------------------------------------------

/// 48 kHz stereo 16-bit pieces of sound, each with its start time.
static SOUND: Mutex<VecDeque<(i64, Vec<i16>)>> = Mutex::new(VecDeque::new());
static SOUND_ON: AtomicBool = AtomicBool::new(false);
/// Each sound thread's number: an older one still waiting to retry stops
/// when a newer one has started.
static SOUND_GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn sound_wanted(gen: u32) -> bool {
    SOUND_ON.load(Ordering::Relaxed) && SOUND_GEN.load(Ordering::Relaxed) == gen
}
const RATE: u32 = 48_000;

fn sound_thread(gen: u32) {
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    while sound_wanted(gen) {
        let r: windows::core::Result<()> = (|| unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
            let fmt = client.GetMixFormat()?;
            let f = *fmt;
            let ch = f.nChannels.max(1) as usize;
            let rate = f.nSamplesPerSec.max(1);
            let bits = f.wBitsPerSample;
            let float = f.wFormatTag == 3
                || (f.wFormatTag == 0xFFFE && {
                    let ext = &*(fmt as *const WAVEFORMATEXTENSIBLE);
                    let sub = ext.SubFormat;
                    sub.data1 == 3
                });
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, fmt, None)?;
            CoTaskMemFree(Some(fmt as *const _));
            let cap: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            log(&format!("sound: {ch} channels, {rate} Hz, {bits} bit{}", if float { " float" } else { "" }));
            // keeps the sound continuous: silence fills any gap (loopback
            // gives nothing while nothing plays)
            let mut next = now_hns();
            let mut carry = 0.0f64; // resampling position
            let mut last: (f32, f32) = (0.0, 0.0);
            while sound_wanted(gen) {
                std::thread::sleep(Duration::from_millis(10));
                loop {
                    let n = cap.GetNextPacketSize()?;
                    if n == 0 {
                        break;
                    }
                    let mut data: *mut u8 = std::ptr::null_mut();
                    let (mut frames, mut flags) = (0u32, 0u32);
                    let mut qpc = 0u64;
                    cap.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut qpc))?;
                    let silent = flags & 2 != 0; // AUDCLNT_BUFFERFLAGS_SILENT
                    let mut st: Vec<(f32, f32)> = Vec::with_capacity(frames as usize);
                    for i in 0..frames as usize {
                        let get = |c: usize| -> f32 {
                            if silent || data.is_null() {
                                return 0.0;
                            }
                            let k = i * ch + c.min(ch - 1);
                            match (float, bits) {
                                (true, 32) => *(data as *const f32).add(k),
                                (false, 16) => *(data as *const i16).add(k) as f32 / 32768.0,
                                (false, 32) => *(data as *const i32).add(k) as f32 / 2147483648.0,
                                (false, 24) => {
                                    let p = data.add(k * 3);
                                    (((*p as i32) | ((*p.add(1) as i32) << 8) | ((*p.add(2) as i8 as i32) << 16)) as f32) / 8388608.0
                                }
                                _ => 0.0,
                            }
                        };
                        // more than two channels: fold the rest into left and right
                        let (mut l, mut r) = (get(0), get(1));
                        if ch > 2 {
                            for c in 2..ch {
                                let v = get(c) * 0.5;
                                if c % 2 == 0 { l += v } else { r += v }
                            }
                        }
                        st.push((l, r));
                    }
                    cap.ReleaseBuffer(frames)?;
                    let t = qpc as i64;
                    // a gap of more than 30 ms: silence up to this piece
                    if t > next + 300_000 {
                        push_silence(&mut next, t);
                    }
                    // to 48 kHz (linear between neighbours)
                    let step = rate as f64 / RATE as f64;
                    let mut out: Vec<i16> = Vec::with_capacity(st.len() * 2 * RATE as usize / rate as usize + 4);
                    while (carry as usize) < st.len() {
                        let i = carry as usize;
                        let fr = (carry - i as f64) as f32;
                        let a = if i == 0 { last } else { st[i - 1] };
                        let b = st[i];
                        let l = a.0 + (b.0 - a.0) * fr;
                        let r = a.1 + (b.1 - a.1) * fr;
                        out.push((l.clamp(-1.0, 1.0) * 32767.0) as i16);
                        out.push((r.clamp(-1.0, 1.0) * 32767.0) as i16);
                        carry += step;
                    }
                    carry -= st.len() as f64;
                    if let Some(l) = st.last() {
                        last = *l;
                    }
                    push_sound(&mut next, out);
                }
                // nothing playing for a while: silence up to a little before now
                let now = now_hns();
                if now - 400_000 > next {
                    push_silence(&mut next, now - 200_000);
                }
            }
            let _ = client.Stop();
            Ok(())
        })();
        if let Err(e) = r {
            log(&format!("sound: {e}; trying again in 2 s"));
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

fn push_sound(next: &mut i64, pcm: Vec<i16>) {
    if pcm.is_empty() {
        return;
    }
    let dur = (pcm.len() / 2) as i64 * 10_000_000 / RATE as i64;
    let mut q = SOUND.lock().unwrap();
    q.push_back((*next, pcm));
    while q.len() > 1000 {
        q.pop_front();
    }
    *next += dur;
}

fn push_silence(next: &mut i64, until: i64) {
    while *next < until {
        let frames = (((until - *next) * RATE as i64 / 10_000_000) as usize).clamp(1, 4800);
        push_sound(next, vec![0i16; frames * 2]);
    }
}

// ---- the encoder: one .mp4 being written ---------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Manual,
    Bench,
    Replay,
}

struct Enc {
    w: IMFSinkWriter,
    vs: u32,
    aus: Option<u32>,
    t0: i64,
    last_v: i64,
    path: PathBuf,
    role: Role,
}

unsafe impl Send for Enc {}

fn video_type(sub: &windows::core::GUID, w: u32, h: u32, fps: u32) -> windows::core::Result<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, sub)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, ((w as u64) << 32) | h as u64)?;
        t.SetUINT64(&MF_MT_FRAME_RATE, ((fps as u64) << 32) | 1)?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        Ok(t)
    }
}

fn audio_type(aac: bool) -> windows::core::Result<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetGUID(&MF_MT_SUBTYPE, if aac { &MFAudioFormat_AAC } else { &MFAudioFormat_PCM })?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        if aac {
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)?; // 192 kbit/s
            t.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
        } else {
            t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, RATE * 4)?;
        }
        Ok(t)
    }
}

/// Opens an .mp4 for writing with the hardware encoder.
fn open_enc(path: &Path, mgr: &IMFDXGIDeviceManager, w: u32, h: u32, fps: u32, codec: usize, quality: i32, sound: bool,
            role: Role, t0: i64) -> windows::core::Result<Enc> {
    unsafe {
        let mut a: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut a, 4)?;
        let a = a.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        a.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, mgr)?;
        let p = wide(&path.to_string_lossy());
        let wr = MFCreateSinkWriterFromURL(PCWSTR(p.as_ptr()), None, &a)?;
        let out = video_type(&codec_guid(codec), w, h, fps)?;
        out.SetUINT32(&MF_MT_AVG_BITRATE, bitrate(w, h, fps, codec, quality))?;
        if codec == 2 {
            out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        }
        let vs = wr.AddStream(&out)?;
        let inp = video_type(&MFVideoFormat_NV12, w, h, fps)?;
        wr.SetInputMediaType(vs, &inp, None)?;
        let aus = if sound {
            let s = wr.AddStream(&audio_type(true)?)?;
            wr.SetInputMediaType(s, &audio_type(false)?, None)?;
            Some(s)
        } else {
            None
        };
        wr.BeginWriting()?;
        Ok(Enc { w: wr, vs, aus, t0, last_v: -1, path: path.to_path_buf(), role })
    }
}

/// Finishes files in the background (writing the end of an .mp4 can take a moment).
static FINISHING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn finish(e: Enc, then: impl FnOnce(&Path, bool) + Send + 'static) {
    FINISHING.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let ok = unsafe { e.w.Finalize() }.is_ok();
        if !ok {
            log(&format!("couldn't finish {}", e.path.display()));
        }
        let p = e.path.clone();
        drop(e);
        then(&p, ok);
        FINISHING.fetch_sub(1, Ordering::SeqCst);
    });
}

// ---- the screen: Desktop Duplication and the GPU's scaler ---------------------------

struct Screen {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    dup: IDXGIOutputDuplication,
    mgr: IMFDXGIDeviceManager,
    vdev: ID3D11VideoDevice,
    vctx: ID3D11VideoContext,
    vp: ID3D11VideoProcessor,
    venum: ID3D11VideoProcessorEnumerator,
    last: Option<(ID3D11Texture2D, ID3D11VideoProcessorInputView)>,
    dup_view: Option<(usize, ID3D11VideoProcessorInputView)>,
    direct: bool,
    latest: Option<usize>,
    ring: Vec<(ID3D11Texture2D, ID3D11VideoProcessorOutputView)>,
    next: usize,
    out: (u32, u32),
}

/// The screen the game is on (the window in front), else the main one.
fn pick_output() -> windows::core::Result<(IDXGIAdapter1, IDXGIOutput)> {
    use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTOPRIMARY};
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    unsafe {
        let want = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
        let f: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut first: Option<(IDXGIAdapter1, IDXGIOutput)> = None;
        let mut i = 0;
        while let Ok(a) = f.EnumAdapters1(i) {
            let mut j = 0;
            while let Ok(o) = a.EnumOutputs(j) {
                let d = o.GetDesc()?;
                if d.AttachedToDesktop.as_bool() {
                    if d.Monitor == want {
                        return Ok((a, o));
                    }
                    if first.is_none() {
                        first = Some((a.clone(), o.clone()));
                    }
                }
                j += 1;
            }
            i += 1;
        }
        first.ok_or_else(|| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, "no screen found"))
    }
}

impl Screen {
    fn open(size: i32) -> windows::core::Result<Screen> {
        unsafe {
            let (adapter, output) = pick_output()?;
            let mut dev: Option<ID3D11Device> = None;
            let mut ctx: Option<ID3D11DeviceContext> = None;
            D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, None,
                              D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                              Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION,
                              Some(&mut dev), None, Some(&mut ctx))?;
            let dev = dev.unwrap();
            let ctx = ctx.unwrap();
            // the encoder uses the device from its own threads
            if let Ok(mt) = dev.cast::<ID3D11Multithread>() {
                let _ = mt.SetMultithreadProtected(true);
            }
            // the recorder's small jobs go ahead of the game's on the
            // graphics card, so a busy card doesn't keep Windows waiting
            // for them (OBS does the same; only FrameLens's own priority)
            if let Ok(dd) = dev.cast::<IDXGIDevice>() {
                match dd.SetGPUThreadPriority(7) {
                    Ok(()) => log("GPU priority for the recorder: raised"),
                    Err(e) => log(&format!("GPU priority for the recorder: not raised ({})", msg(&e))),
                }
            }
            gpu_priority(true);
            let dup = match output.cast::<IDXGIOutput5>() {
                Ok(o5) => o5.DuplicateOutput1(&dev, 0, &[DXGI_FORMAT_B8G8R8A8_UNORM])
                    .or_else(|_| output.cast::<IDXGIOutput1>()?.DuplicateOutput(&dev))?,
                Err(_) => output.cast::<IDXGIOutput1>()?.DuplicateOutput(&dev)?,
            };
            let dd = dup.GetDesc();
            let src = (dd.ModeDesc.Width, dd.ModeDesc.Height);
            let (ow, oh, crop) = out_size(src.0, src.1, size);
            let mut token = 0u32;
            let mut mgr: Option<IMFDXGIDeviceManager> = None;
            MFCreateDXGIDeviceManager(&mut token, &mut mgr)?;
            let mgr = mgr.unwrap();
            mgr.ResetDevice(&dev, token)?;
            let vdev: ID3D11VideoDevice = dev.cast()?;
            let vctx: ID3D11VideoContext = ctx.cast()?;
            let cd = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: DXGI_RATIONAL { Numerator: 60, Denominator: 1 },
                InputWidth: src.0,
                InputHeight: src.1,
                OutputFrameRate: DXGI_RATIONAL { Numerator: 60, Denominator: 1 },
                OutputWidth: ow,
                OutputHeight: oh,
                Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
            };
            let venum = vdev.CreateVideoProcessorEnumerator(&cd)?;
            let vp = vdev.CreateVideoProcessor(&venum, 0)?;
            // screen colours (full range RGB) to video colours (BT.709, 16 to 235)
            let inc = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 };
            let outc = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0x4 | (1 << 4) };
            vctx.VideoProcessorSetStreamColorSpace(&vp, 0, &inc);
            vctx.VideoProcessorSetOutputColorSpace(&vp, &outc);
            vctx.VideoProcessorSetStreamAutoProcessingMode(&vp, 0, false);
            vctx.VideoProcessorSetStreamFrameFormat(&vp, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
            vctx.VideoProcessorSetStreamSourceRect(&vp, 0, true, Some(&crop));
            let full = RECT { left: 0, top: 0, right: ow as i32, bottom: oh as i32 };
            vctx.VideoProcessorSetStreamDestRect(&vp, 0, true, Some(&full));
            vctx.VideoProcessorSetOutputTargetRect(&vp, true, Some(&full));
            // the encoder's pictures: a ring, so a picture isn't drawn over
            // while the encoder still reads it
            let mut ring = Vec::new();
            for _ in 0..16 {
                let mut d = D3D11_TEXTURE2D_DESC {
                    Width: ow, Height: oh, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_NV12,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0) as u32, CPUAccessFlags: 0, MiscFlags: 0,
                };
                let mut t: Option<ID3D11Texture2D> = None;
                if dev.CreateTexture2D(&d, None, Some(&mut t)).is_err() {
                    d.BindFlags = D3D11_BIND_RENDER_TARGET.0 as u32;
                    dev.CreateTexture2D(&d, None, Some(&mut t))?;
                }
                let t = t.unwrap();
                let vd = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                    Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 } },
                };
                let mut v: Option<ID3D11VideoProcessorOutputView> = None;
                vdev.CreateVideoProcessorOutputView(&t, &venum, &vd, Some(&mut v))?;
                ring.push((t, v.unwrap()));
            }
            log(&format!("screen {} x {} -> video {} x {}", src.0, src.1, ow, oh));
            let _ = output;
            Ok(Screen { dev, ctx, dup, mgr, vdev, vctx, vp, venum, last: None, dup_view: None, direct: true, latest: None, ring, next: 0, out: (ow, oh) })
        }
    }

    /// Takes a new screen picture if there is one (else keeps the last) and
    /// scales it into the next encoder picture straight away. The work is
    /// sent to the graphics card at once and Windows' picture handed back
    /// right after, so Windows (and the game) never wait on the recorder.
    /// Err(ACCESS_LOST) means the screen changed (mode switch, UAC): reopen.
    fn grab(&mut self) -> windows::core::Result<bool> {
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res: Option<IDXGIResource> = None;
            match self.dup.AcquireNextFrame(0, &mut info, &mut res) {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(false),
                Err(e) => return Err(e),
            }
            let r: windows::core::Result<bool> = (|| {
                let Some(res) = res else { return Ok(false) };
                if info.LastPresentTime == 0 && self.latest.is_some() {
                    return Ok(false); // only the mouse moved
                }
                let tex: ID3D11Texture2D = res.cast()?;
                // scale from Windows' picture itself (one step); if the
                // driver won't allow that, copy it first (two steps)
                let iv = if self.direct { self.view_of(&tex) } else { None };
                let iv = match iv {
                    Some(v) => v,
                    None => {
                        if self.direct {
                            self.direct = false;
                            log("scaling from a copy of the screen (the driver won't scale it directly)");
                        }
                        if self.last.is_none() {
                            let mut d = D3D11_TEXTURE2D_DESC::default();
                            tex.GetDesc(&mut d);
                            d.BindFlags = (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32;
                            d.MiscFlags = 0;
                            d.CPUAccessFlags = 0;
                            d.Usage = D3D11_USAGE_DEFAULT;
                            d.MipLevels = 1;
                            d.ArraySize = 1;
                            let mut t: Option<ID3D11Texture2D> = None;
                            self.dev.CreateTexture2D(&d, None, Some(&mut t))?;
                            let t = t.unwrap();
                            let v = self.input_view(&t)?;
                            self.last = Some((t, v));
                        }
                        let (t, v) = self.last.as_ref().unwrap();
                        self.ctx.CopyResource(t, &tex);
                        v.clone()
                    }
                };
                let i = self.next % self.ring.len();
                let (_, ov) = &self.ring[i];
                let s = D3D11_VIDEO_PROCESSOR_STREAM {
                    Enable: true.into(),
                    pInputSurface: std::mem::ManuallyDrop::new(Some(iv)),
                    ..Default::default()
                };
                let b = self.vctx.VideoProcessorBlt(&self.vp, ov, 0, std::slice::from_ref(&s));
                drop(std::mem::ManuallyDrop::into_inner(s.pInputSurface));
                b?;
                self.next += 1;
                self.latest = Some(i);
                Ok(true)
            })();
            // send the work now, then give the picture back
            self.ctx.Flush();
            let _ = self.dup.ReleaseFrame();
            r
        }
    }

    fn input_view(&self, t: &ID3D11Texture2D) -> windows::core::Result<ID3D11VideoProcessorInputView> {
        unsafe {
            let vd = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                FourCC: 0,
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: 0 } },
            };
            let mut v: Option<ID3D11VideoProcessorInputView> = None;
            self.vdev.CreateVideoProcessorInputView(t, &self.venum, &vd, Some(&mut v))?;
            v.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))
        }
    }

    /// A scaler view of Windows' own picture (kept: Windows hands back the
    /// same picture each time; a new one gets a new view).
    fn view_of(&mut self, tex: &ID3D11Texture2D) -> Option<ID3D11VideoProcessorInputView> {
        let key = tex.as_raw() as usize;
        if let Some((k, v)) = &self.dup_view {
            if *k == key {
                return Some(v.clone());
            }
        }
        let v = self.input_view(tex).ok()?;
        self.dup_view = Some((key, v.clone()));
        Some(v)
    }

    /// The latest picture at the video's size, ready for the encoder.
    fn picture(&self) -> Option<ID3D11Texture2D> {
        self.latest.map(|i| self.ring[i].0.clone())
    }
}

fn video_sample(tex: &ID3D11Texture2D, t: i64, dur: i64) -> windows::core::Result<IMFSample> {
    unsafe {
        let buf = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, tex, 0, false)?;
        if let Ok(b2) = buf.cast::<IMF2DBuffer>() {
            buf.SetCurrentLength(b2.GetContiguousLength()?)?;
        }
        let s = MFCreateSample()?;
        s.AddBuffer(&buf)?;
        s.SetSampleTime(t)?;
        s.SetSampleDuration(dur)?;
        Ok(s)
    }
}

fn sound_sample(pcm: &[i16], t: i64) -> windows::core::Result<IMFSample> {
    unsafe {
        let bytes = (pcm.len() * 2) as u32;
        let buf = MFCreateMemoryBuffer(bytes)?;
        let mut p: *mut u8 = std::ptr::null_mut();
        buf.Lock(&mut p, None, None)?;
        std::ptr::copy_nonoverlapping(pcm.as_ptr() as *const u8, p, bytes as usize);
        buf.Unlock()?;
        buf.SetCurrentLength(bytes)?;
        let s = MFCreateSample()?;
        s.AddBuffer(&buf)?;
        s.SetSampleTime(t)?;
        s.SetSampleDuration((pcm.len() / 2) as i64 * 10_000_000 / RATE as i64)?;
        Ok(s)
    }
}

/// The recorder's timings, summed between log lines.
struct Stats {
    since: Instant,
    ticks: u32,
    new_pics: u32,
    written: u32,
    grab_sum: f64,
    grab_max: f64,
    write_sum: f64,
    write_max: f64,
}

impl Stats {
    fn new() -> Stats {
        Stats { since: Instant::now(), ticks: 0, new_pics: 0, written: 0, grab_sum: 0.0, grab_max: 0.0, write_sum: 0.0, write_max: 0.0 }
    }
}

/// FrameLens's own GPU scheduling class (Windows' D3DKMT call on our own
/// process only): high while recording, normal again after.
fn gpu_priority(high: bool) {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    type SetClass = unsafe extern "system" fn(*mut std::ffi::c_void, i32) -> i32;
    static F: OnceLock<Option<SetClass>> = OnceLock::new();
    let Some(f) = *F.get_or_init(|| unsafe {
        let lib = LoadLibraryW(wide("gdi32.dll").as_ptr());
        if lib.is_null() {
            return None;
        }
        GetProcAddress(lib, b"D3DKMTSetProcessSchedulingPriorityClass\0".as_ptr()).map(|p| std::mem::transmute::<_, SetClass>(p))
    }) else { return };
    let me = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcess() };
    // 4 high, 3 above normal, 2 normal
    if high {
        for class in [4, 3] {
            let r = unsafe { f(me, class) };
            if r == 0 {
                log(&format!("GPU scheduling for FrameLens: {}", if class == 4 { "high" } else { "above normal" }));
                return;
            }
        }
        log("GPU scheduling for FrameLens: stays normal (Windows refused; running as administrator allows it)");
    } else {
        unsafe { f(me, 2) };
    }
}

// ---- the recorder thread ---------------------------------------------------------------

/// Instant replay pieces: (file, start, end), oldest first.
static PIECES: Mutex<VecDeque<(PathBuf, i64, i64)>> = Mutex::new(VecDeque::new());
const PIECE: i64 = 10 * 10_000_000;

fn replay_dir() -> PathBuf {
    std::env::temp_dir().join("FrameLens FPS replay")
}

fn stamp() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

fn clean_name(s: &str) -> String {
    let c: String = s.chars().map(|c| if "\\/:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let c = c.trim().to_string();
    if c.is_empty() { "Desktop".into() } else { c }
}

/// The game's name for a file name (or "Desktop").
fn game_for_file() -> String {
    let (fs, _, _) = crate::frames::current(0.0);
    clean_name(&fs.map(|f| crate::game_title(f.pid, &f.exe)).unwrap_or_default())
}

fn run() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
            set_state(|s| s.error = format!("Windows' video tools didn't start ({e})."));
            CMDS.lock().unwrap().clear();
            return;
        }
    }
    let _ = std::fs::create_dir_all(replay_dir());
    // old pieces from an earlier session
    if let Ok(rd) = std::fs::read_dir(replay_dir()) {
        for e in rd.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
    PIECES.lock().unwrap().clear();
    let mut scr: Option<Screen> = None;
    let mut encs: Vec<Enc> = Vec::new();
    let mut key = (0i32, 0i32, 0i32, 0i32, false); // size, fps, codec, quality, sound
    let mut codec = 2usize;
    let mut next_frame = now_hns();
    let mut retry_at = Instant::now();
    let mut idle_since: Option<Instant> = None;
    let mut stats = Stats::new();
    // the recorder thread itself runs just above normal
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
    loop {
        let st = crate::settings::get_normal();
        let fps = if st.rec_fps == 30 { 30u32 } else { 60u32 };
        let period = 10_000_000 / fps as i64;
        let k = (st.rec_size, fps as i32, st.rec_codec, st.rec_quality, st.rec_sound);
        // the settings changed: finish what's being written and start again
        if k != key {
            for e in encs.drain(..) {
                let role = e.role;
                finish(e, move |p, _| if role == Role::Replay { let _ = std::fs::remove_file(p); });
            }
            scr = None;
            key = k;
            codec = codec_order(st.rec_codec)[0];
            // sound on or off
            let want_sound = st.rec_sound;
            if want_sound && !SOUND_ON.swap(true, Ordering::SeqCst) {
                let gen = SOUND_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                std::thread::spawn(move || sound_thread(gen));
            } else if !want_sound {
                SOUND_ON.store(false, Ordering::SeqCst);
            }
        }
        let cmds: Vec<Cmd> = std::mem::take(&mut *CMDS.lock().unwrap());
        let replay_wanted = st.replay_on;
        // the screen, opened when something needs it
        let needs = !cmds.is_empty() || replay_wanted || !encs.is_empty();
        if needs && scr.is_none() && Instant::now() >= retry_at {
            match Screen::open(st.rec_size) {
                Ok(s) => {
                    set_state(|x| { x.error.clear(); x.using = format!("{} {} \u{d7} {}", codec_name(codec), s.out.0, s.out.1); });
                    scr = Some(s);
                }
                Err(e) => {
                    log(&format!("screen capture didn't start: {e}"));
                    set_state(|x| x.error = format!("Screen capture didn't start ({}).", msg(&e)));
                    retry_at = Instant::now() + Duration::from_secs(2);
                }
            }
        }
        let now = now_hns();
        // commands
        for c in cmds {
            match c {
                Cmd::Toggle => {
                    if let Some(i) = encs.iter().position(|e| e.role == Role::Manual) {
                        let e = encs.remove(i);
                        finish(e, |p, ok| {
                            if ok {
                                log(&format!("saved {}", p.display()));
                                set_state(|s| s.saved = Some((p.to_path_buf(), Instant::now())));
                            }
                        });
                        set_state(|s| s.rec = None);
                    } else if let Some(s) = &scr {
                        let dir = folder();
                        let _ = std::fs::create_dir_all(&dir);
                        let path = dir.join(format!("{} {}.mp4", game_for_file(), stamp()));
                        match open_any(&path, s, fps, &mut codec, &st, Role::Manual, now) {
                            Ok(e) => {
                                log(&format!("recording to {}", path.display()));
                                set_state(|x| { x.rec = Some((Instant::now(), path.clone())); x.error.clear(); });
                                encs.push(e);
                            }
                            Err(e) => set_state(|x| x.error = format!("Recording didn't start ({}).", msg(&e))),
                        }
                    }
                }
                Cmd::SaveReplay => {
                    // close the piece being written, then join the last pieces
                    if let Some(i) = encs.iter().position(|e| e.role == Role::Replay) {
                        let e = encs.remove(i);
                        let t0 = e.t0;
                        finish(e, move |p, ok| if ok { PIECES.lock().unwrap().push_back((p.to_path_buf(), t0, now)) });
                    }
                    let secs = st.replay_secs.clamp(10, 600) as i64;
                    let out = folder().join(format!("Replay {} {}.mp4", game_for_file(), stamp()));
                    std::thread::spawn(move || join_replay(out, now - secs * 10_000_000));
                }
                Cmd::BenchStart(path, t0) => {
                    if let Some(s) = &scr {
                        if let Some(d) = path.parent() {
                            let _ = std::fs::create_dir_all(d);
                        }
                        match open_any(&path, s, fps, &mut codec, &st, Role::Bench, t0) {
                            Ok(e) => {
                                set_state(|x| x.bench = true);
                                encs.push(e);
                            }
                            Err(e) => set_state(|x| x.error = format!("The run's video didn't start ({}).", msg(&e))),
                        }
                    }
                }
                Cmd::BenchStop(keep) => {
                    if let Some(i) = encs.iter().position(|e| e.role == Role::Bench) {
                        let e = encs.remove(i);
                        finish(e, move |p, ok| if !keep || !ok { let _ = std::fs::remove_file(p); });
                    }
                    set_state(|x| x.bench = false);
                }
            }
        }
        // instant replay: a piece is always being written; a new one every 10 s
        if let Some(s) = &scr {
            let has = encs.iter().position(|e| e.role == Role::Replay);
            match (replay_wanted, has) {
                (true, None) => {
                    let path = replay_dir().join(format!("piece {now}.mp4"));
                    match open_any(&path, s, fps, &mut codec, &st, Role::Replay, now) {
                        Ok(e) => encs.push(e),
                        Err(e) => {
                            set_state(|x| x.error = format!("Instant replay didn't start ({}).", msg(&e)));
                            retry_at = Instant::now() + Duration::from_secs(5);
                        }
                    }
                }
                (true, Some(i)) if now - encs[i].t0 >= PIECE => {
                    let e = encs.remove(i);
                    let t0 = e.t0;
                    finish(e, move |p, ok| if ok { PIECES.lock().unwrap().push_back((p.to_path_buf(), t0, now)) });
                    let path = replay_dir().join(format!("piece {now}.mp4"));
                    if let Ok(e) = open_any(&path, s, fps, &mut codec, &st, Role::Replay, now) {
                        encs.push(e);
                    }
                }
                (false, Some(i)) => {
                    let e = encs.remove(i);
                    finish(e, |p, _| { let _ = std::fs::remove_file(p); });
                }
                _ => {}
            }
            set_state(|x| x.replay = replay_wanted && encs.iter().any(|e| e.role == Role::Replay));
        }
        // old pieces: only as many as the replay length needs
        {
            let keep_from = now - (st.replay_secs.clamp(10, 600) as i64 + 25) * 10_000_000;
            let mut q = PIECES.lock().unwrap();
            while q.front().map_or(false, |p| p.2 < keep_from) {
                if let Some((p, _, _)) = q.pop_front() {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        // nothing to do for a while: the thread ends (it starts again when needed)
        if encs.is_empty() && !replay_wanted && CMDS.lock().unwrap().is_empty() {
            let since = *idle_since.get_or_insert_with(Instant::now);
            if since.elapsed() > Duration::from_secs(3) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        idle_since = None;
        // one picture per frame time
        let wait = next_frame - now_hns();
        if wait > 0 {
            std::thread::sleep(Duration::from_nanos(wait as u64 * 100));
        }
        let t = now_hns();
        next_frame = if t - next_frame > period * 4 { t + period } else { next_frame + period };
        if let Some(s) = scr.as_mut() {
            let g0 = Instant::now();
            let got = s.grab();
            let g_ms = g0.elapsed().as_secs_f64() * 1000.0;
            if let Ok(true) = got {
                stats.new_pics += 1;
            }
            stats.grab_sum += g_ms;
            stats.grab_max = stats.grab_max.max(g_ms);
            if let Err(e) = got {
                // the screen changed (resolution, fullscreen switch, a UAC
                // prompt): open it again; the videos keep their size
                log(&format!("screen capture lost ({}), reopening", msg(&e)));
                let out = s.out;
                scr = None;
                if !encs.is_empty() {
                    if let Ok(n) = Screen::open(st.rec_size) {
                        if n.out == out {
                            scr = Some(n);
                        } else {
                            // a different size: the files being written end here
                            for e in encs.drain(..) {
                                let role = e.role;
                                finish(e, move |p, ok| {
                                    if role == Role::Replay { let _ = std::fs::remove_file(p); }
                                    else if ok { set_state(|s| s.saved = Some((p.to_path_buf(), Instant::now()))); }
                                });
                            }
                            set_state(|x| { x.rec = None; x.bench = false; });
                            scr = Some(n);
                        }
                    }
                }
                continue;
            }
            let w0 = Instant::now();
            match s.picture() {
                Some(tex) => {
                    for e in encs.iter_mut() {
                        let ts = t - e.t0;
                        if ts < 0 || ts <= e.last_v {
                            continue;
                        }
                        e.last_v = ts;
                        if let Ok(smp) = video_sample(&tex, ts, period) {
                            if let Err(err) = unsafe { e.w.WriteSample(e.vs, &smp) } {
                                log(&format!("video write: {}", msg(&err)));
                            }
                        }
                        stats.written += 1;
                    }
                }
                None => {}
            }
            let w_ms = w0.elapsed().as_secs_f64() * 1000.0;
            stats.write_sum += w_ms;
            stats.write_max = stats.write_max.max(w_ms);
            stats.ticks += 1;
            // the recorder's timings, every 5 s while it runs (debug.txt)
            if stats.since.elapsed() >= Duration::from_secs(5) {
                let n = stats.ticks.max(1) as f64;
                log(&format!("5 s: {} new screen pictures, {} written, take {:.2} ms avg / {:.2} max, write {:.2} ms avg / {:.2} max",
                             stats.new_pics, stats.written, stats.grab_sum / n, stats.grab_max, stats.write_sum / n, stats.write_max));
                stats = Stats::new();
            }
        }
        // sound for every file that takes it
        let pieces: Vec<(i64, Vec<i16>)> = SOUND.lock().unwrap().drain(..).collect();
        for (t, pcm) in pieces {
            for e in encs.iter() {
                if let Some(a) = e.aus {
                    if t >= e.t0 {
                        if let Ok(smp) = sound_sample(&pcm, t - e.t0) {
                            let _ = unsafe { e.w.WriteSample(a, &smp) };
                        }
                    }
                }
            }
        }
    }
    SOUND_ON.store(false, Ordering::SeqCst);
    scr = None;
    let _ = scr;
    gpu_priority(false);
    log("recorder idle");
}

/// Opens a file with the chosen codec, falling back to H.264.
fn open_any(path: &Path, s: &Screen, fps: u32, codec: &mut usize, st: &crate::settings::Settings, role: Role, t0: i64)
            -> windows::core::Result<Enc> {
    let mut last = None;
    for c in codec_order(st.rec_codec) {
        match open_enc(path, &s.mgr, s.out.0, s.out.1, fps, c, st.rec_quality, st.rec_sound, role, t0) {
            Ok(e) => {
                if c != *codec {
                    *codec = c;
                    set_state(|x| x.using = format!("{} {} \u{d7} {}", codec_name(c), s.out.0, s.out.1));
                }
                return Ok(e);
            }
            Err(e) => {
                log(&format!("{} encoder didn't open: {}", codec_name(c), msg(&e)));
                let _ = std::fs::remove_file(path);
                last = Some(e);
            }
        }
    }
    Err(last.unwrap_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL)))
}

/// Saves the instant replay: the pieces from `from` on, joined into `out`.
fn join_replay(out: PathBuf, from: i64) {
    // the piece just closed is still being finished
    let t = Instant::now();
    while FINISHING.load(Ordering::SeqCst) > 0 && t.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let parts: Vec<(PathBuf, i64, i64)> = PIECES.lock().unwrap().iter().filter(|p| p.2 > from).cloned().collect();
    if parts.is_empty() {
        set_state(|s| s.error = "Nothing to save yet: instant replay needs a few seconds first.".into());
        return;
    }
    let _ = std::fs::create_dir_all(out.parent().unwrap_or(Path::new(".")));
    let base = parts[0].1;
    let list: Vec<(PathBuf, i64, i64)> = parts.iter().enumerate()
        .map(|(i, p)| (p.0.clone(), p.1 - base, if i == 0 { (from - p.1).max(0) } else { 0 })).collect();
    match remux(&list, &out, None) {
        Ok(()) => {
            log(&format!("replay saved: {}", out.display()));
            set_state(|s| s.saved = Some((out.clone(), Instant::now())));
        }
        Err(e) => {
            log(&format!("replay save failed: {e}"));
            set_state(|s| s.error = format!("The replay couldn't be saved ({}).", msg(&e)));
        }
    }
}

// ---- joining and cutting without re-encoding ------------------------------------------

/// Copies the video and sound of each part, in order, into `out` without
/// encoding again. Each part: (file, where it sits in the result, where to
/// start reading in it). `to` cuts the result short (100 ns units).
pub fn remux(parts: &[(PathBuf, i64, i64)], out: &Path, to: Option<i64>) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let open = |p: &Path| -> windows::core::Result<IMFSourceReader> {
            let w = wide(&p.to_string_lossy());
            MFCreateSourceReaderFromURL(PCWSTR(w.as_ptr()), None)
        };
        let first = open(&parts[0].0)?;
        let wv = wide(&out.to_string_lossy());
        let wr = MFCreateSinkWriterFromURL(PCWSTR(wv.as_ptr()), None, None)?;
        let vt = first.GetNativeMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0)?;
        let vs = wr.AddStream(&vt)?;
        wr.SetInputMediaType(vs, &vt, None)?;
        let aus = match first.GetNativeMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, 0) {
            Ok(at) => {
                let s = wr.AddStream(&at)?;
                wr.SetInputMediaType(s, &at, None)?;
                Some(s)
            }
            Err(_) => None,
        };
        drop(first);
        wr.BeginWriting()?;
        let mut base: Option<i64> = None;
        'parts: for (path, at, from) in parts {
            let r = open(path)?;
            if *from > 0 {
                let pv = windows::core::PROPVARIANT::from(*from);
                let _ = r.SetCurrentPosition(&windows::core::GUID::zeroed(), &pv);
            }
            loop {
                let mut idx = 0u32;
                let mut flags = 0u32;
                let mut ts = 0i64;
                let mut smp: Option<IMFSample> = None;
                r.ReadSample(MF_SOURCE_READER_ANY_STREAM.0 as u32, 0, Some(&mut idx), Some(&mut flags), Some(&mut ts), Some(&mut smp))?;
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    break;
                }
                let Some(smp) = smp else { continue };
                let video = r.GetCurrentMediaType(idx).ok()
                    .and_then(|t| t.GetGUID(&MF_MT_MAJOR_TYPE).ok()).map_or(false, |g| g == MFMediaType_Video);
                let t_all = ts + at;
                // everything is timed from the first picture written
                if base.is_none() {
                    if !video {
                        continue;
                    }
                    base = Some(t_all);
                }
                let tt = t_all - base.unwrap();
                if tt < 0 {
                    continue;
                }
                if let Some(end) = to {
                    if tt > end && video {
                        break 'parts;
                    }
                }
                smp.SetSampleTime(tt)?;
                let stream = if video { vs } else if let Some(a) = aus { a } else { continue };
                wr.WriteSample(stream, &smp)?;
            }
        }
        wr.Finalize()?;
        Ok(())
    }
}

/// Saves `from` to `to` seconds of a benchmark video as its own file (in the
/// videos folder). Runs in the background; the result shows in state().
pub fn save_clip(src: PathBuf, from: f64, to: f64, name: String) {
    std::thread::spawn(move || {
        let dir = folder();
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join(format!("{} {}.mp4", clean_name(&name), stamp()));
        let a = (from.max(0.0) * 1e7) as i64;
        match remux(&[(src, 0, a)], &out, Some(((to - from).max(0.5) * 1e7) as i64)) {
            Ok(()) => set_state(|s| s.saved = Some((out.clone(), Instant::now()))),
            Err(e) => set_state(|s| s.error = format!("The clip couldn't be saved ({}).", msg(&e))),
        }
    });
}

// ---- the benchmark video player --------------------------------------------------------
//
// Decodes a run's video at the size it's shown (Windows' own decoder and
// scaler), one worker per open video. The settings window asks for the
// picture at a time; the worker seeks and decodes forward to it.

/// A decoded picture: RGBA bytes, its size and its time in seconds.
#[derive(Clone)]
pub struct Frame {
    pub rgba: Arc<Vec<u8>>,
    pub w: i32,
    pub h: i32,
    #[allow(dead_code)]
    pub t: f64,
}

struct Player {
    want: f64,
    size: (u32, u32),
    frame: Option<Frame>,
    fps: f64,
    asked: Instant,
    error: String,
}

static PLAYERS: Mutex<Vec<(PathBuf, Arc<Mutex<Player>>)>> = Mutex::new(Vec::new());

/// The picture of `path` at `t` seconds, at about `w` x `h` (the latest one
/// decoded; the right one follows in a moment). Also its frame rate.
pub fn video_frame(path: &Path, t: f64, w: u32, h: u32) -> (Option<Frame>, f64, String) {
    let mut ps = PLAYERS.lock().unwrap();
    let p = match ps.iter().find(|(pp, _)| pp == path) {
        Some((_, p)) => p.clone(),
        None => {
            let p = Arc::new(Mutex::new(Player { want: t, size: (w & !1, h & !1), frame: None, fps: 60.0, asked: Instant::now(), error: String::new() }));
            ps.push((path.to_path_buf(), p.clone()));
            let (pp, pc) = (path.to_path_buf(), p.clone());
            std::thread::spawn(move || player_thread(pp, pc));
            p
        }
    };
    drop(ps);
    let mut g = p.lock().unwrap();
    g.want = t.max(0.0);
    g.asked = Instant::now();
    (g.frame.clone(), g.fps, g.error.clone())
}

fn player_thread(path: PathBuf, me: Arc<Mutex<Player>>) {
    let r: windows::core::Result<()> = (|| unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let mut a: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut a, 2)?;
        let a = a.unwrap();
        a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        let w = wide(&path.to_string_lossy());
        let r = MFCreateSourceReaderFromURL(PCWSTR(w.as_ptr()), &a)?;
        let vid = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        r.SetStreamSelection(vid, true)?;
        let native = r.GetNativeMediaType(vid, 0)?;
        let fr = native.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or((60u64 << 32) | 1);
        let fps = ((fr >> 32) as f64 / (fr & 0xFFFF_FFFF).max(1) as f64).clamp(1.0, 500.0);
        let (sw, sh) = native.GetUINT64(&MF_MT_FRAME_SIZE).map(|v| ((v >> 32) as u32, v as u32)).unwrap_or((1920, 1080));
        // decoded at the size it's shown (keeping its shape)
        let (bw, bh) = me.lock().unwrap().size;
        let f = (bw as f64 / sw as f64).min(bh as f64 / sh as f64).min(1.0);
        let (ow, oh) = (((sw as f64 * f) as u32 & !1).max(16), ((sh as f64 * f) as u32 & !1).max(16));
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, ((ow as u64) << 32) | oh as u64)?;
        t.SetUINT32(&MF_MT_DEFAULT_STRIDE, ow * 4)?;
        r.SetCurrentMediaType(vid, None, &t)?;
        let cur = r.GetCurrentMediaType(vid)?;
        let (ow, oh) = cur.GetUINT64(&MF_MT_FRAME_SIZE).map(|v| ((v >> 32) as u32, v as u32)).unwrap_or((ow, oh));
        let stride = cur.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|v| v as i32).unwrap_or((ow * 4) as i32);
        me.lock().unwrap().fps = fps;
        let half = 0.5 / fps;
        let mut at: f64 = -1.0; // the time of the picture decoded last
        let mut ended = false;
        loop {
            let (want, idle) = {
                let g = me.lock().unwrap();
                (g.want, g.asked.elapsed() > Duration::from_secs(20))
            };
            if idle {
                break;
            }
            // close enough already
            if at >= 0.0 && (want - at).abs() <= half && !ended || (ended && want >= at) {
                std::thread::sleep(Duration::from_millis(4));
                continue;
            }
            // backwards, or far ahead: jump (to the key picture before) and decode on
            if at < 0.0 || want < at - half || want > at + 1.5 || ended {
                let pv = windows::core::PROPVARIANT::from(((want - 0.05).max(0.0) * 1e7) as i64);
                r.SetCurrentPosition(&windows::core::GUID::zeroed(), &pv)?;
                ended = false;
                at = -1.0;
            }
            // decode forward to the wanted picture (checking for a new want)
            loop {
                let mut flags = 0u32;
                let mut ts = 0i64;
                let mut smp: Option<IMFSample> = None;
                r.ReadSample(vid, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut smp))?;
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    ended = true;
                    break;
                }
                let Some(smp) = smp else { continue };
                let st = ts as f64 / 1e7;
                at = st;
                let target = me.lock().unwrap().want;
                if st + half < target && target - st < 1.5 {
                    continue; // not there yet
                }
                // this one: to RGBA for the settings window
                let buf = smp.ConvertToContiguousBuffer()?;
                let mut p: *mut u8 = std::ptr::null_mut();
                let mut len = 0u32;
                buf.Lock(&mut p, None, Some(&mut len))?;
                let need = (ow * oh * 4) as usize;
                let mut rgba = vec![0u8; need];
                if !p.is_null() && len as usize >= need {
                    let rowb = (ow * 4) as usize;
                    for y in 0..oh as usize {
                        let sy = if stride < 0 { oh as usize - 1 - y } else { y };
                        let src = std::slice::from_raw_parts(p.add(sy * rowb), rowb);
                        let dst = &mut rgba[y * rowb..(y + 1) * rowb];
                        for x in 0..ow as usize {
                            dst[x * 4] = src[x * 4 + 2];
                            dst[x * 4 + 1] = src[x * 4 + 1];
                            dst[x * 4 + 2] = src[x * 4];
                            dst[x * 4 + 3] = 255;
                        }
                    }
                }
                let _ = buf.Unlock();
                me.lock().unwrap().frame = Some(Frame { rgba: Arc::new(rgba), w: ow as i32, h: oh as i32, t: st });
                crate::hud::repaint_soon();
                break;
            }
        }
        Ok(())
    })();
    if let Err(e) = r {
        log(&format!("player {}: {e}", path.display()));
        me.lock().unwrap().error = format!("This video can't be played here ({}).", msg(&e));
        crate::hud::repaint_soon();
        // keep the error showing a while, then let it be tried again
        std::thread::sleep(Duration::from_secs(10));
    }
    PLAYERS.lock().unwrap().retain(|(_, p)| !Arc::ptr_eq(p, &me));
}

/// Forgets open videos (a run deleted, the tab left).
pub fn close_videos() {
    PLAYERS.lock().unwrap().clear();
}

#[allow(dead_code)]
fn _unused(b: BOOL) -> bool {
    b.as_bool()
}
