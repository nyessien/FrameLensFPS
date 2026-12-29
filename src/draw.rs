// Drawing for the overlay and the settings window: a canvas of premultiplied
// BGRA pixels with soft (antialiased) text, lines, rings and panels. Text is
// drawn by Windows (GDI) into a mask, then blended in its colour, so it
// works on see-through glass too.

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;

use crate::wide;

// ---- fonts (Barlow, Roboto Mono, Chakra Petch and JetBrains Mono, SIL Open Font License, carried
// inside the app so nothing has to be installed) ----

static CHAKRA_MED: &[u8] = include_bytes!("../fonts/ChakraPetch-Medium.ttf");
static CHAKRA_SEMI: &[u8] = include_bytes!("../fonts/ChakraPetch-SemiBold.ttf");
static CHAKRA_BOLD: &[u8] = include_bytes!("../fonts/ChakraPetch-Bold.ttf");
static MONO_BOLD: &[u8] = include_bytes!("../fonts/JetBrainsMono-Bold.ttf");
static VT323: &[u8] = include_bytes!("../fonts/VT323-Regular.ttf");
// the settings window's font: Barlow, with arrows and triangles added (see OFL-Barlow.txt)
static BARLOW_REG: &[u8] = include_bytes!("../fonts/BarlowFL-400.ttf");
static BARLOW_SEMI: &[u8] = include_bytes!("../fonts/BarlowFL-600.ttf");
static BARLOW_BOLD: &[u8] = include_bytes!("../fonts/BarlowFL-700.ttf");
// the overlay's own font: Barlow Semi Condensed for names, Roboto Mono for figures
// (symbols added; see OFL-Barlow.txt and OFL-RobotoMono.txt)
static BSC_MED: &[u8] = include_bytes!("../fonts/BarlowSCFL-500.ttf");
static BSC_SEMI: &[u8] = include_bytes!("../fonts/BarlowSCFL-600.ttf");
static BSC_BOLD: &[u8] = include_bytes!("../fonts/BarlowSCFL-700.ttf");
static ROBOTO_MONO: &[u8] = include_bytes!("../fonts/RobotoMonoFL-700.ttf");
/// The overlay's default font (its Windows name).
pub const OVERLAY_DEFAULT: &str = "Barlow SC FL";
// the themed overlay styles' fonts (SIL Open Font License or Apache 2.0, see
// fonts\themes), registered as "FLT Face 1" .. "FLT Face 12"
static THEME_FONTS: [&[u8]; 15] = [
    include_bytes!("../fonts/themes/Orbitron.ttf"),
    include_bytes!("../fonts/themes/ShareTech.ttf"),
    include_bytes!("../fonts/themes/Creepster.ttf"),
    include_bytes!("../fonts/themes/Elite.ttf"),
    include_bytes!("../fonts/themes/Bangers.ttf"),
    include_bytes!("../fonts/themes/Fredoka.ttf"),
    include_bytes!("../fonts/themes/Rajdhani.ttf"),
    include_bytes!("../fonts/themes/Bowlby.ttf"),
    include_bytes!("../fonts/themes/Audiowide.ttf"),
    include_bytes!("../fonts/themes/Manrope.ttf"),
    include_bytes!("../fonts/themes/PressStart.ttf"),
    include_bytes!("../fonts/themes/Stencil.ttf"),
    // Libre Baskerville, renamed "FLT Face 13" (E-ink's FPS)
    include_bytes!("../fonts/themes/Serif.ttf"),
    // Manrope semi-bold and bold, renamed "FLT Face 14" and "15" (E-ink's text)
    include_bytes!("../fonts/themes/EinkSemi.ttf"),
    include_bytes!("../fonts/themes/EinkBold.ttf"),
];
/// Theme font numbers.
pub const TF_ORBITRON: u8 = 0;
pub const TF_SHARETECH: u8 = 1;
pub const TF_CREEPSTER: u8 = 2;
pub const TF_ELITE: u8 = 3;
pub const TF_BANGERS: u8 = 4;
pub const TF_FREDOKA: u8 = 5;
pub const TF_RAJDHANI: u8 = 6;
pub const TF_BOWLBY: u8 = 7;
pub const TF_AUDIOWIDE: u8 = 8;
pub const TF_MANROPE: u8 = 9;
pub const TF_PRESSSTART: u8 = 10;
pub const TF_STENCIL: u8 = 11;
pub const TF_VT323: u8 = 12;
pub const TF_SERIF: u8 = 13;
pub const TF_EINK_SEMI: u8 = 14;
pub const TF_EINK_BOLD: u8 = 15;

pub unsafe fn load_fonts() {
    for f in [CHAKRA_MED, CHAKRA_SEMI, CHAKRA_BOLD, MONO_BOLD, VT323, BARLOW_REG, BARLOW_SEMI, BARLOW_BOLD, BSC_MED, BSC_SEMI, BSC_BOLD, ROBOTO_MONO].into_iter().chain(THEME_FONTS) {
        let mut n = 0u32;
        AddFontMemResourceEx(f.as_ptr() as *const c_void, f.len() as u32, null_mut(), &mut n);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    // the settings window: Barlow FL (ships with FrameLens)
    Medium,
    Semi,
    Bold,
    Mono,
    // the overlay: the font chosen on the Look tab
    OMedium,
    OSemi,
    OBold,
    OMono,
    // the Retro LCD style's digits
    Lcd,
    // a themed style's font (TF_ numbers)
    T(u8),
}

static FONT_GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn overlay_font() -> &'static Mutex<String> {
    static F: OnceLock<Mutex<String>> = OnceLock::new();
    F.get_or_init(|| Mutex::new(OVERLAY_DEFAULT.into()))
}

/// Choose the overlay's font.
pub fn set_overlay_font(name: &str) {
    let mut f = overlay_font().lock().unwrap();
    if *f != name {
        *f = name.to_string();
        FONT_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Whether Windows has a font of this name (the built in ones always count).
pub fn font_installed(name: &str) -> bool {
    if name == "Chakra Petch" || name == "JetBrains Mono" || name == OVERLAY_DEFAULT {
        return true;
    }
    static CACHE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let c = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(v) = c.lock().unwrap().get(name).copied() {
        return v;
    }
    let ok = unsafe {
        let f = CreateFontW(-20, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, wide(name).as_ptr());
        let dc = CreateCompatibleDC(null_mut());
        let old = SelectObject(dc, f as HGDIOBJ);
        let mut buf = [0u16; 64];
        let n = GetTextFaceW(dc, 64, buf.as_mut_ptr()).clamp(0, 64) as usize;
        SelectObject(dc, old);
        DeleteDC(dc);
        DeleteObject(f as HGDIOBJ);
        let got: String = String::from_utf16_lossy(&buf[..n]).trim_end_matches('\0').to_string();
        got.eq_ignore_ascii_case(name)
    };
    c.lock().unwrap().insert(name.to_string(), ok);
    ok
}

/// The settings window's fonts: (body, labels, titles). Barlow FL ships with
/// FrameLens, so the window looks the same on every PC; body text at a normal
/// weight, which holds up at small sizes.
const APP_BODY: &str = "Barlow FL";
const APP_LABEL: &str = "Barlow FL SemiBold";
const APP_TITLE: &str = "Barlow FL";

/// A Bahnschrift variant that carries its own weight in its name.
fn named_weight(name: &str) -> bool {
    name.starts_with("Bahnschrift") && (name.contains("Light") || name.contains("SemiBold"))
}

fn font(face: Face, px: i32) -> HFONT {
    font_q(face, px, false)
}

/// A font, with ClearType smoothing (the settings window's solid background)
/// or grey (everything laid on see-through panels). ClearType here keeps the
/// same letter widths as grey, so text measures the same either way.
fn font_q(face: Face, px: i32, cleartype: bool) -> HFONT {
    static CACHE: OnceLock<Mutex<HashMap<(Face, i32, u32, bool), usize>>> = OnceLock::new();
    let c = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let gen = FONT_GEN.load(std::sync::atomic::Ordering::Relaxed);
    if let Some(f) = c.lock().unwrap().get(&(face, px, gen, cleartype)).copied() {
        return f as HFONT;
    }
    // CLEARTYPE_QUALITY (5) or ANTIALIASED_QUALITY (4)
    let q: u32 = if cleartype { 5 } else { 4 };
    let ovl = overlay_font().lock().unwrap().clone();
    let ovl = if font_installed(&ovl) { ovl } else { OVERLAY_DEFAULT.to_string() };
    let chakra = ovl == "Chakra Petch";
    let barlow = ovl == OVERLAY_DEFAULT;
    let (name, weight): (String, i32) = match face {
        Face::Medium => (APP_BODY.into(), 400),
        Face::Semi => (APP_LABEL.into(), 600),
        Face::Bold => (APP_TITLE.into(), 700),
        Face::Mono => (APP_LABEL.into(), 600),
        // Barlow Semi Condensed comes as one family per weight
        Face::OMedium if barlow => ("Barlow SC FL Medium".to_string(), 500),
        Face::OSemi if barlow => ("Barlow SC FL SemiBold".to_string(), 600),
        Face::OBold if barlow => (OVERLAY_DEFAULT.to_string(), 700),
        Face::OMono if barlow => ("Roboto Mono FL".to_string(), 700),
        Face::OMedium => (ovl.clone(), 500),
        Face::OSemi => (ovl.clone(), 600),
        Face::OBold => (ovl.clone(), 700),
        Face::OMono => (if chakra { "JetBrains Mono".to_string() } else { ovl.clone() }, 700),
        Face::Lcd => ("VT323".to_string(), 400),
        Face::T(i) => (match i {
            TF_VT323 => "VT323".to_string(),
            _ if i >= TF_SERIF => format!("FLT Face {i}"),
            _ => format!("FLT Face {}", i + 1),
        }, 400),
    };
    // a Light or SemiBold Bahnschrift keeps the weight in its name
    let weight = if matches!(face, Face::OMedium | Face::OSemi | Face::OBold | Face::OMono) && named_weight(&name) { 400 } else { weight };
    // grey antialiasing (4): text is laid on see-through panels
    let mut f = unsafe { CreateFontW(-px.max(6), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, q, 0, wide(&name).as_ptr()) };
    // Some Windows builds give plain Bahnschrift spread-out digits at some
    // sizes (digits far wider than letters). Checked once per size; such a
    // font is swapped for SemiBold, whose digits come out right.
    if name == "Bahnschrift" && digits_spread(f) {
        let alt = if font_installed("Bahnschrift SemiBold") { "Bahnschrift SemiBold" } else { "Segoe UI" };
        let f2 = unsafe { CreateFontW(-px.max(6), 0, 0, 0, if alt == "Segoe UI" { 600 } else { 400 }, 0, 0, 0, 1, 0, 0, q, 0, wide(alt).as_ptr()) };
        if !f2.is_null() {
            unsafe { DeleteObject(f as HGDIOBJ) };
            f = f2;
        }
    }
    c.lock().unwrap().insert((face, px, gen, cleartype), f as usize);
    f
}

/// Digits much wider than letters: "0123456789" against "nnnnnnnnnn"
/// (normally about the same width in Bahnschrift).
fn digits_spread(f: HFONT) -> bool {
    unsafe {
        // its own DC: measuring elsewhere may be using the shared one
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return false;
        }
        let old = SelectObject(dc, f as HGDIOBJ);
        let w = |s: &str| {
            let t: Vec<u16> = s.encode_utf16().collect();
            let mut sz = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut sz);
            sz.cx
        };
        let (d, n) = (w("0123456789"), w("nnnnnnnnnn"));
        SelectObject(dc, old);
        DeleteDC(dc);
        n > 0 && d as f64 > n as f64 * 1.35
    }
}

/// One DC with a 1×1 bitmap, for measuring text.
fn measure_dc() -> HDC {
    static DC: OnceLock<usize> = OnceLock::new();
    *DC.get_or_init(|| unsafe { CreateCompatibleDC(null_mut()) as usize }) as HDC
}

/// While a themed style is laid out, the overlay's fonts are measured as the
/// fonts that style really draws with, so a panel is always wide enough.
#[derive(Clone, Copy)]
pub struct MeasureAs {
    pub head: u8,
    pub label: u8,
    pub num: u8,
    pub big: u8,
    pub big_px: i32,
    pub scale: fn(u8, bool) -> f32,
    /// readings and names stay in the overlay's own font (Use my font for figures)
    pub mine: bool,
}

thread_local! {
    static MEASURE_AS: std::cell::Cell<Option<MeasureAs>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    /// The overlay is drawing with superscript units (App settings, Numbers).
    static SUP_UNITS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn set_sup_units(on: bool) {
    SUP_UNITS.with(|c| c.set(on));
}

/// "7.0 ms" -> ("7.0", "ms"): a figure followed by one of the overlay's units.
fn split_unit(s: &str) -> Option<(&str, &str)> {
    const UNITS: [&str; 18] = ["MB/s", "GB/s", "KB/s", "rpm", "RPM", "MHz", "GHz", "FPS", "\u{b0}C", "\u{b0}F", "ms", "GB", "MB", "TB", "mV", "dB", "%", "W"];
    let t = s.trim();
    for u in UNITS {
        if let Some(num) = t.strip_suffix(u) {
            let num = num.trim_end();
            let ok = !num.is_empty() && num.chars().any(|c| c.is_ascii_digit())
                && num.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+' | '\u{2212}' | ':' | ' ' | '\u{b7}'));
            if ok {
                return Some((num, u));
            }
        }
    }
    None
}

/// Which theme fonts measuring uses now (0 for the overlay's own), so held
/// widths from one style aren't reused for another.
pub fn measure_tag() -> u32 {
    MEASURE_AS.with(|c| c.get()).map_or(0, |m| 1 + m.num as u32 * 256 + m.label as u32)
}

pub fn measure_as(m: Option<MeasureAs>) {
    MEASURE_AS.with(|c| c.set(m));
}

/// A figure's small tag after it ("86°C MEM"): its size and the gap before.
fn tag_px(px: i32) -> (i32, i32) {
    (((px as f32) * 0.62).round().max(6.0) as i32, (px / 5).max(2))
}

pub fn measure(s: &str, face: Face, px: i32) -> (i32, i32) {
    // a figure, then a small tag naming it (see text_a): just a small gap,
    // so it takes no more room than it needs
    if let Some((main, tag)) = s.split_once('\x1e') {
        let (mw, mh) = measure(main, face, px);
        let (tp, gap) = tag_px(px);
        let tw = measure_raw(tag, Face::Semi, tp).0;
        return (mw + gap + tw, mh);
    }
    // what's added, a divider, then the figure (see text_a)
    if let Some((add, main)) = s.split_once('\x1f') {
        let (aw, _) = measure(add, face, px);
        let (mw, mh) = measure(main, face, px);
        let gap = (px / 3).max(3);
        return (aw + gap * 2 + 1 + mw, mh);
    }
    // superscript units are measured as they're drawn
    if SUP_UNITS.with(|c| c.get()) {
        if let Some((num, unit)) = split_unit(s) {
            SUP_UNITS.with(|c| c.set(false));
            let up = ((px as f32) * 0.6).round().max(6.0) as i32;
            let (nw, nh) = measure(num, face, px);
            let uw = measure(unit, face, up).0;
            SUP_UNITS.with(|c| c.set(true));
            return (nw + (px / 12).max(1) + uw, nh);
        }
    }
    if let Some(m) = MEASURE_AS.with(|c| c.get()) {
        let pick = match face {
            Face::OBold => Some((m.head, true)),
            Face::OMedium | Face::OSemi if !m.mine => Some((m.label, true)),
            Face::OMono if px >= m.big_px => Some((m.big, false)),
            Face::OMono if !m.mine => Some((m.num, false)),
            _ => None,
        };
        if let Some((f, label)) = pick {
            let mut p2 = ((px as f32) * (m.scale)(f, label)).round() as i32;
            if f == TF_PRESSSTART {
                p2 = ((p2 + 3) / 8 * 8).max(8);
            }
            return measure_raw(s, Face::T(f), p2);
        }
    }
    measure_raw(s, face, px)
}

fn measure_raw(s: &str, face: Face, px: i32) -> (i32, i32) {
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = LOCK.lock().unwrap();
    unsafe {
        let dc = measure_dc();
        SelectObject(dc, font(face, px) as HGDIOBJ);
        let t: Vec<u16> = s.encode_utf16().collect();
        let mut sz = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut sz);
        (sz.cx, sz.cy)
    }
}

pub const LEFT: u8 = 0;
pub const CENTRE: u8 = 1;
pub const RIGHT: u8 = 2;

/// Text shadows drawn as a thin outline instead (No panel's choice).
pub static OUTLINE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    dc: HDC,
    mask_bmp: HBITMAP,
    mask: *mut u32,
    cover: Vec<f32>,
    /// The settings window in its light theme: colours swap as they're drawn
    pub light: bool,
    /// Text with ClearType smoothing: only on a solid background (the settings window)
    pub cleartype: bool,
}

unsafe impl Send for Canvas {}

fn dib(w: i32, h: i32) -> (HBITMAP, *mut u32) {
    unsafe {
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut bits: *mut c_void = null_mut();
        let b = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        (b, bits as *mut u32)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.mask_bmp as HGDIOBJ);
        }
    }
}

fn rgb_of(c: u32) -> (f32, f32, f32) {
    (((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32)
}

impl Canvas {
    /// A colour as this canvas draws it: itself, or its light-theme version.
    #[inline]
    fn tc(&self, rgb: u32, kind: u8) -> u32 {
        if self.light { light_of(rgb, kind) } else { rgb }
    }

    pub fn new(w: i32, h: i32) -> Canvas {
        let (w, h) = (w.max(1), h.max(1));
        let (mask_bmp, mask) = dib(w, h);
        let dc = unsafe {
            let dc = CreateCompatibleDC(null_mut());
            SelectObject(dc, mask_bmp as HGDIOBJ);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0x00FF_FFFF);
            dc
        };
        Canvas { w, h, px: vec![0; (w * h) as usize], dc, mask_bmp, mask, cover: Vec::new(), light: false, cleartype: false }
    }

    /// Blend one pixel (a = 0..1 coverage × opacity).
    #[inline]
    /// One pixel with its own cover for red, green and blue (ClearType text).
    fn put3(&mut self, x: i32, y: i32, c: (f32, f32, f32), a: (f32, f32, f32)) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let d = &mut self.px[(y * self.w + x) as usize];
        let ch = |v: u32, sh: u32, s: f32, a: f32| -> u32 {
            let a = a.clamp(0.0, 1.0);
            let o = ((v >> sh) & 255) as f32;
            ((s * a + o * (1.0 - a)).round().clamp(0.0, 255.0) as u32) << sh
        };
        *d = 0xFF00_0000 | ch(*d, 16, c.0, a.0) | ch(*d, 8, c.1, a.1) | ch(*d, 0, c.2, a.2);
    }

    fn put(&mut self, x: i32, y: i32, c: (f32, f32, f32), a: f32) {
        if a <= 0.0 || x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let a = a.min(1.0);
        let d = &mut self.px[(y * self.w + x) as usize];
        let ch = |v: u32, sh: u32, s: f32| -> u32 {
            let o = ((v >> sh) & 255) as f32;
            ((s * a + o * (1.0 - a)).round().clamp(0.0, 255.0) as u32) << sh
        };
        *d = ch(*d, 24, 255.0) | ch(*d, 16, c.0) | ch(*d, 8, c.1) | ch(*d, 0, c.2);
    }

    /// Paint everything one solid colour.
    pub fn clear(&mut self, rgb: u32) {
        let rgb = self.tc(rgb, 0);
        let v = 0xFF00_0000 | (rgb & 0xFF_FFFF);
        for p in self.px.iter_mut() {
            *p = v;
        }
    }

    /// A filled polygon (hills in the previews, arrow buttons).
    pub fn fill_poly(&mut self, pts: &[(f32, f32)], rgb: u32, alpha: f32) {
        if pts.len() < 3 {
            return;
        }
        let rgb = self.tc(rgb, 0);
        let c = rgb_of(rgb);
        let miny = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor().max(0.0) as i32;
        let maxy = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil().min(self.h as f32) as i32;
        for yy in miny..maxy {
            let fy = yy as f32 + 0.5;
            let mut xs: Vec<f32> = Vec::new();
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                if (a.1 <= fy && b.1 > fy) || (b.1 <= fy && a.1 > fy) {
                    xs.push(a.0 + (fy - a.1) / (b.1 - a.1) * (b.0 - a.0));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in xs.chunks(2) {
                if pair.len() == 2 {
                    for xx in (pair[0].round() as i32).max(0)..(pair[1].round() as i32).min(self.w) {
                        self.put(xx, yy, c, alpha);
                    }
                }
            }
        }
    }

    /// A picture (RGBA bytes, `sw` x `sh`) drawn at x, y, scaled to `size` x `size`
    /// by averaging the source pixels under each one.
    pub fn image(&mut self, x: i32, y: i32, size: i32, src: &[u8], sw: i32, sh: i32) {
        if size <= 0 {
            return;
        }
        for dy in 0..size {
            for dx in 0..size {
                let (x0, x1) = (dx * sw / size, ((dx + 1) * sw / size).max(dx * sw / size + 1));
                let (y0, y1) = (dy * sh / size, ((dy + 1) * sh / size).max(dy * sh / size + 1));
                let (mut r, mut g, mut b, mut a, mut n) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
                for sy in y0..y1.min(sh) {
                    for sx in x0..x1.min(sw) {
                        let i = ((sy * sw + sx) * 4) as usize;
                        let pa = src[i + 3] as f32 / 255.0;
                        r += src[i] as f32 * pa;
                        g += src[i + 1] as f32 * pa;
                        b += src[i + 2] as f32 * pa;
                        a += pa;
                        n += 1.0;
                    }
                }
                if a > 0.0 && n > 0.0 {
                    self.put(x + dx, y + dy, (r / a, g / a, b / a), a / n);
                }
            }
        }
    }

    /// A picture in a box: `cover` fills the box and trims the overflow,
    /// otherwise the whole picture fits inside it, centred.
    pub fn picture(&mut self, x: i32, y: i32, w: i32, h: i32, src: &[u8], sw: i32, sh: i32, cover: bool, alpha: f32) {
        if w <= 0 || h <= 0 || sw <= 0 || sh <= 0 || src.len() < (sw * sh * 4) as usize {
            return;
        }
        let f = if cover { (w as f64 / sw as f64).max(h as f64 / sh as f64) } else { (w as f64 / sw as f64).min(h as f64 / sh as f64) };
        let (dw, dh) = (sw as f64 * f, sh as f64 * f);
        let (ox, oy) = (x as f64 + (w as f64 - dw) / 2.0, y as f64 + (h as f64 - dh) / 2.0);
        let (x0, y0) = (x.max(ox.floor() as i32).max(0), y.max(oy.floor() as i32).max(0));
        let (x1, y1) = ((x + w).min((ox + dw).ceil() as i32).min(self.w), (y + h).min((oy + dh).ceil() as i32).min(self.h));
        let px = |sx: i32, sy: i32| -> [f32; 4] {
            let i = ((sy.clamp(0, sh - 1) * sw + sx.clamp(0, sw - 1)) * 4) as usize;
            [src[i] as f32, src[i + 1] as f32, src[i + 2] as f32, src[i + 3] as f32 / 255.0]
        };
        let step = 1.0 / f; // source pixels per screen pixel
        for dy in y0..y1 {
            for dx in x0..x1 {
                let (fx, fy) = ((dx as f64 + 0.5 - ox) * step, (dy as f64 + 0.5 - oy) * step);
                let mut acc = [0f32; 4];
                let mut n = 0f32;
                if step > 1.0 {
                    // shrinking: average the source pixels under this one
                    let (ax, bx) = ((fx - step / 2.0).floor() as i32, ((fx + step / 2.0).ceil() as i32).max((fx - step / 2.0).floor() as i32 + 1));
                    let (ay, by) = ((fy - step / 2.0).floor() as i32, ((fy + step / 2.0).ceil() as i32).max((fy - step / 2.0).floor() as i32 + 1));
                    for sy in ay..by {
                        for sx in ax..bx {
                            let c = px(sx, sy);
                            acc[0] += c[0] * c[3];
                            acc[1] += c[1] * c[3];
                            acc[2] += c[2] * c[3];
                            acc[3] += c[3];
                            n += 1.0;
                        }
                    }
                } else {
                    // growing: blend the four nearest
                    let (gx, gy) = (fx - 0.5, fy - 0.5);
                    let (ix, iy) = (gx.floor() as i32, gy.floor() as i32);
                    let (tx, ty) = ((gx - ix as f64) as f32, (gy - iy as f64) as f32);
                    for (sx, sy, wt) in [(ix, iy, (1.0 - tx) * (1.0 - ty)), (ix + 1, iy, tx * (1.0 - ty)), (ix, iy + 1, (1.0 - tx) * ty), (ix + 1, iy + 1, tx * ty)] {
                        let c = px(sx, sy);
                        acc[0] += c[0] * c[3] * wt;
                        acc[1] += c[1] * c[3] * wt;
                        acc[2] += c[2] * c[3] * wt;
                        acc[3] += c[3] * wt;
                        n += wt;
                    }
                }
                if acc[3] > 0.0 && n > 0.0 {
                    self.put(dx, dy, (acc[0] / acc[3], acc[1] / acc[3], acc[2] / acc[3]), acc[3] / n * alpha);
                }
            }
        }
    }

    /// A colour that fades from one strength to another, left to right
    /// (or top to bottom).
    /// A fade from left (a0) to right (a1).
    pub fn fade_h(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32, a0: f32, a1: f32) {
        if w <= 0 {
            return;
        }
        let steps = w.min(64);
        for i in 0..steps {
            let x0 = x + w * i / steps;
            let x1 = x + w * (i + 1) / steps;
            let t = (i as f32 + 0.5) / steps as f32;
            self.fill(x0, y, x1 - x0, h, rgb, a0 + (a1 - a0) * t);
        }
    }

    pub fn fade(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32, from: f32, to: f32, down: bool) {
        let rgb = self.tc(rgb, 0);
        let c = rgb_of(rgb);
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                let t = if down { (yy - y) as f32 / h.max(1) as f32 } else { (xx - x) as f32 / w.max(1) as f32 };
                self.put(xx, yy, c, from + (to - from) * t);
            }
        }
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32, alpha: f32) {
        let rgb = self.tc(rgb, 0);
        if alpha >= 1.0 {
            let v = 0xFF00_0000 | (rgb & 0xFF_FFFF);
            for yy in y.max(0)..(y + h).min(self.h) {
                let row = (yy * self.w) as usize;
                for xx in x.max(0)..(x + w).min(self.w) {
                    self.px[row + xx as usize] = v;
                }
            }
            return;
        }
        let c = rgb_of(rgb);
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                self.put(xx, yy, c, alpha);
            }
        }
    }

    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32, alpha: f32, t: i32) {
        self.fill(x, y, w, t, rgb, alpha);
        self.fill(x, y + h - t, w, t, rgb, alpha);
        self.fill(x, y + t, t, h - 2 * t, rgb, alpha);
        self.fill(x + w - t, y + t, t, h - 2 * t, rgb, alpha);
    }

    /// A panel with rounded corners (soft edges).
    pub fn round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: f32, rgb: u32, alpha: f32) {
        let rgb = self.tc(rgb, 0);
        if w <= 0 || h <= 0 {
            return;
        }
        let c = rgb_of(rgb);
        let r = r.min(w as f32 / 2.0).min(h as f32 / 2.0).max(0.0);
        let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                let (fx, fy) = (xx as f32 + 0.5, yy as f32 + 0.5);
                let cx = fx.clamp(x0 + r, x1 - r);
                let cy = fy.clamp(y0 + r, y1 - r);
                let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
                let cov = (r - d + 0.5).clamp(0.0, 1.0);
                self.put(xx, yy, c, alpha * cov);
            }
        }
    }

    /// A rounded outline `t` pixels thick.
    pub fn round_frame(&mut self, x: i32, y: i32, w: i32, h: i32, r: f32, t: f32, rgb: u32, alpha: f32) {
        let rgb = self.tc(rgb, 0);
        if w <= 0 || h <= 0 {
            return;
        }
        let c = rgb_of(rgb);
        let r = r.min(w as f32 / 2.0).min(h as f32 / 2.0).max(0.0);
        let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                let (fx, fy) = (xx as f32 + 0.5, yy as f32 + 0.5);
                let inside = (fx - x0).min(x1 - fx).min(fy - y0).min(y1 - fy);
                if inside > t + 1.0 && inside > r {
                    continue;
                }
                let cx = fx.clamp(x0 + r, x1 - r);
                let cy = fy.clamp(y0 + r, y1 - r);
                // distance in from the edge
                let corner = (fx - cx).abs() > 0.0 && (fy - cy).abs() > 0.0;
                let d = if corner { r - ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() } else { inside };
                let cov = (d + 0.5).clamp(0.0, 1.0) * (t - d + 0.5).clamp(0.0, 1.0);
                self.put(xx, yy, c, alpha * cov);
            }
        }
    }

    /// The edge of a piece of glass on a rounded shape: a bright rim catching
    /// the light from the top left, a fainter one bottom right, a shine across
    /// the top and (with `fringe`) red and blue splitting at the sides.
    pub fn glass_rim(&mut self, x: i32, y: i32, w: i32, h: i32, r: f32, rim: f32, rim_a: f32, shine_a: f32, fringe: bool) {
        if w <= 2 || h <= 2 {
            return;
        }
        let r = r.min(w as f32 / 2.0).min(h as f32 / 2.0).max(0.0);
        let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
        let (wf, hf) = (w as f32, h as f32);
        let shine_h = hf * 0.46;
        let reach = rim * 3.2 + 1.0;
        let band = (r.max(reach) + 2.0) as i32;
        for yy in y.max(0)..(y + h).min(self.h) {
            let fy0 = yy as f32 + 0.5;
            // away from the top, the bottom and the shine only the two sides have anything
            let full = fy0 - y0 < reach || y1 - fy0 < reach || fy0 < y0 + shine_h;
            let (a0, a1) = (x.max(0), (x + w).min(self.w));
            let mid = if full || w <= band * 2 { (a1, a1) } else { (x + band, x + w - band) };
            for xx in (a0..mid.0.min(a1)).chain(mid.1.max(a0)..a1) {
                let (fx, fy) = (xx as f32 + 0.5, fy0);
                let cx = fx.clamp(x0 + r, x1 - r);
                let cy = fy.clamp(y0 + r, y1 - r);
                let corner = (fx - cx).abs() > 0.0 && (fy - cy).abs() > 0.0;
                let straight = (fx - x0).min(x1 - fx).min(fy - y0).min(y1 - fy);
                let d = if corner { r - ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() } else { straight };
                let cov = (d + 0.5).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let u = (fx - x0) / wf;
                let v = (fy - y0) / hf;
                // light from the top left; a weaker bounce at the bottom right
                let tl = (1.0 - (u * 0.45 + v * 0.75) * 1.5).clamp(0.0, 1.0);
                let br = ((u * 0.4 + v * 0.6 - 0.62) * 2.6).clamp(0.0, 1.0) * 0.6;
                let light = tl.max(br).max(0.16);
                if d < rim + 1.0 {
                    let e = (rim + 0.5 - d).clamp(0.0, 1.0);
                    self.put(xx, yy, (255.0, 255.0, 255.0), rim_a * light * e * cov);
                }
                if fringe && d < rim * 3.2 {
                    let e = (1.0 - d / (rim * 3.2)).clamp(0.0, 1.0);
                    if u < 0.5 {
                        let k = ((0.5 - u) * 2.0).powi(2);
                        self.put(xx, yy, (255.0, 70.0, 100.0), 0.30 * e * k * cov);
                    } else {
                        let k = ((u - 0.5) * 2.0).powi(2);
                        self.put(xx, yy, (70.0, 160.0, 255.0), 0.32 * e * k * cov);
                    }
                }
                if shine_a > 0.0 && fy < y0 + shine_h && u > 0.05 && u < 0.72 && d > rim * 0.6 {
                    let t = 1.0 - (fy - y0) / shine_h;
                    let ends = ((u - 0.05) / 0.12).min((0.72 - u) / 0.2).clamp(0.0, 1.0);
                    self.put(xx, yy, (255.0, 255.0, 255.0), shine_a * t * t * ends * cov);
                }
            }
        }
    }

    /// A shape with one corner cut off (the HUD look): cut at bottom right.
    pub fn cut_rect(&mut self, x: i32, y: i32, w: i32, h: i32, cut: i32, rgb: u32, alpha: f32) {
        let rgb = self.tc(rgb, 0);
        let c = rgb_of(rgb);
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                // inside unless past the diagonal of the bottom right corner
                let dx = xx - (x + w - cut);
                let dy = yy - (y + h - cut);
                if dx >= 0 && dy >= 0 && dx + dy > cut {
                    continue;
                }
                self.put(xx, yy, c, alpha);
            }
        }
    }

    pub fn text(&mut self, x: i32, y: i32, w: i32, h: i32, s: &str, face: Face, px: i32, rgb: u32, align: u8) {
        self.text_a(x, y, w, h, s, face, px, rgb, align, 1.0, false);
    }

    /// Text, optionally with a soft shadow (for numbers straight on the game).
    pub fn text_a(&mut self, x: i32, y: i32, w: i32, h: i32, s: &str, face: Face, px: i32, rgb: u32, align: u8,
                  alpha: f32, shadow: bool) {
        if s.is_empty() || w <= 0 || h <= 0 {
            return;
        }
        // a figure with a small tag naming it ("86°C MEM"): the figure as
        // usual (units superscript or not), then the tag, small and orange
        if let Some((main, tag)) = s.split_once('\x1e') {
            let mw = measure(main, face, px).0;
            let (tp, gap) = tag_px(px);
            let tw = measure_raw(tag, Face::Semi, tp).0;
            let total = mw + gap + tw;
            let x0 = match align { CENTRE => x + (w - total) / 2, RIGHT => x + w - total, _ => x };
            self.text_a(x0, y, mw + 2, h, main, face, px, rgb, LEFT, alpha, shadow);
            self.text_a(x0 + mw + gap, y, tw + 2, h, tag, Face::Semi, tp, 0xFF8A65, LEFT, alpha, shadow);
            return;
        }
        // what's added in front of a figure ("+24 ms | 46 ms"): the added part
        // in amber, a thin divider, then the figure; both follow the units
        // setting (superscript or normal) the same way
        if let Some((add, main)) = s.split_once('\x1f') {
            let aw = measure(add, face, px).0;
            let mw = measure(main, face, px).0;
            let gap = (px / 3).max(3);
            let total = aw + gap * 2 + 1 + mw;
            let x0 = match align { CENTRE => x + (w - total) / 2, RIGHT => x + w - total, _ => x };
            self.text_a(x0, y, aw + 2, h, add, face, px, 0xF2C14E, LEFT, alpha, shadow);
            let dh = ((px as f32) * 0.8).round() as i32;
            let dc = self.tc(rgb, 1);
            self.fill(x0 + aw + gap, y + (h - dh) / 2, 1, dh, dc, 0.45 * alpha);
            self.text_a(x0 + aw + gap * 2 + 1, y, mw + 2, h, main, face, px, rgb, LEFT, alpha, shadow);
            return;
        }
        // superscript units: "7.0 ms" as 7.0 with a small raised "ms"
        if SUP_UNITS.with(|c| c.get()) {
            if let Some((num, unit)) = split_unit(s) {
                SUP_UNITS.with(|c| c.set(false));
                let up = ((px as f32) * 0.6).round().max(6.0) as i32;
                let nw = measure(num, face, px).0;
                let uw = measure(unit, face, up).0;
                let gap = (px / 12).max(1);
                let total = nw + gap + uw;
                let x0 = match align { CENTRE => x + (w - total) / 2, RIGHT => x + w - total, _ => x };
                self.text_a(x0, y, nw + 2, h, num, face, px, rgb, LEFT, alpha, shadow);
                let lift = ((px as f32) * 0.24).round() as i32;
                self.text_a(x0 + nw + gap, y - lift, uw + 2, h, unit, face, up, rgb, LEFT, alpha * 0.8, shadow);
                SUP_UNITS.with(|c| c.set(true));
                return;
            }
        }
        let rgb = self.tc(rgb, 1);
        let (rx0, ry0) = ((x - 2).max(0), (y - 2).max(0));
        let (rx1, ry1) = ((x + w + 3).min(self.w), (y + h + 3).min(self.h));
        if rx1 <= rx0 || ry1 <= ry0 {
            return;
        }
        unsafe {
            let mask = std::slice::from_raw_parts_mut(self.mask, (self.w * self.h) as usize);
            for yy in ry0..ry1 {
                for xx in rx0..rx1 {
                    mask[(yy * self.w + xx) as usize] = 0;
                }
            }
            // ClearType on the window's solid background; grey wherever a
            // shadow or outline is wanted (text over pictures and scenes)
            let ct = self.cleartype && !shadow;
            // testing only: FLFPS_CUTS=1 logs window text too long for its room
            if self.cleartype && crate::testenv("FLFPS_CUTS").is_ok() {
                let tw = measure(s, face, px).0;
                if tw > w + 1 {
                    crate::log(&format!("CUT {:?} needs {} has {} px {}", s, tw, w, px));
                }
            }
            SelectObject(self.dc, font_q(face, px, ct) as HGDIOBJ);
            let t = wide(s);
            let mut rc = RECT { left: x, top: y, right: x + w, bottom: y + h };
            let fl = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS
                | match align { RIGHT => DT_RIGHT, CENTRE => DT_CENTER, _ => DT_LEFT };
            DrawTextW(self.dc, t.as_ptr(), -1, &mut rc, fl);
            GdiFlush();
            let c = rgb_of(rgb);
            let sh = (px / 14).max(1);
            // dark text (on a chip) never gets the outline
            let light = ((rgb >> 16) & 255) * 3 + ((rgb >> 8) & 255) * 6 + (rgb & 255) > 900;
            if shadow && light && OUTLINE.load(std::sync::atomic::Ordering::Relaxed) {
                // a thin dark outline all round: reads over bright scenes
                for yy in ry0..ry1 {
                    for xx in rx0..rx1 {
                        let m = (mask[(yy * self.w + xx) as usize] & 255) as f32 / 255.0;
                        if m > 0.0 {
                            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                                self.put(xx + dx, yy + dy, (0.0, 0.0, 0.0), m * 0.9 * alpha);
                            }
                        }
                    }
                }
            } else if shadow {
                for yy in ry0..ry1 {
                    for xx in rx0..rx1 {
                        let m = (mask[(yy * self.w + xx) as usize] & 255) as f32 / 255.0;
                        if m > 0.0 {
                            self.put(xx + sh, yy + sh, (0.0, 0.0, 0.0), m * 0.75 * alpha);
                            self.put(xx + sh + 1, yy + sh, (0.0, 0.0, 0.0), m * 0.35 * alpha);
                        }
                    }
                }
            }
            if ct {
                for yy in ry0..ry1 {
                    for xx in rx0..rx1 {
                        let v = mask[(yy * self.w + xx) as usize];
                        if v & 0xFF_FFFF != 0 {
                            let f = |sh: u32| ((v >> sh) & 255) as f32 / 255.0 * alpha;
                            self.put3(xx, yy, c, (f(16), f(8), f(0)));
                        }
                    }
                }
                return;
            }
            for yy in ry0..ry1 {
                for xx in rx0..rx1 {
                    let m = (mask[(yy * self.w + xx) as usize] & 255) as f32 / 255.0;
                    if m > 0.0 {
                        self.put(xx, yy, c, m * alpha);
                    }
                }
            }
        }
    }

    /// A smooth line through points (graphs, tick marks).
    pub fn polyline(&mut self, pts: &[(f32, f32)], width: f32, rgb: u32, alpha: f32) {
        let rgb = self.tc(rgb, 2);
        if pts.len() < 2 {
            return;
        }
        let (mut minx, mut miny, mut maxx, mut maxy) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in pts {
            minx = minx.min(p.0);
            miny = miny.min(p.1);
            maxx = maxx.max(p.0);
            maxy = maxy.max(p.1);
        }
        let pad = width + 2.0;
        let bx0 = ((minx - pad).floor() as i32).max(0);
        let by0 = ((miny - pad).floor() as i32).max(0);
        let bx1 = ((maxx + pad).ceil() as i32).min(self.w);
        let by1 = ((maxy + pad).ceil() as i32).min(self.h);
        if bx1 <= bx0 || by1 <= by0 {
            return;
        }
        let bw = bx1 - bx0;
        self.cover.clear();
        self.cover.resize((bw * (by1 - by0)) as usize, 0.0);
        let half = width / 2.0;
        for s in pts.windows(2) {
            let (ax, ay, cx, cy) = (s[0].0, s[0].1, s[1].0, s[1].1);
            let x0 = ((ax.min(cx) - pad).floor() as i32).max(bx0);
            let x1 = ((ax.max(cx) + pad).ceil() as i32).min(bx1);
            let y0 = ((ay.min(cy) - pad).floor() as i32).max(by0);
            let y1 = ((ay.max(cy) + pad).ceil() as i32).min(by1);
            let (dx, dy) = (cx - ax, cy - ay);
            let len2 = (dx * dx + dy * dy).max(1e-6);
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let (px, py) = (xx as f32 + 0.5, yy as f32 + 0.5);
                    let t = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
                    let (qx, qy) = (ax + t * dx - px, ay + t * dy - py);
                    let d = (qx * qx + qy * qy).sqrt();
                    let cov = (half + 0.5 - d).clamp(0.0, 1.0);
                    let i = ((yy - by0) * bw + (xx - bx0)) as usize;
                    if cov > self.cover[i] {
                        self.cover[i] = cov;
                    }
                }
            }
        }
        let c = rgb_of(rgb);
        let cover = std::mem::take(&mut self.cover);
        for yy in by0..by1 {
            for xx in bx0..bx1 {
                let v = cover[((yy - by0) * bw + (xx - bx0)) as usize];
                if v > 0.0 {
                    self.put(xx, yy, c, v * alpha);
                }
            }
        }
        self.cover = cover;
    }

    /// A ring gauge: a faint full track and an arc from the top, clockwise.
    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, thick: f32, frac: f32, rgb: u32, track: u32, track_a: f32) {
        let (rgb, track) = (self.tc(rgb, 2), self.tc(track, 0));
        let (c, tc) = (rgb_of(rgb), rgb_of(track));
        let frac = frac.clamp(0.0, 1.0);
        let x0 = ((cx - r - thick).floor() as i32).max(0);
        let x1 = ((cx + r + thick).ceil() as i32).min(self.w);
        let y0 = ((cy - r - thick).floor() as i32).max(0);
        let y1 = ((cy + r + thick).ceil() as i32).min(self.h);
        let half = thick / 2.0;
        let tau = std::f32::consts::TAU;
        for yy in y0..y1 {
            for xx in x0..x1 {
                let (dx, dy) = (xx as f32 + 0.5 - cx, yy as f32 + 0.5 - cy);
                let d = (dx * dx + dy * dy).sqrt();
                let cov = (half + 0.5 - (d - r).abs()).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                // angle from the top, clockwise, 0..1
                let mut ang = dx.atan2(-dy) / tau;
                if ang < 0.0 {
                    ang += 1.0;
                }
                // soft end of the arc
                let arc = ((frac - ang) * tau * r + 0.5).clamp(0.0, 1.0);
                self.put(xx, yy, tc, cov * track_a * (1.0 - arc));
                self.put(xx, yy, c, cov * arc);
            }
        }
    }

    /// The pixels as a top-down 32-bit image (for SetDIBitsToDevice).
    pub fn bitmap_info(&self) -> BITMAPINFO {
        let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = self.w;
        bi.bmiHeader.biHeight = -self.h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi
    }

    /// Draw another canvas on this one (its pixels are premultiplied).
    /// A smaller copy, each pixel the average of the pixels it covers.
    pub fn scaled(&self, nw: i32, nh: i32) -> Canvas {
        let mut out = Canvas::new(nw.max(1), nh.max(1));
        for y in 0..out.h {
            let (sy0, sy1) = ((y * self.h / out.h), (((y + 1) * self.h + out.h - 1) / out.h).max(y * self.h / out.h + 1).min(self.h));
            for x in 0..out.w {
                let (sx0, sx1) = ((x * self.w / out.w), (((x + 1) * self.w + out.w - 1) / out.w).max(x * self.w / out.w + 1).min(self.w));
                let (mut a, mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
                for sy in sy0..sy1 {
                    for sx in sx0..sx1 {
                        let p = self.px[(sy * self.w + sx) as usize];
                        a += p >> 24;
                        r += (p >> 16) & 255;
                        g += (p >> 8) & 255;
                        b += p & 255;
                        n += 1;
                    }
                }
                let n = n.max(1);
                out.px[(y * out.w + x) as usize] = ((a / n) << 24) | ((r / n) << 16) | ((g / n) << 8) | (b / n);
            }
        }
        out
    }

    pub fn draw_canvas(&mut self, src: &Canvas, x: i32, y: i32) {
        for sy in 0..src.h {
            let ty = y + sy;
            if ty < 0 || ty >= self.h {
                continue;
            }
            for sx in 0..src.w {
                let tx = x + sx;
                if tx < 0 || tx >= self.w {
                    continue;
                }
                let s = src.px[(sy * src.w + sx) as usize];
                let a = (s >> 24) as f32 / 255.0;
                if a <= 0.0 {
                    continue;
                }
                let d = &mut self.px[(ty * self.w + tx) as usize];
                let ch = |dv: u32, sv: u32, sh: u32| -> u32 {
                    let o = ((dv >> sh) & 255) as f32;
                    let s = ((sv >> sh) & 255) as f32;
                    ((s + o * (1.0 - a)).round().clamp(0.0, 255.0) as u32) << sh
                };
                *d = ch(*d, s, 24) | ch(*d, s, 16) | ch(*d, s, 8) | ch(*d, s, 0);
            }
        }
    }
}

/// A frame of the overlay handed to Windows (per-pixel transparency).
pub unsafe fn present_layered(hwnd: HWND, c: &Canvas, x: i32, y: i32) {
    let screen = GetDC(null_mut());
    let (bmp, bits) = dib(c.w, c.h);
    std::ptr::copy_nonoverlapping(c.px.as_ptr(), bits, (c.w * c.h) as usize);
    let dc = CreateCompatibleDC(screen);
    let old = SelectObject(dc, bmp as HGDIOBJ);
    let pos = POINT { x, y };
    let size = SIZE { cx: c.w, cy: c.h };
    let src = POINT { x: 0, y: 0 };
    let bf = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
    windows_sys::Win32::UI::WindowsAndMessaging::UpdateLayeredWindow(
        hwnd, screen, &pos, &size, dc, &src, 0, &bf, windows_sys::Win32::UI::WindowsAndMessaging::ULW_ALPHA);
    SelectObject(dc, old);
    DeleteObject(bmp as HGDIOBJ);
    DeleteDC(dc);
    ReleaseDC(null_mut(), screen);
}


/// A colour's light-theme version. `kind`: 0 a surface (fill, border), 1 text,
/// 2 a line or ring. The window's own greys follow the mockup's table; the
/// rest by rule: dark surfaces turn light (keeping a hint of their colour),
/// light text turns near black, bright text and lines get a deeper shade,
/// bright fills (accent, brand, alerts) stay as they are.
pub fn light_of(rgb: u32, kind: u8) -> u32 {
    let rgb = rgb & 0xFF_FFFF;
    match (kind, rgb) {
        (0, 0x07090C) => return 0xEEF1F5,
        (0 | 2, 0x0E1319) | (0 | 2, 0x0B0F14) => return 0xFFFFFF,
        (0 | 2, 0x0A0D11) => return 0xF5F7FA,
        (0 | 2, 0x1E2630) => return 0xD5DBE2,
        (0 | 2, 0x2A3440) => return 0xC3CBD4,
        (0 | 2, 0x161C24) => return 0xE3E8EE,
        (1, 0xE6EDF3) => return 0x0E141B,
        (1, 0x8B98A5) => return 0x4F5B67,
        (1, 0x5C6775) => return 0x7E8A96,
        (1, 0xC9D3DC) => return 0x2B3540,
        _ => {}
    }
    let (r, g, b) = (((rgb >> 16) & 255) as f32 / 255.0, ((rgb >> 8) & 255) as f32 / 255.0, (rgb & 255) as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    let d = mx - mn;
    let s = if d == 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-4) };
    let h = if d == 0.0 { 0.0 } else if mx == r { 60.0 * (((g - b) / d) % 6.0) } else if mx == g { 60.0 * ((b - r) / d + 2.0) } else { 60.0 * ((r - g) / d + 4.0) };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let neutral = s < 0.2 || d < 0.06;
    let (s2, l2) = match kind {
        // text: dark ink stays; light greys turn dark; colours get deeper
        1 => {
            if l < 0.25 {
                return rgb;
            }
            if neutral {
                (s, (1.0 - l).clamp(0.06, 0.62))
            } else {
                let cap = if (40.0..=95.0).contains(&h) { 0.30 } else { 0.40 };
                (s.min(0.95), l.min(cap))
            }
        }
        _ => {
            // dark ink lines (a tick or a cross on a bright button) stay dark
            if kind == 2 && neutral && l < 0.08 {
                return rgb;
            }
            if neutral {
                // dark surfaces light, light overlays (white at low opacity) dark
                (s.min(0.15), if l < 0.5 { 0.97 - l * 0.6 } else { 1.0 - l })
            } else if l < 0.3 {
                (s.min(0.6), 0.97 - l * 0.6)
            } else if kind == 2 && l > 0.6 {
                (s, 0.45)
            } else {
                return rgb;
            }
        }
    };
    hsl_rgb(h, s2, l2)
}

fn hsl_rgb(h: f32, s: f32, l: f32) -> u32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let q = |v: f32| (((v + m) * 255.0).round().clamp(0.0, 255.0)) as u32;
    (q(r) << 16) | (q(g) << 8) | q(b)
}
