//! HOME OF THE PHASE-5 "SHELL / DOS LAYER" AGENT.
//!
//! Intended content (port of src/shell/dos.c): the DOS-style commands (`dir`, `copy`, `del`, `ren`, `md`, `rd`, `type`,
//! `find`, `sort`, `set`, `echo`, `date`, ...) registered through `cmd::register_all("dos", ..)`, pipes and `>`/`>>`
//! redirection, `.bat` batch files (`%1`, `goto`, `if`, `call`), `.c` auto-run, `autoexec.bat`, and the capture/stdin
//! plumbing behind `run_command`. It replaces the temporary built-ins `cd`/`dir`/`type` of `builtins.rs`.
//!
//! What exists today is the shell *session*: the state that is the shell's and nothing else's (cwd, environment, the
//! last exit status). The services protocol (`shell_*`, `get_context`) and the prompt read it through the functions
//! below, so the DOS layer only has to keep using them.
//!
//! Interfaces the DOS layer must provide for the rest of the kernel:
//! * `pub fn execute(cx: &mut Cx, line: &str)`: run one command line (pipes, redirection, batch, built-ins, programs).
//!   Until then `shell::run_line` is the entry point (no pipes).
//! * `pub fn autoexec(cx: &mut Cx)`: called by boot after `services_init`.
//! * stdin for `run_command(.., input, inlen, ..)`: `TODO(phase5)`.
use crate::global::Global;
use alloc::string::String;
use alloc::vec::Vec;

/// The shell session. Owner: `dos`. Read by the prompt, `services`, `exec` (PATH, argv[0]).
pub struct Session { cwd: String, env: Vec<(String, String)>, status: i32 }

static SESSION: Global<Session> = Global::new(Session { cwd: String::new(), env: Vec::new(), status: 0 });

/// The current directory, absolute, '/'-separated ("/" at the root).
pub fn cwd() -> String { SESSION.with(|s| if s.cwd.is_empty() { String::from("/") } else { s.cwd.clone() }) }
/// Set the current directory (the caller has checked that it exists and passes an absolute path).
pub fn set_cwd(abs: &str) { SESSION.with(|s| s.cwd = String::from(abs)); }
/// Exit status of the last command (`%errorlevel%`).
pub fn status() -> i32 { SESSION.with(|s| s.status) }
pub fn set_status(v: i32) { SESSION.with(|s| s.status = v); }

pub fn getenv(name: &str) -> Option<String> {
    SESSION.with(|s| s.env.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone()))
}
/// Set a variable; an empty value removes it.
pub fn setenv(name: &str, value: &str) {
    SESSION.with(|s| {
        s.env.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
        if !value.is_empty() { s.env.push((String::from(name), String::from(value))); }
    });
}
/// "NAME=value\0NAME=value\0\0", the services protocol's environment block.
pub fn environ_block() -> Vec<u8> {
    let mut b = Vec::new();
    SESSION.with(|s| for (k, v) in &s.env { b.extend_from_slice(k.as_bytes()); b.push(b'='); b.extend_from_slice(v.as_bytes()); b.push(0); });
    b.push(0);
    if b.len() == 1 { b.push(0); }
    b
}
/// Replace the whole environment from a block.
pub fn import_environ(block: &[u8]) {
    SESSION.with(|s| {
        s.env.clear();
        for item in block.split(|&c| c == 0).take_while(|i| !i.is_empty()) {
            if let Some(eq) = item.iter().position(|&c| c == b'=') {
                s.env.push((String::from_utf8_lossy(&item[..eq]).into_owned(), String::from_utf8_lossy(&item[eq + 1..]).into_owned()));
            }
        }
    });
}
/// A copy of the session (cwd, environment) to restore after a command that runs in another context.
pub fn snapshot() -> (String, Vec<u8>) { (cwd(), environ_block()) }
pub fn restore(snap: &(String, Vec<u8>)) { set_cwd(&snap.0); import_environ(&snap.1); }

/// The PATH to search for programs: the variable, or the default "/apps".
pub fn path_var() -> String { getenv("PATH").unwrap_or_else(|| String::from(crate::exec::DEFAULT_PATH)) }

/// Tests that touch the session (a process-wide global) hold this lock.
#[cfg(test)]
pub static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_state() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(cwd(), "/");
        set_cwd("/apps"); assert_eq!(cwd(), "/apps");
        setenv("Path", "/apps:/"); setenv("X", "1");
        assert_eq!(getenv("PATH").as_deref(), Some("/apps:/"));
        assert_eq!(path_var(), "/apps:/");
        let snap = snapshot();
        setenv("X", ""); setenv("Y", "2"); set_cwd("/");
        assert_eq!(getenv("X"), None);
        assert_eq!(environ_block(), b"Path=/apps:/\0Y=2\0\0");
        restore(&snap);
        assert_eq!((cwd(), getenv("X").as_deref(), getenv("Y")), (String::from("/apps"), Some("1"), None));
        import_environ(b"A=b\0\0");
        assert_eq!(environ_block(), b"A=b\0\0");
        setenv("A", ""); assert_eq!(environ_block(), b"\0\0");
        set_status(3); assert_eq!(status(), 3);
        setenv("PATH", ""); assert_eq!(path_var(), "/apps");
    }
}

/// Boot hook: run `autoexec.bat` (called by `boot` only when the file exists). TODO(phase5): run the batch file; the
/// skeleton shell cannot, so it says so in the log.
pub fn autoexec(cx: &mut crate::cmd::Cx) {
    crate::klog_warn!(crate::klog::Fac::Shell, "autoexec.bat found but the skeleton shell has no batch support yet (phase 5)");
    cx.io.write_str("note: autoexec.bat is not run by the skeleton Rust kernel (no batch files yet)\n");
}
