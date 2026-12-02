//! Nova's own text console: the software character grid of `nova-tui`, installed as the system table's ConOut/StdErr, so
//! the shell and every program that prints through the firmware use it. It fills the whole screen at any resolution (the
//! firmware's grid covers only about 1280x800 of a larger framebuffer). `console=firmware` in nova.ini keeps the firmware
//! console, `console_scale=1..4` overrides the glyph size; without a GOP nothing changes.
//!
//! The pure part (`write`) is host tested; `imp` is the UEFI protocol and the GOP platform.
use nova_tui::{Console, Platform};

/// ConOut `OutputString` semantics on the grid: CR, LF (also returns to column 0), backspace moves left without erasing,
/// BEL is silent; everything else is printed, wrapping and scrolling.
pub fn write<P: Platform>(c: &mut Console<P>, text: &str) {
    let mut rest = text;
    while let Some(i) = rest.find(['\u{8}', '\u{7}']) {
        c.print(&rest[..i]);
        if rest.as_bytes()[i] == 8 { let (x, y) = c.pos(); c.goto(x.saturating_sub(1), y); }
        rest = &rest[i + 1..];
    }
    c.print(rest);
}

/// The glyph scale asked for in nova.ini (None = chosen from the screen height).
pub fn wanted_scale(ini: &str) -> Option<u32> {
    crate::ini::get(ini, "console_scale").and_then(|v| v.trim().parse().ok()).filter(|s| (1..=4).contains(s))
}
/// Does nova.ini keep the firmware console?
pub fn disabled(ini: &str) -> bool { crate::ini::get(ini, "console").is_some_and(|v| v.trim().eq_ignore_ascii_case("firmware")) }

#[cfg(target_os = "uefi")]
pub use imp::*;

#[cfg(not(target_os = "uefi"))]
mod stubs {
    pub fn repaint() -> bool { false }
}
#[cfg(not(target_os = "uefi"))]
pub use stubs::*;

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::global::Global;
    use crate::klog::Fac;
    use crate::{klog_info, klog_warn};
    use alloc::string::String;
    use core::ffi::c_void;
    use core::sync::atomic::{AtomicBool, Ordering};
    use nova_sys::*;
    use nova_tui::RawKey;

    const BLT_VIDEO_TO_VIDEO: u32 = 3;
    const UNSUPPORTED: Status = (1 << 63) | 3;

    /// Pixels through the GOP. Keys are not this console's business.
    struct Screen { gop: *mut Gop, size: (u32, u32), attr: u8 }
    impl Platform for Screen {
        fn pixel_size(&self) -> Option<(u32, u32)> { Some(self.size) }
        fn blit(&mut self, x: u32, y: u32, w: u32, h: u32, pixels: &[u32]) {
            // SAFETY: BufferToVideo of w*h pixels the caller provides, inside the screen.
            unsafe { ((*self.gop).blt)(self.gop, pixels.as_ptr() as *mut c_void, BLT_BUFFER_TO_VIDEO, 0, 0, x as usize, y as usize, w as usize, h as usize, w as usize * 4); }
        }
        fn fill(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32) {
            let mut c = color;
            // SAFETY: a one-pixel source for VideoFill.
            unsafe { ((*self.gop).blt)(self.gop, &mut c as *mut u32 as *mut c_void, BLT_VIDEO_FILL, 0, 0, x as usize, y as usize, w as usize, h as usize, 0); }
        }
        fn move_up(&mut self, x: u32, src_y: u32, dst_y: u32, w: u32, h: u32) -> bool {
            // SAFETY: VideoToVideo between rectangles inside the screen.
            unsafe { ((*self.gop).blt)(self.gop, core::ptr::null_mut(), BLT_VIDEO_TO_VIDEO, x as usize, src_y as usize, x as usize, dst_y as usize, w as usize, h as usize, 0) == SUCCESS }
        }
        fn poll_raw(&mut self) -> Option<RawKey> { None }
        fn wait_raw(&mut self) {}
        fn base_attr(&self) -> u8 { self.attr }
        fn restore(&mut self) {}
    }

    struct State { con: Option<Console<Screen>>, scale: Option<u32>, firmware: (*mut SimpleTextOutput, *mut SimpleTextOutput) }
    static STATE: Global<State> = Global::new(State { con: None, scale: None, firmware: (core::ptr::null_mut(), core::ptr::null_mut()) });
    static BUSY: AtomicBool = AtomicBool::new(false);
    static mut MODE: TextMode = TextMode { max_mode: 1, mode: 0, attribute: 0x07, cursor_column: 0, cursor_row: 0, cursor_visible: 0 };
    static mut PROTOCOL: Option<SimpleTextOutput> = None;

    fn screen() -> Option<(*mut Gop, (u32, u32))> {
        let g = crate::display::gop()?;
        // SAFETY: display::gop has checked mode and info.
        let size = unsafe { ((*(*g.mode).info).hres, (*(*g.mode).info).vres) };
        Some((g as *mut Gop, size))
    }
    fn build(scale: Option<u32>, attr: u8) -> Option<Console<Screen>> {
        let (gop, size) = screen()?;
        let s = Screen { gop, size, attr };
        Some(match scale { Some(n) => Console::with_scale(s, n), None => Console::new(s) })
    }

    /// Run `f` on the console, then show the changes. Follows a changed resolution. Output that arrives while the console
    /// is already being drawn is dropped.
    fn with(f: impl FnOnce(&mut Console<Screen>)) -> Status {
        if BUSY.swap(true, Ordering::Acquire) { return SUCCESS; }
        STATE.with(|st| {
            if let (Some(c), Some((_, size))) = (st.con.as_ref(), screen()) {
                if c.platform().size != size {
                    let (attr, cursor) = (c.color(), c.cursor_visible());
                    st.con = build(st.scale, attr);
                    if let Some(c) = st.con.as_mut() { c.show_cursor(cursor); }
                }
            }
            let Some(c) = st.con.as_mut() else { return };
            f(c);
            c.flush();
            let ((x, y), (cols, _)) = (c.pos(), c.size());
            // SAFETY: the mode record is only written here, on the one thread of the kernel.
            unsafe {
                let m = &mut *core::ptr::addr_of_mut!(MODE);
                (m.attribute, m.cursor_column, m.cursor_row, m.cursor_visible) =
                    (c.color() as i32, x.min(cols - 1) as i32, y as i32, c.cursor_visible() as u8);
            }
        });
        BUSY.store(false, Ordering::Release);
        SUCCESS
    }

    unsafe extern "efiapi" fn reset(_: *mut SimpleTextOutput, _: bool) -> Status { with(|c| { c.set_color(0x07); c.clear(); c.resume(); }) }
    unsafe extern "efiapi" fn output_string(_: *mut SimpleTextOutput, s: *const u16) -> Status {
        let mut n = 0;
        while *s.add(n) != 0 { n += 1; }
        let text: String = char::decode_utf16(core::slice::from_raw_parts(s, n).iter().copied()).map(|r| r.unwrap_or('?')).collect();
        with(|c| write(c, &text))
    }
    unsafe extern "efiapi" fn test_string(_: *mut SimpleTextOutput, _: *const u16) -> Status { SUCCESS }
    unsafe extern "efiapi" fn query_mode(_: *mut SimpleTextOutput, mode: usize, cols: *mut usize, rows: *mut usize) -> Status {
        if mode != 0 { return UNSUPPORTED; }
        let Some((c, r)) = STATE.with(|s| s.con.as_ref().map(|c| c.size())) else { return UNSUPPORTED };
        *cols = c; *rows = r;
        SUCCESS
    }
    unsafe extern "efiapi" fn set_mode(_: *mut SimpleTextOutput, mode: usize) -> Status { if mode == 0 { with(|c| { c.clear(); c.resume(); }) } else { UNSUPPORTED } }
    unsafe extern "efiapi" fn set_attribute(_: *mut SimpleTextOutput, a: usize) -> Status { with(|c| c.set_color(a as u8)) }
    /// Blank the grid and repaint everything (the framebuffer may hold another program's pixels).
    unsafe extern "efiapi" fn clear_screen(_: *mut SimpleTextOutput) -> Status { with(|c| { c.clear(); c.resume(); }) }
    unsafe extern "efiapi" fn set_cursor_position(_: *mut SimpleTextOutput, col: usize, row: usize) -> Status {
        let Some((c, r)) = STATE.with(|s| s.con.as_ref().map(|c| c.size())) else { return UNSUPPORTED };
        if col >= c || row >= r { return UNSUPPORTED; }
        with(|c| c.goto(col, row))
    }
    unsafe extern "efiapi" fn enable_cursor(_: *mut SimpleTextOutput, on: bool) -> Status { with(|c| c.show_cursor(on)) }

    /// Draw the whole grid again (after a program drew on the screen). False when the firmware console is in use.
    pub fn repaint() -> bool {
        if STATE.with(|s| s.con.is_none()) { return false; }
        with(|c| c.resume());
        true
    }

    fn st() -> *mut SystemTable { nova_rt::system_table() as *const SystemTable as *mut SystemTable }

    /// Boot step: take over ConOut and StdErr.
    pub fn install(ini: &str) {
        if disabled(ini) { klog_info!(Fac::Display, "nova.ini console=firmware: keeping the firmware text console"); return; }
        let scale = wanted_scale(ini);
        // SAFETY: the firmware's ConOut and its mode record are valid.
        let (real, err, attr) = unsafe { let t = &*st(); (t.con_out, t.std_err, (*(*t.con_out).mode).attribute as u8) };
        // SAFETY: as above: hide the firmware's cursor before nobody tells it anything any more.
        unsafe { ((*real).enable_cursor)(real, false); }
        let Some(con) = build(scale, if attr > 0 { attr } else { 0x07 }) else { klog_warn!(Fac::Display, "no graphics output: keeping the firmware text console"); return };
        let (cols, rows) = con.size();
        klog_info!(Fac::Display, "own text console installed: {}x{} characters, glyph scale {}", cols, rows, con.scale());
        STATE.with(|s| *s = State { con: Some(con), scale, firmware: (real, err) });
        // SAFETY: the protocol lives in a static for the rest of the boot; the system table is writable.
        unsafe {
            let p = core::ptr::addr_of_mut!(PROTOCOL);
            *p = Some(SimpleTextOutput {
                reset, output_string, test_string: test_string as *const () as *mut c_void, query_mode,
                set_mode: set_mode as *const () as *mut c_void, set_attribute, clear_screen, set_cursor_position, enable_cursor,
                mode: core::ptr::addr_of_mut!(MODE),
            });
            let p: *mut SimpleTextOutput = (*p).as_mut().unwrap();
            (*st()).con_out = p;
            (*st()).std_err = p;
        }
        with(|c| c.show_cursor(true));
    }

    /// Give the system table its firmware consoles back (the kernel is returning to the firmware).
    pub fn uninstall() {
        let (real, err) = STATE.with(|s| { s.con = None; s.firmware });
        if real.is_null() { return; }
        // SAFETY: the pointers saved by `install`.
        unsafe { (*st()).con_out = real; (*st()).std_err = err; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nova_tui::testing::MemPlatform;

    #[test]
    fn output_string_semantics() {
        let mut c = Console::with_scale(MemPlatform::new(320, 64), 1);       // 40x4
        write(&mut c, "abc\r\nlong line\u{8} \u{8}!\u{7}");
        assert_eq!(c.text()[..2], ["abc", "long lin!"]);
        write(&mut c, "\n3\n4\n5");
        assert_eq!(c.text(), ["long lin!", "3", "4", "5"]);
    }
    #[test]
    fn ini_keys() {
        assert!(disabled("console=Firmware\n") && !disabled("console=nova\n") && !disabled(""));
        assert_eq!((wanted_scale("console_scale=3"), wanted_scale("console_scale=9"), wanted_scale("")), (Some(3), None, None));
    }
}
