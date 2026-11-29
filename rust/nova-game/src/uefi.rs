//! The firmware side of a full-screen game (UEFI target only). All `unsafe` of the crate is here: GOP Blt, ConIn,
//! the pointer protocols, the services `pointer` function and the ARM generic timer.
use crate::keys::map_scan;
use crate::view::{place, scale_into, Placement};
use alloc::vec;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::null_mut;
use nova_rt::{boot_services, system_table};
use nova_sys::*;

const SPP_GUID: Guid = Guid { a: 0x31878c87, b: 0x0b75, c: 0x11d5, d: [0x9a, 0x4f, 0x00, 0x90, 0x27, 0x3f, 0xc1, 0x4d] };
const APP_GUID: Guid = Guid { a: 0x8D59D32B, b: 0xC655, c: 0x4AE9, d: [0x9B, 0x15, 0xF2, 0x59, 0x04, 0x99, 0x2A, 0x43] };

#[repr(C)] struct AbsState { x: u64, y: u64, z: u64, act: u32 }
#[repr(C)] struct AbsMode { minx: u64, miny: u64, minz: u64, maxx: u64, maxy: u64, maxz: u64, attr: u32 }
#[repr(C)] struct AbsPtr {
    reset: unsafe extern "efiapi" fn(*mut AbsPtr, bool) -> Status,
    get_state: unsafe extern "efiapi" fn(*mut AbsPtr, *mut AbsState) -> Status,
    wait: *mut c_void, mode: *mut AbsMode,
}
#[repr(C)] struct RelState { x: i32, y: i32, z: i32, l: u8, r: u8 }
#[repr(C)] struct RelPtr {
    reset: unsafe extern "efiapi" fn(*mut RelPtr, bool) -> Status,
    get_state: unsafe extern "efiapi" fn(*mut RelPtr, *mut RelState) -> Status,
    wait: *mut c_void, mode: *mut c_void,
}

/// Which source feeds the pointer (for the log line and the VM checklist).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MouseSource { Tablet, Absolute, Relative, None }

pub struct GameHw {
    gop: *mut Gop,
    place: Placement,
    swap_rb: bool,
    scaled: Vec<u32>,
    absp: *mut AbsPtr,
    relp: *mut RelPtr,
    px: i32, py: i32, abs_b: i32, rel_l: bool, rel_r: bool,
}

fn locate(guid: &Guid) -> *mut c_void {
    let mut p: *mut c_void = null_mut();
    // SAFETY: LocateProtocol with a valid GUID and out pointer
    unsafe { if (boot_services().locate_protocol)(guid, null_mut(), &mut p) != SUCCESS { return null_mut(); } }
    p
}

impl GameHw {
    /// Prepares the machine for a `pic_w` x `pic_h` picture: no watchdog, GOP found and scaled to fit, pointers reset,
    /// text cursor off and screen cleared, ConIn reset. Err = no graphics output (the caller prints a message).
    pub fn new(pic_w: u32, pic_h: u32) -> Result<GameHw, &'static str> {
        // SAFETY: firmware calls on tables that live as long as the program
        unsafe {
            (boot_services().set_watchdog_timer)(0, 0, 0, core::ptr::null());
            let gop = locate(&GOP_GUID) as *mut Gop;
            if gop.is_null() || (*gop).mode.is_null() || (*(*gop).mode).info.is_null() { return Err("no graphics output available"); }
            let info = &*(*(*gop).mode).info;
            let swap_rb = info.pixel_format == 0;                     // 0 = RGB reserved, 1 = BGR reserved (what we draw)
            let mut pl = place(info.hres, info.vres, pic_w, pic_h);
            let mut scaled = Vec::new();
            if pl.scale > 1 || swap_rb {
                let n = (pic_w * pl.scale * pic_h * pl.scale) as usize;
                scaled = vec![0u32; n];
            }
            if scaled.is_empty() && (pl.scale > 1 || swap_rb) { pl.scale = 1; }
            let absp = locate(&APP_GUID) as *mut AbsPtr; let relp = locate(&SPP_GUID) as *mut RelPtr;
            if !absp.is_null() { ((*absp).reset)(absp, false); }
            if !relp.is_null() { ((*relp).reset)(relp, false); }
            let con = system_table().con_out; let cin = system_table().con_in;
            ((*con).enable_cursor)(con, false); ((*con).clear_screen)(con);
            ((*cin).reset)(cin, false);
            Ok(GameHw { gop, place: pl, swap_rb, scaled, absp, relp, px: pic_w as i32 / 2, py: pic_h as i32 / 2, abs_b: 0, rel_l: false, rel_r: false })
        }
    }

    pub fn placement(&self) -> Placement { self.place }
    pub fn mouse_source(&self) -> MouseSource {
        if tablet_available() { MouseSource::Tablet } else if !self.absp.is_null() { MouseSource::Absolute } else if !self.relp.is_null() { MouseSource::Relative } else { MouseSource::None }
    }

    /// Milliseconds from the ARM generic timer.
    pub fn ms(&self) -> u32 {
        let (c, f): (u64, u64);
        // SAFETY: reading the virtual counter and its frequency is always allowed at EL1/EL2 for UEFI applications
        unsafe { core::arch::asm!("mrs {0}, cntvct_el0", out(reg) c); core::arch::asm!("mrs {0}, cntfrq_el0", out(reg) f); }
        if f == 0 { return 0; }
        ((c / f) * 1000 + ((c % f) * 1000) / f) as u32
    }
    /// Entropy for a RNG: the ARM counter, mixed (never 0).
    pub fn seed(&self) -> u32 {
        let c: u64;
        // SAFETY: as in `ms`
        unsafe { core::arch::asm!("mrs {0}, cntvct_el0", out(reg) c); }
        let mut c = c; c ^= c >> 29; c = c.wrapping_mul(0xBF58476D1CE4E5B9); c ^= c >> 32;
        c as u32 | 1
    }
    pub fn sleep_ms(&self, ms: u32) { unsafe { (boot_services().stall)(ms as usize * 1000); } }

    /// Key presses waiting in ConIn (at most `max`), already mapped to game key codes.
    pub fn poll_keys(&mut self, out: &mut Vec<i32>, max: usize) {
        let cin = system_table().con_in;
        let mut k = InputKey::default();
        // SAFETY: ConIn is valid for the life of the program
        while out.len() < max && unsafe { ((*cin).read_key_stroke)(cin, &mut k) } == SUCCESS {
            let c = map_scan(k.scan_code, k.unicode); if c != 0 { out.push(c); }
        }
    }

    /// Pointer in picture pixels (clamped) and the button bits (0 left, 1 right, 2 middle). Priority: the kernel's USB
    /// tablet (services `pointer`, silent firmware protocols on VirtualBox), else the absolute pointer, plus the
    /// relative one (both are polled; only button *state* is reported, never events).
    pub fn poll_pointer(&mut self) -> (i32, i32, i32) {
        let mut abs_b = 0;
        if let Some((tx, ty, tb)) = tablet_state() {
            let (x, y) = self.place.from_tablet(tx, ty); self.px = x; self.py = y; abs_b = (tb & 7) as i32;
        } else if !self.absp.is_null() {
            let mut s = AbsState { x: 0, y: 0, z: 0, act: 0 };
            // SAFETY: protocol pointers come from LocateProtocol and stay valid
            unsafe {
                if ((*self.absp).get_state)(self.absp, &mut s) == SUCCESS {
                    let m = &*(*self.absp).mode;
                    if let Some((x, y)) = self.place.from_absolute(s.x, s.y, m.minx, m.miny, m.maxx, m.maxy) { self.px = x; self.py = y; }
                    abs_b = (s.act & 7) as i32;
                }
            }
        }
        if !self.relp.is_null() {
            let mut s = RelState { x: 0, y: 0, z: 0, l: 0, r: 0 };
            // SAFETY: as above
            unsafe { if ((*self.relp).get_state)(self.relp, &mut s) == SUCCESS { self.px += s.x / 2; self.py += s.y / 2; self.rel_l = s.l != 0; self.rel_r = s.r != 0; } }
        }
        self.abs_b = abs_b;
        let b = abs_b | self.rel_l as i32 | (self.rel_r as i32) << 1;
        self.px = self.px.clamp(0, self.place.pic_w as i32 - 1); self.py = self.py.clamp(0, self.place.pic_h as i32 - 1);
        (self.px, self.py, b)
    }

    /// Show the picture (pic_w x pic_h, 0x00RRGGBB).
    pub fn present(&mut self, fb: &[u32]) {
        let (w, h, s) = (self.place.pic_w as usize, self.place.pic_h as usize, self.place.scale as usize);
        // SAFETY: Blt reads `w*s*h*s` pixels from the buffer we pass, which has exactly that size
        unsafe {
            if s == 1 && !self.swap_rb {
                ((*self.gop).blt)(self.gop, fb.as_ptr() as *mut c_void, BLT_BUFFER_TO_VIDEO, 0, 0, self.place.org_x as usize, self.place.org_y as usize, w, h, w * 4);
            } else {
                scale_into(fb, w, h, s, self.swap_rb, &mut self.scaled);
                ((*self.gop).blt)(self.gop, self.scaled.as_mut_ptr() as *mut c_void, BLT_BUFFER_TO_VIDEO, 0, 0, self.place.org_x as usize, self.place.org_y as usize, w * s, h * s, w * s * 4);
            }
        }
    }

    /// Leave a clean screen for the shell: black framebuffer (the firmware console only clears its own area), cleared
    /// text console, cursor on.
    pub fn restore(&mut self) {
        let mut black = 0u32;
        // SAFETY: video fill reads one pixel
        unsafe {
            ((*self.gop).blt)(self.gop, &mut black as *mut u32 as *mut c_void, BLT_VIDEO_FILL, 0, 0, 0, 0, self.place.hres as usize, self.place.vres as usize, 0);
            let con = system_table().con_out;
            ((*con).clear_screen)(con); ((*con).set_cursor_position)(con, 0, 0); ((*con).enable_cursor)(con, true);
        }
    }
}

/// The kernel-driven USB tablet: services v3 `pointer` (x,y 0..32767 over the whole screen, buttons bit0 left, bit1 right, bit2 middle).
fn tablet_available() -> bool {
    match nova_rt::services() {
        Some(s) => s.version >= 3 && s.size as usize >= core::mem::offset_of!(Services, pointer) + core::mem::size_of::<usize>(),
        None => false,
    }
}
fn tablet_state() -> Option<(u32, u32, u32)> {
    if !tablet_available() { return None; }
    let s = nova_rt::services()?;
    let (mut x, mut y, mut b) = (0u32, 0u32, 0u32);
    // SAFETY: the function pointer was published by the kernel for version >= 3
    if unsafe { (s.pointer)(&mut x, &mut y, &mut b) } != 0 { Some((x, y, b)) } else { None }
}
