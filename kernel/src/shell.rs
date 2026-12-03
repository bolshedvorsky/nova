//! The command loop: prompt, line editing with history, and `run_line`, which hands the line to the DOS layer
//! (`dos::execute`: the `nova-sh` language; unknown commands give "not found" with status 127).
use crate::cmd::Cx;
use crate::io::Io;
use crate::lineedit::{read_line, History, LINE_MAX};
use crate::{dos, klog_debug, out};
use alloc::string::String;
use crate::klog::Fac;
use core::sync::atomic::{AtomicBool, Ordering};
use nova_fs::Fs;

static EXIT: AtomicBool = AtomicBool::new(false);
/// `exit` asks the top-level loop to return to the firmware.
pub fn request_exit() { EXIT.store(true, Ordering::Relaxed); }
pub fn exit_requested() -> bool { EXIT.load(Ordering::Relaxed) }

/// "nova:/bin> " with the name in green.
pub fn prompt(io: &mut dyn Io) {
    io.set_color(0x0A); io.write_str("nova"); io.reset_color();
    out!(io, ":{}> ", dos::cwd());
}

/// Split "dir  /w" into ("dir", "/w").
pub fn split_command(line: &str) -> (&str, &str) {
    let line = line.trim_start();
    match line.find(' ') { Some(i) => (&line[..i], line[i + 1..].trim_start()), None => (line, "") }
}

/// Run one command line (expansion, pipes, redirection, commands, batch files, programs: all in `dos`); returns its
/// exit status (also stored with `dos::set_status`, i.e. `%ERRORLEVEL%`). A blank line changes nothing.
pub fn run_line(cx: &mut Cx, line: &str) -> i32 {
    if line.trim().is_empty() { return dos::status(); }
    dos::execute(cx, line)
}

/// Read one command, asking for more lines while a quote or a block is open, and run it. False on `exit` typed alone.
fn read_and_run(cx: &mut Cx, hist: &mut History, nested: bool) -> bool {
    prompt(&mut *cx.io);
    let mut src = String::new();
    loop {
        let line = read_line(&mut *cx.io, Some(hist), LINE_MAX);
        hist.push(&line);
        if nested && src.is_empty() && line.trim() == "exit" { return false; }
        klog_debug!(Fac::Shell, "command: {}", line);
        src.push_str(&line);
        reset_interrupt();
        if src.trim().is_empty() { return true; }
        if let Some(status) = dos::try_execute(cx, &src) { klog_debug!(Fac::Shell, "command finished, status {}", status); return true; }
        if cx.io.interrupted() { return true; }
        src.push('\n');
        cx.io.write_str("> ");
    }
}

/// The nested prompt of the `command` command: lines run until `exit`.
pub fn run_nested(cx: &mut Cx) {
    let mut hist = History::new();
    while read_and_run(cx, &mut hist, true) {
        crate::store::sync();
        crate::klog::global().flush();
    }
}

/// A typed command line starts: an old Ctrl-C must not stop it.
fn reset_interrupt() {
    #[cfg(target_os = "uefi")]
    crate::console::interrupt_reset();
}

/// The loop. Returns only after `exit`.
pub fn run_loop(io: &mut dyn Io, fs: &mut dyn Fs, hist: &mut History) {
    while !exit_requested() {
        { let mut cx = Cx { io: &mut *io, fs: &mut *fs, status: 0 }; read_and_run(&mut cx, hist, false); }
        crate::store::sync();                                   // what the command wrote reaches the disk
        crate::klog::global().flush();                          // safe point: the command is done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::testing::TestIo;

    #[test]
    fn splitting() {
        assert_eq!(split_command("  dir  /w "), ("dir", "/w "));
        assert_eq!(split_command("cls"), ("cls", ""));
        assert_eq!(split_command(""), ("", ""));
    }

    #[test]
    fn dispatch_and_unknown_command() {
        fn hello(cx: &mut Cx, args: &str) { out!(cx.io, "hello [{}]\n", args); cx.status = 7; }
        crate::cmd::register_all("test", &[crate::cmd::Command { name: "hellotest", group: None, usage: "", help: "", run: hello }]);
        let mut io = TestIo::new();
        let _g = crate::dos::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut fs = nova_fs::std_fs::StdFs::new(&std::env::temp_dir(), "/");
        let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 };
        assert_eq!(run_line(&mut cx, "hellotest  a b"), 7);
        assert_eq!(dos::status(), 7);
        assert_eq!(run_line(&mut cx, "nonexistent_zzz"), 127);
        assert_eq!(run_line(&mut cx, "   "), dos::status());     // blank line: nothing runs, status unchanged
        assert_eq!(io.out, "hello [a b]\nsh: nonexistent_zzz: not found\n");
    }
}
