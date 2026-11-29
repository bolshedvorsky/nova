//! HOME OF THE PHASE-5 "DISPLAY / INPUT" AGENT (modes, `mode` command, pointer mapping; the tablet reader is `tablet.rs`).
//!
//! Built today: the saved resolution of nova.ini (`resolution=WxH`): parsing/rewriting (pure, tested) and the boot step
//! `apply_saved` on the firmware's GOP; plus the GOP primitives `mode_count/current/info/set`, `black`,
//! `black_outside_text` that `exec` and the console use.
//! TODO(phase5): the `mode` command (list / switch / `default`, port of src/kernel/display.c `c_mode`), the graphics
//! open/present/close of the desktop (os_gfx_*) for the GUI service, pointer mapping with the scaled desktop.
use alloc::string::String;
use alloc::format;

/// "1920x1200" -> (1920, 1200) when the whole string has that shape (digits 1..5 each, 'x' or 'X' between).
pub fn parse_wxh(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.split_once(['x', 'X'])?;
    let ok = |t: &str| !t.is_empty() && t.len() <= 5 && t.bytes().all(|c| c.is_ascii_digit());
    if ok(a) && ok(b) { Some((a.parse().ok()?, b.parse().ok()?)) } else { None }
}

/// The saved resolution in the ini text.
pub fn saved_resolution(ini: &str) -> Option<(u32, u32)> { crate::ini::get(ini, "resolution").and_then(parse_wxh) }

/// The ini text with `resolution=` replaced (or removed for `None`).
pub fn rewrite_resolution(ini: &str, res: Option<(u32, u32)>) -> String {
    crate::ini::set(ini, "resolution", res.map(|(w, h)| format!("{}x{}", w, h)).as_deref())
}

/// Integer scale graphics programs get at this resolution (their picture is 640x400).
pub fn scale_of(w: u32, h: u32) -> u32 { (w / 640).min(h / 400) }

#[cfg(target_os = "uefi")]
pub use imp::*;

#[cfg(not(target_os = "uefi"))]
pub fn black_outside_text() {}

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::klog::Fac;
    use crate::{klog_err, klog_info, klog_warn};
    use core::ffi::c_void;
    use core::ptr::null_mut;
    use nova_sys::*;

    type QueryFn = unsafe extern "efiapi" fn(*mut Gop, u32, *mut usize, *mut *mut GopInfo) -> Status;
    type SetFn = unsafe extern "efiapi" fn(*mut Gop, u32) -> Status;

    fn gop() -> Option<&'static mut Gop> {
        let mut g: *mut c_void = null_mut();
        // SAFETY: LocateProtocol with the GOP GUID; the protocol lives as long as the firmware.
        unsafe {
            if (nova_rt::boot_services().locate_protocol)(&GOP_GUID, null_mut(), &mut g) != SUCCESS || g.is_null() { return None; }
            let g = &mut *(g as *mut Gop);
            if g.mode.is_null() || (*g.mode).info.is_null() { None } else { Some(g) }
        }
    }
    pub fn mode_count() -> u32 { gop().map_or(0, |g| unsafe { (*g.mode).max_mode }) }
    pub fn current() -> Option<u32> { gop().map(|g| unsafe { (*g.mode).mode }) }
    /// (width, height) of mode `i`.
    pub fn info(i: u32) -> Option<(u32, u32)> {
        let g = gop()?;
        let (mut sz, mut inf): (usize, *mut GopInfo) = (0, null_mut());
        // SAFETY: QueryMode slot of the GOP; the returned info is pool memory we free.
        unsafe {
            let q: QueryFn = core::mem::transmute(g.query_mode);
            if q(g, i, &mut sz, &mut inf) != SUCCESS || inf.is_null() { return None; }
            let r = ((*inf).hres, (*inf).vres);
            (nova_rt::boot_services().free_pool)(inf as *mut c_void);
            Some(r)
        }
    }
    /// Paint the whole framebuffer black (the text console only clears what it believes in).
    pub fn black() {
        if let Some(g) = gop() {
            let mut px = 0u32;
            // SAFETY: a one-pixel source for VideoFill.
            unsafe { (g.blt)(g, &mut px as *mut u32 as *mut c_void, BLT_VIDEO_FILL, 0, 0, 0, 0, (*(*g.mode).info).hres as usize, (*(*g.mode).info).vres as usize, 0); }
        }
    }
    /// After a program: blank only what lies OUTSIDE the text console's area (the grid is 8x19 pixels per cell).
    pub fn black_outside_text() {
        let Some(g) = gop() else { return };
        let Some((cols, rows)) = crate::console::size() else { return };
        let (w, h) = unsafe { ((*(*g.mode).info).hres as usize, (*(*g.mode).info).vres as usize) };
        let (tw, th) = (cols * 8, rows * 19);
        let mut px = 0u32;
        let p = &mut px as *mut u32 as *mut c_void;
        // SAFETY: VideoFill rectangles inside the framebuffer.
        unsafe {
            if tw < w { (g.blt)(g, p, BLT_VIDEO_FILL, 0, 0, tw, 0, w - tw, h, 0); }
            if th < h { (g.blt)(g, p, BLT_VIDEO_FILL, 0, 0, 0, th, tw.min(w), h - th, 0); }
        }
    }
    /// Switch graphics mode (clears the screen). True on success.
    pub fn set_mode(i: u32) -> bool {
        let Some(g) = gop() else { return false };
        if i >= unsafe { (*g.mode).max_mode } { klog_warn!(Fac::Display, "mode {} does not exist", i); return false; }
        // SAFETY: SetMode slot of the GOP.
        let rc = unsafe { let s: SetFn = core::mem::transmute(g.set_mode); s(g, i) };
        if rc != SUCCESS { klog_err!(Fac::Display, "SetMode({}) failed (status 0x{:x})", i, rc); return false; }
        klog_info!(Fac::Display, "graphics mode {} set: {}x{}", i, unsafe { (*(*g.mode).info).hres }, unsafe { (*(*g.mode).info).vres });
        crate::console::clear();
        true
    }
    /// Boot step: apply the resolution saved in nova.ini (before anything is drawn).
    pub fn apply_saved(ini: &str) {
        let Some((w, h)) = saved_resolution(ini) else { return };
        let Some(i) = (0..mode_count()).find(|&i| info(i) == Some((w, h))) else {
            klog_warn!(Fac::Display, "saved resolution {}x{} (nova.ini) is not offered by the firmware", w, h); return;
        };
        if current() == Some(i) { klog_info!(Fac::Display, "saved resolution {}x{} already active (mode {})", w, h, i); return; }
        klog_info!(Fac::Display, "applying saved resolution {}x{} (mode {})", w, h, i);
        set_mode(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolution_text() {
        assert_eq!(parse_wxh("1920x1200"), Some((1920, 1200)));
        assert_eq!(parse_wxh("640X400"), Some((640, 400)));
        for bad in ["", "x", "1920", "1920x", "x1200", "123456x1", "1x123456", "19 x1", "1920x1200 ", "ax1"] { assert_eq!(parse_wxh(bad), None, "{bad:?}"); }
        let ini = "theme=blue\nresolution=1920x1200\n";
        assert_eq!(saved_resolution(ini), Some((1920, 1200)));
        assert_eq!(saved_resolution("resolution=big\n"), None);
        assert_eq!(rewrite_resolution(ini, Some((1280, 800))), "theme=blue\nresolution=1280x800\n");
        assert_eq!(rewrite_resolution(ini, None), "theme=blue\n");
        assert_eq!((scale_of(1920, 1200), scale_of(1280, 800), scale_of(800, 600), scale_of(640, 400)), (3, 2, 1, 1));
    }
}
