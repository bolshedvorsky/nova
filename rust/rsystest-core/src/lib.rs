//! rsystest: a conformance self-test for the Rust runtime on Nova, in the spirit of examples/posixtest.c + libctest.c.
//! Prints `PASS group` / `FAIL group` (with `    FAIL line N: expr` lines before it) and a final
//! `N checks, M failed: ALL PASSED`; the program exits 0 only if every check passed.
//!
//! The checks run against two traits: `Sys` (the kernel's services protocol) and `nova_fs::Fs` (files). On the VM the real
//! implementations are plugged in (`apps/rsystest`); the host tests use `StdFs` on a temp directory and a fake `Sys`.
#![no_std]
extern crate alloc;

mod alloc_fmt;
mod files;
mod services;
mod sys;
mod tester;

pub use sys::{LogRec, Output, Sys};
pub use tester::Tester;

use nova_fs::Fs;

/// Where the test finds its helpers.
pub struct Config {
    /// scratch directory (relative to the current directory), removed again
    pub scratch: &'static str,
    /// a sample program that prints its argv and exits with `hello_status`
    pub hello: &'static str,
    pub hello_status: u64,
}

impl Default for Config { fn default() -> Self { Config { scratch: "rtest_d", hello: "/apps/rhello", hello_status: 0x2b } } }

/// Run every group; returns the exit status (0 = all passed). `say` receives the output text.
pub fn run_all<S: Sys, F: Fs>(sys: &mut S, fs: &mut F, cfg: &Config, say: &mut dyn FnMut(&str)) -> usize {
    let mut t = Tester::new(say);
    alloc_fmt::allocator(&mut t);
    alloc_fmt::formatting(&mut t);
    alloc_fmt::collections(&mut t);
    services::args(&mut t);
    services::context_and_env(&mut t, sys);
    services::commands(&mut t, sys, cfg);
    services::spawning(&mut t, sys, cfg);
    services::log(&mut t, sys);
    services::pointer_and_clock(&mut t, sys);
    files::basic(&mut t, fs, cfg);
    files::directories(&mut t, fs, cfg);
    files::big_file(&mut t, fs, cfg);
    files::rescan(&mut t, sys, fs, cfg);
    t.finish()
}
