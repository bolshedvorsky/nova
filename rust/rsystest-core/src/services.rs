//! argv splitting, the services protocol (context, shell cwd/env, commands, spawn), the kernel log, pointer and clock.
use crate::sys::Sys;
use crate::tester::Tester;
use crate::{check, check_eq, Config};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::args::{parse_args, quote_arg};

fn text(b: &[u8]) -> String { String::from_utf8_lossy(b).into_owned() }

fn env_block(vars: &[(&str, &str)]) -> Vec<u8> {
    let mut b = Vec::new();
    for (k, v) in vars { b.extend_from_slice(k.as_bytes()); b.push(b'='); b.extend_from_slice(v.as_bytes()); b.push(0); }
    b.push(0);
    b
}

pub fn args(t: &mut Tester) {
    t.begin("argv parsing");
    check_eq!(t, parse_args("prog a  b"), ["prog", "a", "b"]);
    check_eq!(t, parse_args("prog \"two words\" x\"y z\"w \"\" last"), ["prog", "two words", "xy zw", "", "last"]);
    check_eq!(t, parse_args("   "), Vec::<String>::new());
    check_eq!(t, parse_args("\"open"), ["open"]);
    check_eq!(t, parse_args(&format!("p {} {}", quote_arg("a b"), quote_arg(""))), ["p", "a b", ""]);
    t.end();
}

pub fn context_and_env<S: Sys>(t: &mut Tester, sys: &mut S) {
    t.begin("services: context, cwd, environment");
    check!(t, sys.version() >= 4);
    // the program's context is a COPY of the shell's directory and `set` variables taken when the program started (empty
    // environment by default on Nova): later shell_setenv calls change the live shell, never this copy
    check!(t, sys.shell_setenv("RTEST_CTX", Some("snapshot")) == 0);
    match sys.context() {
        Some((cwd, env)) => {
            check!(t, cwd.starts_with('/'));
            check_eq!(t, sys.shell_getcwd().as_deref(), Some(cwd.as_str()));
        }
        None => check!(t, false),
    }
    // the shell's live variables: set, read back, list, remove (and put back what was there)
    let old = sys.shell_getenv("RTEST_VAR");
    check!(t, sys.shell_setenv("RTEST_VAR", Some("from-rsystest")) == 0);
    check_eq!(t, sys.shell_getenv("RTEST_VAR").as_deref(), Some("from-rsystest"));
    check!(t, sys.shell_environ().iter().any(|(k, v)| k == "RTEST_VAR" && v == "from-rsystest"));
    check!(t, sys.shell_setenv("RTEST_VAR", None) == 0);
    check_eq!(t, sys.shell_getenv("RTEST_VAR"), None);
    if let Some(v) = old { sys.shell_setenv("RTEST_VAR", Some(&v)); }
    sys.shell_setenv("RTEST_CTX", None);
    t.end();
}

pub fn commands<S: Sys>(t: &mut Tester, sys: &mut S, _cfg: &Config) {
    t.begin("services: run_command with capture");
    match sys.run_command("echo hello from rsystest", None, None, true) {
        Some(o) => { check!(t, o.status == 0); check!(t, text(&o.out).starts_with("hello from rsystest")); }
        None => check!(t, false),
    }
    // the explicit environment of the call wins over the shell's
    let env = env_block(&[("RTEST_X", "explicit")]);
    match sys.run_command("echo %RTEST_X%", None, Some(&env), true) {
        Some(o) => check!(t, o.status == 0 && text(&o.out).starts_with("explicit")),
        None => check!(t, false),
    }
    match sys.run_command("no-such-command-rsystest", None, None, true) { Some(o) => check_eq!(t, o.status, 127), None => check!(t, false) }
    t.end();
}

pub fn spawning<S: Sys>(t: &mut Tester, sys: &mut S, cfg: &Config) {
    t.begin("services: spawn");
    let cmdline = format!("rhello {} plain {}", quote_arg("two words"), quote_arg(""));
    match sys.spawn(cfg.hello, &cmdline, true) {
        Ok((status, out)) => {
            let o = text(&out);
            check_eq!(t, status, cfg.hello_status);
            check!(t, o.contains("argc = 4"));
            check!(t, o.contains("argv[1] = \"two words\"") && o.contains("argv[2] = \"plain\"") && o.contains("argv[3] = \"\""));
        }
        Err(e) => { t.check_eq(e, 0, "spawn of the sample program", line!()); }
    }
    match sys.spawn("/apps/does-not-exist", "x", true) { Err(e) => check_eq!(t, e, -2), Ok(_) => check!(t, false) }
    t.end();
}

pub fn log<S: Sys>(t: &mut Tester, sys: &mut S) {
    t.begin("kernel log");
    let marker = format!("rsystest: log write check {}", sys.ms());
    check!(t, sys.log_facility(0).is_some());
    check!(t, sys.log_write("app", 3, &marker) == 0);
    check!(t, sys.log_write("app", 9, "bad level") < 0);
    let (mut cursor, mut found, mut rounds) = (0u64, 0, 0);
    while rounds < 1000 {
        rounds += 1;
        match sys.log_read(cursor, 8) {
            Some((recs, next)) => {
                if recs.is_empty() { break; }
                found += recs.iter().filter(|r| r.text.contains(&marker)).count();
                cursor = next;
            }
            None => { check!(t, false); break; }
        }
    }
    check_eq!(t, found, 1);
    check!(t, sys.log_get_level("app") >= 0 && sys.log_get_level("nosuch") < 0);
    t.end();
}

pub fn pointer_and_clock<S: Sys>(t: &mut Tester, sys: &mut S) {
    t.begin("pointer + clock");
    // the tablet may be absent (then None); when present the coordinates are in 0..32767
    if let Some((x, y, b)) = sys.pointer() { check!(t, x <= 32767 && y <= 32767 && b < 8); }
    let t0 = sys.ms();
    let mut t1 = t0;
    for _ in 0..2_000_000u32 { t1 = sys.ms(); if t1 >= t0 + 20 { break; } }
    check!(t, t1 >= t0 + 20 || t1 > t0);
    check!(t, sys.ms() >= t1);
    t.end();
}
