//! Nova's shell: a POSIX-style language (quoting, variables, `$(...)`, `$((...))`, globs, pipes, redirections, `&& ||`,
//! `if for while until case`, functions, scripts). What runs commands and holds files and variables is a [`Host`], so the
//! language is tested on the Mac and the kernel supplies the real thing.
//!
//! Differences from POSIX, because Nova has no processes: every variable is part of the environment (`export` changes
//! nothing), a pipeline runs one stage after the other, `$(...)` runs in the shell itself, there are no background jobs and
//! only one output stream (`2>` is accepted and ignored).
#![cfg_attr(not(test), no_std)]
extern crate alloc;

mod arith;
mod interp;
mod lex;
mod parse;
mod test_cmd;

pub use interp::{wild, Flow, Shell};
pub use lex::Error;
pub use parse::parse;

use alloc::string::String;
use alloc::vec::Vec;

pub trait Host {
    fn var(&mut self, name: &str) -> Option<String>;
    /// `None` removes the variable. False when there is no room.
    fn set_var(&mut self, name: &str, value: Option<&str>) -> bool;
    fn vars(&mut self) -> Vec<(String, String)>;
    /// (name, is a directory) of every entry of a directory given as typed ("" = the current one).
    fn list(&mut self, dir: &str) -> Vec<(String, bool)>;
    /// `Some((is a directory, size))` when the path exists.
    fn stat(&mut self, path: &str) -> Option<(bool, u64)>;
    fn read_file(&mut self, path: &str) -> Option<Vec<u8>>;
    fn write_file(&mut self, path: &str, data: &[u8], append: bool) -> bool;
    /// Run a command that is not built into the shell. With `capture` its output is returned, else it goes to the screen.
    fn command(&mut self, argv: &[String], stdin: Option<&[u8]>, capture: bool) -> (i32, Vec<u8>);
    /// Output of the shell itself that is not captured.
    fn print(&mut self, text: &[u8]);
    fn interrupted(&mut self) -> bool { false }
}

#[cfg(test)]
mod tests;
