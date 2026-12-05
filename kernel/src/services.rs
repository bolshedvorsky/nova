//! The Nova services protocol (kernel side): what native programs can ask of the kernel. The interface is declared in
//! `libs/libc/include/nova/services.h` (shared with the C library) and published on a new handle with the same GUID
//! (`NOVA_SERVICES_GUID`), so C and Rust programs work unchanged against this kernel.
//!
//! The whole table is in this one file: the `#[repr(C)]` struct (version 8), its field list, and below it the
//! functions. To add a service function: append a field to `Services` (never reorder, bump `VERSION` if the C header
//! does), add its name to `FIELD_NAMES`, implement it in `imp`, put it in `build()`; the test `layout_matches_header`
//! parses the C header and fails until both agree. Functions that wait for phase 5 return `-ENOSYS` (38) and carry a
//! `TODO(phase5)` marker. Return convention (as in the C kernel): 0 / a count on success, `-errno` on failure.

pub const VERSION: u32 = 9;
pub const E_NOENT: i32 = 2;
pub const E_NOEXEC: i32 = 8;
pub const E_INVAL: i32 = 22;
pub const E_RANGE: i32 = 34;
pub const E_EXIST: i32 = 17;
pub const E_NOSPC: i32 = 28;

/// The table the kernel installs: `nova_sys::Services` (one definition for kernel and programs; its layout is checked
/// against services.h by nova-sys' own test and again here).
pub use nova_sys::Services;

/// The field names in order, as declared in services.h (checked against the header by the tests).
pub const FIELD_NAMES: [&str; 31] = [
    "version", "size", "get_context", "run_command", "shell_getcwd", "shell_chdir", "shell_getenv", "shell_setenv",
    "shell_environ", "disk_rescan", "spawn", "ms", "gui", "pointer", "log_write", "log_read", "log_get_level",
    "log_set_level", "log_facility", "log_clear", "acct",
    "read_stdin", "stdout_captured", "entropy",
    "cores", "job_start", "job_poll", "core_busy_us",
    "service_register", "service_lookup", "idle_add",
];

/// Where every field must sit (the C struct: two u32, then twenty-nine 8-byte slots).
pub fn expected_offset(index: usize) -> usize { if index == 0 { 0 } else if index == 1 { 4 } else { 8 + 8 * (index - 2) } }

/// Copy `s` plus NUL into a caller buffer of `max` bytes; `-ERANGE` when it was cut.
pub fn put_cstr(dst: &mut [u8], s: &str) -> i32 {
    if dst.is_empty() { return -E_RANGE; }
    let n = s.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&s.as_bytes()[..n]);
    dst[n] = 0;
    if n < s.len() { -E_RANGE } else { 0 }
}

/// Copy whole `NAME=value\0` strings of an environment block that fit, then the final NUL(s) (`get_context` semantics).
pub fn put_env(dst: &mut [u8], block: &[u8]) -> i32 {
    let (mut n, mut rc) = (0usize, 0);
    for item in block.split(|&c| c == 0).take_while(|i| !i.is_empty()) {
        if n + item.len() + 2 > dst.len() { rc = -E_RANGE; break; }
        dst[n..n + item.len()].copy_from_slice(item); n += item.len(); dst[n] = 0; n += 1;
    }
    if n < dst.len() { dst[n] = 0; n += 1; }
    if n < dst.len() { dst[n] = 0; }
    rc
}

/// Facility argument of the log functions: NULL, "" or "default" = the default; else a facility name.
pub fn log_target(name: &str) -> Option<crate::klog::Target> {
    use crate::klog::{Fac, Target};
    if name.is_empty() || name.eq_ignore_ascii_case("default") { Some(Target::Default) } else { Fac::from_name(name).map(Target::Fac) }
}

/// `log_write`'s facility: unknown or empty means "app".
pub fn log_write_facility(name: &str) -> crate::klog::Fac { crate::klog::Fac::from_name(name).unwrap_or(crate::klog::Fac::App) }

#[cfg(target_os = "uefi")]
pub use imp::*;

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use alloc::string::String;
    use alloc::vec::Vec;
    use crate::global::Global;
    use crate::klog::{self, Fac, Level};
    use crate::{console, disk, dos, exec, klog_debug, klog_err, klog_info, klog_warn, platform, tablet};
    use core::ffi::c_void;
    use core::ptr::{null, null_mut};
    use nova_sys::{Guid, Handle, Status, NOVA_SERVICES_GUID, SUCCESS};

    // ---- the context handed to a program that is about to start: a snapshot taken by `child_begin`
    struct Ctx { cwd: String, env: Vec<u8> }
    static CTX: Global<Ctx> = Global::new(Ctx { cwd: String::new(), env: Vec::new() });
    static TABLE: Global<Option<Services>> = Global::new(None);

    /// Snapshot of cwd + environment for the program that is about to start (called by `exec`).
    pub fn child_begin() { CTX.with(|c| { c.cwd = dos::cwd(); c.env = dos::environ_block(); }); }

    unsafe fn cstr<'a>(p: *const u8) -> &'a str {
        if p.is_null() { return ""; }
        let mut n = 0; while *p.add(n) != 0 { n += 1; }
        core::str::from_utf8(core::slice::from_raw_parts(p, n)).unwrap_or("")
    }
    unsafe fn buf<'a>(p: *mut u8, n: u64) -> &'a mut [u8] { if p.is_null() { &mut [] } else { core::slice::from_raw_parts_mut(p, n as usize) } }
    unsafe fn opt(p: *const u8) -> Option<&'static str> { if p.is_null() { None } else { Some(cstr(p)) } }

    unsafe extern "efiapi" fn get_context(cwd: *mut u8, cwdmax: u64, env: *mut u8, envmax: u64) -> i32 {
        let mut rc = 0;
        CTX.with(|c| {
            if !cwd.is_null() && cwdmax > 0 { rc = put_cstr(buf(cwd, cwdmax), &c.cwd); }
            if !env.is_null() && envmax > 0 { let r = put_env(buf(env, envmax), &c.env); if r != 0 { rc = r; } }
        });
        rc
    }

    /// Run `f` with the shell's cwd/env temporarily replaced (a program's own context), restoring them afterwards.
    fn in_context<R>(cwd: Option<&str>, env: Option<&str>, f: impl FnOnce() -> R) -> Result<R, i32> {
        crate::turn::begin();
        let r = crate::boot::with_fs(|fs| dos::with_context(fs, cwd, env.map(|e| e.as_bytes()), |_| f())).map_err(|_| -E_NOENT);
        crate::turn::end();
        r
    }

    /// Copy captured output into the caller's buffer.
    unsafe fn deliver(text: &[u8], out: *mut u8, outmax: u64, outlen: *mut u64) {
        let n = text.len().min(outmax as usize);
        if !out.is_null() { core::ptr::copy_nonoverlapping(text.as_ptr(), out, n); }
        if !outlen.is_null() { *outlen = n as u64; }
    }

    unsafe extern "efiapi" fn run_command(line: *const u8, cwd: *const u8, env: *const u8, input: *const u8, inlen: u64,
                                          out: *mut u8, outmax: u64, outlen: *mut u64) -> i32 {
        let line = cstr(line);
        if !outlen.is_null() { *outlen = 0; }
        if !crate::interrupt::in_killable_program() { console::interrupt_reset(); }   // a desktop Terminal: a new command
        klog_debug!(Fac::Posix, "run_command \"{}\"{}", line, if out.is_null() { "" } else { " (captured)" });
        crate::store::rescan();
        let capture = !out.is_null();
        // stdin text (like the right side of a pipe); the DOS layer captures the output itself
        let stdin: Option<&[u8]> = if input.is_null() { None } else { Some(core::slice::from_raw_parts(input, inlen as usize)) };
        let r = in_context(opt(cwd), opt(env).map(|_| cstr(env)), || crate::boot::run_command_ex(line, stdin, capture));
        match r {
            Err(_) => { klog_warn!(Fac::Posix, "run_command: cannot enter directory \"{}\"", cstr(cwd)); 127 }
            Ok((status, text)) => { if capture { deliver(&text, out, outmax, outlen); } crate::store::rescan();
                klog_debug!(Fac::Posix, "run_command \"{}\" -> status {}, {} bytes of output", line, status & 0xFF, text.len()); status & 0xFF }
        }
    }

    unsafe extern "efiapi" fn shell_getcwd(b: *mut u8, max: u64) -> i32 { put_cstr(buf(b, max), &dos::cwd()) }
    unsafe extern "efiapi" fn shell_chdir(path: *const u8) -> i32 {
        let found = crate::boot::with_fs(|fs| crate::dos::vol::lookup(fs, cstr(path))).filter(|d| d.is_dir);
        let ok = found.map(|d| dos::set_cwd(&d.abs)).is_some();
        klog_debug!(Fac::Posix, "chdir \"{}\" {}", cstr(path), if ok { "ok" } else { "failed" });
        if ok { 0 } else { -E_NOENT }
    }
    unsafe extern "efiapi" fn shell_getenv(name: *const u8, value: *mut u8, max: u64) -> i32 {
        match dos::getenv(cstr(name)) { None => -1, Some(v) => { put_cstr(buf(value, max), &v); v.len() as i32 } }
    }
    unsafe extern "efiapi" fn shell_setenv(name: *const u8, value: *const u8) -> i32 { dos::setenv(cstr(name), cstr(value)); 0 }
    unsafe extern "efiapi" fn shell_environ(block: *mut u8, max: u64) -> i32 {
        let b = dos::environ_block();
        if b.len() as u64 > max { return -1; }
        buf(block, max)[..b.len()].copy_from_slice(&b);
        b.len() as i32
    }
    unsafe extern "efiapi" fn disk_rescan() { klog_debug!(Fac::Posix, "disk_rescan requested by a program"); crate::store::rescan(); }
    unsafe extern "efiapi" fn ms() -> u64 { platform::ms64() }

    unsafe extern "efiapi" fn spawn(path: *const u8, cmdline: *const u8, cwd: *const u8, env: *const u8,
                                    out: *mut u8, outmax: u64, outlen: *mut u64, status: *mut u64) -> i32 {
        let (path, cmdline) = (cstr(path), cstr(cmdline));
        if !outlen.is_null() { *outlen = 0; }
        crate::store::rescan();
        let Some(abs) = exec::find_program(path, &dos::cwd(), "", &mut |p| disk::is_file(p)) else {
            klog_warn!(Fac::Exec, "spawn \"{}\": no such program", path); return -E_NOENT;
        };
        klog_info!(Fac::Exec, "spawn {} ({})", abs, cmdline);
        let capture = !out.is_null();
        let r = in_context(opt(cwd), opt(env).map(|_| cstr(env)), || {
            if capture { console::capture_begin(); }
            let r = exec::run_file(&abs, cmdline);
            (r, if capture { console::capture_end() } else { Vec::new() })
        });
        let Ok((r, text)) = r else { return -E_NOENT };
        if capture { deliver(&text, out, outmax, outlen); }
        match r {
            Ok(st) => { if !status.is_null() { *status = st; } klog_info!(Fac::Exec, "spawn {} finished, status {}", abs, st); 0 }
            Err(why) => { klog_err!(Fac::Exec, "spawn {}: {}", abs, why); -E_NOEXEC }
        }
    }

    /// Start a desktop client program (the GUI service calls this on the client's own task stack, like the C
    /// `gui_run_program`): look it up, run it with the shell context snapshot, no capture. The exit status, or -errno.
    pub fn run_client(path: &str, cmdline: &str) -> i32 {
        crate::store::rescan();
        let Some(abs) = exec::find_program(path, &dos::cwd(), "", &mut |p| disk::is_file(p)) else {
            klog_warn!(Fac::Exec, "desktop client \"{}\": no such program", path); return -E_NOENT;
        };
        klog_info!(Fac::Exec, "desktop client {} ({})", abs, cmdline);
        crate::interrupt::protect_next();
        match exec::run_file(&abs, cmdline) {
            Ok(st) => { klog_info!(Fac::Exec, "desktop client {} finished, status {}", abs, st); st as i32 }
            Err(why) => { klog_err!(Fac::Exec, "desktop client {}: {}", abs, why); -E_NOEXEC }
        }
    }

    unsafe extern "efiapi" fn pointer(x: *mut u32, y: *mut u32, b: *mut u32) -> i32 {
        crate::tablet::start();
        match tablet::latest() { Some((px, py, pb)) => { *x = px; *y = py; *b = pb; 1 } None => 0 }
    }

    // ---- the kernel log
    unsafe extern "efiapi" fn log_write(facility: *const u8, level: i32, msg: *const u8) -> i32 {
        let (Some(l), false) = (u8::try_from(level).ok().and_then(Level::from_u8), msg.is_null()) else { return -E_INVAL };
        let f = log_write_facility(cstr(facility));
        let k = klog::global();
        if k.on(f, l) { k.write(f, l, cstr(msg)); }
        0
    }
    unsafe extern "efiapi" fn log_read(cursor: u64, b: *mut nova_sys::LogEntry, max: u32, next: *mut u64) -> i32 {
        if b.is_null() { return 0; }
        let (n, nx) = klog::global().read(cursor, core::slice::from_raw_parts_mut(b as *mut crate::klog::Entry, max as usize));
        if !next.is_null() { *next = nx; }
        n as i32
    }
    unsafe extern "efiapi" fn log_get_level(facility: *const u8) -> i32 {
        match log_target(cstr(facility)) { Some(t) => klog::global().level(t) as i32, None => -E_INVAL }
    }
    unsafe extern "efiapi" fn log_set_level(facility: *const u8, level: i32) -> i32 {
        let Some(l) = u8::try_from(level).ok().and_then(Level::from_u8) else { return -E_INVAL };
        let name = cstr(facility);
        if !facility.is_null() && name.eq_ignore_ascii_case("all") { klog::global().set_all(l); return 0; }
        match log_target(name) { Some(t) if klog::global().set_level(t, Some(l)) => 0, _ => -E_INVAL }
    }
    unsafe extern "efiapi" fn log_facility(i: u32) -> *const u8 {
        // names are static NUL-terminated strings (klog::FAC_CSTRS)
        klog::FAC_CSTRS.get(i as usize).map_or(null(), |s| s.as_ptr())
    }
    unsafe extern "efiapi" fn log_clear() { klog::global().clear(); }
    unsafe extern "efiapi" fn acct(kind: u32, bytes: u64) {
        if let Some(k) = nova_kbase::acct::Kind::from_u32(kind) { nova_kbase::acct::add(k, bytes); }
        // no bytes: a program waiting inside a service asks for its turn to be taken (desktop) and for Ctrl-C
        if bytes == 0 { crate::turn::pass_if_due(); }
        console::stop_if_interrupted();
    }

    // ---- standard streams of the running program
    static STDIN: Global<Option<Vec<u8>>> = Global::new(None);

    /// Give the next program this stdin; returns the previous one, to be restored when the program has ended.
    pub fn swap_stdin(new: Option<Vec<u8>>) -> Option<Vec<u8>> { STDIN.with(|s| core::mem::replace(s, new)) }

    unsafe extern "efiapi" fn read_stdin(offset: u64, out: *mut u8, max: u64) -> i64 {
        STDIN.with(|s| match s {
            None => -1,
            Some(d) => {
                let from = (offset as usize).min(d.len());
                let n = (d.len() - from).min(max as usize);
                if !out.is_null() { core::ptr::copy_nonoverlapping(d[from..].as_ptr(), out, n); }
                n as i64
            }
        })
    }
    /// The context the running program was given (swapped out while another desktop task runs).
    pub fn take_context() -> (String, Vec<u8>) { CTX.with(|c| (c.cwd.clone(), c.env.clone())) }
    pub fn put_context(c: (String, Vec<u8>)) { CTX.with(|x| { x.cwd = c.0; x.env = c.1; }); }

    unsafe extern "efiapi" fn stdout_captured() -> i32 { console::capturing() as i32 }

    unsafe extern "efiapi" fn entropy(out: *mut u8, len: u64) -> i32 {
        if out.is_null() || len > 1 << 20 { return -E_INVAL; }
        if crate::entropy::fill(core::slice::from_raw_parts_mut(out, len as usize)) { 0 } else { 1 }
    }

    // ---- the other cores
    unsafe extern "efiapi" fn cores() -> u32 { crate::smp::cores() }
    unsafe extern "efiapi" fn job_start(f: nova_sys::JobFn, arg: *mut u8, parts: u32) -> i32 { crate::smp::start(Some(f), arg, parts) }
    unsafe extern "efiapi" fn job_poll() -> i32 { console::stop_if_interrupted(); crate::smp::poll() }
    unsafe extern "efiapi" fn core_busy_us(core: u32) -> u64 { crate::smp::busy_us(core) }

    // ---- resident services (version 9)
    unsafe fn cname<'a>(p: *const u8) -> Option<&'a str> {
        if p.is_null() { return None; }
        let mut n = 0; while n < 64 && *p.add(n) != 0 { n += 1; }
        core::str::from_utf8(core::slice::from_raw_parts(p, n)).ok()
    }
    unsafe extern "efiapi" fn service_register(name: *const u8, version: u32, table: *const c_void) -> i32 {
        let Some(n) = cname(name).filter(|n| !n.is_empty()) else { return -E_INVAL };
        if table.is_null() { return -E_INVAL; }
        if crate::registry::register(n, version, table as usize) { klog_info!(Fac::Posix, "service \"{}\" version {} registered", n, version); 0 } else { -E_EXIST }
    }
    unsafe extern "efiapi" fn service_lookup(name: *const u8, version: *mut u32) -> *const c_void {
        let Some(s) = cname(name).and_then(crate::registry::lookup) else { return core::ptr::null() };
        if !version.is_null() { *version = s.version; }
        s.table as *const c_void
    }
    unsafe extern "efiapi" fn idle_add(f: nova_sys::IdleFn) -> i32 {
        if crate::idle::add(f as usize) { 0 } else { -E_NOSPC }
    }

    fn build() -> Services {
        Services {
            version: VERSION, size: core::mem::size_of::<Services>() as u32,
            get_context, run_command, shell_getcwd, shell_chdir, shell_getenv, shell_setenv, shell_environ, disk_rescan, spawn, ms,
            gui: null_mut(), pointer,               // set while the desktop runs (`set_gui`)
            log_write, log_read, log_get_level, log_set_level, log_facility, log_clear, acct, read_stdin, stdout_captured, entropy,
            cores, job_start, job_poll, core_busy_us, service_register, service_lookup, idle_add,
        }
    }

    /// The desktop publishes its window service here (null when it ends).
    pub fn set_gui(gui: *mut nova_sys::gui::Gui) { TABLE.with(|t| if let Some(s) = t.as_mut() { s.gui = gui; }); }

    /// Publish the protocol on a new handle (boot step). False when the firmware refused.
    pub fn install() -> bool {
        child_begin();
        let p: *mut Services = TABLE.with(|t| { *t = Some(build()); t.as_mut().unwrap() as *mut Services });
        let mut h: Handle = null_mut();
        // InstallProtocolInterface(&handle, guid, EFI_NATIVE_INTERFACE = 0, interface)
        type InstallFn = unsafe extern "efiapi" fn(*mut Handle, *const Guid, u32, *mut c_void) -> Status;
        // SAFETY: slot 13 of BootServices; the table lives in a static for the rest of the boot.
        let ok = unsafe { let f: InstallFn = core::mem::transmute(nova_rt::boot_services().install_protocol_interface); f(&mut h, &NOVA_SERVICES_GUID, 0, p as *mut c_void) } == SUCCESS;
        if ok { klog_info!(Fac::Posix, "services protocol published (version {}, {} bytes)", VERSION, core::mem::size_of::<Services>()); }
        else { klog_err!(Fac::Posix, "could not publish the services protocol: programs will run without kernel services"); }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::{String, ToString};
    use alloc::vec::Vec;
    use core::mem::offset_of;

    const HEADER: &str = include_str!("../../libs/libc/include/nova/services.h");

    /// Field names of `struct NovaServices` in the C header, in order.
    fn header_fields() -> Vec<String> {
        let start = HEADER.find("typedef struct NovaServices {").expect("struct in header");
        let body = &HEADER[start + "typedef struct NovaServices {".len()..];
        let body = &body[..body.find("} NovaServices;").expect("end of struct")];
        let mut text = String::new();                                  // strip /* ... */ comments
        let mut rest = body;
        while let Some(i) = rest.find("/*") {
            text.push_str(&rest[..i]);
            rest = &rest[i + 2 + rest[i + 2..].find("*/").expect("comment end") + 2..];
        }
        text.push_str(rest);
        text.split(';').map(|s| s.trim()).filter(|s| !s.is_empty()).map(|stmt| {
            if let Some(i) = stmt.find("(*") { stmt[i + 2..stmt[i..].find(')').unwrap() + i].trim().to_string() }
            else { stmt.rsplit(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap().to_string() }
        }).collect()
    }

    #[test]
    fn layout_matches_header() {
        let hf = header_fields();
        assert_eq!(hf, FIELD_NAMES.to_vec(), "field order differs from services.h");
        let offs = [offset_of!(Services, version), offset_of!(Services, size), offset_of!(Services, get_context), offset_of!(Services, run_command),
            offset_of!(Services, shell_getcwd), offset_of!(Services, shell_chdir), offset_of!(Services, shell_getenv), offset_of!(Services, shell_setenv),
            offset_of!(Services, shell_environ), offset_of!(Services, disk_rescan), offset_of!(Services, spawn), offset_of!(Services, ms),
            offset_of!(Services, gui), offset_of!(Services, pointer), offset_of!(Services, log_write), offset_of!(Services, log_read),
            offset_of!(Services, log_get_level), offset_of!(Services, log_set_level), offset_of!(Services, log_facility), offset_of!(Services, log_clear), offset_of!(Services, acct),
            offset_of!(Services, read_stdin), offset_of!(Services, stdout_captured), offset_of!(Services, entropy),
            offset_of!(Services, cores), offset_of!(Services, job_start), offset_of!(Services, job_poll), offset_of!(Services, core_busy_us),
            offset_of!(Services, service_register), offset_of!(Services, service_lookup), offset_of!(Services, idle_add)];
        for (i, o) in offs.iter().enumerate() { assert_eq!(*o, expected_offset(i), "offset of {}", FIELD_NAMES[i]); }
        assert_eq!(core::mem::size_of::<Services>(), 8 + 29 * 8);
        assert_eq!(core::mem::size_of::<Services>(), expected_offset(FIELD_NAMES.len()));
    }

    #[test]
    fn log_entry_matches_nova_sys() {
        assert_eq!(core::mem::size_of::<nova_sys::LogEntry>(), core::mem::size_of::<crate::klog::Entry>());
        assert_eq!(nova_sys::LOG_TEXT, crate::klog::TEXT);
        assert_eq!(nova_sys::SERVICES_VERSION, VERSION);
    }

    #[test]
    fn version_guid_and_log_entry_match_header() {
        assert!(HEADER.contains(&alloc::format!("#define NOVA_SERVICES_VERSION {}", VERSION)));
        assert!(HEADER.contains("#define NOVA_LOG_TEXT 112"));
        assert_eq!(crate::klog::TEXT, 112);
        let g = nova_sys::NOVA_SERVICES_GUID;
        let want = alloc::format!("{{ 0x{:08x}u, 0x{:04x}, 0x{:04x}, {{ {} }} }}", g.a, g.b, g.c,
            g.d.iter().map(|b| alloc::format!("0x{:02x}", b)).collect::<Vec<_>>().join(", "));
        assert!(HEADER.contains(&want), "GUID differs: {want}");
    }

    #[test]
    fn copy_helpers() {
        let mut b = [9u8; 6];
        assert_eq!(put_cstr(&mut b, "abc"), 0);
        assert_eq!(&b[..4], b"abc\0");
        assert_eq!(put_cstr(&mut b, "abcdefghi"), -E_RANGE);
        assert_eq!(&b, b"abcde\0");
        assert_eq!(put_cstr(&mut [], "x"), -E_RANGE);
        let mut e = [7u8; 12];
        assert_eq!(put_env(&mut e, b"A=1\0BB=22\0\0"), 0);
        assert_eq!(&e[..11], b"A=1\0BB=22\0\0");
        let mut small = [7u8; 8];
        assert_eq!(put_env(&mut small, b"A=1\0BB=22\0\0"), -E_RANGE);   // the second variable does not fit: whole strings only
        assert_eq!(&small[..5], b"A=1\0\0");
    }

    #[test]
    fn log_arguments() {
        use crate::klog::{Fac, Target};
        assert_eq!(log_target(""), Some(Target::Default));
        assert_eq!(log_target("Default"), Some(Target::Default));
        assert_eq!(log_target("disk"), Some(Target::Fac(Fac::Disk)));
        assert_eq!(log_target("nope"), None);
        assert_eq!(log_write_facility("nope"), Fac::App);
        assert_eq!(log_write_facility(""), Fac::App);
        assert_eq!(log_write_facility("gui"), Fac::Gui);
    }
}
