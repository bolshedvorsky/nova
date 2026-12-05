//! Safe wrappers around the Nova services protocol (`nova/services.h`): context, shell cwd/environment, running commands and
//! programs with captured output, disk rescan, pointer state and the kernel log. Every function answers `None` / an error
//! code (-ENOSYS = -38) when the kernel (or its version) lacks the call, instead of crashing. The `unsafe` is in here only:
//! strings are NUL-terminated copies, buffers are sized by the callee's `max` arguments.
use crate::services;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::offset_of;
use nova_sys::{LogEntry, Services};

pub const ENOSYS: i32 = -38;

fn cstr(s: &str) -> Vec<u8> { let mut v = Vec::from(s.as_bytes()); v.push(0); v }
fn text(b: &[u8]) -> String { let n = b.iter().position(|&c| c == 0).unwrap_or(b.len()); String::from_utf8_lossy(&b[..n]).into_owned() }
/// Is the call at `offset` inside the kernel's struct (functions are only ever appended)?
/// Tell the kernel this program moved `bytes` of data (kind: 0 disk read, 1 disk write, 2 network received, 3 network sent)
/// so the Activity Monitor can show it per task. Silent on kernels without version 5.
pub fn acct(kind: u32, bytes: u64) {
    if bytes == 0 { return; }
    if let Some(s) = services() { if has(s, offset_of!(Services, acct)) { unsafe { (s.acct)(kind, bytes) } } }
}

/// A safe point for a program that waits in a loop without printing: Ctrl-C ends it here, and in the desktop the other
/// tasks get a turn. Call only with nothing held that ending the program would leave behind.
pub fn checkpoint() {
    if let Some(s) = services() { if has(s, offset_of!(Services, acct)) { unsafe { (s.acct)(2, 0) } } }
}

fn has(s: &Services, offset: usize) -> bool { offset < s.size as usize }

/// Split an environment block into (name, value) pairs.
pub fn parse_env(block: &[u8]) -> Vec<(String, String)> {
    block.split(|&c| c == 0).take_while(|e| !e.is_empty()).map(|e| {
        let s = String::from_utf8_lossy(e).into_owned();
        match s.split_once('=') { Some((k, v)) => (k.into(), v.into()), None => (s, String::new()) }
    }).collect()
}

pub fn version() -> u32 { services().map(|s| s.version).unwrap_or(0) }

/// The context this program was started with: (cwd, environment pairs).
pub fn context() -> Option<(String, Vec<(String, String)>)> {
    let s = services()?;
    let mut cwd = [0u8; 256]; let mut env = alloc::vec![0u8; 8192];
    unsafe { (s.get_context)(cwd.as_mut_ptr(), cwd.len() as u64, env.as_mut_ptr(), env.len() as u64); }
    Some((text(&cwd), parse_env(&env)))
}

pub struct Output { pub status: i32, pub out: Vec<u8> }

/// Run a shell command line synchronously; `capture` collects its console output. Status 0..255 (127 = not found).
pub fn run_command(line: &str, cwd: Option<&str>, env: Option<&[u8]>, input: Option<&[u8]>, capture: bool) -> Option<Output> {
    let s = services()?;
    let (l, c) = (cstr(line), cwd.map(cstr));
    let mut out = alloc::vec![0u8; if capture { 65536 } else { 1 }]; let mut outlen: u64 = 0;
    let cp = c.as_ref().map(|v| v.as_ptr()).unwrap_or(core::ptr::null());
    let ep = env.map(|e| e.as_ptr()).unwrap_or(core::ptr::null());
    let (ip, il) = input.map(|i| (i.as_ptr(), i.len() as u64)).unwrap_or((core::ptr::null(), 0));
    let st = unsafe {
        (s.run_command)(l.as_ptr(), cp, ep, ip, il, if capture { out.as_mut_ptr() } else { core::ptr::null_mut() },
                        if capture { out.len() as u64 } else { 0 }, &mut outlen)
    };
    out.truncate(if capture { (outlen as usize).min(out.len()) } else { 0 });
    Some(Output { status: st, out })
}

/// Start a native program and wait: `Ok((exit status, output))` or `Err(-errno)` (-ENOENT = no such program).
pub fn spawn(path: &str, cmdline: &str, cwd: Option<&str>, env: Option<&[u8]>, capture: bool) -> Result<(u64, Vec<u8>), i32> {
    let s = services().ok_or(ENOSYS)?;
    let (p, l, c) = (cstr(path), cstr(cmdline), cwd.map(cstr));
    let mut out = alloc::vec![0u8; if capture { 65536 } else { 1 }]; let mut outlen: u64 = 0; let mut status: u64 = 0;
    let cp = c.as_ref().map(|v| v.as_ptr()).unwrap_or(core::ptr::null());
    let ep = env.map(|e| e.as_ptr()).unwrap_or(core::ptr::null());
    let r = unsafe {
        (s.spawn)(p.as_ptr(), l.as_ptr(), cp, ep, if capture { out.as_mut_ptr() } else { core::ptr::null_mut() },
                  if capture { out.len() as u64 } else { 0 }, &mut outlen, &mut status)
    };
    if r != 0 { return Err(r); }
    out.truncate(if capture { (outlen as usize).min(out.len()) } else { 0 });
    Ok((status, out))
}

pub fn shell_getcwd() -> Option<String> {
    let s = services()?; let mut b = [0u8; 256];
    if unsafe { (s.shell_getcwd)(b.as_mut_ptr(), b.len() as u64) } < 0 { return None; }
    Some(text(&b))
}
pub fn shell_chdir(path: &str) -> i32 { match services() { Some(s) => unsafe { (s.shell_chdir)(cstr(path).as_ptr()) }, None => ENOSYS } }
/// The value of a shell variable, None when unset.
pub fn shell_getenv(name: &str) -> Option<String> {
    let s = services()?; let mut b = [0u8; 512];
    let n = unsafe { (s.shell_getenv)(cstr(name).as_ptr(), b.as_mut_ptr(), b.len() as u64) };
    if n < 0 { None } else { Some(text(&b)) }
}
/// Set (or with `None` / "" remove) a shell variable.
pub fn shell_setenv(name: &str, value: Option<&str>) -> i32 {
    let Some(s) = services() else { return ENOSYS };
    let v = value.map(cstr);
    unsafe { (s.shell_setenv)(cstr(name).as_ptr(), v.as_ref().map(|v| v.as_ptr()).unwrap_or(core::ptr::null())) }
}
pub fn shell_environ() -> Vec<(String, String)> {
    let Some(s) = services() else { return Vec::new() };
    let mut b = alloc::vec![0u8; 8192];
    let n = unsafe { (s.shell_environ)(b.as_mut_ptr(), b.len() as u64) };
    if n < 0 { return Vec::new(); }
    parse_env(&b)
}

/// Tell the kernel files changed on the disk behind its back.
pub fn disk_rescan() { if let Some(s) = services() { unsafe { (s.disk_rescan)(); } } }

/// The kernel-driven tablet: (x, y, buttons) with x, y in 0..32767; None when there is none.
pub fn pointer() -> Option<(u32, u32, u32)> {
    let s = services()?;
    if !has(s, offset_of!(Services, pointer)) { return None; }
    let (mut x, mut y, mut b) = (0u32, 0u32, 0u32);
    if unsafe { (s.pointer)(&mut x, &mut y, &mut b) } == 1 { Some((x, y, b)) } else { None }
}

fn log_service() -> Option<&'static Services> { let s = services()?; if has(s, offset_of!(Services, log_clear)) { Some(s) } else { None } }
/// Add a message to the kernel log (facility "app" when unknown). Level 0 critical .. 5 verbose.
pub fn log_write(facility: &str, level: i32, msg: &str) -> i32 {
    match log_service() { Some(s) => unsafe { (s.log_write)(cstr(facility).as_ptr(), level, cstr(msg).as_ptr()) }, None => ENOSYS }
}
/// Up to `max` entries with seq >= `cursor`, and the cursor to continue with.
pub fn log_read(cursor: u64, max: usize) -> Option<(Vec<LogEntry>, u64)> {
    let s = log_service()?;
    let mut buf = alloc::vec![LogEntry { seq: 0, ms: 0, facility: 0, level: 0, len: 0, text: [0; nova_sys::LOG_TEXT] }; max];
    let mut next = cursor;
    let n = unsafe { (s.log_read)(cursor, buf.as_mut_ptr(), max as u32, &mut next) };
    if n < 0 { return None; }
    buf.truncate(n as usize);
    Some((buf, next))
}
pub fn log_facility(index: u32) -> Option<String> {
    let s = log_service()?;
    let p = unsafe { (s.log_facility)(index) };
    if p.is_null() { return None; }
    let mut v = Vec::new();
    // SAFETY: the kernel returns a NUL-terminated static string
    unsafe { let mut q = p; while *q != 0 { v.push(*q); q = q.add(1); } }
    Some(String::from_utf8_lossy(&v).into_owned())
}
/// Text of a log entry.
pub fn entry_text(e: &LogEntry) -> String { String::from_utf8_lossy(&e.text[..(e.len as usize).min(nova_sys::LOG_TEXT)]).into_owned() }
/// A facility's log threshold, or a negative errno (-EINVAL for an unknown facility, -ENOSYS without the log service).
pub fn log_get_level(facility: &str) -> i32 {
    match log_service() { Some(s) => unsafe { (s.log_get_level)(cstr(facility).as_ptr()) }, None => ENOSYS }
}

// ---------------------------------------------------------------- resident services (version 9)
/// Offer `table` (a static `#[repr(C)]` table of a resident image) under `name`: 0, -17 taken, -22 invalid, -38 old kernel.
pub fn service_register(name: &str, version: u32, table: *const core::ffi::c_void) -> i32 {
    let Some(s) = services() else { return ENOSYS };
    if !has(s, offset_of!(Services, service_register)) { return ENOSYS; }
    let n = cstr(name);
    unsafe { (s.service_register)(n.as_ptr(), version, table) }
}
/// The table registered under `name` and its version.
pub fn service_lookup(name: &str) -> Option<(*const core::ffi::c_void, u32)> {
    let s = services()?;
    if !has(s, offset_of!(Services, service_lookup)) { return None; }
    let n = cstr(name);
    let mut v = 0u32;
    let t = unsafe { (s.service_lookup)(n.as_ptr(), &mut v) };
    (!t.is_null()).then_some((t, v))
}
/// Have the kernel call `f` while it waits (background work of a resident image): 0, -28 full, -38 old kernel.
pub fn idle_add(f: nova_sys::IdleFn) -> i32 {
    let Some(s) = services() else { return ENOSYS };
    if !has(s, offset_of!(Services, idle_add)) { return ENOSYS; }
    unsafe { (s.idle_add)(f) }
}

/// Fill `buf` with random bytes from the kernel: Some(true) seeded by hardware, Some(false) by timing only, None without
/// the call (version 7).
pub fn entropy(buf: &mut [u8]) -> Option<bool> {
    let s = services()?;
    if !has(s, offset_of!(Services, entropy)) { return None; }
    let r = unsafe { (s.entropy)(buf.as_mut_ptr(), buf.len() as u64) };
    (r >= 0).then_some(r == 0)
}
