//! The UEFI platform: pixels go to the Graphics Output Protocol with Blt, keys come from ConIn, and without a GOP the
//! firmware text console (ConOut) is used. This is the only unsafe code of the crate (firmware calls).
use crate::keys::RawKey;
use crate::platform::Platform;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::null_mut;
use nova_rt::{boot_services, system_table};
use nova_sys::*;

pub struct UefiPlatform {
    gop: *mut Gop,
    size: Option<(u32, u32)>,
    base_attr: u8,
}

impl Default for UefiPlatform { fn default() -> Self { UefiPlatform::new() } }

impl UefiPlatform {
    /// Finds the GOP (None = text fallback) and remembers the attribute the program started with.
    pub fn new() -> UefiPlatform {
        let mut gop: *mut c_void = null_mut();
        let found = unsafe { (boot_services().locate_protocol)(&GOP_GUID, null_mut(), &mut gop) } == SUCCESS && !gop.is_null();
        let gop = if found { gop as *mut Gop } else { null_mut() };
        let size = if gop.is_null() { None } else {
            // SAFETY: the firmware owns these structures for the life of the program
            unsafe {
                let m = (*gop).mode;
                if m.is_null() || (*m).info.is_null() { None } else {
                    let i = &*(*m).info;
                    if i.hres == 0 || i.vres == 0 { None } else { Some((i.hres, i.vres)) }
                }
            }
        };
        let attr = unsafe { let m = (*system_table().con_out).mode; if m.is_null() { 0 } else { (*m).attribute } };
        UefiPlatform { gop: if size.is_some() { gop } else { null_mut() }, size, base_attr: if attr > 0 { attr as u8 & 0x7F } else { 0x07 } }
    }

    fn con() -> *mut SimpleTextOutput { system_table().con_out }
}

impl Platform for UefiPlatform {
    fn pixel_size(&self) -> Option<(u32, u32)> { self.size }

    fn blit(&mut self, x: u32, y: u32, w: u32, h: u32, pixels: &[u32]) {
        debug_assert!(pixels.len() >= (w * h) as usize);
        // BufferToVideo: source buffer is w*h BltPixels (B,G,R,reserved = our 0x00RRGGBB little endian), delta = bytes per row
        unsafe { ((*self.gop).blt)(self.gop, pixels.as_ptr() as *mut c_void, BLT_BUFFER_TO_VIDEO, 0, 0, x as usize, y as usize, w as usize, h as usize, w as usize * 4); }
    }

    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32) {
        let mut c = color;
        unsafe { ((*self.gop).blt)(self.gop, &mut c as *mut u32 as *mut c_void, BLT_VIDEO_FILL, 0, 0, x as usize, y as usize, w as usize, h as usize, 0); }
    }

    fn poll_raw(&mut self) -> Option<RawKey> {
        let cin = system_table().con_in;
        let mut k = InputKey::default();
        if unsafe { ((*cin).read_key_stroke)(cin, &mut k) } == SUCCESS { Some(RawKey { scan: k.scan_code, unicode: k.unicode }) } else { None }
    }

    fn wait_raw(&mut self) {
        let cin = system_table().con_in;
        let mut idx = 0usize;
        unsafe { (boot_services().wait_for_event)(1, &mut (*cin).wait_for_key, &mut idx); }
    }

    fn base_attr(&self) -> u8 { self.base_attr }

    fn text_size(&self) -> (usize, usize) {
        let con = Self::con();
        let (mut c, mut r) = (80usize, 25usize);
        unsafe { let m = (*con).mode; if !m.is_null() { ((*con).query_mode)(con, (*m).mode as usize, &mut c, &mut r); } }
        (c, r)
    }

    fn text_put(&mut self, col: usize, row: usize, attr: u8, text: &[char]) {
        let con = Self::con();
        let mut w: Vec<u16> = Vec::with_capacity(text.len() + 1);
        for &c in text { let mut b = [0u16; 2]; w.extend_from_slice(c.encode_utf16(&mut b)); }
        w.push(0);
        unsafe { ((*con).set_cursor_position)(con, col, row); ((*con).set_attribute)(con, attr as usize); ((*con).output_string)(con, w.as_ptr()); }
    }

    fn text_cursor(&mut self, col: usize, row: usize, visible: bool) {
        let con = Self::con();
        unsafe { ((*con).set_cursor_position)(con, col, row); ((*con).enable_cursor)(con, visible); }
    }

    fn text_attr(&mut self, attr: u8) { let con = Self::con(); unsafe { ((*con).set_attribute)(con, attr as usize); } }

    fn print(&mut self, s: &str) { nova_rt::print!("{}", s); }

    /// What the C library does on exit: black framebuffer (the firmware console only clears its own area), the
    /// program's colour, a clean console with the cursor on, so the shell prompt comes back normally.
    fn restore(&mut self) {
        if let Some((w, h)) = self.size { self.fill(0, 0, w, h, 0); }
        let con = Self::con();
        unsafe { ((*con).set_attribute)(con, self.base_attr as usize); ((*con).clear_screen)(con); ((*con).set_cursor_position)(con, 0, 0); ((*con).enable_cursor)(con, true); }
    }

    fn reclaim(&mut self) {
        let con = Self::con();
        unsafe { ((*con).enable_cursor)(con, false); if self.size.is_none() { ((*con).clear_screen)(con); } }
    }
}
