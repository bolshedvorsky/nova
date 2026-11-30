//! The DOS layer of the Rust kernel (port of src/shell/dos.c).
//!
//! * `engine`: the command line: `%VAR%`/`%1`/`%ERRORLEVEL%` expansion, pipes, `>` `>>`, command and program lookup, batch
//!   files, output capture, stdin, `autoexec.bat`, `startup=`, `run_ex` (the `run_command` service).
//! * `files` (dir type copy ren move xcopy cd md rd tree del chkdsk), `filters` (more find sort wc hex fc), `misc` (set echo
//!   rem pause if goto call exit cls ver date exec): the commands, all on `nova_fs::Fs` through `Cx`.
//! * `vol`: lookup with stored case, wildcards, size limits.
//! * this file: the shell *session* (cwd, environment, last status = `%ERRORLEVEL%`) that `services`, `exec`, `builtins`
//!   and the prompt read, and `register()`.
//!
//! Differences from the C shell are listed in docs/KERNEL.md ("DOS layer").
use crate::global::Global;
use alloc::string::String;
use alloc::vec::Vec;

mod engine;
mod files;
mod filters;
mod misc;
pub mod vol;

pub use engine::{abort_batch, autoexec, execute, exec_cmd, expand, in_batch, request_goto, run_ex, run_native, run_startup,
                 set_runner, startup_command, stdin, CaptureIo, RunRequest, RunnerFn};

/// Register the DOS commands (module "dos") and `exec` (module "exec").
pub fn register() {
    files::register();
    filters::register();
    misc::register();
}

/// Environment limits of the C shell: 32 variables, values up to 255 bytes.
pub const ENV_MAX: usize = 32;
pub const ENV_VALUE_MAX: usize = 255;

/// The shell session. Owner: `dos`. Read by the prompt, `services`, `exec` (PATH, argv[0]).
pub struct Session { cwd: String, env: Vec<(String, String)>, status: i32 }

static SESSION: Global<Session> = Global::new(Session { cwd: String::new(), env: Vec::new(), status: 0 });

/// The current directory, absolute, '/'-separated ("/" at the root).
pub fn cwd() -> String { SESSION.with(|s| if s.cwd.is_empty() { String::from("/") } else { s.cwd.clone() }) }
/// Set the current directory (the caller has checked that it exists and passes an absolute path).
pub fn set_cwd(abs: &str) { SESSION.with(|s| s.cwd = String::from(abs)); }
/// Exit status of the last command (`%ERRORLEVEL%`).
pub fn status() -> i32 { SESSION.with(|s| s.status) }
pub fn set_status(v: i32) { SESSION.with(|s| s.status = v); }

pub fn getenv(name: &str) -> Option<String> {
    SESSION.with(|s| s.env.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone()))
}
/// Set a variable (names are stored upper case, DOS style; lookups ignore case); an empty value removes it.
/// False when the environment is full.
pub fn setenv(name: &str, value: &str) -> bool {
    SESSION.with(|s| {
        if value.is_empty() { s.env.retain(|(k, _)| !k.eq_ignore_ascii_case(name)); return true; }
        let mut v = String::from(value);
        while v.len() > ENV_VALUE_MAX { v.pop(); }
        if let Some(slot) = s.env.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(name)) { slot.1 = v; return true; }
        if s.env.len() >= ENV_MAX { return false; }
        s.env.push((name.to_ascii_uppercase(), v));
        true
    })
}
/// All variables in the order they were set.
pub fn environ() -> Vec<(String, String)> { SESSION.with(|s| s.env.clone()) }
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
    SESSION.with(|s| s.env.clear());
    for item in block.split(|&c| c == 0).take_while(|i| !i.is_empty()) {
        if let Some(eq) = item.iter().position(|&c| c == b'=') {
            if eq > 0 { setenv(&String::from_utf8_lossy(&item[..eq]), &String::from_utf8_lossy(&item[eq + 1..])); }
        }
    }
}
/// A copy of the session (cwd, environment) to restore after a command that runs in another context.
pub fn snapshot() -> (String, Vec<u8>) { (cwd(), environ_block()) }
pub fn restore(snap: &(String, Vec<u8>)) { set_cwd(&snap.0); import_environ(&snap.1); }

/// Run `f` in a program's own context (services `run_command`/`spawn`): cwd and/or environment replaced, restored after.
/// `Err` when the directory does not exist.
pub fn with_context<R>(fs: &mut dyn nova_fs::Fs, cwd_arg: Option<&str>, env: Option<&[u8]>, f: impl FnOnce(&mut dyn nova_fs::Fs) -> R) -> Result<R, ()> {
    let snap = snapshot();
    if let Some(c) = cwd_arg {
        match vol::canon(fs, &nova_fs::path::normalize(&snap.0, c, vol::PATH_MAX).ok_or(())?) {
            Some(d) if d.is_dir => set_cwd(&d.abs),
            _ => return Err(()),
        }
    }
    if let Some(e) = env { import_environ(e); }
    let r = f(fs);
    restore(&snap);
    Ok(r)
}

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
        set_cwd("/");
        assert_eq!(cwd(), "/");
        set_cwd("/apps"); assert_eq!(cwd(), "/apps");
        setenv("Path", "/apps:/"); setenv("X", "1");
        assert_eq!(getenv("PATH").as_deref(), Some("/apps:/"));
        assert_eq!(path_var(), "/apps:/");
        let snap = snapshot();
        setenv("X", ""); setenv("Y", "2"); set_cwd("/");
        assert_eq!(getenv("X"), None);
        assert_eq!(environ_block(), b"PATH=/apps:/\0Y=2\0\0");        // names are upper case
        restore(&snap);
        assert_eq!((cwd(), getenv("X").as_deref(), getenv("Y")), (String::from("/apps"), Some("1"), None));
        import_environ(b"A=b\0c=two words\0\0");
        assert_eq!(environ_block(), b"A=b\0C=two words\0\0");
        setenv("A", ""); setenv("C", ""); assert_eq!(environ_block(), b"\0\0");
        set_status(3); assert_eq!(status(), 3); set_status(0);
        setenv("PATH", ""); assert_eq!(path_var(), "/apps");
        set_cwd("/");
    }
    #[test]
    fn environment_limits() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        import_environ(b"\0\0");
        for i in 0..ENV_MAX { assert!(setenv(&alloc::format!("V{i}"), "1")); }
        assert!(!setenv("ONE_TOO_MANY", "1"));
        assert!(setenv("V0", "changed"));                              // replacing is fine
        assert_eq!(getenv("v0").as_deref(), Some("changed"));
        assert!(setenv("V1", &"x".repeat(400)) && getenv("V1").unwrap().len() == ENV_VALUE_MAX);
        import_environ(b"\0\0");
    }
}
