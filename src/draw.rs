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

// ---- fonts (Chakra Petch and JetBrains Mono, SIL Open Font License, carried
// inside the app so nothing has to be installed) ----

static CHAKRA_MED: &[u8] = include_bytes!("../fonts/ChakraPetch-Medium.ttf");
static CHAKRA_SEMI: &[u8] = include_bytes!("../fonts/ChakraPetch-SemiBold.ttf");
static CHAKRA_BOLD: &[u8] = include_bytes!("../fonts/ChakraPetch-Bold.ttf");
static MONO_BOLD: &[u8] = include_bytes!("../fonts/JetBrainsMono-Bold.ttf");
static VT323: &[u8] = include_bytes!("../fonts/VT323-Regular.ttf");

pub unsafe fn load_fonts() {
    for f in [CHAKRA_MED, CHAKRA_SEMI, CHAKRA_BOLD, MONO_BOLD, VT323] {
        let mut n = 0u32;
        AddFontMemResourceEx(f.as_ptr() as *const c_void, f.len() as u32, null_mut(), &mut n);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    // the settings window: Segoe UI Variable (Windows 11), else Segoe UI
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
}

static FONT_GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn overlay_font() -> &'static Mutex<String> {
    static F: OnceLock<Mutex<String>> = OnceLock::new();
    F.get_or_init(|| Mutex::new("Chakra Petch".into()))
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
    if name == "Chakra Petch" || name == "JetBrains Mono" {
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

/// The settings window's fonts: (body, labels, titles). Bahnschrift comes with
/// Windows 10 and 11; Segoe UI if it is missing.
fn app_fonts() -> (&'static str, &'static str, &'static str) {
    static F: OnceLock<(&'static str, &'static str, &'static str)> = OnceLock::new();
    *F.get_or_init(|| {
        if font_installed("Bahnschrift") {
            let light = if font_installed("Bahnschrift SemiLight") { "Bahnschrift SemiLight" } else { "Bahnschrift" };
            let bold = if font_installed("Bahnschrift SemiBold") { "Bahnschrift SemiBold" } else { "Bahnschrift" };
            (light, "Bahnschrift", bold)
        } else {
            ("Segoe UI", "Segoe UI", "Segoe UI")
        }
    })
}

/// A Bahnschrift variant that carries its own weight in its name.
fn named_weight(name: &str) -> bool {
    name.starts_with("Bahnschrift") && (name.contains("Light") || name.contains("SemiBold"))
}

fn font(face: Face, px: i32) -> HFONT {
    static CACHE: OnceLock<Mutex<HashMap<(Face, i32, u32), usize>>> = OnceLock::new();
    let c = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let gen = FONT_GEN.load(std::sync::atomic::Ordering::Relaxed);
    if let Some(f) = c.lock().unwrap().get(&(face, px, gen)).copied() {
        return f as HFONT;
    }
    let (app_body, app_label, app_title) = app_fonts();
    let bahn = app_label == "Bahnschrift";
    let ovl = overlay_font().lock().unwrap().clone();
    let ovl = if font_installed(&ovl) { ovl } else { "Chakra Petch".to_string() };
    let chakra = ovl == "Chakra Petch";
    let (name, weight): (String, i32) = match face {
        Face::Medium => (app_body.into(), 400),
        Face::Semi => (app_label.into(), if bahn { 400 } else { 600 }),
        Face::Bold => (app_title.into(), if bahn { 400 } else { 700 }),
        Face::Mono => (app_label.into(), if bahn { 400 } else { 600 }),
        Face::OMedium => (ovl.clone(), 500),
        Face::OSemi => (ovl.clone(), 600),
        Face::OBold => (ovl.clone(), 700),
        Face::OMono => (if chakra { "JetBrains Mono".to_string() } else { ovl.clone() }, 700),
        Face::Lcd => ("VT323".to_string(), 400),
    };
    // a Light or SemiBold Bahnschrift keeps the weight in its name
    let weight = if matches!(face, Face::OMedium | Face::OSemi | Face::OBold | Face::OMono) && named_weight(&name) { 400 } else { weight };
    // grey antialiasing (4): text is laid on see-through panels
    let f = unsafe { CreateFontW(-px.max(6), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 4, 0, wide(&name).as_ptr()) };
    c.lock().unwrap().insert((face, px, gen), f as usize);
    f
}

/// One DC with a 1×1 bitmap, for measuring text.
fn measure_dc() -> HDC {
    static DC: OnceLock<usize> = OnceLock::new();
    *DC.get_or_init(|| unsafe { CreateCompatibleDC(null_mut()) as usize }) as HDC
}

pub fn measure(s: &str, face: Face, px: i32) -> (i32, i32) {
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

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    dc: HDC,
    mask_bmp: HBITMAP,
    mask: *mut u32,
    cover: Vec<f32>,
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
        Canvas { w, h, px: vec![0; (w * h) as usize], dc, mask_bmp, mask, cover: Vec::new() }
    }

    /// Blend one pixel (a = 0..1 coverage × opacity).
    #[inline]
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

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32, alpha: f32) {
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

    /// A shape with one corner cut off (the HUD look): cut at bottom right.
    pub fn cut_rect(&mut self, x: i32, y: i32, w: i32, h: i32, cut: i32, rgb: u32, alpha: f32) {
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
            SelectObject(self.dc, font(face, px) as HGDIOBJ);
            let t = wide(s);
            let mut rc = RECT { left: x, top: y, right: x + w, bottom: y + h };
            let fl = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS
                | match align { RIGHT => DT_RIGHT, CENTRE => DT_CENTER, _ => DT_LEFT };
            DrawTextW(self.dc, t.as_ptr(), -1, &mut rc, fl);
            GdiFlush();
            let c = rgb_of(rgb);
            let sh = (px / 14).max(1);
            if shadow {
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
