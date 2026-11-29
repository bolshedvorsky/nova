//! rsystest: run `rsystest` at the Nova prompt (it starts /apps/rhello, which exits with 0x2b, and works in a scratch
//! directory `rtest_d` in the current directory, removed again). Exit 0 only if every check passed. Run it twice.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use nova_rt::fs::UefiFs;
use nova_rt::{nova_main, svc};
use rsystest_core::{Config, LogRec, Output, Sys};

/// The services protocol through the safe wrappers of nova-rt.
struct Kernel;

impl Sys for Kernel {
    fn version(&mut self) -> u32 { svc::version() }
    fn context(&mut self) -> Option<(String, Vec<(String, String)>)> { svc::context() }
    fn run_command(&mut self, line: &str, cwd: Option<&str>, env: Option<&[u8]>, capture: bool) -> Option<Output> {
        svc::run_command(line, cwd, env, None, capture).map(|o| Output { status: o.status, out: o.out })
    }
    fn spawn(&mut self, path: &str, cmdline: &str, capture: bool) -> Result<(u64, Vec<u8>), i32> { svc::spawn(path, cmdline, None, None, capture) }
    fn shell_getcwd(&mut self) -> Option<String> { svc::shell_getcwd() }
    fn shell_getenv(&mut self, name: &str) -> Option<String> { svc::shell_getenv(name) }
    fn shell_setenv(&mut self, name: &str, value: Option<&str>) -> i32 { svc::shell_setenv(name, value) }
    fn shell_environ(&mut self) -> Vec<(String, String)> { svc::shell_environ() }
    fn disk_rescan(&mut self) { svc::disk_rescan() }
    fn ms(&mut self) -> u64 { nova_rt::ms() }
    fn pointer(&mut self) -> Option<(u32, u32, u32)> { svc::pointer() }
    fn log_write(&mut self, facility: &str, level: i32, msg: &str) -> i32 { svc::log_write(facility, level, msg) }
    fn log_read(&mut self, cursor: u64, max: usize) -> Option<(Vec<LogRec>, u64)> {
        let (v, next) = svc::log_read(cursor, max)?;
        Some((v.iter().map(|e| LogRec { seq: e.seq, level: e.level, text: svc::entry_text(e) }).collect(), next))
    }
    fn log_get_level(&mut self, facility: &str) -> i32 { svc::log_get_level(facility) }
    fn log_facility(&mut self, index: u32) -> Option<String> { svc::log_facility(index) }
}

fn main(_args: &[String]) -> usize {
    let mut fs = UefiFs::new();
    rsystest_core::run_all(&mut Kernel, &mut fs, &Config::default(), &mut |s| nova_rt::print!("{}", s))
}

nova_main!(main);
