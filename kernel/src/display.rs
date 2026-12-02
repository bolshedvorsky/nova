//! Display: the saved resolution (nova.ini `resolution=WxH`), GOP modes, the `mode` command, `black*`; and `display::gfx`,
//! the graphics output + pointer API of the desktop (port of src/kernel/display.c and the os_gfx_*/os_display_* parts of
//! kernel.c).
//!
//! Layering: the pure part (this file: parsing, the `mode` command over the `Modes`/`IniStore` traits, the boot step) is
//! host tested with a fake firmware; `imp` (UEFI only) is the real GOP; `gfx` has the scale/centre/pointer maths (pure)
//! and the backend.
use crate::cmd::{self, Command, Cx};
use crate::io::Io;
use crate::out;
use alloc::format;
use alloc::string::String;

pub mod gfx;

/// "1920x1200" -> (1920, 1200) when the whole string has that shape (digits 1..5 each, 'x' or 'X' between).
pub fn parse_wxh(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.split_once(['x', 'X'])?;
    let ok = |t: &str| !t.is_empty() && t.len() <= 5 && t.bytes().all(|c| c.is_ascii_digit());
    if ok(a) && ok(b) { Some((a.parse().ok()?, b.parse().ok()?)) } else { None }
}

/// The saved resolution in the ini text.
pub fn saved_resolution(ini: &str) -> Option<(u32, u32)> { crate::ini::get(ini, "resolution").and_then(parse_wxh) }

/// The ini text with `resolution=` replaced (or removed for `None`); every other line is kept.
pub fn rewrite_resolution(ini: &str, res: Option<(u32, u32)>) -> String {
    crate::ini::set(ini, "resolution", res.map(|(w, h)| format!("{}x{}", w, h)).as_deref())
}

/// Integer scale graphics programs get at this resolution (their picture is 640x400).
pub fn scale_of(w: u32, h: u32) -> u32 { (w / 640).min(h / 400) }

// ---------------------------------------------------------------- the firmware seen by the `mode` command
/// The firmware's list of graphics modes. The real one is `Firmware` (the GOP); host tests use a fake.
pub trait Modes {
    fn count(&self) -> u32;
    fn current(&self) -> Option<u32>;
    /// (width, height) of mode `i`.
    fn info(&self, i: u32) -> Option<(u32, u32)>;
    /// Switch mode (the real one also blanks the screen); true on success.
    fn set(&mut self, i: u32) -> bool;
}

/// Where nova.ini lives (the RAM store + disk on the real kernel, a string in tests).
pub trait IniStore {
    fn read(&self) -> String;
    fn write(&mut self, text: &str) -> bool;
}

/// The real GOP (on the host: no graphics output).
pub struct Firmware;
impl Modes for Firmware {
    fn count(&self) -> u32 { mode_count() }
    fn current(&self) -> Option<u32> { current() }
    fn info(&self, i: u32) -> Option<(u32, u32)> { info(i) }
    fn set(&mut self, i: u32) -> bool { set_mode(i) }
}
/// nova.ini in the global RAM store (mirrored to the disk when it is written).
pub struct StoreIni;
impl IniStore for StoreIni {
    fn read(&self) -> String { crate::store::read_ini() }
    fn write(&mut self, text: &str) -> bool { crate::store::write_ini(text) }
}

fn find_mode(fw: &dyn Modes, w: u32, h: u32) -> Option<u32> { (0..fw.count()).find(|&i| fw.info(i) == Some((w, h))) }

/// Boot step: apply the resolution saved in nova.ini (before anything is drawn); log lines as in the C kernel.
pub fn apply_saved_with(fw: &mut dyn Modes, ini: &str) {
    use crate::klog::Fac;
    use crate::{klog_info, klog_warn};
    let Some((w, h)) = saved_resolution(ini) else { return };
    let Some(i) = find_mode(fw, w, h) else {
        klog_warn!(Fac::Display, "saved resolution {}x{} (nova.ini) is not offered by the firmware", w, h);
        return;
    };
    if fw.current() == Some(i) { klog_info!(Fac::Display, "saved resolution {}x{} already active (mode {})", w, h, i); return; }
    klog_info!(Fac::Display, "applying saved resolution {}x{} (mode {})", w, h, i);
    fw.set(i);
}
/// Boot step on the real GOP.
pub fn apply_saved(ini: &str) { apply_saved_with(&mut Firmware, ini); }

// ---------------------------------------------------------------- the `mode` command
fn list_modes(io: &mut dyn Io, fw: &dyn Modes, ini: &str) {
    let (n, cur, saved) = (fw.count(), fw.current(), saved_resolution(ini));
    if n == 0 { out!(io, "no graphics output\n"); return; }
    out!(io, "Graphics modes (the text console and all programs follow the current one):\n");
    for i in 0..n {
        let Some((w, h)) = fw.info(i) else { continue };
        out!(io, "{}{}: {}x{}", if i < 10 { "   " } else { "  " }, i, w, h);
        if scale_of(w, h) >= 1 && w % 640 == 0 && h % 400 == 0 { out!(io, "   (exact {}x for graphics programs)", scale_of(w, h)); }
        if cur == Some(i) { out!(io, "   <-- current"); }
        if saved == Some((w, h)) { out!(io, "   [saved default]"); }
        out!(io, "\n");
    }
    out!(io, "Use: mode <number>  or  mode <width>x<height>   (saved for next boot);   mode default   forgets the saved choice.\n");
}

/// The target of `mode <arg>`: a WxH or a mode number -> (index, w, h). `Err` carries the message to print.
fn parse_target(fw: &dyn Modes, arg: &str) -> Result<(u32, u32, u32), &'static str> {
    const NO_SUCH: &str = "no such mode; type `mode` for the list\n";
    if let Some((w, h)) = parse_wxh(arg) { return find_mode(fw, w, h).map(|i| (i, w, h)).ok_or(NO_SUCH); }
    if arg.is_empty() || !arg.bytes().all(|c| c.is_ascii_digit()) { return Err("usage: mode [list | <number> | <width>x<height> | default]\n"); }
    let i: u32 = arg.parse().map_err(|_| NO_SUCH)?;
    fw.info(i).map(|(w, h)| (i, w, h)).ok_or(NO_SUCH)
}

/// `mode [list | N | WxH | default]` over any firmware and ini store (what the registered command calls).
pub fn mode_command(io: &mut dyn Io, fw: &mut dyn Modes, store: &mut dyn IniStore, args: &str) {
    use crate::klog::Fac;
    use crate::{klog_err, klog_info};
    let args = args.trim_start_matches(' ');
    if args.is_empty() || args.starts_with("list") { list_modes(io, fw, &store.read()); return; }
    if args.starts_with("default") {
        store.write(&rewrite_resolution(&store.read(), None));
        out!(io, "saved resolution removed: the firmware default is used at the next boot\n");
        return;
    }
    let arg: String = args.chars().take_while(|&c| c != ' ').take(23).collect();
    let (idx, w, h) = match parse_target(fw, &arg) { Ok(t) => t, Err(msg) => { out!(io, "{}", msg); return; } };
    if !fw.set(idx) {
        klog_err!(Fac::Display, "mode command: could not switch to mode {}", idx);
        out!(io, "could not switch to that mode\n");
        return;
    }
    klog_info!(Fac::Display, "mode command: now {}x{} (mode {}), saved in nova.ini", w, h, idx);
    store.write(&rewrite_resolution(&store.read(), Some((w, h))));
    out!(io, "{}x{}: saved as the default. Graphics programs scale to {}x; text gets smaller at higher resolutions.\n", w, h, scale_of(w, h));
}

fn c_mode(cx: &mut Cx, args: &str) { mode_command(cx.io, &mut Firmware, &mut StoreIni, args); }

/// Register the `mode` command (called from `boot`).
pub fn register() { cmd::register_all("display", &commands()); }

/// The command table of this module.
pub fn commands() -> [Command; 1] {
    [Command { name: "mode", group: Some("System"), usage: "mode [number | WxH | default]", help: "list / switch the screen resolution (saved for next boot)", run: c_mode }]
}

// ---------------------------------------------------------------- GOP primitives
#[cfg(target_os = "uefi")]
pub use imp::*;

/// Host stand-ins: no graphics output, nothing to blank.
#[cfg(not(target_os = "uefi"))]
mod imp {
    pub fn mode_count() -> u32 { 0 }
    pub fn current() -> Option<u32> { None }
    pub fn info(_i: u32) -> Option<(u32, u32)> { None }
    pub fn set_mode(_i: u32) -> bool { false }
    pub fn black() {}
    pub fn black_outside_text() {}
}
#[cfg(not(target_os = "uefi"))]
pub use imp::*;

#[cfg(target_os = "uefi")]
mod imp {
    use crate::klog::Fac;
    use crate::{klog_err, klog_info, klog_warn};
    use core::ffi::c_void;
    use core::ptr::null_mut;
    use nova_sys::*;

    type QueryFn = unsafe extern "efiapi" fn(*mut Gop, u32, *mut usize, *mut *mut GopInfo) -> Status;
    type SetFn = unsafe extern "efiapi" fn(*mut Gop, u32) -> Status;

    /// The firmware's graphics output protocol (None without one).
    pub(crate) fn gop() -> Option<&'static mut Gop> {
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
    /// With Nova's own console (it covers the screen) that means drawing the whole grid again.
    pub fn black_outside_text() {
        if crate::textcon::repaint() { return; }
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
        crate::console::clear();                 // black framebuffer + ClearScreen: nothing of the old mode is left
        true
    }
}

#[cfg(test)]
mod tests;
