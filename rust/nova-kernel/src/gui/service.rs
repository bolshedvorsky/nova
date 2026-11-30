//! The GUI service proper (port of the service half of src/gui/wm.c and src/gui/gui.c): the `NovaGui` table the
//! services protocol publishes, the client tasks (one coroutine per program, started through the exec path on its own
//! 2 MiB stack), the session loop (compose + present when something changed, poll pointer and keys, route them, resume
//! every task until it waits) and the `gui` command.
//!
//! Everything platform specific (time, graphics output, input, starting a program, the text console) is behind the
//! `Env` trait: the kernel installs `kenv::KernelEnv` (UEFI), host tests install a scripted fake.
//!
//! Limits (as in the C service): 24 windows, 8 client tasks, 64 queued events per window, 2 MiB per task stack, a client
//! that never waits for an event freezes the desktop (cooperative, no preemption), 2 s grace for clients at session end,
//! stragglers are abandoned (leaked), not killed.
//!
//! Locking rule: never keep a `Global::with` open across a task switch or a call into `Env` that can run client code.
use super::task::{self, Co};
use super::wm::{Wm, E_INVAL, E_NOMEM, E_NODEV, GH, GW};
use crate::global::Global;
use crate::klog::Fac;
use crate::{klog_debug, klog_err, klog_info, klog_warn};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, Ordering};
use nova_sys::gui::{Gui, GuiEvent, GuiInfo, GuiSurface, GUI_VERSION, LAUNCH_SINGLE};

pub const MAXTASK: usize = 8;

/// The platform under the service.
pub trait Env {
    fn ms(&self) -> u32;
    fn sleep(&self, ms: u32);
    /// Take over the screen; false without graphics.
    fn gfx_open(&self) -> bool;
    fn gfx_close(&self);
    /// Show a 640x400 BGRX frame.
    fn present(&self, frame: &[u32]);
    /// New pointer state (logical pixels, buttons bit0 left, bit1 right), None when nothing changed.
    fn pointer(&self) -> Option<(i32, i32, u32)>;
    fn key_poll(&self) -> Option<(u16, u16)>;
    /// Run a client program to completion; called on the client's own task stack.
    fn run_program(&self, path: &str, cmdline: &str) -> i32;
    /// Run a command line on the text console (graphics already closed); its exit status.
    fn console_run(&self, cmd: &str) -> i32;
    fn console_print(&self, s: &str);
    fn console_wait_key(&self);
}

static ENV: Global<Option<&'static dyn Env>> = Global::new(None);
static WM: Global<Option<Wm>> = Global::new(None);
/// True while the desktop owns the screen (not while a console command runs): `exec` then leaves the screen alone.
static SCREEN_OWNED: AtomicBool = AtomicBool::new(false);

/// Install the platform (boot, or a test).
pub fn install_env(e: &'static dyn Env) { ENV.with(|s| *s = Some(e)); }
fn env() -> Option<&'static dyn Env> { ENV.with(|s| *s) }
pub fn screen_owned() -> bool { SCREEN_OWNED.load(Ordering::Relaxed) }

/// Run `f` on the window manager with its clock set.
pub fn with_wm<R>(f: impl FnOnce(&mut Wm) -> R) -> R {
    let now = env().map_or(0, |e| e.ms());
    WM.with(|w| { let w = w.get_or_insert_with(Wm::new); w.now = now; f(w) })
}

// ---------------------------------------------------------------- tasks
struct Task { co: Box<Co>, path: String, shell: bool }
static TASKS: Global<[Option<Task>; MAXTASK]> = Global::new([const { None }; MAXTASK]);

fn clip(s: &str, max: usize) -> String { s.chars().take(max).collect() }
fn cur_owner() -> i32 { task::current_tag().unwrap_or(-1) }

fn task_new(path: &str, cmd: &str, shell: bool) -> bool {
    let Some(slot) = TASKS.with(|t| t.iter().position(|s| s.is_none())) else {
        klog_warn!(Fac::Gui, "cannot start {}: no free client task", path); return false;
    };
    let (p, c) = (clip(path, 79), clip(cmd, 95));
    let (rp, rc) = (p.clone(), c.clone());
    let body = move || { if let Some(e) = env() { e.run_program(&rp, &rc); } };
    let Some(co) = Co::new(slot as i32, Box::new(body)) else {
        klog_warn!(Fac::Gui, "cannot start {}: out of memory", path); return false;
    };
    TASKS.with(|t| t[slot] = Some(Task { co, path: p, shell }));
    klog_debug!(Fac::Gui, "client task {} started: {} ({})", slot, path, if shell { "desktop shell" } else { "client" });
    true
}
fn task_ptr(i: usize) -> Option<*mut Co> { TASKS.with(|t| t[i].as_mut().map(|k| &mut *k.co as *mut Co)) }
fn task_reap(i: usize) {
    let t = TASKS.with(|t| t[i].take());
    if let Some(t) = &t { klog_debug!(Fac::Gui, "client task {} exited: {}", i, t.path); }
    drop(t);
    with_wm(|w| w.free_owned(i as i32));
}
/// Let every client run until it waits again; finished clients are cleaned up (their windows vanish).
fn run_tasks() {
    let mut reaped = false;
    for i in 0..MAXTASK {
        let Some(c) = task_ptr(i) else { continue };
        // SAFETY: the coroutine is alive (its slot is occupied), not running, and no `with` is open here.
        let done = unsafe { Co::resume(c); (*c).done() };
        if done { task_reap(i); reaped = true; }
    }
    if reaped { for i in 0..MAXTASK { if let Some(c) = task_ptr(i) { unsafe { Co::resume(c); } } } }   // focus moved: tell the others now
}
fn tasks_alive() -> usize { TASKS.with(|t| t.iter().flatten().count()) }
fn shell_alive() -> bool { TASKS.with(|t| t.iter().flatten().any(|k| k.shell)) }

// ---------------------------------------------------------------- the client API (also what the table calls)
pub fn api_wait_event(timeout_ms: i32) -> Result<Option<GuiEvent>, i32> {
    let Some(e) = env() else { return Err(-E_NODEV) };
    let (owner, start) = (cur_owner(), e.ms());
    loop {
        if let Some(ev) = with_wm(|w| w.pop_for(owner)) { return Ok(Some(ev)); }
        if timeout_ms < 0 && with_wm(|w| w.count_owned(owner)) == 0 { return Err(-E_INVAL); }
        if timeout_ms >= 0 && (e.ms().wrapping_sub(start) as i32) >= timeout_ms { return Ok(None); }
        if task::current_tag().is_none() { e.sleep(10); return Ok(None); }
        task::yield_now();
        if timeout_ms == 0 { return Ok(with_wm(|w| w.pop_for(owner))); }
    }
}

pub fn api_launch(path: &str, cmd: &str, flags: u32) -> i32 {
    if !with_wm(|w| w.session) { return -E_NODEV; }
    if flags & LAUNCH_SINGLE != 0 {
        let hit = TASKS.with(|t| t.iter().position(|k| matches!(k, Some(k) if !k.shell && k.path.eq_ignore_ascii_case(path))));
        if let Some(i) = hit { with_wm(|w| w.show_owned(i as i32)); return 0; }
    }
    klog_debug!(Fac::Gui, "launch {}", path);
    if task_new(path, cmd, false) { 0 } else { -E_NOMEM }
}

/// Leave graphics, run a command on the text console, wait for a key (except for a nested prompt), come back. A leading
/// '!' marks a full-screen graphical program: on a clean exit the desktop returns without "Press any key".
pub fn api_run_console(cmd: &str) -> i32 {
    let Some(e) = env() else { return -E_NODEV };
    let cmd = cmd.trim_start_matches(' ');
    let (quiet, cmd) = match cmd.strip_prefix('!') { Some(r) => (true, r), None => (false, cmd) };
    if cmd.is_empty() { return 0; }
    klog_info!(Fac::Gui, "console command from the desktop: {}", cmd);
    SCREEN_OWNED.store(false, Ordering::Relaxed);
    e.gfx_close();
    let status = e.console_run(cmd);
    klog_debug!(Fac::Gui, "console command finished, status {}", status);
    crate::klog::global().flush();
    let nested = cmd.len() >= 5 && cmd.as_bytes()[..5].eq_ignore_ascii_case(b"comma");
    if !nested && !(quiet && status == 0) { e.console_print("\nPress any key to return to the desktop..."); e.console_wait_key(); }
    let ok = e.gfx_open();
    SCREEN_OWNED.store(ok, Ordering::Relaxed);
    with_wm(|w| { w.after_console(); if !ok { w.shutting = true; } });
    status
}

// ---------------------------------------------------------------- the session
fn iteration(e: &dyn Env) {
    let drawn = with_wm(|w| {
        if w.dirty { w.dirty = false; w.compose(); e.present(w.frame.data()); true } else { false }
    });
    let _ = drawn;
    if let Some((x, y, b)) = e.pointer() { with_wm(|w| w.on_pointer(x, y, b as i32)); }
    while let Some((sc, c)) = e.key_poll() { with_wm(|w| w.on_key(sc, c)); }
    with_wm(|w| w.sync_focus());
    run_tasks();
    if !with_wm(|w| w.dirty) { e.sleep(10); }
}

/// Run a desktop session: start `shell_prog` (Program Manager) as the first client, serve until it exits, ask the rest to
/// close (2 s grace). Graphics must already be open. 0, or -1 when the first client could not be started.
pub fn session(shell_prog: &str, cmdline: &str) -> i32 {
    let Some(e) = env() else { return -1 };
    let t_start = e.ms();
    with_wm(|w| { w.reset(); w.session = true; });
    SCREEN_OWNED.store(true, Ordering::Relaxed);
    klog_info!(Fac::Gui, "desktop session started (shell program {})", shell_prog);
    if !task_new(shell_prog, cmdline, true) {
        with_wm(|w| w.session = false); SCREEN_OWNED.store(false, Ordering::Relaxed);
        klog_err!(Fac::Gui, "desktop session failed: cannot start {}", shell_prog);
        return -1;
    }
    run_tasks();                                       // let Program Manager build its desktop before the first frame
    while shell_alive() && !with_wm(|w| w.shutting) { iteration(e); }
    with_wm(|w| w.request_close_all());                // the desktop is going away
    let t0 = e.ms();
    while tasks_alive() > 0 && (e.ms().wrapping_sub(t0) as i32) < 2000 { iteration(e); }
    with_wm(|w| w.free_all());
    // stragglers are abandoned, not killed: their stacks are leaked on purpose (the firmware may still refer to them)
    for t in TASKS.with(|t| t.iter_mut().filter_map(|s| s.take()).collect::<Vec<_>>()) { core::mem::forget(t); }
    with_wm(|w| w.session = false);
    SCREEN_OWNED.store(false, Ordering::Relaxed);
    klog_info!(Fac::Gui, "desktop session ended after {} ms", e.ms().wrapping_sub(t_start));
    crate::klog::global().flush();
    0
}

// ---------------------------------------------------------------- the NovaGui table
unsafe fn cstr<'a>(p: *const u8) -> &'a str {
    if p.is_null() { return ""; }
    let mut n = 0;
    while *p.add(n) != 0 { n += 1; }
    core::str::from_utf8(core::slice::from_raw_parts(p, n)).unwrap_or("")
}

unsafe extern "efiapi" fn t_create(title: *const u8, w: i32, h: i32, flags: u32) -> i32 { let o = cur_owner(); with_wm(|m| m.api_create(o, cstr(title), w, h, flags)) }
unsafe extern "efiapi" fn t_destroy(win: i32) -> i32 { with_wm(|m| m.api_destroy(win)) }
unsafe extern "efiapi" fn t_surface(win: i32, s: *mut GuiSurface) -> i32 {
    if s.is_null() { return -E_INVAL; }
    match with_wm(|m| m.api_surface(win)) {
        Ok((p, w, h, st)) => { *s = GuiSurface { pixels: p, width: w, height: h, stride: st }; 0 }
        Err(e) => e,
    }
}
unsafe extern "efiapi" fn t_present(win: i32, _x: i32, _y: i32, _w: i32, _h: i32) -> i32 { with_wm(|m| m.api_present(win)) }
unsafe extern "efiapi" fn t_wait(ev: *mut GuiEvent, timeout: i32) -> i32 {
    match api_wait_event(timeout) {
        Ok(Some(e)) => { if !ev.is_null() { *ev = e; } 1 }
        Ok(None) => 0,
        Err(e) => e,
    }
}
unsafe extern "efiapi" fn t_poll(ev: *mut GuiEvent) -> i32 { t_wait(ev, 0) }
unsafe extern "efiapi" fn t_title(win: i32, t: *const u8) -> i32 { with_wm(|m| m.api_set_title(win, cstr(t))) }
unsafe extern "efiapi" fn t_icon(win: i32, i: i32) -> i32 { with_wm(|m| m.api_set_icon(win, i)) }
unsafe extern "efiapi" fn t_move(win: i32, x: i32, y: i32) -> i32 { with_wm(|m| m.api_move(win, x, y)) }
unsafe extern "efiapi" fn t_resize(win: i32, w: i32, h: i32) -> i32 { with_wm(|m| m.api_resize(win, w, h)) }
unsafe extern "efiapi" fn t_raise(win: i32) -> i32 { with_wm(|m| m.api_raise(win)) }
unsafe extern "efiapi" fn t_state(win: i32, st: i32) -> i32 { with_wm(|m| m.api_set_state(win, st)) }
unsafe extern "efiapi" fn t_info(win: i32, info: *mut GuiInfo) -> i32 {
    if info.is_null() { return -E_INVAL; }
    match with_wm(|m| m.api_get_info(win)) { Ok(i) => { *info = i; 0 } Err(e) => e }
}
unsafe extern "efiapi" fn t_fullscreen(win: i32, on: i32) -> i32 { with_wm(|m| m.api_fullscreen(win, on != 0)) }
unsafe extern "efiapi" fn t_screen(w: *mut i32, h: *mut i32) { if !w.is_null() { *w = GW; } if !h.is_null() { *h = GH; } }
unsafe extern "efiapi" fn t_launch(path: *const u8, cmd: *const u8, flags: u32) -> i32 { api_launch(cstr(path), cstr(cmd), flags) }
unsafe extern "efiapi" fn t_console(cmd: *const u8) -> i32 { api_run_console(cstr(cmd)) }
unsafe extern "efiapi" fn t_ms() -> u32 { env().map_or(0, |e| e.ms()) }

static TABLE: Gui = Gui {
    version: GUI_VERSION, size: core::mem::size_of::<Gui>() as u32,
    create_window: t_create, destroy_window: t_destroy, get_surface: t_surface, present: t_present, wait_event: t_wait, poll_event: t_poll,
    set_title: t_title, set_icon: t_icon, move_window: t_move, resize_window: t_resize, raise_window: t_raise, focus_window: t_raise,
    set_state: t_state, get_info: t_info, set_fullscreen: t_fullscreen, screen_size: t_screen, launch: t_launch, run_console: t_console, ms: t_ms,
};

/// The `NovaGui` table for `Services.gui`.
pub fn table() -> *mut c_void { &TABLE as *const Gui as *mut c_void }
pub fn table_ref() -> &'static Gui { &TABLE }

// ---------------------------------------------------------------- the `gui` command
fn c_gui(cx: &mut crate::cmd::Cx, _args: &str) {
    use crate::out;
    let present = matches!(cx.fs.stat("/apps/progman.efi"), Ok(st) if !st.is_dir);
    if !present {
        klog_err!(Fac::Gui, "/apps/progman.efi not found: the desktop cannot start");
        out!(cx.io, "gui: /apps/progman.efi not found (run make disk)\n"); cx.status = 1; return;
    }
    let Some(e) = env() else { out!(cx.io, "gui: no graphics output on this machine\n"); cx.status = 1; return };
    if !e.gfx_open() {
        klog_err!(Fac::Gui, "no graphics output: the desktop cannot start");
        out!(cx.io, "gui: no graphics output on this machine\n"); cx.status = 1; return;
    }
    if session("/apps/progman", "progman") < 0 { out!(cx.io, "gui: could not start Program Manager\n"); cx.status = 1; }
    e.gfx_close();
    crate::klog::global().flush();
}

/// Register the `gui` command.
pub fn register_command() {
    use crate::cmd::{self, Command};
    cmd::register_all("gui", &[Command { name: "gui", group: Some("System"), usage: "gui",
        help: "open the desktop: Program Manager + windows (mouse + keyboard)", run: c_gui }]);
}

/// Test support: forget tasks and windows between scenarios.
#[cfg(test)]
pub fn reset_for_test() {
    for t in TASKS.with(|t| t.iter_mut().filter_map(|s| s.take()).collect::<Vec<_>>()) { core::mem::forget(t); }
    WM.with(|w| *w = None);
    SCREEN_OWNED.store(false, Ordering::Relaxed);
}
