//! The command-line engine (port of the dispatch half of src/shell/dos.c): `%VAR%` / `%1` expansion, pipes, `>` / `>>`,
//! command lookup (registered command, `.bat`, native program on cwd/PATH), batch files, output
//! capture, stdin for filters, and the boot hooks (`autoexec.bat`, `startup=`).
//!
//! Capture: a captured command runs with a `CaptureIo` in its `Cx`; everything it prints (and the `[exit ..]` marker)
//! lands in a buffer that becomes the stdin of the right side of a pipe, a file, or the `run_command` result.
//! Native programs start through the `RunnerFn` the boot code installs (`exec::device_runner`; a fake in host tests).
use crate::cmd::{self, Cx};
use crate::dos::{self, vol};
use crate::global::Global;
use crate::io::Io;
use crate::klog::Fac;
use crate::keys::Key;
use crate::{exec, klog_debug, klog_info, klog_warn, out};
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use nova_fs::{path, Fs};

const BATCH_MAX_DEPTH: usize = 4;
const NEST_MAX: usize = 3;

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

// ---------------------------------------------------------------- run state (batch, stdin, nesting)
#[derive(Default)]
struct Run {
    bat_depth: usize,
    abort: bool,
    goto_label: Option<String>,
    /// %0..%9 of the running batch file
    argv: Vec<String>,
    stdin: Option<Rc<Vec<u8>>>,
    pipe_depth: usize,
    redir_depth: usize,
}
static RUN: Global<Run> = Global::new(Run { bat_depth: 0, abort: false, goto_label: None, argv: Vec::new(), stdin: None, pipe_depth: 0, redir_depth: 0 });

/// stdin of the running command (set when it is the right side of a pipe or `run_command` had input).
pub fn stdin() -> Option<Rc<Vec<u8>>> { RUN.with(|r| r.stdin.clone()) }
pub fn in_batch() -> bool { RUN.with(|r| r.bat_depth > 0) }
pub fn abort_batch() { RUN.with(|r| r.abort = true); }
pub fn request_goto(label: &str) { RUN.with(|r| r.goto_label = Some(String::from(label))); }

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

// ---------------------------------------------------------------- expansion
fn errorlevel_name(n: &str) -> bool { n.eq_ignore_ascii_case("errorlevel") }

/// `%%` -> `%`; `%0`..`%9` in a batch file; `%NAME%` from the environment (`%ERRORLEVEL%` = the last status when no such
/// variable is set). An unknown name vanishes in a batch file and stays as typed at the prompt.
pub fn expand(input: &str) -> String {
    let b = input.as_bytes();
    let (in_bat, argv) = RUN.with(|r| (r.bat_depth > 0, r.argv.clone()));
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'%' { out.push(b[i]); i += 1; continue; }
        if b.get(i + 1) == Some(&b'%') { out.push(b'%'); i += 2; continue; }
        if let (Some(d @ b'0'..=b'9'), true) = (b.get(i + 1), in_bat) {
            if let Some(a) = argv.get((d - b'0') as usize) { out.extend_from_slice(a.as_bytes()); }
            i += 2; continue;
        }
        let mut e = i + 1;
        while e < b.len() && (b[e].is_ascii_alphanumeric() || b[e] == b'_') { e += 1; }
        if e > i + 1 && b.get(e) == Some(&b'%') {
            let name = &input[i + 1..e];
            match dos::getenv(name) {
                Some(v) => out.extend_from_slice(v.as_bytes()),
                None if errorlevel_name(name) => out.extend_from_slice(dos::status().to_string().as_bytes()),
                None if !in_bat => out.extend_from_slice(&b[i..=e]),
                None => {}
            }
            i = e + 1; continue;
        }
        out.push(b'%'); i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Byte index of the first `ch` outside double quotes.
fn find_unquoted(s: &str, ch: u8) -> Option<usize> {
    let mut q = false;
    for (i, &c) in s.as_bytes().iter().enumerate() { if c == b'"' { q = !q; } else if !q && c == ch { return Some(i); } }
    None
}

// ---------------------------------------------------------------- the public entry points
/// Run one command line (expansion, pipes, redirection, batch, commands, programs). Returns the exit status.
pub fn execute(cx: &mut Cx, line: &str) -> i32 {
    let l = expand(line);
    exec_line(cx, &l);
    let s = dos::status();
    cx.status = s;
    s
}

/// `run_command` of the services protocol: run `line` for a program, optionally with stdin text, optionally capturing the
/// output. Batch/pipe state of the caller's command line is saved and restored around it.
pub fn run_ex(cx: &mut Cx, line: &str, input: Option<&[u8]>, capture: bool) -> (i32, Vec<u8>) {
    let saved = RUN.with(|r| core::mem::take(r));
    RUN.with(|r| r.stdin = input.map(|d| Rc::new(d.to_vec())));
    let (status, text) = if capture { captured(cx, |c| execute(c, line)) } else { (execute(cx, line), Vec::new()) };
    RUN.with(|r| *r = saved);
    (status, text)
}

/// Boot: run `/etc/autoexec.bat` when it exists.
pub fn autoexec(cx: &mut Cx) {
    if vol::lookup(cx.fs, "/etc/autoexec.bat").is_some_and(|f| !f.is_dir) {
        klog_info!(Fac::Shell, "running /etc/autoexec.bat");
        execute(cx, "/etc/autoexec.bat");
    }
}

/// The command of nova.ini `startup=` (trimmed; `None` for empty, missing or `none`).
pub fn startup_command(ini_text: &str) -> Option<String> {
    let v = crate::ini::get(ini_text, "startup")?.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("none") { None } else { Some(String::from(v)) }
}
/// Boot, after autoexec: run the `startup=<command>` of nova.ini (`make run` sets `startup=gui`).
pub fn run_startup(cx: &mut Cx, ini_text: &str) {
    if let Some(c) = startup_command(ini_text) {
        klog_info!(Fac::Shell, "startup command: {}", c);
        execute(cx, &c);
    }
}

// ---------------------------------------------------------------- pipes and redirection
fn exec_line(cx: &mut Cx, line: &str) {
    let Some(bar) = find_unquoted(line, b'|') else { run_segment(cx, line); return };
    if RUN.with(|r| r.pipe_depth) >= NEST_MAX { cx.io.write_str("Pipe too deep\n"); return; }
    let (_, left) = captured(cx, |c| exec_cmd(c, &line[..bar]));        // left side, output captured
    let old = RUN.with(|r| { r.pipe_depth += 1; core::mem::replace(&mut r.stdin, Some(Rc::new(left))) });
    if cx.io.interrupted() { cx.io.write_str("^C\n"); } else { exec_line(cx, &line[bar + 1..]); }
    RUN.with(|r| { r.pipe_depth -= 1; r.stdin = old; });
}

fn run_segment(cx: &mut Cx, seg: &str) {
    let Some(gt) = find_unquoted(seg, b'>') else { exec_cmd(cx, seg); return };
    let app = seg.as_bytes().get(gt + 1) == Some(&b'>');
    let (fname, _) = vol::token(&seg[gt + 1 + app as usize..]);
    if fname.is_empty() { cx.io.write_str("Missing file name after >\n"); return; }
    if RUN.with(|r| r.redir_depth) >= NEST_MAX { cx.io.write_str("Redirection nested too deeply\n"); return; }
    RUN.with(|r| r.redir_depth += 1);
    let (_, data) = captured(cx, |c| exec_cmd(c, &seg[..gt]));
    RUN.with(|r| r.redir_depth -= 1);
    write_redirect(cx, fname, &data, app);
}

/// Store captured output in a file (replace or append) with the C shell's messages.
fn write_redirect(cx: &mut Cx, fname: &str, data: &[u8], append: bool) {
    let Some(a) = vol::abs(fname) else { cx.io.write_str("Cannot create output file\n"); return };
    let existing = vol::canon(cx.fs, &a);
    if existing.as_ref().is_some_and(|f| f.is_dir) { cx.io.write_str("Cannot create output file\n"); return; }
    if existing.as_ref().is_some_and(|f| f.big()) { cx.io.write_str("Output file is a large file: not overwritten\n"); return; }
    let mut all = if append && existing.is_some() { vol::read_small(cx.fs, &a).unwrap_or_default() } else { Vec::new() };
    if (all.len() + data.len()) as u64 > vol::FILE_MAX { cx.io.write_str("Output too large for a file\n"); } else { all.extend_from_slice(data); }
    if nova_fs::write_file(cx.fs, &a, &all).is_err() { cx.io.write_str("Cannot create output file\n"); }
}

// ---------------------------------------------------------------- one command
/// The command word: lower-cased, up to a blank; a '/' ends it when the part so far is a command (`dir/w`), else it is
/// part of a path (`src/prog`).
fn command_word(s: &str) -> (String, &str) {
    let mut w = String::new();
    for (i, c) in s.char_indices() {
        if c == ' ' || c == '\t' { return (w, s[i..].trim_start_matches([' ', '\t'])); }
        if c == '/' && !w.is_empty() && cmd::find(&w).is_some() { return (w, s[i..].trim_start_matches([' ', '\t'])); }
        w.push(c.to_ascii_lowercase());
    }
    (w, "")
}

/// Run one command (no pipes): command, batch file, native program.
pub fn exec_cmd(cx: &mut Cx, cmdline: &str) {
    cx.status = 0;
    dos::set_status(0);
    run_cmd(cx, cmdline);
    dos::set_status(cx.status);
}

fn run_cmd(cx: &mut Cx, cmdline: &str) {
    let mut s = cmdline.trim_start_matches([' ', '\t']);
    while let Some(r) = s.strip_prefix('@') { s = r.trim_start_matches([' ', '\t']); }
    if s.is_empty() { return; }
    let (mut word, rest) = command_word(s);
    let mut args = String::from(rest);
    if word.starts_with(':') { return; }                                        // batch label
    if word.len() > 2 && word.starts_with("cd") && matches!(word.as_bytes()[2], b'.' | b'\\') { args = String::from(&word[2..]); word.truncate(2); }   // cd.. cd\
    if let Some(c) = cmd::find(&word) { (c.run)(cx, &args); return; }
    if let Some(b) = find_with_ext(cx.fs, &word, ".bat") { run_batch(cx, &b, &args); return; }
    match find_native(cx.fs, &word) {
        Some(abs) => run_native(cx, &abs, &args),
        None => {
            cx.status = 127;
            klog_info!(Fac::Shell, "command not found: {}", word);
            cx.io.write_str("Bad command or file name\n");
        }
    }
}

/// `name` when it already ends in `ext`, else `name` + `ext`: the file's absolute path when it exists as a file.
fn find_with_ext(fs: &mut dyn Fs, name: &str, ext: &str) -> Option<String> {
    let cand = if path::ends_with_ci(name, ext) { String::from(name) } else { alloc::format!("{}{}", name, ext) };
    vol::lookup(fs, &cand).filter(|f| !f.is_dir).map(|f| f.abs)
}

/// A native program by name: cwd, then every PATH directory (default /bin); `.efi` optional; names with a path only direct.
fn find_native(fs: &mut dyn Fs, name: &str) -> Option<String> {
    let (cwd, pv) = (dos::cwd(), dos::path_var());
    for cand in exec::candidates(name, &cwd, &pv) {
        if let Some(f) = vol::canon(fs, &cand).filter(|f| !f.is_dir) { return Some(f.abs); }
    }
    None
}

/// Start a native program, printing an `[exit 0x..]` marker when it fails; status 126 when it cannot start.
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
            // only failures are marked, and never inside a pipe or a file: it would become part of the data
            if st != 0 && !cx.io.capturing() { cx.io.set_color(0x0E); cx.io.write_str(&exec::exit_marker(st)); cx.io.write_str("\n"); cx.io.reset_color(); }
        }
        Err(why) => {
            cx.status = 126;
            klog_warn!(Fac::Exec, "cannot start {}: {}", abs, why);
            cx.io.set_color(0x0C); out!(cx.io, "cannot start program: {}\n", why); cx.io.reset_color();
        }
    }
}

// ---------------------------------------------------------------- batch files
fn split_batch_args(args: &str) -> Vec<String> { args.split(' ').filter(|a| !a.is_empty()).take(9).map(String::from).collect() }

/// Position just after the line `:label` (case-insensitive) in `text`.
fn find_label(text: &str, label: &str) -> Option<usize> {
    let mut pos = 0;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start_matches([' ', '\t']);
        if let Some(l) = t.strip_prefix(':') {
            let name = l.split([' ', '\t', '\r', '\n']).next().unwrap_or("");
            if path::eq_ci(name, label) { return Some(pos + line.len()); }
        }
        pos += line.len();
    }
    None
}

fn run_batch(cx: &mut Cx, abs: &str, args: &str) {
    if RUN.with(|r| r.bat_depth) >= BATCH_MAX_DEPTH { cx.io.write_str("Batch files nested too deeply\n"); return; }
    let Some(data) = vol::read_small(cx.fs, abs) else { out!(cx.io, "File not found - {}\n", abs); cx.status = 1; return };
    let text = String::from_utf8_lossy(&data).into_owned();          // a private copy: the file may be edited while it runs
    let mut argv = Vec::from([String::from(abs.trim_start_matches('/'))]);
    argv.extend(split_batch_args(args));
    let saved = RUN.with(|r| { r.bat_depth += 1; core::mem::replace(&mut r.argv, argv) });
    let mut pos = 0;
    while pos < text.len() {
        let end = text[pos..].find('\n').map_or(text.len(), |i| pos + i);
        let line = text[pos..end].replace('\r', "");
        pos = (end + 1).min(text.len());
        let t = line.trim_start_matches([' ', '\t']);
        if t.is_empty() || t.starts_with(':') || t.starts_with("@:") { continue; }
        execute(cx, &line);
        if cx.io.interrupted() { cx.io.write_str("^C\n"); break; }
        if RUN.with(|r| r.abort) { break; }
        if let Some(label) = RUN.with(|r| r.goto_label.take()) {
            match find_label(&text, &label) { Some(p) => pos = p, None => { out!(cx.io, "Label not found: {}\n", label); break; } }
        }
    }
    RUN.with(|r| { r.bat_depth -= 1; r.abort = false; r.argv = saved; });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expansion() {
        let _g = crate::dos::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        dos::setenv("NAME", "World"); dos::set_status(3);
        assert_eq!(expand("echo Hello %name%! 100%% %NOPE% %errorlevel% %1"), "echo Hello World! 100% %NOPE% 3 %1");
        RUN.with(|r| { r.bat_depth = 1; r.argv = Vec::from([String::from("x.bat"), String::from("one")]); });
        assert_eq!(expand("%0 %1 %2 %NOPE%."), "x.bat one  .");
        RUN.with(|r| *r = Run::default());
        dos::setenv("NAME", ""); dos::set_status(0);
    }
    #[test]
    fn words_quotes_labels_startup() {
        assert_eq!(find_unquoted("a \"x|y\" | b", b'|'), Some(8));
        assert_eq!(find_unquoted("echo \"a>b\"", b'>'), None);
        assert_eq!(find_label("a\n:One \r\nb\n:two\nc", "TWO"), Some(16));
        assert_eq!(find_label("x\n", "no"), None);
        assert_eq!(startup_command("a=b\nstartup= gui \n").as_deref(), Some("gui"));
        assert_eq!(startup_command("startup=none\n"), None);
        assert_eq!(startup_command("startup=\n"), None);
        assert_eq!(startup_command("a=b\n"), None);
    }
}
