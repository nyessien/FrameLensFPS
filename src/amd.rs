// AMD Radeon readings from AMD's own driver library (ADL, atiadlxx.dll),
// the AMD counterpart of NVIDIA's NVML: read-only, part of the driver, and
// it never touches any game. Only opened when the main card is an AMD one.
//
// One call (ADL2_New_QueryPMLogData_Get) returns every sensor the card has:
// 256 entries, each "supported" and a value. The entry numbers are AMD's
// published ADL_PMLOG_ list. Values are checked for sense before use, and
// the buffer given to ADL is twice the size it needs, as a safety margin.

use std::ffi::c_void;

// ADL_PMLOG_ sensor numbers (AMD's published list)
const GFX_CLK: usize = 1;
const MEM_CLK: usize = 2;
const TEMP_EDGE: usize = 8;
const TEMP_MEM: usize = 9;
const FAN_PCT: usize = 15;
const ACTIVITY_GFX: usize = 19;
const ASIC_POWER: usize = 23;
const TEMP_HOTSPOT: usize = 27;

type Alloc = unsafe extern "C" fn(i32) -> *mut c_void;
type Create = unsafe extern "C" fn(Alloc, i32, *mut *mut c_void) -> i32;
type Count = unsafe extern "C" fn(*mut c_void, *mut i32) -> i32;
type Query = unsafe extern "C" fn(*mut c_void, i32, *mut i32) -> i32;

unsafe extern "C" fn alloc(size: i32) -> *mut c_void {
    // ADL asks for a little memory at start; it's kept for the app's life
    Box::leak(vec![0u8; size.max(0) as usize].into_boxed_slice()).as_mut_ptr() as *mut c_void
}

pub struct Adl {
    ctx: *mut c_void,
    query: Query,
    index: i32,
}

unsafe impl Send for Adl {}

/// The readings in AMD's units.
#[derive(Default, Clone, Copy, Debug)]
pub struct Now {
    pub util: Option<f64>,
    pub temp: Option<f64>,
    pub hot: Option<f64>,
    pub mem_t: Option<f64>,
    pub power: Option<f64>,
    pub clk: Option<f64>,
    pub mem_clk: Option<f64>,
    pub fan: Option<f64>,
}

impl Adl {
    pub fn open() -> Option<Adl> {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        unsafe {
            let w: Vec<u16> = "atiadlxx.dll".encode_utf16().chain(Some(0)).collect();
            let lib = LoadLibraryW(w.as_ptr());
            if lib.is_null() {
                return None;
            }
            let create: Create = std::mem::transmute(GetProcAddress(lib, b"ADL2_Main_Control_Create\0".as_ptr())?);
            let count: Count = std::mem::transmute(GetProcAddress(lib, b"ADL2_Adapter_NumberOfAdapters_Get\0".as_ptr())?);
            let query: Query = std::mem::transmute(GetProcAddress(lib, b"ADL2_New_QueryPMLogData_Get\0".as_ptr())?);
            let mut ctx: *mut c_void = std::ptr::null_mut();
            if create(alloc, 1, &mut ctx) != 0 || ctx.is_null() {
                return None;
            }
            let mut n = 0i32;
            if count(ctx, &mut n) != 0 {
                return None;
            }
            // the adapter that reports a GPU temperature and the most activity
            // (several ADL entries can be one card; a built-in Radeon may be one)
            let mut best: Option<(i32, f64)> = None;
            for i in 0..n.clamp(0, 32) {
                let a = Adl { ctx, query, index: i };
                let Some(s) = a.raw() else { continue };
                if s.temp.is_none() {
                    continue;
                }
                let score = s.power.unwrap_or(0.0) + s.clk.unwrap_or(0.0) / 1000.0;
                if best.map_or(true, |b| score > b.1) {
                    best = Some((i, score));
                }
            }
            let (index, _) = best?;
            crate::log(&format!("AMD driver library (ADL): reading adapter {index}"));
            Some(Adl { ctx, query, index })
        }
    }

    fn raw(&self) -> Option<Now> {
        // size, then 256 × (supported, value); twice that as a margin
        let mut buf = vec![0i32; (1 + 256 * 2) * 2];
        buf[0] = ((1 + 256 * 2) * 4) as i32;
        if unsafe { (self.query)(self.ctx, self.index, buf.as_mut_ptr()) } != 0 {
            return None;
        }
        let get = |j: usize| -> Option<f64> { (buf[1 + 2 * j] != 0).then(|| buf[2 + 2 * j] as f64) };
        let t = |v: Option<f64>| v.filter(|v| *v > 5.0 && *v < 130.0);
        Some(Now {
            util: get(ACTIVITY_GFX).filter(|v| (0.0..=100.0).contains(v)),
            temp: t(get(TEMP_EDGE)),
            hot: t(get(TEMP_HOTSPOT)),
            mem_t: t(get(TEMP_MEM)),
            power: get(ASIC_POWER).filter(|v| *v > 0.0 && *v < 1500.0),
            clk: get(GFX_CLK).filter(|v| *v > 0.0 && *v < 10000.0),
            mem_clk: get(MEM_CLK).filter(|v| *v > 0.0 && *v < 40000.0),
            fan: get(FAN_PCT).filter(|v| (0.0..=100.0).contains(v)),
        })
    }

    pub fn read(&self) -> Now {
        self.raw().unwrap_or_default()
    }
}
