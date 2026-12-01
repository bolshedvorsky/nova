//! The kernel console layer (port of the `os_*` console functions of kernel.c): put characters/strings, colours, clear,
//! cursor, size, the key queue with type-ahead, `read_key`/`key_poll`/`interrupted`, the base colour, and the output
//! capture used by `run_command`/`spawn` (and, later, pipes and `>`).
//!
//! API (all plain functions, no trait objects): `puts`, `set_color`/`reset_color`/`set_base_color`, `clear`, `goto`,
//! `size`, `cursor`, `read_key`, `key_poll`, `interrupted`, `sleep_ms`, `capture_begin`/`capture_end`/`capturing`,
//! `proxy_begin`/`proxy_end` (ConOut capture proxy for native programs). `Console` implements `io::Io` on top of them so
//! commands stay testable.
//!
//! Capture: while `capture_begin` is active, `puts` appends UTF-8 to the capture buffer (CRs removed) instead of the
//! screen; captures nest. A native program writes through `SystemTable.ConOut`, so for its duration `proxy_begin` points
//! ConOut at a proxy whose `OutputString` feeds the same capture buffer; every other proxy method forwards to the real
//! console. Global state (`CON`) is owned by this module; nothing else touches it.
use crate::global::Global;
use crate::io::Io;
use crate::keys::{Key, KeyQueue};
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::null_mut;
use nova_sys::*;

struct State {
    base_attr: usize,
    /// The firmware console while `SystemTable.ConOut` is replaced by the proxy (null otherwise).
    real: *mut SimpleTextOutput,
    captures: Vec<Vec<u8>>,
    keys: KeyQueue,
}
static CON: Global<State> = Global::new(State { base_attr: 0x0F, real: null_mut(), captures: Vec::new(), keys: KeyQueue::new() });
static PROXY: Global<Option<SimpleTextOutput>> = Global::new(None);

fn st() -> *mut SystemTable { nova_rt::system_table() as *const SystemTable as *mut SystemTable }
/// The console to draw on: the real one even while the proxy is installed.
fn out() -> *mut SimpleTextOutput { let r = CON.with(|c| c.real); if r.is_null() { unsafe { (*st()).con_out } } else { r } }

// ---------------------------------------------------------------- output
/// Write text ('\n' becomes CR LF). Captured instead while a capture is active.
pub fn puts(s: &str) {
    let captured = CON.with(|c| match c.captures.last_mut() {
        Some(buf) => { buf.extend(s.bytes().filter(|&b| b != b'\r')); true }
        None => false,
    });
    if captured { return; }
    let con = out();
    let mut buf = [0u16; 128];
    let mut n = 0;
    let flush = |buf: &mut [u16; 128], n: &mut usize| if *n > 0 {
        buf[*n] = 0;
        // SAFETY: con is the firmware ConOut; buf is NUL terminated UCS-2.
        unsafe { ((*con).output_string)(con, buf.as_ptr()); }
        *n = 0;
    };
    for c in s.chars() {
        let mut units = [0u16; 2];
        let enc = c.encode_utf16(&mut units);
        if n + enc.len() + 1 >= 126 { flush(&mut buf, &mut n); }
        if c == '\n' { buf[n] = b'\r' as u16; n += 1; }
        for u in enc.iter() { buf[n] = *u; n += 1; }
    }
    flush(&mut buf, &mut n);
}

pub fn set_color(attr: u8) { let c = out(); unsafe { ((*c).set_attribute)(c, attr as usize); } }
/// Back to the user's base colour (`color` command; default white on black).
pub fn reset_color() { let a = CON.with(|c| c.base_attr); let c = out(); unsafe { ((*c).set_attribute)(c, a); } }
pub fn set_base_color(attr: u8) { CON.with(|c| c.base_attr = attr as usize); reset_color(); }
/// Clear the whole framebuffer (black) and the text screen.
pub fn clear() { crate::display::black(); let c = out(); unsafe { ((*c).clear_screen)(c); } }
pub fn goto(col: usize, row: usize) { let c = out(); unsafe { ((*c).set_cursor_position)(c, col, row); } }
pub fn cursor(on: bool) { let c = out(); unsafe { ((*c).enable_cursor)(c, on); } }
/// (columns, rows) of the current text mode.
pub fn size() -> Option<(usize, usize)> {
    let c = out();
    let (mut cols, mut rows) = (80usize, 25usize);
    // SAFETY: QueryMode with the current mode number from the Mode record.
    let rc = unsafe { ((*c).query_mode)(c, (*(*c).mode).mode as usize, &mut cols, &mut rows) };
    if rc == SUCCESS { Some((cols, rows)) } else { None }
}

// ---------------------------------------------------------------- keys
fn raw_poll() -> Option<Key> {
    let con_in = unsafe { (*st()).con_in };
    let mut k = InputKey::default();
    // SAFETY: ReadKeyStroke on the firmware ConIn.
    if unsafe { ((*con_in).read_key_stroke)(con_in, &mut k) } == SUCCESS { Some(Key { scan: k.scan_code, ch: k.unicode }) } else { None }
}
/// Non-blocking key read: type-ahead queue first, then the firmware.
pub fn key_poll() -> Option<Key> { CON.with(|c| c.keys.pop()).or_else(raw_poll) }
/// Blocking key read.
pub fn read_key() -> Key {
    loop {
        if let Some(k) = key_poll() { return k; }
        let con_in = unsafe { (*st()).con_in };
        let mut idx = 0usize;
        // SAFETY: wait on ConIn's event; the event pointer is the field itself.
        unsafe { (nova_rt::boot_services().wait_for_event)(1, &mut (*con_in).wait_for_key, &mut idx); }
    }
}
/// Non-blocking: is Ctrl-C or Esc waiting? Other keys read meanwhile are queued (type-ahead), not lost.
pub fn interrupted() -> bool {
    let mut hit = false;
    while let Some(k) = raw_poll() { if k.is_interrupt() { hit = true; } else { CON.with(|c| { c.keys.push(k); }); } }
    hit
}
pub fn sleep_ms(ms: u32) { unsafe { (nova_rt::boot_services().stall)(ms as usize * 1000); } }

// ---------------------------------------------------------------- capture
pub fn capture_begin() { CON.with(|c| c.captures.push(Vec::new())); }
/// Stop the innermost capture and return what it collected.
pub fn capture_end() -> Vec<u8> { CON.with(|c| c.captures.pop().unwrap_or_default()) }
pub fn capturing() -> bool { CON.with(|c| !c.captures.is_empty()) }

unsafe extern "efiapi" fn px_string(_: *mut SimpleTextOutput, s: *const u16) -> Status {
    let mut text = alloc::string::String::new();
    let mut i = 0;
    while *s.add(i) != 0 { text.push(char::decode_utf16([*s.add(i)]).next().and_then(|r| r.ok()).unwrap_or('?')); i += 1; }
    CON.with(|c| if let Some(buf) = c.captures.last_mut() { buf.extend(text.bytes().filter(|&b| b != b'\r')); });
    SUCCESS
}
unsafe extern "efiapi" fn px_reset(_: *mut SimpleTextOutput, a: bool) -> Status { let r = out(); ((*r).reset)(r, a) }
unsafe extern "efiapi" fn px_test(_: *mut SimpleTextOutput, s: *const u16) -> Status {
    let r = out(); let f: unsafe extern "efiapi" fn(*mut SimpleTextOutput, *const u16) -> Status = core::mem::transmute((*r).test_string); f(r, s)
}
unsafe extern "efiapi" fn px_query(_: *mut SimpleTextOutput, m: usize, c: *mut usize, r: *mut usize) -> Status { let o = out(); ((*o).query_mode)(o, m, c, r) }
unsafe extern "efiapi" fn px_setmode(_: *mut SimpleTextOutput, m: usize) -> Status {
    let r = out(); let f: unsafe extern "efiapi" fn(*mut SimpleTextOutput, usize) -> Status = core::mem::transmute((*r).set_mode); f(r, m)
}
unsafe extern "efiapi" fn px_attr(_: *mut SimpleTextOutput, a: usize) -> Status { let o = out(); ((*o).set_attribute)(o, a) }
unsafe extern "efiapi" fn px_clear(_: *mut SimpleTextOutput) -> Status { let o = out(); ((*o).clear_screen)(o) }
unsafe extern "efiapi" fn px_pos(_: *mut SimpleTextOutput, c: usize, r: usize) -> Status { let o = out(); ((*o).set_cursor_position)(o, c, r) }
unsafe extern "efiapi" fn px_cursor(_: *mut SimpleTextOutput, on: bool) -> Status { let o = out(); ((*o).enable_cursor)(o, on) }

/// Point `SystemTable.ConOut` at the capture proxy. False (nothing changed) when it already is.
pub fn proxy_begin() -> bool {
    if !CON.with(|c| c.real).is_null() { return false; }
    let real = unsafe { (*st()).con_out };
    CON.with(|c| c.real = real);
    // SAFETY: `mode` is copied from the real console so programs reading ConOut->Mode see the real state.
    let mode = unsafe { (*real).mode };
    let p = PROXY.with(|p| {
        *p = Some(SimpleTextOutput {
            reset: px_reset, output_string: px_string, test_string: px_test as *const () as *mut c_void, query_mode: px_query,
            set_mode: px_setmode as *const () as *mut c_void, set_attribute: px_attr, clear_screen: px_clear,
            set_cursor_position: px_pos, enable_cursor: px_cursor, mode,
        });
        p.as_mut().unwrap() as *mut SimpleTextOutput
    });
    unsafe { (*st()).con_out = p; }
    true
}
/// Put the real console back.
pub fn proxy_end() {
    let real = CON.with(|c| core::mem::replace(&mut c.real, null_mut()));
    if !real.is_null() { unsafe { (*st()).con_out = real; } }
}

// ---------------------------------------------------------------- power
/// RuntimeServices up to ResetSystem (UEFI spec order).
#[repr(C)]
struct Runtime { hdr: TableHeader, get_time: unsafe extern "efiapi" fn(*mut EfiTime, *mut c_void) -> Status, slots: [*mut c_void; 8],
                 reset_system: unsafe extern "efiapi" fn(u32, Status, usize, *mut c_void) }
/// # Safety
/// Never returns on success; only call when the machine should restart or power off.
pub unsafe fn reset_system(kind: crate::platform::Reset) {
    let rt = (*st()).runtime_services as *const Runtime;
    let k = match kind { crate::platform::Reset::Cold => 0, crate::platform::Reset::Shutdown => 2 };
    ((*rt).reset_system)(k, 0, 0, null_mut());
}
/// Current date and time from the firmware, if it has a clock.
pub fn time() -> Option<EfiTime> {
    let mut t = EfiTime { year: 0, month: 0, day: 0, hour: 0, minute: 0, second: 0, pad1: 0, nanosecond: 0, timezone: 0, daylight: 0, pad2: 0 };
    let rt = unsafe { (*st()).runtime_services as *const Runtime };
    if unsafe { ((*rt).get_time)(&mut t, null_mut()) } == SUCCESS { Some(t) } else { None }
}

// ---------------------------------------------------------------- the Io implementation
/// The real console as an `Io` for commands.
pub struct Console;
impl Io for Console {
    fn write_str(&mut self, s: &str) { puts(s); }
    fn set_color(&mut self, attr: u8) { set_color(attr); }
    fn reset_color(&mut self) { reset_color(); }
    fn key_poll(&mut self) -> Option<Key> { key_poll() }
    fn read_key(&mut self) -> Key { read_key() }
    fn sleep_ms(&mut self, ms: u32) { sleep_ms(ms); }
    fn capturing(&self) -> bool { capturing() }
    fn size(&self) -> (usize, usize) { size().unwrap_or((80, 25)) }
    fn interrupted(&mut self) -> bool { interrupted() }
    fn clear(&mut self) { clear(); }
    fn set_base_color(&mut self, attr: u8) { set_base_color(attr); clear(); }
}
