//! MiniC for Nova in Rust: the compiler + VM (`compiler`, `vm`, port of apps/cc/cc.c) and the `cc` / `run` driver (`driver`,
//! port of apps/cc/ccmain.c). Generic over the console (`Host`) and the file system (`nova_fs::Fs`), so the programs
//! `rcc.efi` / `rrun.efi` and the host tests share all logic.
#![no_std]
extern crate alloc;

pub mod compiler;
pub mod driver;
pub mod host;
mod vm;

pub use compiler::{compile, CompileError, Program};
pub use driver::cc_main;
pub use host::{Host, PlatformHost, ERROR_ATTR};
