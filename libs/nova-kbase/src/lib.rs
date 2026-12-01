//! `nova-kbase`: the small foundations the kernel and the window system (`nova-wm`) both stand on, so neither has to
//! depend on the other.
//!
//! * `global`  `Global<T>`: the one pattern for global state in a single-threaded kernel
//! * `task`    AArch64 coroutines (asymmetric: a scheduler resumes a task, the task yields back); also owns the context switch
//! * `thread`  cooperative threads (symmetric, run queue) with `Semaphore`, `Lock` and `Condvar`
#![cfg_attr(not(test), no_std)]
extern crate alloc;
#[cfg(test)]
extern crate std;

pub mod global;
pub mod task;
pub mod thread;

pub use global::Global;
