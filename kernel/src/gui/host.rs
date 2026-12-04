//! The hook table the desktop program calls (`nova_sys::desktop::Host`) and the code that runs the program.
use super::SCREEN_OWNED;
use crate::display::gfx;
use crate::klog::Fac;
use crate::{console, disk, exec, klog_err, klog_info, platform, registry, services};
use alloc::format;
use alloc::string::String;
use core::ffi::c_void;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use nova_kbase::{acct, Global};
use nova_sys::desktop::{KEY_ALT, AcctSink, Desktop, Host, HOST_GUID, SERVICE_NAME, SERVICE_VERSION, VERSION};
use nova_sys::{gui::Gui, Guid, Handle, Status, SUCCESS};

/// The serial port while the desktop session owns it (the host clipboard bridge).
static SERIAL: Global<Option<nova_rt::devices::SerialPort>> = Global::new(None);
static ATTACHED: AtomicBool = AtomicBool::new(false);
/// Is the desktop reading the serial line (its clipboard bridge)?
pub fn serial_attached() -> bool { ATTACHED.load(Ordering::Relaxed) }
static RUNNING: AtomicBool = AtomicBool::new(false);
static SINK: AtomicUsize = AtomicUsize::new(0);

unsafe fn text<'a>(p: *const u8, n: usize) -> &'a str {
    if p.is_null() { return ""; }
    core::str::from_utf8(core::slice::from_raw_parts(p, n)).unwrap_or("")
}

fn forward(kind: acct::Kind, bytes: u64) {
    let p = SINK.load(Ordering::Relaxed);
    // SAFETY: non-zero only between publish and withdrawal, while the desktop image is loaded.
    if p != 0 { unsafe { core::mem::transmute::<usize, AcctSink>(p)(kind as u32, bytes) } }
}

unsafe extern "efiapi" fn publish(table: *mut Gui, sink: Option<AcctSink>) {
    services::set_gui(table);
    SINK.store(sink.map_or(0, |f| f as usize), Ordering::Relaxed);
    acct::set_forward(if sink.is_some() { Some(forward) } else { None });
}
unsafe extern "efiapi" fn screen_owned(owned: u32) { SCREEN_OWNED.store(owned != 0, Ordering::Relaxed); }
unsafe extern "efiapi" fn ms() -> u32 { platform::ms64() as u32 }
unsafe extern "efiapi" fn sleep(ms: u32) { console::sleep_ms(ms); }
unsafe extern "efiapi" fn heap_kb(used: *mut u32, peak: *mut u32) {
    let (u, p) = nova_rt::heap_stats(); *used = (u / 1024) as u32; *peak = (p / 1024) as u32;
}
unsafe extern "efiapi" fn gfx_open() -> u32 { gfx::open().is_some() as u32 }
unsafe extern "efiapi" fn gfx_close() { gfx::close(); }
unsafe extern "efiapi" fn desktop_size(w: *mut i32, h: *mut i32) { (*w, *h) = gfx::desktop_size().unwrap_or((640, 400)); }
unsafe extern "efiapi" fn present(frame: *const u32, pixels: usize) { gfx::present(core::slice::from_raw_parts(frame, pixels)); }
unsafe extern "efiapi" fn pointer(x: *mut i32, y: *mut i32, b: *mut u32) -> u32 {
    match gfx::pointer() { Some(p) => { (*x, *y, *b) = p; 1 } None => 0 }
}
unsafe extern "efiapi" fn wheel() -> i32 { crate::tablet::take_wheel() }
unsafe extern "efiapi" fn key_poll(scan: *mut u16, ch: *mut u16) -> u32 {
    match console::key_poll_alt() {
        Some((k, alt)) => { *scan = if alt { k.scan | KEY_ALT } else { k.scan }; *ch = k.ch; 1 }
        None => 0,
    }
}
unsafe extern "efiapi" fn host_attach() -> u32 {
    let Some(p) = nova_rt::devices::serial_ports().into_iter().next() else { return 0 };
    if p.take_over() != 0 { return 0; }
    SERIAL.with(|s| *s = Some(p));
    ATTACHED.store(true, Ordering::Relaxed);
    1
}
unsafe extern "efiapi" fn host_detach() { ATTACHED.store(false, Ordering::Relaxed); SERIAL.with(|s| *s = None); }      // the kernel keeps the port (see boot)
unsafe extern "efiapi" fn host_read(buf: *mut u8, cap: usize) -> usize {
    let b = core::slice::from_raw_parts_mut(buf, cap);
    let n = SERIAL.with(|s| s.as_ref().and_then(|p| p.read(b).ok()).unwrap_or(0));
    crate::trace::heard(&b[..n]);
    n
}
unsafe extern "efiapi" fn host_write(data: *const u8, len: usize) {
    let mut d = core::slice::from_raw_parts(data, len);
    SERIAL.with(|s| if let Some(p) = s.as_ref() {
        let mut tries = 0;
        while !d.is_empty() && tries < 200 {
            match p.write(d) { Ok(n) if n > 0 => d = &d[n.min(d.len())..], _ => tries += 1 }
        }
    });
}
unsafe extern "efiapi" fn run_program(path: *const u8, pl: usize, cmd: *const u8, cl: usize) -> i32 { services::run_client(text(path, pl), text(cmd, cl)) }
unsafe extern "efiapi" fn console_run(cmd: *const u8, len: usize) -> i32 { console::interrupt_reset(); crate::boot::run_command_ex(text(cmd, len), None, false).0 }
unsafe extern "efiapi" fn console_print(s: *const u8, len: usize) { console::puts(text(s, len)); }
unsafe extern "efiapi" fn console_wait_key() { console::read_key(); }
unsafe extern "efiapi" fn log(level: u32, msg: *const u8, len: usize) { super::log_to_klog(level, format_args!("{}", text(msg, len))); }
unsafe extern "efiapi" fn log_flush() { crate::klog::global().flush(); }
unsafe extern "efiapi" fn register_service(name: *const u8, len: usize, version: u32, table: *const c_void) -> i32 {
    if registry::register(text(name, len), version, table as usize) { klog_info!(Fac::Gui, "service \"{}\" registered", text(name, len)); 0 } else { -1 }
}

unsafe extern "efiapi" fn slice(yield_now: Option<unsafe extern "efiapi" fn()>, ms: u32) { crate::preempt::slice(yield_now, ms); }

static HOST: Host = Host {
    version: VERSION, size: core::mem::size_of::<Host>() as u32,
    publish, screen_owned, ms, sleep, heap_kb, gfx_open, gfx_close, desktop_size, present, pointer, wheel, key_poll,
    host_attach, host_detach, host_read, host_write, run_program, console_run, console_print, console_wait_key, log, log_flush,
    register_service, slice,
};

/// Publish the hook table on a handle of its own (boot step).
pub fn install() {
    let mut h: Handle = null_mut();
    type InstallFn = unsafe extern "efiapi" fn(*mut Handle, *const Guid, u32, *mut c_void) -> Status;
    // SAFETY: slot 13 of BootServices is InstallProtocolInterface; the table is a static and is only read.
    let ok = unsafe {
        let f: InstallFn = core::mem::transmute(nova_rt::boot_services().install_protocol_interface);
        f(&mut h, &HOST_GUID, 0, &HOST as *const Host as *mut c_void)
    } == SUCCESS;
    if !ok { klog_err!(Fac::Gui, "could not publish the desktop hooks"); }
    registry::register("desktop-host", VERSION, &HOST as *const Host as usize);
}

/// The resident desktop's table, loading `/bin/desktop` first when it is not in memory yet.
fn resident() -> Result<&'static Desktop, String> {
    const PATH: &str = "/bin/desktop.efi";
    if registry::lookup(SERVICE_NAME).is_none() {
        crate::store::rescan();
        if !disk::is_file(PATH) { return Err(format!("{} is missing", PATH)); }
        klog_info!(Fac::Gui, "loading {}", PATH);
        // a driver: its entry registers the service and returns, and the firmware keeps the image
        crate::interrupt::protect_next();
        match exec::run_file(PATH, "desktop.efi")? { 0 => {} s => return Err(format!("the desktop did not load (status 0x{:x})", s)) }
    }
    let s = registry::lookup(SERVICE_NAME).ok_or_else(|| String::from("the desktop registered no service"))?;
    if s.version < SERVICE_VERSION { return Err(String::from("the desktop is too old for this kernel")); }
    // SAFETY: the table is a static of the resident image, registered under this name by the desktop only.
    Ok(unsafe { &*(s.table as *const Desktop) })
}

/// The resident desktop's table, when it is loaded.
fn loaded() -> Option<&'static Desktop> {
    let s = registry::lookup(SERVICE_NAME).filter(|s| s.version >= SERVICE_VERSION)?;
    // SAFETY: as in `resident`.
    Some(unsafe { &*(s.table as *const Desktop) })
}
/// The client task running now (-1: none), and ending another one.
pub fn current_task() -> i32 { loaded().map_or(-1, |d| unsafe { (d.current_task)() }) }
pub fn kill_task(slot: i32) -> bool { loaded().is_some_and(|d| unsafe { (d.kill_task)(slot) } == 0) }

/// Abandon the client task that is running (returns only when there is none).
pub fn abort_current() { if let Some(d) = loaded() { unsafe { (d.abort_current)() } } }

/// Run a desktop session until the user leaves it, then take back whatever it still held.
pub fn run_desktop() -> Result<(), String> {
    if RUNNING.load(Ordering::Relaxed) { return Err(String::from("the desktop is already running")); }
    let desktop = resident()?;
    RUNNING.store(true, Ordering::Relaxed);
    klog_info!(Fac::Gui, "starting a desktop session");
    console::interrupt_reset();
    crate::trace::event(crate::trace::Kind::Desktop, 1, 0);
    // SAFETY: the resident image's entry point for one session.
    let r = unsafe { (desktop.session)() };
    // SAFETY: the same calls the desktop makes itself on a clean exit.
    unsafe { publish(null_mut(), None); host_detach(); }
    SCREEN_OWNED.store(false, Ordering::Relaxed);
    crate::turn::reset();                          // commands abandoned with their windows
    gfx::close();
    RUNNING.store(false, Ordering::Relaxed);
    crate::trace::event(crate::trace::Kind::Desktop, 0, 0);
    crate::store::rescan();                       // programs of the session wrote files through UEFI
    crate::display::black_outside_text();
    console::reset_color();
    crate::klog::global().flush();
    match r {
        0 => Ok(()),
        1 => Err(String::from("could not start the desktop")),
        2 => Err(String::from("no graphics output on this machine")),
        s => Err(format!("the desktop ended with status {}", s)),
    }
}
