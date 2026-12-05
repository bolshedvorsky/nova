//! nova-kernel: the Nova kernel in Rust (phase 4 skeleton). Module map, ownership of global state, call rules and how to
//! add a command or a service function: docs/KERNEL.md.
//!
//! The crate is a library (everything testable on the Mac with `cargo test -p nova-kernel`) plus the binary
//! `nova-kernel` (`src/main.rs`, only the UEFI entry). Code that touches the firmware lives in modules/blocks gated with
//! `#[cfg(target_os = "uefi")]`; everything else is plain `core`/`alloc` and runs under host tests.
#![cfg_attr(not(test), no_std)]
extern crate alloc;
#[cfg(test)]
extern crate std;

// ---- foundations (pure)
pub use nova_kbase::global;
pub mod version;
pub mod klog;
pub mod io;
pub mod keys;
pub mod interrupt;
pub mod fault;
pub mod preempt;
pub mod smp;
pub mod cpu;
pub mod turn;
pub mod entropy;
pub mod trace;
pub mod guard;
pub mod ps;
pub mod reclaim;
pub mod lineedit;
pub mod cmd;
pub mod ini;
pub mod memfs;
// ---- logging sinks and command (pure, generic over Volume / Io)
pub mod logfile;
pub mod logcmd;
// ---- shell, programs, services
pub mod shell;
pub mod builtins;
pub mod exec;
pub mod services;
pub mod registry;
pub mod idle;
pub mod tablet;
pub mod platform;
// ---- homes of the phase-5 parts (documented stubs)
pub mod dos;
pub mod store;
pub mod gui;
pub use nova_kbase::thread;
pub mod display;
pub mod textcon;
// ---- firmware-only modules
#[cfg(target_os = "uefi")]
pub mod console;
pub mod disk;
#[cfg(target_os = "uefi")]
pub mod boot;
