//! desktop: the window manager as a program of its own. The window system is `nova-wm`; this file is its platform, the
//! `Env` trait over the kernel's hook table (`nova_sys::desktop::Host`).
//!
//! It is a resident boot service driver (see build.rs): the entry point only registers the `desktop` service and returns,
//! the image stays in memory, and the kernel's `gui` command calls `session` each time. So the clipboard survives leaving
//! the desktop. Entry status: 0 registered, 1 not usable (the firmware then unloads the image).
#![no_std]
#![no_main]
extern crate alloc;

use alloc::format;
use alloc::string::String;
use core::ffi::c_void;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use nova_kbase::acct;
use nova_rt::{nova_main, println};
use nova_sys::desktop::{Desktop, Host, HOST_GUID, SERVICE_NAME, SERVICE_VERSION, VERSION};
use nova_sys::gui::Gui;
use nova_sys::SUCCESS;
use nova_wm::{Env, Level};

static HOST: AtomicPtr<Host> = AtomicPtr::new(null_mut());
/// SAFETY of every use: `main` sets the pointer to the kernel's static table before anything calls this.
fn host() -> &'static Host { unsafe { &*HOST.load(Ordering::Relaxed) } }

/// Milliseconds spent inside kernel calls on the desktop's own behalf (not sleeping, not running programs).
static KERNEL_MS: AtomicU32 = AtomicU32::new(0);
fn timed<R>(f: impl FnOnce() -> R) -> R {
    let t0 = unsafe { (host().ms)() };
    let r = f();
    KERNEL_MS.fetch_add(unsafe { (host().ms)() }.wrapping_sub(t0), Ordering::Relaxed);
    r
}

/// How long a client may run without waiting before the others get their turn.
const SLICE_MS: u32 = 30;
/// Called from inside a client that used its slice up (on that client's own thread).
unsafe extern "efiapi" fn preempted() { nova_kbase::thread::yield_to_parent(); }

struct HostEnv;
static ENV: HostEnv = HostEnv;

impl Env for HostEnv {
    fn ms(&self) -> u32 { unsafe { (host().ms)() } }
    fn sleep(&self, ms: u32) { unsafe { (host().sleep)(ms) } }
    fn heap_kb(&self) -> (u32, u32) { let (mut u, mut p) = (0, 0); unsafe { (host().heap_kb)(&mut u, &mut p) }; (u, p) }
    fn gfx_open(&self) -> bool {
        let ok = unsafe { (host().gfx_open)() } != 0;
        if ok { unsafe { (host().screen_owned)(1) } }
        ok
    }
    fn gfx_close(&self) { unsafe { (host().screen_owned)(0); (host().gfx_close)() } }
    fn desktop_size(&self) -> (i32, i32) { let (mut w, mut h) = (0, 0); unsafe { (host().desktop_size)(&mut w, &mut h) }; (w, h) }
    fn present(&self, frame: &[u32]) { timed(|| unsafe { (host().present)(frame.as_ptr(), frame.len()) }) }
    fn pointer(&self) -> Option<(i32, i32, u32)> {
        let (mut x, mut y, mut b) = (0, 0, 0);
        (timed(|| unsafe { (host().pointer)(&mut x, &mut y, &mut b) }) != 0).then_some((x, y, b))
    }
    fn wheel(&self) -> i32 { unsafe { (host().wheel)() } }
    fn key_poll(&self) -> Option<(u16, u16)> {
        let (mut s, mut c) = (0, 0);
        (timed(|| unsafe { (host().key_poll)(&mut s, &mut c) }) != 0).then_some((s, c))
    }
    fn host_attach(&self) -> bool { unsafe { (host().host_attach)() != 0 } }
    fn host_detach(&self) { unsafe { (host().host_detach)() } }
    fn host_read(&self, buf: &mut [u8]) -> usize { unsafe { (host().host_read)(buf.as_mut_ptr(), buf.len()) } }
    fn host_write(&self, d: &[u8]) { unsafe { (host().host_write)(d.as_ptr(), d.len()) } }
    fn net_present(&self) -> bool { nova_rt::svc::service_lookup(nova_sys::net::NET_SERVICE).is_some() }
    fn split_usage(&self) -> Option<(u64, u32)> { Some((KERNEL_MS.load(Ordering::Relaxed) as u64, (nova_rt::heap_stats().0 / 1024) as u32)) }
    fn run_program(&self, path: &str, cmd: &str) -> i32 { unsafe { (host().run_program)(path.as_ptr(), path.len(), cmd.as_ptr(), cmd.len()) } }
    fn console_run(&self, cmd: &str) -> i32 { unsafe { (host().console_run)(cmd.as_ptr(), cmd.len()) } }
    fn console_print(&self, s: &str) { unsafe { (host().console_print)(s.as_ptr(), s.len()) } }
    fn console_wait_key(&self) { unsafe { (host().console_wait_key)() } }
    fn log(&self, level: Level, msg: core::fmt::Arguments) {
        let n = match level { Level::Debug => 0, Level::Info => 1, Level::Warn => 2, Level::Err => 3 };
        let s: String = format!("{}", msg);
        unsafe { (host().log)(n, s.as_ptr(), s.len()) }
    }
    fn log_flush(&self) { unsafe { (host().log_flush)() } }
    fn slice(&self, on: bool) { unsafe { (host().slice)(on.then_some(preempted as unsafe extern "efiapi" fn()), SLICE_MS) } }
}

unsafe extern "efiapi" fn traffic(kind: u32, bytes: u64) { if let Some(k) = acct::Kind::from_u32(kind) { acct::add(k, bytes); } }

fn find_host() -> Option<*mut Host> {
    let mut p: *mut c_void = null_mut();
    // SAFETY: LocateProtocol with a static GUID, no registration key and a valid out pointer.
    let st = unsafe { (nova_rt::boot_services().locate_protocol)(&HOST_GUID, null_mut(), &mut p) };
    (st == SUCCESS && !p.is_null()).then_some(p as *mut Host)
}

/// One desktop session (0 the user left, 1 it could not start, 2 no graphics).
unsafe extern "efiapi" fn session() -> i32 {
    if !ENV.gfx_open() { return 2; }
    unsafe { (host().publish)(nova_wm::table() as *mut Gui, Some(traffic)) };
    // The desktop is the window manager itself: a taskbar with the Nova menu, no shell program. Exit Nova ends it.
    let r = nova_wm::session("", "");
    ENV.gfx_close();
    unsafe { (host().publish)(null_mut(), None) };
    if r < 0 { 1 } else { 0 }
}

unsafe extern "efiapi" fn current_task() -> i32 { nova_wm::current_task() }
unsafe extern "efiapi" fn kill_task(slot: i32) -> i32 { if nova_wm::kill_task(slot) { 0 } else { -1 } }

unsafe extern "efiapi" fn abort_current() { nova_wm::abort_current_task() }

static SERVICE: Desktop = Desktop { version: SERVICE_VERSION, size: core::mem::size_of::<Desktop>() as u32, session, current_task, kill_task, abort_current };

fn main(_args: &[String]) -> usize {
    let Some(p) = find_host() else { println!("desktop: this program needs the Nova kernel"); return 1 };
    // SAFETY: the kernel's table is a static; version and size are its first two fields.
    let (v, size) = unsafe { ((*p).version, (*p).size as usize) };
    if v < VERSION || size < core::mem::size_of::<Host>() { println!("desktop: the kernel is too old for this desktop"); return 1; }
    HOST.store(p, Ordering::Relaxed);
    nova_wm::install_env(&ENV);
    let table = &SERVICE as *const Desktop as *const c_void;
    if unsafe { (host().register_service)(SERVICE_NAME.as_ptr(), SERVICE_NAME.len(), SERVICE_VERSION, table) } != 0 {
        println!("desktop: already loaded (type gui to use it)");
        return 1;
    }
    0
}

nova_main!(main);
