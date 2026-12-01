//! `nova-kbase`: the small foundations the kernel and the window system (`nova-wm`) both stand on, so neither has to
//! depend on the other.
//!
//! * `global`  `Global<T>`: the one pattern for global state in a single-threaded kernel
//! * `acct`    per-task resource counters (cpu time, disk and network traffic) for the Activity Monitor
//! * `ctx`     the AArch64 context switch
//! * `thread`  cooperative threads with `Semaphore`, `Lock` and `Condvar`; run-queue scheduling (`yield_now`, `block`) and
//!             directed coroutine-style scheduling (`spawn_parked`, `resume`, `yield_to_parent`) that the GUI service uses for
//!             its client tasks (deterministic slot order, which the C-service goldens depend on)
#![cfg_attr(not(test), no_std)]
extern crate alloc;
#[cfg(test)]
extern crate std;

pub mod acct;
pub mod global;
pub mod ctx;
pub mod thread;

pub use global::Global;
