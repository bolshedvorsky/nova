//! The command line, run by the shell (`nova-sh`): this file is its host. Registered commands and programs on PATH are
//! what it runs; variables are the session's environment; files are the volume. Also output capture, stdin for `more`,
//! and the boot hooks (`/etc/profile`, `startup=`).
//!
//! Capture: a captured command runs with a `CaptureIo` in its `Cx`; everything it prints lands in a buffer that becomes
//! the next stage's stdin, a file, or the `run_command` result. Native programs start through the `RunnerFn` the boot code
//! installs (`exec::device_runner`; a fake in host tests).
use crate::cmd::{self, Cx};
use crate::dos::{self, vol};
use crate::global::Global;
use crate::io::Io;
use crate::klog::Fac;
use crate::keys::Key;
use crate::{exec, klog_debug, klog_info, klog_warn, out};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::{path, Fs};
use nova_sh::{Error, Host, Shell};

// ---------------------------------------------------------------- native program runner
/// What the shell asks the platform to start.
pub struct RunRequest<'a> {
    /// Absolute path of the program.
    pub abs: &'a str,
    /// The whole file; empty for a big file (size above `vol::FILE_MAX`), which the runner reads from the disk itself.
    pub image: &'a [u8],
    /// File size in bytes.
    pub size: u64,
    /// argv[0] (the file name) and the arguments.
    pub cmdline: &'a str,
    /// stdin (right side of a pipe, or the `input` of `run_command`): `None` when there is none.
    pub input: Option<&'a [u8]>,
}
/// Start a program, wait, return its exit status or why it could not start. Output goes to `io` (the runner redirects
/// the program's console output into it when `io.capturing()`).
pub type RunnerFn = fn(&mut dyn Io, &RunRequest) -> Result<u64, String>;
static RUNNER: Global<Option<RunnerFn>> = Global::new(None);
pub fn set_runner(f: RunnerFn) { RUNNER.with(|r| *r = Some(f)); }

// ---------------------------------------------------------------- state
static STDIN: Global<Option<Rc<Vec<u8>>>> = Global::new(None);
/// The shell of the prompt: its status, arguments and functions. Taken while a line runs (a nested line gets a new one).
static SHELL: Global<Option<Shell>> = Global::new(None);

/// stdin of the running command (set when it is the right side of a pipe or `run_command` had input).
pub fn stdin() -> Option<Rc<Vec<u8>>> { STDIN.with(|s| s.clone()) }

// ---------------------------------------------------------------- capture
/// An `Io` that collects text; colours are dropped, keys and sleeping go to the real console.
pub struct CaptureIo<'a> { inner: &'a mut dyn Io, pub buf: Vec<u8> }
impl Io for CaptureIo<'_> {
    fn write_str(&mut self, s: &str) { self.buf.extend_from_slice(s.as_bytes()); }
    fn set_color(&mut self, _: u8) {}
    fn reset_color(&mut self) {}
    fn key_poll(&mut self) -> Option<Key> { self.inner.key_poll() }
    fn read_key(&mut self) -> Key { self.inner.read_key() }
    fn sleep_ms(&mut self, ms: u32) { self.inner.sleep_ms(ms); }
    fn capturing(&self) -> bool { true }
    fn size(&self) -> (usize, usize) { self.inner.size() }
    fn interrupted(&mut self) -> bool { self.inner.interrupted() }
}

/// Run `f` with a capturing `Cx` over the same volume; returns its result and what it printed.
fn captured<R>(cx: &mut Cx, f: impl FnOnce(&mut Cx) -> R) -> (R, Vec<u8>) {
    let mut cap = CaptureIo { inner: &mut *cx.io, buf: Vec::new() };
    let r = { let mut inner = Cx { io: &mut cap, fs: &mut *cx.fs, status: 0 }; f(&mut inner) };
    (r, cap.buf)
}

// ---------------------------------------------------------------- the shell's host
struct KernelHost<'a, 'b> { cx: &'a mut Cx<'b> }

impl Host for KernelHost<'_, '_> {
    fn var(&mut self, name: &str) -> Option<String> { dos::getenv(name) }
    fn set_var(&mut self, name: &str, value: Option<&str>) -> bool { dos::setenv(name, value.unwrap_or("")) }
    fn vars(&mut self) -> Vec<(String, String)> { dos::environ() }
    fn list(&mut self, dir: &str) -> Vec<(String, bool)> {
        let Some(at) = vol::abs(if dir.is_empty() { "." } else { dir }) else { return Vec::new() };
        self.cx.fs.list(&at, 4096).unwrap_or_default().into_iter().map(|e| (e.name, e.is_dir)).collect()
    }
    fn stat(&mut self, p: &str) -> Option<(bool, u64)> { vol::lookup(self.cx.fs, p).map(|f| (f.is_dir, f.size)) }
    fn read_file(&mut self, p: &str) -> Option<Vec<u8>> {
        let f = vol::lookup(self.cx.fs, p).filter(|f| !f.is_dir && !f.big())?;
        vol::read_small(self.cx.fs, &f.abs)
    }
    fn write_file(&mut self, p: &str, data: &[u8], append: bool) -> bool { write_redirect(self.cx, p, data, append) }
    fn command(&mut self, argv: &[String], input: Option<&[u8]>, capture: bool) -> (i32, Vec<u8>) {
        let old = STDIN.with(|s| core::mem::replace(s, input.map(|d| Rc::new(d.to_vec()))));
        let r = if capture {
            captured(self.cx, |c| { run_command(c, argv); c.status })
        } else {
            self.cx.status = 0;
            run_command(self.cx, argv);
            (self.cx.status, Vec::new())
        };
        STDIN.with(|s| *s = old);
        r
    }
    fn print(&mut self, text: &[u8]) { self.cx.io.write_str(&vol::text(text)); }
    fn interrupted(&mut self) -> bool {
        #[cfg(target_os = "uefi")]
        crate::turn::pass_if_due();                            // a shell loop in a desktop window lets the others run
        let hit = self.cx.io.interrupted();
        if hit { self.cx.io.write_str("^C\n"); }
        hit
    }
}

/// A command the shell does not have itself: a kernel command, or a program.
fn run_command(cx: &mut Cx, argv: &[String]) {
    let name = &argv[0];
    if let Some(c) = cmd::find(name) { (c.run)(cx, &argv[1..].join(" ")); return; }
    match find_native(cx.fs, name) {
        Some(abs) => {
            // quoted again, so that the program sees the words the shell made
            let args = argv[1..].iter().map(|a| nova_fs::args::quote_arg(a)).collect::<Vec<_>>().join(" ");
            run_native(cx, &abs, &args);
        }
        None => {
            cx.status = 127;
            klog_info!(Fac::Shell, "command not found: {}", name);
            out!(cx.io, "sh: {}: not found\n", name);
        }
    }
}

// ---------------------------------------------------------------- the public entry points
fn with_shell<R>(cx: &mut Cx, f: impl FnOnce(&mut Shell, &mut KernelHost) -> R) -> R {
    let mut sh = SHELL.with(|s| s.take()).unwrap_or_else(Shell::new);
    sh.status = dos::status();
    let r = f(&mut sh, &mut KernelHost { cx });
    dos::set_status(sh.status);
    cx.status = sh.status;
    SHELL.with(|s| *s = Some(sh));
    r
}

/// Run source text typed at the prompt. `None`: it is not complete (an open quote or block) and nothing ran.
pub fn try_execute(cx: &mut Cx, src: &str) -> Option<i32> {
    with_shell(cx, |sh, host| {
        let r = match sh.run(host, src) { Ok(s) => Some(s), Err(Error::Incomplete) => None, Err(Error::Syntax(_)) => Some(2) };
        if sh.take_exit() && !host.cx.io.interrupted() { crate::shell::request_exit(); }
        r
    })
}

/// Run one line or script text. Returns the exit status.
pub fn execute(cx: &mut Cx, line: &str) -> i32 {
    match try_execute(cx, line) {
        Some(s) => s,
        None => { cx.io.write_str("sh: syntax error: unexpected end\n"); dos::set_status(2); cx.status = 2; 2 }
    }
}

/// `run_command` of the services protocol: run `line` for a program, optionally with stdin text, optionally capturing the
/// output. It gets a shell of its own, so the prompt's shell is untouched.
pub fn run_ex(cx: &mut Cx, line: &str, input: Option<&[u8]>, capture: bool) -> (i32, Vec<u8>) {
    let mut sh = Shell::new();
    let r = {
        let mut host = KernelHost { cx };
        if capture {
            sh.run_captured(&mut host, line, input)
        } else {
            let old = STDIN.with(|s| core::mem::replace(s, input.map(|d| Rc::new(d.to_vec()))));
            if sh.run(&mut host, line).is_err() { host.print(b"sh: syntax error: unexpected end\n"); sh.status = 2; }
            STDIN.with(|s| *s = old);
            (sh.status, Vec::new())
        }
    };
    dos::set_status(r.0);
    cx.status = r.0;
    r
}

/// Boot: run `/etc/profile` when it exists.
pub fn profile(cx: &mut Cx) {
    if vol::lookup(cx.fs, "/etc/profile").is_some_and(|f| !f.is_dir) {
        klog_info!(Fac::Shell, "running /etc/profile");
        execute(cx, ". /etc/profile");
    }
}

/// The command of nova.ini `startup=` (trimmed; `None` for empty, missing or `none`).
pub fn startup_command(ini_text: &str) -> Option<String> {
    let v = crate::ini::get(ini_text, "startup")?.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("none") { None } else { Some(String::from(v)) }
}
/// Boot, after the profile: run the `startup=<command>` of nova.ini (`make run` sets `startup=gui`).
pub fn run_startup(cx: &mut Cx, ini_text: &str) {
    if let Some(c) = startup_command(ini_text) {
        klog_info!(Fac::Shell, "startup command: {}", c);
        execute(cx, &c);
    }
}

// ---------------------------------------------------------------- redirection
/// Store output in a file (replace or append).
fn write_redirect(cx: &mut Cx, fname: &str, data: &[u8], append: bool) -> bool {
    let Some(a) = vol::abs(fname) else { return false };
    let existing = vol::canon(cx.fs, &a);
    if existing.as_ref().is_some_and(|f| f.is_dir || f.big()) { return false; }
    let mut all = if append && existing.is_some() { vol::read_small(cx.fs, &a).unwrap_or_default() } else { Vec::new() };
    if (all.len() + data.len()) as u64 > vol::FILE_MAX { return false; }
    all.extend_from_slice(data);
    nova_fs::write_file(cx.fs, &a, &all).is_ok()
}

/// A native program by name: cwd, then every PATH directory (default /bin); `.efi` optional; names with a path only direct.
fn find_native(fs: &mut dyn Fs, name: &str) -> Option<String> {
    let (cwd, pv) = (dos::cwd(), dos::path_var());
    for cand in exec::candidates(name, &cwd, &pv) {
        if let Some(f) = vol::canon(fs, &cand).filter(|f| !f.is_dir && path::ends_with_ci(&f.abs, ".efi")) { return Some(f.abs); }
    }
    None
}

/// Start a native program; its status is the command's (`$?`), 126 when it cannot start.
pub fn run_native(cx: &mut Cx, abs: &str, args: &str) {
    let size = vol::canon(cx.fs, abs).map_or(0, |f| f.size);
    // a program over the boot-load size is read from the disk by the runner itself, not through the store
    let image = if size > crate::store::LOAD_MAX as u64 { Ok(Vec::new()) } else { nova_fs::read_file(cx.fs, abs, vol::FILE_MAX as usize) };
    let Ok(image) = image else { cx.status = 126; cx.io.write_str("cannot start program: cannot read the file\n"); return };
    let cmdline = exec::command_line(abs, args);
    let input = stdin();
    let Some(run) = RUNNER.with(|r| *r) else { cx.status = 126; cx.io.write_str("cannot start program: no program runner\n"); return };
    klog_debug!(Fac::Exec, "shell starts {}", abs);
    match run(&mut *cx.io, &RunRequest { abs, image: &image, size, cmdline: &cmdline, input: input.as_ref().map(|v| v.as_slice()) }) {
        Ok(st) => {
            cx.status = (st & 0xFF) as i32;
        }
        Err(why) => {
            cx.status = 126;
            klog_warn!(Fac::Exec, "cannot start {}: {}", abs, why);
            cx.io.set_color(0x0C); out!(cx.io, "cannot start program: {}\n", why); cx.io.reset_color();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup() {
        assert_eq!(startup_command("a=b\nstartup= gui \n").as_deref(), Some("gui"));
        assert_eq!(startup_command("startup=none\n"), None);
        assert_eq!(startup_command("startup=\n"), None);
        assert_eq!(startup_command("a=b\n"), None);
    }
}
