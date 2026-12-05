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
use crate::keys::{Key, KeyQueue, CTRL_C};
use crate::{interrupt, klog_info, klog_warn};
use crate::klog::Fac;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicPtr, Ordering};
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
/// The firmware ConIn while a program runs with the input proxy.
static REAL_IN: AtomicPtr<SimpleTextInput> = AtomicPtr::new(null_mut());
static IN_PROXY: Global<Option<SimpleTextInput>> = Global::new(None);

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
/// The firmware's input even while the proxy is installed.
fn input() -> *mut SimpleTextInput { let r = REAL_IN.load(Ordering::Relaxed); if r.is_null() { unsafe { (*st()).con_in } } else { r } }
fn raw_poll() -> Option<Key> {
    let con_in = input();
    let mut k = InputKey::default();
    crate::trace::polled();
    // SAFETY: ReadKeyStroke on the firmware ConIn.
    if unsafe { ((*con_in).read_key_stroke)(con_in, &mut k) } != SUCCESS { return None; }
    crate::trace::key(k.scan_code, k.unicode);
    Some(Key { scan: k.scan_code, ch: k.unicode })
}
/// A key typed over the serial line (`NTR? type`).
fn serial_key() -> Option<Key> {
    let ch = crate::trace::typed()? as u16;
    crate::trace::key(0, ch);
    Some(Key { scan: 0, ch })
}
/// Non-blocking key read: type-ahead queue first, then the serial line, then the firmware.
pub fn key_poll() -> Option<Key> { CON.with(|c| c.keys.pop()).or_else(serial_key).or_else(raw_poll) }
/// `key_poll` that also tells whether Alt was held (only the extended input protocol knows; type-ahead has forgotten).
pub fn key_poll_alt() -> Option<(Key, bool)> {
    crate::idle::run();                                     // the desktop's input loop is a safe point
    if let Some(k) = CON.with(|c| c.keys.pop()).or_else(serial_key) { return Some((k, false)); }
    let ex = INPUT_EX.load(Ordering::Relaxed);
    if ex.is_null() { return raw_poll().map(|k| (k, false)); }
    let mut d = KeyData { key: InputKey::default(), shift_state: 0, toggle_state: 0 };
    crate::trace::polled();
    // SAFETY: ReadKeyStrokeEx on the protocol found at boot.
    if unsafe { ((*ex).read_key_stroke_ex)(ex, &mut d) } != SUCCESS { return None; }
    crate::trace::key(d.key.scan_code, d.key.unicode);
    let alt = d.shift_state & SHIFT_VALID != 0 && d.shift_state & SHIFT_ALT != 0;
    // the extended protocol reports Ctrl-C as 'c' with a flag: make it the control character everybody expects
    let ctrl = d.shift_state & SHIFT_VALID != 0 && d.shift_state & SHIFT_CTRL != 0;
    let ch = if ctrl && !alt && (d.key.unicode | 0x20) >= b'a' as u16 && (d.key.unicode | 0x20) <= b'z' as u16 { d.key.unicode & 0x1f } else { d.key.unicode };
    Some((Key { scan: d.key.scan_code, ch }, alt))
}
/// A periodic 10 ms timer that wakes the key wait while idle hooks exist (null without hooks or when it cannot be made).
fn idle_tick() -> *mut core::ffi::c_void {
    static TICK: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(core::ptr::null_mut());
    if crate::idle::count() == 0 { return core::ptr::null_mut(); }
    let t = TICK.load(Ordering::Relaxed);
    if !t.is_null() { return t; }
    type CreateEvent = unsafe extern "efiapi" fn(u32, usize, *mut core::ffi::c_void, *mut core::ffi::c_void, *mut *mut core::ffi::c_void) -> nova_sys::Status;
    type SetTimer = unsafe extern "efiapi" fn(*mut core::ffi::c_void, u32, u64) -> nova_sys::Status;
    let bs = nova_rt::boot_services();
    let mut e = core::ptr::null_mut();
    // SAFETY: CreateEvent(EVT_TIMER, no notify) and SetTimer(TimerPeriodic, 10 ms in 100 ns units): the spec's slots.
    unsafe {
        let (create, set): (CreateEvent, SetTimer) = (core::mem::transmute(bs.create_event), core::mem::transmute(bs.set_timer));
        if create(0x8000_0000, 0, core::ptr::null_mut(), core::ptr::null_mut(), &mut e) != SUCCESS || e.is_null() { return core::ptr::null_mut(); }
        if set(e, 1, 100_000) != SUCCESS { return core::ptr::null_mut(); }
    }
    TICK.store(e, Ordering::Relaxed);
    e
}
/// Blocking key read.
pub fn read_key() -> Key {
    loop {
        if let Some(k) = key_poll() { return k; }
        let con_in = input();
        let mut idx = 0usize;
        crate::idle::run();
        // SAFETY: ConIn is valid.
        let mut events = [unsafe { (*con_in).wait_for_key }, null_mut(), null_mut()];
        let mut n = 1;
        for e in [crate::trace::arrived_event(), idle_tick()] { if !e.is_null() { events[n] = e; n += 1; } }
        crate::trace::waiting(true);
        // SAFETY: wait for a key or for the serial line.
        unsafe { (nova_rt::boot_services().wait_for_event)(n, events.as_mut_ptr(), &mut idx); }
        crate::trace::waiting(false);
    }
}
/// Non-blocking: was Ctrl-C or Esc typed? Sticky until `interrupt_reset`. Other keys read meanwhile are queued
/// (type-ahead), not lost.
pub fn interrupted() -> bool {
    while let Some(k) = raw_poll() { if k.is_interrupt() { interrupt::raise(); } else { CON.with(|c| { c.keys.push(k); }); } }
    interrupt::pending()
}
/// A new command line starts: drop a pending interrupt together with its keystroke.
pub fn interrupt_reset() {
    if !interrupt::pending() { return; }
    interrupted();
    interrupt::clear();
}
pub fn sleep_ms(ms: u32) {
    crate::turn::pass_if_due();                             // a kernel command that waits lets the desktop run
    crate::idle::run();
    unsafe { (nova_rt::boot_services().stall)(ms as usize * 1000); }
}
/// Take the captured output aside, and put it back (`turn`).
pub fn take_captures() -> Vec<Vec<u8>> { CON.with(|c| core::mem::take(&mut c.captures)) }
pub fn put_captures(v: Vec<Vec<u8>>) { CON.with(|c| c.captures = v); }

// ---------------------------------------------------------------- capture
pub fn capture_begin() { CON.with(|c| c.captures.push(Vec::new())); }
/// Stop the innermost capture and return what it collected.
pub fn capture_end() -> Vec<u8> { CON.with(|c| c.captures.pop().unwrap_or_default()) }
pub fn capturing() -> bool { CON.with(|c| !c.captures.is_empty()) }

/// End the innermost program if Ctrl-C asked for it. Does not return then, so call it only where nothing is borrowed
/// or owned (the program's stack is thrown away).
pub fn stop_if_interrupted() {
    if crate::idle::running() { return; }                   // a hook's kernel call is not the program's
    let Some(image) = interrupt::victim() else { return };
    if capturing() { capture_push("^C\n"); } else { puts("^C\n"); }
    klog_warn!(Fac::Exec, "program stopped by Ctrl-C");
    interrupt::leave(image);
    interrupt::stopped(image);
    crate::smp::drain_image(image);                          // other cores may be in its code
    // SAFETY: `image` is the innermost started image and this call runs on its stack: Exit returns from its StartImage.
    unsafe { (nova_rt::boot_services().exit)(image as Handle, interrupt::STATUS, 0, null_mut()); }
}
fn capture_push(text: &str) { CON.with(|c| if let Some(buf) = c.captures.last_mut() { buf.extend(text.bytes().filter(|&b| b != b'\r')); }); }

unsafe extern "efiapi" fn px_string(_: *mut SimpleTextOutput, s: *const u16) -> Status {
    stop_if_interrupted();
    if !capturing() { let r = out(); return ((*r).output_string)(r, s); }
    let mut text = alloc::string::String::new();
    let mut i = 0;
    while *s.add(i) != 0 { text.push(char::decode_utf16([*s.add(i)]).next().and_then(|r| r.ok()).unwrap_or('?')); i += 1; }
    capture_push(&text);
    drop(text);
    stop_if_interrupted();
    SUCCESS
}
unsafe extern "efiapi" fn in_reset(_: *mut SimpleTextInput, a: bool) -> Status { let r = input(); ((*r).reset)(r, a) }
unsafe extern "efiapi" fn in_read(_: *mut SimpleTextInput, k: *mut InputKey) -> Status {
    let r = input();
    let rc = ((*r).read_key_stroke)(r, k);
    crate::trace::polled();
    if rc == SUCCESS { crate::trace::key((*k).scan_code, (*k).unicode); }
    if rc == SUCCESS && (*k).unicode == CTRL_C { interrupt::consumed(); }
    rc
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

/// While a program runs, point `SystemTable.ConOut`/`ConIn` at proxies (capture, Ctrl-C). False (nothing changed) when
/// they already are.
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
    let real_in = unsafe { (*st()).con_in };
    REAL_IN.store(real_in, Ordering::Relaxed);
    // SAFETY: the real ConIn is valid; its wait event is shared with the proxy.
    let wait_for_key = unsafe { (*real_in).wait_for_key };
    let p = IN_PROXY.with(|p| {
        *p = Some(SimpleTextInput { reset: in_reset, read_key_stroke: in_read, wait_for_key });
        p.as_mut().unwrap() as *mut SimpleTextInput
    });
    unsafe { (*st()).con_in = p; }
    true
}
/// Put the real console back.
pub fn proxy_end() {
    let real = CON.with(|c| core::mem::replace(&mut c.real, null_mut()));
    if !real.is_null() { unsafe { (*st()).con_out = real; } }
    let real_in = REAL_IN.swap(null_mut(), Ordering::Relaxed);
    if !real_in.is_null() { unsafe { (*st()).con_in = real_in; } }
}

// ---------------------------------------------------------------- Ctrl-C notification
const TEXT_INPUT_EX_GUID: Guid = Guid { a: 0xdd9e7534, b: 0x7762, c: 0x4698, d: [0x8c, 0x14, 0xf5, 0x85, 0x17, 0xa6, 0x25, 0xaa] };
#[repr(C)]
struct KeyData { key: InputKey, shift_state: u32, toggle_state: u8 }
type NotifyFn = unsafe extern "efiapi" fn(*mut KeyData) -> Status;
/// EFI_SIMPLE_TEXT_INPUT_EX_PROTOCOL up to RegisterKeyNotify.
#[repr(C)]
struct TextInputEx {
    reset: *mut c_void,
    read_key_stroke_ex: unsafe extern "efiapi" fn(*mut TextInputEx, *mut KeyData) -> Status,
    slots: [*mut c_void; 2],
    register_key_notify: unsafe extern "efiapi" fn(*mut TextInputEx, *const KeyData, NotifyFn, *mut *mut c_void) -> Status,
}
static INPUT_EX: AtomicPtr<TextInputEx> = AtomicPtr::new(null_mut());
const SHIFT_VALID: u32 = 0x8000_0000;
/// Right Ctrl, left Ctrl.
const SHIFT_CTRL: u32 = 0x04 | 0x08;
/// Right Alt, left Alt.
const SHIFT_ALT: u32 = 0x10 | 0x20;
unsafe extern "efiapi" fn ctrl_c(_: *mut KeyData) -> Status { crate::trace::event(crate::trace::Kind::CtrlC, 0, 0); interrupt::raise(); SUCCESS }

/// Ask the firmware to tell us when Ctrl-C is typed (boot step). The keystroke still reaches whoever reads the keyboard.
pub fn install_ctrl_c() {
    let mut p: *mut c_void = null_mut();
    // SAFETY: HandleProtocol on the console input handle.
    let found = unsafe { (nova_rt::boot_services().handle_protocol)((*st()).console_in_handle, &TEXT_INPUT_EX_GUID, &mut p) } == SUCCESS && !p.is_null();
    let mut registered = 0;
    if found {
        let ex = p as *mut TextInputEx;
        INPUT_EX.store(ex, Ordering::Relaxed);
        // The match is exact: 'c' or the control character, with the left or the right Ctrl (SHIFT_STATE_VALID set).
        for ch in [b'c' as u16, CTRL_C] {
            for ctrl in [0x8000_0008u32, 0x8000_0004] {
                let want = KeyData { key: InputKey { scan_code: 0, unicode: ch }, shift_state: ctrl, toggle_state: 0 };
                let mut handle: *mut c_void = null_mut();
                // SAFETY: the protocol just returned by the firmware; `ctrl_c` lives as long as the kernel.
                if unsafe { ((*ex).register_key_notify)(ex, &want, ctrl_c, &mut handle) } == SUCCESS { registered += 1; }
            }
        }
    }
    if registered > 0 { klog_info!(Fac::Kernel, "Ctrl-C notification installed ({} key combinations)", registered); }
    else { klog_warn!(Fac::Kernel, "no key notification: Ctrl-C cannot stop programs"); }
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
