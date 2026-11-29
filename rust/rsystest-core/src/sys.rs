//! The services protocol as the test sees it. `apps/rsystest` implements it with `nova_rt::svc`; the host tests with a fake.
use alloc::string::String;
use alloc::vec::Vec;

pub struct Output { pub status: i32, pub out: Vec<u8> }
#[derive(Clone, Debug)]
pub struct LogRec { pub seq: u64, pub level: u8, pub text: String }

pub trait Sys {
    fn version(&mut self) -> u32;
    /// The context the program started with: (cwd, environment pairs).
    fn context(&mut self) -> Option<(String, Vec<(String, String)>)>;
    fn run_command(&mut self, line: &str, cwd: Option<&str>, env: Option<&[u8]>, capture: bool) -> Option<Output>;
    /// `Ok((exit status, output))` or `Err(-errno)`.
    fn spawn(&mut self, path: &str, cmdline: &str, capture: bool) -> Result<(u64, Vec<u8>), i32>;
    fn shell_getcwd(&mut self) -> Option<String>;
    fn shell_getenv(&mut self, name: &str) -> Option<String>;
    fn shell_setenv(&mut self, name: &str, value: Option<&str>) -> i32;
    fn shell_environ(&mut self) -> Vec<(String, String)>;
    fn disk_rescan(&mut self);
    fn ms(&mut self) -> u64;
    fn pointer(&mut self) -> Option<(u32, u32, u32)>;
    fn log_write(&mut self, facility: &str, level: i32, msg: &str) -> i32;
    /// Up to `max` records with seq >= cursor, and the next cursor; None without a log service.
    fn log_read(&mut self, cursor: u64, max: usize) -> Option<(Vec<LogRec>, u64)>;
    fn log_get_level(&mut self, facility: &str) -> i32;
    fn log_facility(&mut self, index: u32) -> Option<String>;
}
