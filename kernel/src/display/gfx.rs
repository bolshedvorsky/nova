//! Graphics output for the desktop (port of os_gfx_open/present/close, os_pointer, os_key_poll of kernel.c).
//!
//! The desktop draws a fixed 640x400 logical frame. `layout` picks the largest integer scale that fits the screen and
//! centres the picture; `present` scales the frame into a buffer allocated once and blits it; `pointer` maps the
//! pointer devices (USB tablet first, firmware absolute / relative pointer as fallback) into logical pixels.
//! The maths (`layout`, `scale_frame`, `PointerState`) is pure and host tested; the backend (`open`, `close`, ...) talks
//! to the GOP. The `Gfx` trait is what the GUI service codes against, so it can run on `testing::FakeGfx`.
//!
//! Pixel format: frames are BGRX (`0x00RRGGBB` in a u32). The GOP `Blt` buffer is always blue-green-red-reserved
//! whatever the framebuffer's own format is (the firmware converts), so no red/blue swap is needed for RGB-reserved
//! framebuffers; `present` hands the frame over unchanged.
use alloc::vec::Vec;

/// Smallest logical size of the desktop picture.
pub const LOGICAL_W: u32 = 640;
pub const LOGICAL_H: u32 = 400;

/// What the GUI needs to know after `open`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GfxInfo { pub screen_w: u32, pub screen_h: u32, pub scale: u32, pub org_x: u32, pub org_y: u32, pub logical_w: u32, pub logical_h: u32 }

/// The desktop picture for a `screen_w` x `screen_h` screen: pixels are doubled (1x on screens under 1280x800), so the
/// logical desktop is as large as the screen allows (960x600 at 1920x1200), never smaller than 640x400. Any remainder is
/// split into a black border.
pub fn layout(screen_w: u32, screen_h: u32) -> GfxInfo {
    let scale = if (screen_w / LOGICAL_W).min(screen_h / LOGICAL_H) >= 2 { 2 } else { 1 };
    let (lw, lh) = (screen_w / scale, screen_h / scale);
    GfxInfo { screen_w, screen_h, scale, org_x: (screen_w - lw * scale) / 2, org_y: (screen_h - lh * scale) / 2, logical_w: lw.max(LOGICAL_W), logical_h: lh.max(LOGICAL_H) }
}

/// Scale a `w` x `h` frame by `s` into `out` (resized to `w*s * h*s`): each source row is widened once, then copied.
pub fn scale_frame(frame: &[u32], w: usize, h: usize, s: usize, out: &mut Vec<u32>) {
    let stride = w * s;
    out.resize(stride * h * s, 0);
    for y in 0..h {
        let (src, base) = (&frame[y * w..y * w + w], y * s * stride);
        for (x, &c) in src.iter().enumerate() { out[base + x * s..base + x * s + s].fill(c); }
        for k in 1..s { out.copy_within(base..base + stride, base + k * stride); }
    }
}

/// Screen pixel -> logical pixel along one axis: remove the centring offset, divide by the scale, clamp to the frame.
fn to_logical(screen_px: i64, org: u32, scale: u32, logical: u32) -> i32 {
    ((screen_px - org as i64) / scale as i64).clamp(0, logical as i64 - 1) as i32
}
/// Screen pixel -> logical pixel (x, y).
pub fn screen_to_logical(info: &GfxInfo, sx: i64, sy: i64) -> (i32, i32) {
    (to_logical(sx, info.org_x, info.scale, info.logical_w), to_logical(sy, info.org_y, info.scale, info.logical_h))
}

/// The pointer in logical pixels, fed by the three device kinds (as in `os_pointer`).
#[derive(Clone, Copy, Debug)]
pub struct PointerState { x: i32, y: i32, buttons: u32, seen: bool }

impl PointerState {
    /// Starts in the middle of the frame; `get` is `None` until a device has reported.
    pub fn new(info: &GfxInfo) -> PointerState { PointerState { x: info.logical_w as i32 / 2, y: info.logical_h as i32 / 2, buttons: 0, seen: false } }
    /// A USB tablet report: x, y over the whole screen in 0..0x7FFF; buttons bit0 left, bit1 right, bit2 middle.
    pub fn tablet(&mut self, info: &GfxInfo, x: u32, y: u32, buttons: u32) {
        let (sx, sy) = (crate::tablet::to_pixels(x, info.screen_w) as i64, crate::tablet::to_pixels(y, info.screen_h) as i64);
        self.set(info, sx, sy, buttons & 7);
    }
    /// The firmware's absolute pointer: raw x, y within the device's [min, max] range over the whole screen; two buttons.
    pub fn absolute(&mut self, info: &GfxInfo, (x, y): (u64, u64), (min, max): ((u64, u64), (u64, u64)), buttons: u32) {
        let span = |lo: u64, hi: u64| hi.wrapping_sub(lo).wrapping_add(1).max(1);
        let sx = (x.wrapping_sub(min.0) as u128 * info.screen_w as u128 / span(min.0, max.0) as u128) as i64;
        let sy = (y.wrapping_sub(min.1) as u128 * info.screen_h as u128 / span(min.1, max.1) as u128) as i64;
        self.set(info, sx, sy, buttons & 3);
    }
    /// The firmware's relative pointer (a mouse): movement in logical pixels, accumulated and clamped.
    pub fn relative(&mut self, info: &GfxInfo, dx: i32, dy: i32, left: bool, right: bool) {
        self.x = (self.x + dx).clamp(0, info.logical_w as i32 - 1);
        self.y = (self.y + dy).clamp(0, info.logical_h as i32 - 1);
        self.buttons = left as u32 | (right as u32) << 1;
        self.seen = true;
    }
    fn set(&mut self, info: &GfxInfo, sx: i64, sy: i64, buttons: u32) {
        (self.x, self.y) = screen_to_logical(info, sx, sy);
        self.buttons = buttons;
        self.seen = true;
    }
    /// (x, y, buttons) once any device has reported.
    pub fn get(&self) -> Option<(i32, i32, u32)> { self.seen.then_some((self.x, self.y, self.buttons)) }
}

/// What the GUI service needs from the screen and the pointer; implemented by the UEFI backend (`UefiGfx`) and by
/// `testing::FakeGfx`.
pub trait Gfx {
    fn open(&mut self) -> Option<GfxInfo>;
    fn close(&mut self);
    /// Show a 640x400 BGRX frame.
    fn present(&mut self, frame: &[u32]);
    fn pointer(&mut self) -> Option<(i32, i32, u32)>;
    /// Non-blocking key: (scan code, unicode). The default has no keyboard.
    fn key_poll(&mut self) -> Option<(u16, u16)> { None }
}

/// The real screen: forwards to the free functions below.
pub struct UefiGfx;
impl Gfx for UefiGfx {
    fn open(&mut self) -> Option<GfxInfo> { open() }
    fn close(&mut self) { close() }
    fn present(&mut self, frame: &[u32]) { present(frame) }
    fn pointer(&mut self) -> Option<(i32, i32, u32)> { pointer() }
    fn key_poll(&mut self) -> Option<(u16, u16)> { key_poll() }
}

/// Fill the framebuffer black.
pub fn black() { super::black() }

/// Non-blocking (scan code, unicode) from the console key queue / ConIn.
#[cfg(target_os = "uefi")]
pub fn key_poll() -> Option<(u16, u16)> { crate::console::key_poll().map(|k| (k.scan, k.ch)) }
#[cfg(not(target_os = "uefi"))]
pub fn key_poll() -> Option<(u16, u16)> { None }

#[cfg(not(target_os = "uefi"))]
mod host {
    use super::*;
    /// No graphics on the host: the GUI tests use `testing::FakeGfx`.
    pub fn open() -> Option<GfxInfo> { None }
    pub fn close() {}
    pub fn present(_frame: &[u32]) {}
    pub fn pointer() -> Option<(i32, i32, u32)> { None }
    pub fn desktop_size() -> Option<(i32, i32)> { None }
}
#[cfg(not(target_os = "uefi"))]
pub use host::*;
#[cfg(target_os = "uefi")]
pub use imp::*;

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::global::Global;
    use crate::klog::Fac;
    use crate::{console, klog_debug, klog_info, klog_warn, tablet};
    use core::ffi::c_void;
    use core::ptr::null_mut;
    use nova_sys::*;

    /// State of an open graphics session.
    struct State {
        info: Option<GfxInfo>,
        big: Vec<u32>,                       // scaled copy of the frame, allocated once
        ptr: Option<PointerState>,
        last_seq: u32,                       // tablet reports already consumed
        absp: *mut AbsolutePointer,
        relp: *mut SimplePointer,
    }
    static STATE: Global<State> = Global::new(State { info: None, big: Vec::new(), ptr: None, last_seq: 0, absp: null_mut(), relp: null_mut() });

    fn locate<T>(guid: &Guid) -> *mut T {
        let mut p: *mut c_void = null_mut();
        // SAFETY: LocateProtocol with a protocol GUID; the interface lives as long as the firmware.
        if unsafe { (nova_rt::boot_services().locate_protocol)(guid, null_mut(), &mut p) } != SUCCESS { return null_mut(); }
        p as *mut T
    }

    /// Locate the GOP and the pointer devices, compute scale and centring, hide the text cursor, blank the screen.
    pub fn open() -> Option<GfxInfo> {
        let Some(g) = super::super::gop() else { klog_warn!(Fac::Display, "no graphics output (GOP) found"); return None };
        let (absp, relp) = (locate::<AbsolutePointer>(&ABSOLUTE_POINTER_GUID), locate::<SimplePointer>(&SIMPLE_POINTER_GUID));
        tablet::start();                                            // USB tablet without boot protocol (VirtualBox)
        // SAFETY: gop() checked mode and info.
        let info = unsafe { layout((*(*g.mode).info).hres, (*(*g.mode).info).vres) };
        klog_info!(Fac::Display, "graphics opened: screen {}x{}, desktop {}x{} at {}x, absolute pointer {}, relative pointer {}, USB tablet {}",
            info.screen_w, info.screen_h, info.logical_w, info.logical_h, info.scale,
            if absp.is_null() { "no" } else { "yes" }, if relp.is_null() { "no" } else { "yes" }, if tablet::reports() != 0 { "reporting" } else { "silent" });
        STATE.with(|s| { s.info = Some(info); s.ptr = Some(PointerState::new(&info)); s.last_seq = tablet::reports(); s.absp = absp; s.relp = relp; });
        console::cursor(false);
        super::super::black();                                      // black borders around the picture
        Some(info)
    }

    /// Back to the text console: the whole framebuffer black (the desktop covers more than the console area), console
    /// cleared, cursor on.
    pub fn close() {
        klog_debug!(Fac::Display, "graphics closed, back to the text console");
        STATE.with(|s| { s.info = None; s.ptr = None; s.absp = null_mut(); s.relp = null_mut(); });
        console::clear();                                           // black framebuffer + ClearScreen
        console::cursor(true);
    }

    /// Show a 640x400 frame, integer scaled and centred (clipped when the screen is smaller).
    pub fn present(frame: &[u32]) {
        let Some(g) = super::super::gop() else { return };
        STATE.with(|s| {
            let Some(info) = s.info else { return };
            let (w, h, sc) = (info.logical_w as usize, info.logical_h as usize, info.scale as usize);
            if frame.len() < w * h { return; }
            scale_frame(frame, w, h, sc, &mut s.big);
            // SAFETY: gop() checked mode and info.
            let (vw, vh) = unsafe { ((*(*g.mode).info).hres as usize, (*(*g.mode).info).vres as usize) };
            let (bw, bh) = ((w * sc).min(vw), (h * sc).min(vh));
            // SAFETY: BufferToVideo from `big` (w*sc x h*sc BGRX pixels, row stride w*sc*4) to the framebuffer inside bounds.
            unsafe { (g.blt)(g, s.big.as_mut_ptr() as *mut c_void, BLT_BUFFER_TO_VIDEO, 0, 0, info.org_x as usize, info.org_y as usize, bw, bh, w * sc * 4); }
        });
    }

    /// Logical size of the open desktop picture (None when graphics are closed).
    pub fn desktop_size() -> Option<(i32, i32)> { STATE.with(|s| s.info.map(|i| (i.logical_w as i32, i.logical_h as i32))) }

    /// Latest pointer state in logical pixels; `None` until a device has reported.
    pub fn pointer() -> Option<(i32, i32, u32)> {
        STATE.with(|s| {
            let info = s.info?;
            let mut p = s.ptr?;
            if !s.absp.is_null() {
                let mut a = AbsoluteState::default();
                // SAFETY: GetState on the located absolute pointer; Mode is the device's range record (checked non-null).
                unsafe {
                    let m = (*s.absp).mode;
                    if !m.is_null() && ((*s.absp).get_state)(s.absp, &mut a) == SUCCESS {
                        p.absolute(&info, (a.x, a.y), (((*m).abs_min_x, (*m).abs_min_y), ((*m).abs_max_x, (*m).abs_max_y)), a.active_buttons);
                    }
                }
            }
            if tablet::reports() != s.last_seq {                    // a new report from the directly driven USB tablet
                s.last_seq = tablet::reports();
                if let Some((x, y, b)) = tablet::latest() { p.tablet(&info, x, y, b); }
            }
            if !s.relp.is_null() {
                let mut r = SimpleState::default();
                // SAFETY: GetState on the located simple pointer.
                if unsafe { ((*s.relp).get_state)(s.relp, &mut r) } == SUCCESS { p.relative(&info, r.rel_x, r.rel_y, r.left != 0, r.right != 0); }
            }
            s.ptr = Some(p);
            p.get()
        })
    }
}

/// A fake screen for host tests (the GUI service injects it through `Gfx`).
pub mod testing {
    use super::*;
    use alloc::collections::VecDeque;

    /// Records what the GUI does: opened/closed flags, every presented frame; serves scripted pointer states and keys.
    pub struct FakeGfx {
        pub screen: (u32, u32),
        pub has_gfx: bool,
        pub opened: bool,
        pub closes: u32,
        pub frames: Vec<Vec<u32>>,
        pub pointer_script: VecDeque<(i32, i32, u32)>,
        pub keys: VecDeque<(u16, u16)>,
        last_pointer: Option<(i32, i32, u32)>,
    }
    impl FakeGfx {
        pub fn new(screen_w: u32, screen_h: u32) -> FakeGfx {
            FakeGfx { screen: (screen_w, screen_h), has_gfx: true, opened: false, closes: 0, frames: Vec::new(), pointer_script: VecDeque::new(), keys: VecDeque::new(), last_pointer: None }
        }
    }
    impl Gfx for FakeGfx {
        fn open(&mut self) -> Option<GfxInfo> {
            if !self.has_gfx { return None; }
            self.opened = true;
            Some(layout(self.screen.0, self.screen.1))
        }
        fn close(&mut self) { self.opened = false; self.closes += 1; }
        fn present(&mut self, frame: &[u32]) { if self.opened { self.frames.push(frame.to_vec()); } }
        /// The scripted states in order, then the last one again; `None` when none was ever scripted.
        fn pointer(&mut self) -> Option<(i32, i32, u32)> {
            if let Some(p) = self.pointer_script.pop_front() { self.last_pointer = Some(p); }
            self.last_pointer
        }
        fn key_poll(&mut self) -> Option<(u16, u16)> { self.keys.pop_front() }
    }
}
