//! The GUI service proper (port of the service half of src/gui/wm.c and src/gui/gui.c): the `NovaGui` table the
//! services protocol publishes, the client tasks (one kernel thread per program, started through the exec path on its own
//! 2 MiB stack), the session loop (compose + present when something changed, poll pointer and keys, route them, resume
//! every task until it waits) and the `gui` command.
//!
//! Everything platform specific (time, graphics output, input, starting a program, the text console) is behind the
//! `Env` trait: the kernel installs `kenv::KernelEnv` (UEFI), host tests install a scripted fake.
//!
//! Limits (as in the C service): 24 windows, 8 client tasks, 64 queued events per window, 2 MiB per task stack, a client
//! that never waits for an event freezes the desktop (cooperative, no preemption), 2 s grace for clients at session end,
//! stragglers are abandoned (their thread is never scheduled again, its stack is leaked), not killed.
//!
//! Locking rule: never keep a `Global::with` open across a task switch or a call into `Env` that can run client code.
use crate::wm::{Wm, E_INVAL, E_NOMEM, E_NODEV};
use nova_kbase::thread::{self, JoinHandle};
use nova_kbase::Global;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use nova_sys::gui::{Gui, GuiEvent, GuiInfo, GuiProc, GuiSurface, GuiSys, GUI_VERSION, LAUNCH_SINGLE, PROC_KERNEL};

pub const MAXTASK: usize = 8;

/// The platform under the service.
pub trait Env {
    fn ms(&self) -> u32;
    fn sleep(&self, ms: u32);
    /// Take over the screen; false without graphics.
    fn gfx_open(&self) -> bool;
    fn gfx_close(&self);
    /// Size of the desktop in logical pixels once graphics are open (the platform picks it from the screen and the theme).
    /// The kernel heap in KiB: (in use, most ever in use). 0 when unknown.
    fn heap_kb(&self) -> (u32, u32) { (0, 0) }
    /// Is the network service loaded?
    fn net_present(&self) -> bool { false }
    fn desktop_size(&self) -> (i32, i32) { (crate::wm::GW, crate::wm::GH) }
    /// Show a BGRX frame of `desktop_size()`.
    fn present(&self, frame: &[u32]);
    /// New pointer state (logical pixels, buttons bit0 left, bit1 right), None when nothing changed.
    fn pointer(&self) -> Option<(i32, i32, u32)>;
    /// Mouse wheel notches since the last call (positive = down); the default has no wheel.
    fn wheel(&self) -> i32 { 0 }
    fn key_poll(&self) -> Option<(u16, u16)>;
    /// The line to the host (the VM's serial port): take it over at the start of a desktop session ...
    fn host_attach(&self) -> bool { false }
    /// ... give it back at the end ...
    fn host_detach(&self) {}
    /// ... read what the host sent (0 when nothing is waiting) ...
    fn host_read(&self, _buf: &mut [u8]) -> usize { 0 }
    /// ... and write to it (everything, or give up after a while).
    fn host_write(&self, _data: &[u8]) {}
    /// When the window system is a program apart from the kernel: (CPU ms the kernel spent serving it, its own memory in
    /// KiB). The process list then has a `kernel` row and a `desktop` row instead of one for both.
    fn split_usage(&self) -> Option<(u64, u32)> { None }
    /// Run a client program to completion; called on the client's own task stack.
    fn run_program(&self, path: &str, cmdline: &str) -> i32;
    /// Run a command line on the text console (graphics already closed); its exit status.
    fn console_run(&self, cmd: &str) -> i32;
    fn console_print(&self, s: &str);
    fn console_wait_key(&self);
    /// Write a log record (the kernel maps it to its `klog` facility for the GUI); the default drops it.
    fn log(&self, _level: Level, _msg: core::fmt::Arguments) {}
    /// Push buffered log records out (to the log file) after a console command or the end of a session.
    fn log_flush(&self) {}
    /// The thread about to be resumed may be preempted (`true`), or has given the processor back (`false`).
    fn slice(&self, _on: bool) {}
}

/// Severity of a log record from the window system.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level { Debug, Info, Warn, Err }

#[doc(hidden)]
pub fn log(level: Level, msg: core::fmt::Arguments) { if let Some(e) = env() { e.log(level, msg); } }
fn log_flush() { if let Some(e) = env() { e.log_flush(); } }

static ENV: Global<Option<&'static dyn Env>> = Global::new(None);
static WM: Global<Option<Wm>> = Global::new(None);
/// True while the desktop owns the screen (not while a console command runs): `exec` then leaves the screen alone.
static SCREEN_OWNED: AtomicBool = AtomicBool::new(false);

/// Install the platform (boot, or a test).
pub fn install_env(e: &'static dyn Env) { ENV.with(|s| *s = Some(e)); }
pub fn env() -> Option<&'static dyn Env> { ENV.with(|s| *s) }
pub fn screen_owned() -> bool { SCREEN_OWNED.load(Ordering::Relaxed) }

/// Run `f` on the window manager with its clock set.
pub fn with_wm<R>(f: impl FnOnce(&mut Wm) -> R) -> R {
    let now = env().map_or(0, |e| e.ms());
    WM.with(|w| { let w = w.get_or_insert_with(Wm::new); w.now = now; f(w) })
}

// ---------------------------------------------------------------- tasks
struct Task { th: JoinHandle, path: String, shell: bool, start_ms: u32, pid: u32 }
/// Process ids: 1, 2, 3... in start order, never reused (0 is the kernel).
static NEXT_PID: Global<u32> = Global::new(1);
static TASKS: Global<[Option<Task>; MAXTASK]> = Global::new([const { None }; MAXTASK]);

fn clip(s: &str, max: usize) -> String { s.chars().take(max).collect() }
fn cur_owner() -> i32 { thread::current_tag().unwrap_or(-1) }
/// Stack of a client task: programs are `StartImage`d on it.
const TASK_STACK: usize = 2 * 1024 * 1024;

fn task_new(path: &str, cmd: &str, shell: bool) -> bool {
    let Some(slot) = TASKS.with(|t| t.iter().position(|s| s.is_none())) else {
        wm_log!(Warn, "cannot start {}: no free client task", path); return false;
    };
    let (p, c) = (clip(path, 79), clip(cmd, 95));
    let (rp, rc) = (p.clone(), c.clone());
    let body = move || { if let Some(e) = env() { e.run_program(&rp, &rc); } };
    let Some(th) = thread::spawn_parked(&p, slot as i32, TASK_STACK, Box::new(body)) else {
        wm_log!(Warn, "cannot start {}: out of memory", path); return false;
    };
    nova_kbase::acct::reset(slot as i32);
    let start_ms = env().map_or(0, |e| e.ms());
    TASKS.with(|t| t[slot] = Some(Task { th, path: p, shell, start_ms, pid: NEXT_PID.with(|n| { let p = *n; *n += 1; p }) }));
    wm_log!(Debug, "client task {} started: {} ({})", slot, path, if shell { "desktop shell" } else { "client" });
    true
}
fn task_reap(i: usize) {
    let t = TASKS.with(|t| t[i].take());
    if let Some(t) = &t { wm_log!(Debug, "client task {} exited: {}", i, t.path); }
    drop(t);
    with_wm(|w| w.free_owned(i as i32));
}
/// Run a client until it waits, or until its time slice is over.
fn resume(h: &JoinHandle) {
    if let Some(e) = env() { e.slice(true); }
    thread::resume(h);                                     // no `with` is open here
    if let Some(e) = env() { e.slice(false); }
}
/// The slot of the running client task (-1 outside one).
pub fn current_task() -> i32 { cur_owner() }
/// End another client task. It is abandoned where it waits (its stack is leaked, like a straggler's at session end).
pub fn kill_task(slot: i32) -> bool {
    if slot < 0 || slot as usize >= MAXTASK || slot == cur_owner() { return false; }
    let Some(t) = TASKS.with(|t| t[slot as usize].take()) else { return false };
    wm_log!(Info, "client task {} killed: {}", slot, t.path);
    t.th.abandon();
    with_wm(|w| w.free_owned(slot));
    true
}
/// End the running client task from inside it (it crashed). Returns only when no client task is running.
pub fn abort_current_task() {
    let slot = cur_owner();
    if slot < 0 { return; }
    let Some(t) = TASKS.with(|t| t[slot as usize].take()) else { return };
    wm_log!(Warn, "client task {} aborted: {}", slot, t.path);
    drop(t);
    with_wm(|w| w.free_owned(slot));
    thread::abort();
}
/// Milliseconds the clients ran in the current session iteration (what is left of the iteration is the kernel's own time).
static TASK_MS: Global<u64> = Global::new(0);
/// Let every client run until it waits again, in slot order (the order the goldens depend on); finished clients are cleaned
/// up (their windows vanish).
fn run_tasks() {
    let mut reaped = false;
    for i in 0..MAXTASK {
        let Some(h) = TASKS.with(|t| t[i].as_ref().map(|k| k.th.clone())) else { continue };
        let t0 = env().map_or(0, |e| e.ms());
        resume(&h);
        let dt = env().map_or(0, |e| e.ms().wrapping_sub(t0)) as u64;
        nova_kbase::acct::add_cpu(i as i32, dt);
        TASK_MS.with(|t| *t += dt);
        if h.finished() { task_reap(i); reaped = true; }
    }
    if reaped {                                            // focus moved: tell the others now
        for i in 0..MAXTASK { if let Some(h) = TASKS.with(|t| t[i].as_ref().map(|k| k.th.clone())) { resume(&h); } }
    }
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
        if thread::current_tag().is_none() { e.sleep(10); return Ok(None); }
        thread::yield_to_parent();
        if timeout_ms == 0 { return Ok(with_wm(|w| w.pop_for(owner))); }
    }
}

pub fn api_launch(path: &str, cmd: &str, flags: u32) -> i32 {
    if !with_wm(|w| w.session) { return -E_NODEV; }
    if flags & LAUNCH_SINGLE != 0 {
        let hit = TASKS.with(|t| t.iter().position(|k| matches!(k, Some(k) if !k.shell && k.path.eq_ignore_ascii_case(path))));
        if let Some(i) = hit { with_wm(|w| w.show_owned(i as i32)); return 0; }
    }
    wm_log!(Debug, "launch {}", path);
    if task_new(path, cmd, false) { 0 } else { -E_NOMEM }
}

/// Leave graphics, run a command on the text console, wait for a key (except for a nested prompt), come back. A leading
/// '!' marks a full-screen graphical program: on a clean exit the desktop returns without "Press any key".
pub fn api_run_console(cmd: &str) -> i32 {
    let Some(e) = env() else { return -E_NODEV };
    let cmd = cmd.trim_start_matches(' ');
    let (quiet, cmd) = match cmd.strip_prefix('!') { Some(r) => (true, r), None => (false, cmd) };
    if cmd.is_empty() { return 0; }
    wm_log!(Info, "console command from the desktop: {}", cmd);
    SCREEN_OWNED.store(false, Ordering::Relaxed);
    e.gfx_close();
    let status = e.console_run(cmd);
    wm_log!(Debug, "console command finished, status {}", status);
    log_flush();
    let nested = cmd.len() >= 5 && cmd.as_bytes()[..5].eq_ignore_ascii_case(b"comma");
    if !nested && !(quiet && status == 0) { e.console_print("\nPress any key to return to the desktop..."); e.console_wait_key(); }
    let ok = e.gfx_open();
    SCREEN_OWNED.store(ok, Ordering::Relaxed);
    with_wm(|w| { w.after_console(); if !ok { w.shutting = true; } });
    status
}

/// Programs that draw on the whole screen themselves. They must get it to themselves: run inside a Terminal window,
/// the desktop keeps composing and the two pictures flicker over each other.
fn full_screen(cmd: &str) -> bool { ["winmine", "realms", "doom", "diablo"].contains(&cmd) }

/// Run a Nova menu command like Program Manager does: `@name` starts /bin/name as a window (one instance, console fallback),
/// `@exit` ends the desktop, anything else runs on the text console (full-screen graphical programs with the `!` prefix).
fn nova_run(cmd: &str) {
    if cmd == "@exit" { with_wm(|w| w.shutting = true); return; }
    if let Some(name) = cmd.strip_prefix('@') {
        let path = alloc::format!("/bin/{}", name);
        if api_launch(&path, name, LAUNCH_SINGLE) < 0 { api_run_console(&path); }
        return;
    }
    if full_screen(cmd) { api_run_console(&alloc::format!("!{}", cmd)); }
    else {                                                  // a plain command: run it in a Terminal window
        if api_launch("/bin/terminal", &alloc::format!("terminal {}", cmd), 0) < 0 { api_run_console(cmd); }
    }
}

// ---------------------------------------------------------------- the session
fn iteration(e: &dyn Env) {
    let t0 = e.ms();
    TASK_MS.with(|t| *t = 0);
    let drawn = with_wm(|w| {
        if w.dirty { w.dirty = false; w.compose(); e.present(w.frame.data()); true } else { false }
    });
    let _ = drawn;
    if let Some((x, y, b)) = e.pointer() { with_wm(|w| w.on_pointer(x, y, b as i32)); }
    let notches = e.wheel();
    if notches != 0 { with_wm(|w| w.on_wheel(notches)); }
    while let Some((sc, c)) = e.key_poll() { with_wm(|w| w.on_key(sc, c)); }
    let busy = host_bridge(e);
    with_wm(|w| w.sync_focus());
    if let Some(cmd) = with_wm(|w| w.take_nova_command()) { nova_run(cmd); }
    run_tasks();
    let spent = e.ms().wrapping_sub(t0) as u64;
    nova_kbase::acct::add_cpu(-1, spent.saturating_sub(TASK_MS.with(|t| *t)));          // the desktop's own work, not the sleep
    if !busy && !with_wm(|w| w.dirty) { e.sleep(10); }
}

// ---------------------------------------------------------------- the host clipboard bridge
static BRIDGE: Global<crate::bridge::Bridge> = Global::new(crate::bridge::Bridge::new());
static BRIDGE_ON: AtomicBool = AtomicBool::new(false);
/// Bumped whenever a client (not the host) sets the clipboard.
static CLIP_GEN: AtomicU32 = AtomicU32::new(0);
static CLIP_SEEN: AtomicU32 = AtomicU32::new(0);

/// Serve the host line once per iteration: apply clipboards the host sent, answer its requests, announce local changes.
/// True when there was traffic (the loop then does not sleep, so a transfer is not slowed to one chunk per tick).
fn host_bridge(e: &dyn Env) -> bool {
    if !BRIDGE_ON.load(Ordering::Relaxed) { return false; }
    let mut buf = [0u8; 256];
    let n = e.host_read(&mut buf);
    let gen = CLIP_GEN.load(Ordering::Relaxed);
    let changed = gen != CLIP_SEEN.swap(gen, Ordering::Relaxed);
    if n == 0 && !changed { return false; }
    let events = BRIDGE.with(|b| {
        if changed { b.announce(CLIP.with(|c| c.len())); }
        CLIP.with(|c| b.feed(&buf[..n], c))
    });
    for ev in events {
        let crate::bridge::Event::SetClip(data) = ev;
        CLIP.with(|c| { c.clear(); c.extend_from_slice(&data); });
        wm_log!(Info, "clipboard set from the host: {} bytes", data.len());
    }
    let tx = BRIDGE.with(|b| core::mem::take(&mut b.tx));
    if !tx.is_empty() { e.host_write(&tx); }
    true
}

/// Run a desktop session: start `shell_prog` (Program Manager) as the first client, serve until it exits, ask the rest to
/// close (2 s grace). Graphics must already be open. 0, or -1 when the first client could not be started.
pub fn session(shell_prog: &str, cmdline: &str) -> i32 {
    let Some(e) = env() else { return -1 };
    let t_start = e.ms();
    let (dw, dh) = e.desktop_size();
    with_wm(|w| { w.set_desktop(dw, dh); w.reset(); w.session = true; });
    SCREEN_OWNED.store(true, Ordering::Relaxed);
    wm_log!(Info, "desktop session started (shell program {})", shell_prog);
    if e.host_attach() { BRIDGE.with(|b| *b = crate::bridge::Bridge::new()); BRIDGE_ON.store(true, Ordering::Relaxed); wm_log!(Info, "host clipboard bridge on (serial port)"); }
    let shell_less = shell_prog.is_empty();                // the desktop is the window manager itself (taskbar + Nova menu)
    if !shell_less && !task_new(shell_prog, cmdline, true) {
        with_wm(|w| w.session = false); SCREEN_OWNED.store(false, Ordering::Relaxed);
        wm_log!(Err, "desktop session failed: cannot start {}", shell_prog);
        return -1;
    }
    run_tasks();                                       // let Program Manager build its desktop before the first frame
    while (shell_less || shell_alive()) && !with_wm(|w| w.shutting) { iteration(e); }
    with_wm(|w| w.request_close_all());                // the desktop is going away
    let t0 = e.ms();
    while tasks_alive() > 0 && (e.ms().wrapping_sub(t0) as i32) < 2000 { iteration(e); }
    with_wm(|w| w.free_all());
    // stragglers are abandoned, not killed: their stacks are leaked on purpose (the firmware may still refer to them)
    for t in TASKS.with(|t| t.iter_mut().filter_map(|s| s.take()).collect::<Vec<_>>()) { t.th.abandon(); }
    with_wm(|w| w.session = false);
    SCREEN_OWNED.store(false, Ordering::Relaxed);
    if BRIDGE_ON.swap(false, Ordering::Relaxed) { e.host_detach(); }
    wm_log!(Info, "desktop session ended after {} ms", e.ms().wrapping_sub(t_start));
    log_flush();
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
unsafe extern "efiapi" fn t_screen(w: *mut i32, h: *mut i32) { let (gw, gh) = with_wm(|m| (m.gw, m.work_h())); if !w.is_null() { *w = gw; } if !h.is_null() { *h = gh; } }
unsafe extern "efiapi" fn t_launch(path: *const u8, cmd: *const u8, flags: u32) -> i32 { api_launch(cstr(path), cstr(cmd), flags) }
unsafe extern "efiapi" fn t_console(cmd: *const u8) -> i32 { api_run_console(cstr(cmd)) }
unsafe extern "efiapi" fn t_ms() -> u32 { env().map_or(0, |e| e.ms()) }

fn base_name(path: &str) -> &str { path.rsplit('/').next().unwrap_or(path).trim_end_matches(".efi") }
fn put_name(dst: &mut [u8; 40], s: &str) { dst.fill(0); for (d, b) in dst.iter_mut().take(39).zip(s.bytes()) { *d = b; } }

/// Row `index` of the process list: 0 is the kernel, 1 the desktop when it is a program of its own (otherwise row 0 stands
/// for both), then the live client tasks in slot order.
pub fn api_proc_info(index: i32) -> Option<GuiProc> {
    use nova_kbase::acct;
    let c2p = |p: &mut GuiProc, c: acct::Counters| {
        p.cpu_ms = c.cpu_ms as u32; p.disk_read = c.disk_read; p.disk_write = c.disk_write; p.net_rx = c.net_rx; p.net_tx = c.net_tx;
    };
    let mut p = GuiProc::EMPTY;
    if index < 0 { return None; }
    let split = env().and_then(|e| e.split_usage());
    if let Some((kernel_ms, mem_kb)) = split {
        // what the session loop used outside the client tasks, divided between the kernel calls and the rest
        let own = acct::counters(None);
        if index == 0 {
            p.flags = PROC_KERNEL; put_name(&mut p.name, "kernel");
            c2p(&mut p, own);
            p.cpu_ms = kernel_ms as u32;
            return Some(p);
        }
        if index == 1 {
            p.id = 1; put_name(&mut p.name, "desktop"); p.mem_kb = mem_kb;
            p.windows = with_wm(|w| w.count_owned(-1)) as u32;
            p.cpu_ms = own.cpu_ms.saturating_sub(kernel_ms) as u32;
            return Some(p);
        }
    }
    if index == 0 {
        p.flags = PROC_KERNEL; put_name(&mut p.name, "nova (kernel, desktop)");
        p.windows = with_wm(|w| w.count_owned(-1)) as u32;
        c2p(&mut p, acct::counters(None));
        return Some(p);
    }
    let (slot, path, start, shell, pid) = TASKS.with(|t| t.iter().enumerate().filter_map(|(i, k)| k.as_ref().map(|k| (i, k.path.clone(), k.start_ms, k.shell, k.pid))).nth(index as usize - 1 - split.is_some() as usize))?;
    p.id = pid + split.is_some() as u32; put_name(&mut p.name, base_name(&path)); p.start_ms = start;
    if shell { p.flags |= 2; }
    let (n, px) = with_wm(|w| (w.count_owned(slot as i32), (w.gw * w.gh) as usize));
    p.windows = n as u32;
    p.mem_kb = ((TASK_STACK + n * px * 4) / 1024) as u32;
    c2p(&mut p, acct::counters(Some(slot as i32)));
    Some(p)
}
pub fn api_sys_info() -> GuiSys {
    let t = nova_kbase::acct::total();
    let (heap, peak) = env().map_or((0, 0), |e| e.heap_kb());
    GuiSys { uptime_ms: env().map_or(0, |e| e.ms()), tasks: tasks_alive() as u32, windows: with_wm(|w| w.window_count()) as u32,
             heap_kb: heap, heap_peak_kb: peak, net_present: env().is_some_and(|e| e.net_present()) as u32, disk_read: t.disk_read, disk_write: t.disk_write, disk_ops: t.disk_ops, net_rx: t.net_rx, net_tx: t.net_tx }
}
unsafe extern "efiapi" fn t_proc(index: i32, p: *mut GuiProc) -> i32 {
    if p.is_null() { return -E_INVAL; }
    match api_proc_info(index) { Some(r) => { *p = r; 1 } None => 0 }
}
unsafe extern "efiapi" fn t_sys(s: *mut GuiSys) { if !s.is_null() { *s = api_sys_info(); } }

/// The system clipboard: text shared by every client.
static CLIP: Global<Vec<u8>> = Global::new(Vec::new());
pub fn api_clip_set(data: &[u8]) -> i32 {
    if data.len() > nova_sys::gui::CLIP_MAX { return -E_INVAL; }
    CLIP.with(|c| { c.clear(); c.extend_from_slice(data); });
    CLIP_GEN.fetch_add(1, Ordering::Relaxed);
    wm_log!(Debug, "clipboard set: {} bytes", data.len());
    0
}
/// Copy up to `out.len()` bytes; the full length.
pub fn api_clip_get(out: &mut [u8]) -> usize {
    CLIP.with(|c| { let n = c.len().min(out.len()); out[..n].copy_from_slice(&c[..n]); c.len() })
}
unsafe extern "efiapi" fn t_clip_set(data: *const u8, len: u32) -> i32 {
    if data.is_null() && len > 0 { return -E_INVAL; }
    api_clip_set(if len == 0 { &[] } else { core::slice::from_raw_parts(data, len as usize) })
}
unsafe extern "efiapi" fn t_clip_get(buf: *mut u8, cap: u32) -> i32 {
    if buf.is_null() || cap == 0 { return api_clip_get(&mut []) as i32; }
    api_clip_get(core::slice::from_raw_parts_mut(buf, cap as usize)) as i32
}

static TABLE: Gui = Gui {
    version: GUI_VERSION, size: core::mem::size_of::<Gui>() as u32,
    create_window: t_create, destroy_window: t_destroy, get_surface: t_surface, present: t_present, wait_event: t_wait, poll_event: t_poll,
    set_title: t_title, set_icon: t_icon, move_window: t_move, resize_window: t_resize, raise_window: t_raise, focus_window: t_raise,
    set_state: t_state, get_info: t_info, set_fullscreen: t_fullscreen, screen_size: t_screen, launch: t_launch, run_console: t_console, ms: t_ms, proc_info: t_proc, sys_info: t_sys, clip_set: t_clip_set, clip_get: t_clip_get,
};

/// The `NovaGui` table for `Services.gui`.
pub fn table() -> *mut c_void { &TABLE as *const Gui as *mut c_void }
pub fn table_ref() -> &'static Gui { &TABLE }

/// Test support: forget tasks and windows between scenarios.
#[doc(hidden)]
pub fn reset_for_test() {
    for t in TASKS.with(|t| t.iter_mut().filter_map(|s| s.take()).collect::<Vec<_>>()) { t.th.abandon(); }
    WM.with(|w| *w = None);
    SCREEN_OWNED.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod menu_tests {
    #[test]
    fn every_game_in_the_menu_that_takes_the_screen_gets_it() {
        for game in ["realms", "doom", "diablo"] {
            assert!(crate::wm::NOVA_ITEMS.iter().any(|m| m.1 == game), "{} is in the menu", game);
            assert!(super::full_screen(game), "{} gets the whole screen", game);
        }
    }
}
