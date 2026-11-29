//! The command loop: prompt, line editing with history, dispatch of a line to a registered command or to a program on
//! the volume. This is the *minimal* shell of the skeleton (no pipes, no redirection, no batch files): phase 5's `dos`
//! module takes over `run_line` (keeping its signature) and adds those.
//!
//! Dispatch order for the first word: registered command (case-insensitive), then a program (cwd, PATH, `.efi`
//! optional), else "Bad command or file name" with status 127.
use crate::cmd::{self, Cx};
use crate::io::Io;
use crate::lineedit::{read_line, History, LINE_MAX};
use crate::{dos, klog_debug, klog_info, out};
use crate::klog::Fac;
use core::sync::atomic::{AtomicBool, Ordering};
use nova_fs::Fs;

static EXIT: AtomicBool = AtomicBool::new(false);
/// `exit` asks the top-level loop to return to the firmware.
pub fn request_exit() { EXIT.store(true, Ordering::Relaxed); }
pub fn exit_requested() -> bool { EXIT.load(Ordering::Relaxed) }

/// "nova:/apps> " with the name in green.
pub fn prompt(io: &mut dyn Io) {
    io.set_color(0x0A); io.write_str("nova"); io.reset_color();
    out!(io, ":{}> ", dos::cwd());
}

/// Split "dir  /w" into ("dir", "/w").
pub fn split_command(line: &str) -> (&str, &str) {
    let line = line.trim_start();
    match line.find(' ') { Some(i) => (&line[..i], line[i + 1..].trim_start()), None => (line, "") }
}

/// Run a program by name when the platform can (UEFI); `None` = no such program.
fn run_program(io: &mut dyn Io, name: &str, args: &str) -> Option<i32> {
    #[cfg(target_os = "uefi")]
    { crate::exec::run_by_name(io, name, args) }
    #[cfg(not(target_os = "uefi"))]
    { let _ = (io, name, args); None }
}

/// Run one command line; returns its exit status (also stored with `dos::set_status`).
pub fn run_line(cx: &mut Cx, line: &str) -> i32 {
    let (word, args) = split_command(line.trim_end());
    if word.is_empty() { return dos::status(); }
    let status = if let Some(c) = cmd::find(word) {
        cx.status = 0;
        (c.run)(cx, args);
        cx.status
    } else if let Some(s) = run_program(cx.io, word, args) {
        s
    } else {
        klog_info!(Fac::Shell, "command not found: {}", word);
        cx.io.write_str("Bad command or file name\n");
        127
    };
    dos::set_status(status);
    status
}

/// The loop. Returns only after `exit`.
pub fn run_loop(io: &mut dyn Io, fs: &mut dyn Fs, hist: &mut History) {
    while !exit_requested() {
        prompt(io);
        let line = read_line(io, Some(hist), LINE_MAX);
        hist.push(&line);
        klog_debug!(Fac::Shell, "command: {}", line);
        let status = { let mut cx = Cx { io: &mut *io, fs: &mut *fs, status: 0 }; run_line(&mut cx, &line) };
        klog_debug!(Fac::Shell, "command finished, status {}", status);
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
        cmd::register_all("test", &[cmd::Command { name: "hellotest", group: None, usage: "", help: "", run: hello }]);
        let mut io = TestIo::new();
        let _g = crate::dos::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut fs = nova_fs::std_fs::StdFs::new(&std::env::temp_dir(), "/");
        let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 };
        assert_eq!(run_line(&mut cx, "HelloTest  a b"), 7);
        assert_eq!(dos::status(), 7);
        assert_eq!(run_line(&mut cx, "nonexistent_zzz"), 127);
        assert_eq!(run_line(&mut cx, "   "), dos::status());     // blank line: nothing runs, status unchanged
        assert_eq!(io.out, "hello [a b]\nBad command or file name\n");
    }
}
