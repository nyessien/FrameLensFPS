//! Start with Windows: a shortcut to FrameLens in your own Startup folder
//! (the same as dragging it there yourself). Nothing goes in the registry;
//! turning it off deletes just that shortcut.

use std::ffi::c_void;
use std::path::PathBuf;

const NAME: &str = "FrameLens FPS.lnk";

/// Your Startup folder (opens what's in it when you sign in).
fn startup_dir() -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Startup, SHGetKnownFolderPath};
    unsafe {
        let mut p: *mut u16 = std::ptr::null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Startup, 0, std::ptr::null_mut(), &mut p) != 0 || p.is_null() {
            return None;
        }
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        CoTaskMemFree(p as *const c_void);
        Some(PathBuf::from(s))
    }
}

fn link_path() -> Option<PathBuf> {
    startup_dir().map(|d| d.join(NAME))
}

/// Whether the shortcut is there now.
pub fn is_on() -> bool {
    link_path().map_or(false, |p| p.exists())
}

/// Put the shortcut in (on) or take it out (off). True when it worked.
pub fn set(on: bool) -> bool {
    let Some(link) = link_path() else { return false };
    if !on {
        return !link.exists() || std::fs::remove_file(&link).is_ok();
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let dir = exe.parent().map(|d| d.to_path_buf()).unwrap_or_default();
    unsafe { make_link(&exe, &dir, "--tray", &link) }
}

fn wide(s: &std::path::Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

fn wide_str(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// Windows' shell link object, called through its own tables of functions
// (IShellLinkW and IPersistFile): Windows writes the shortcut file itself.
type Hr = i32;
#[repr(C)]
struct Unknown {
    vt: *const *const c_void,
}

unsafe fn call<F: Copy>(obj: *mut Unknown, slot: usize) -> F {
    let f = *(*obj).vt.add(slot);
    std::mem::transmute_copy::<*const c_void, F>(&f)
}

unsafe fn make_link(exe: &std::path::Path, dir: &std::path::Path, args: &str, link: &std::path::Path) -> bool {
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    const IID_SHELL_LINK_W: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
    const IID_PERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);
    let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
    let mut sl: *mut c_void = std::ptr::null_mut();
    if CoCreateInstance(&CLSID_SHELL_LINK, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_SHELL_LINK_W, &mut sl) != 0 || sl.is_null() {
        return false;
    }
    let sl = sl as *mut Unknown;
    type Release = unsafe extern "system" fn(*mut Unknown) -> u32;
    type SetStr = unsafe extern "system" fn(*mut Unknown, *const u16) -> Hr;
    type QueryInterface = unsafe extern "system" fn(*mut Unknown, *const GUID, *mut *mut c_void) -> Hr;
    type Save = unsafe extern "system" fn(*mut Unknown, *const u16, i32) -> Hr;
    // IShellLinkW: 7 SetDescription, 9 SetWorkingDirectory, 11 SetArguments, 20 SetPath
    let (e, d, a, desc) = (wide(exe), wide(dir), wide_str(args), wide_str("FrameLens FPS overlay (starts in the tray)"));
    let mut ok = call::<SetStr>(sl, 20)(sl, e.as_ptr()) == 0;
    ok &= call::<SetStr>(sl, 9)(sl, d.as_ptr()) == 0;
    ok &= call::<SetStr>(sl, 11)(sl, a.as_ptr()) == 0;
    let _ = call::<SetStr>(sl, 7)(sl, desc.as_ptr());
    let mut pf: *mut c_void = std::ptr::null_mut();
    if ok && call::<QueryInterface>(sl, 0)(sl, &IID_PERSIST_FILE, &mut pf) == 0 && !pf.is_null() {
        let pf = pf as *mut Unknown;
        let l = wide(link);
        // IPersistFile: 6 Save
        ok = call::<Save>(pf, 6)(pf, l.as_ptr(), 1) == 0;
        call::<Release>(pf, 2)(pf);
    } else {
        ok = false;
    }
    call::<Release>(sl, 2)(sl);
    ok && link.exists()
}
