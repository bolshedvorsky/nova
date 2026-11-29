//! HOME OF THE PHASE-5 "GUI SERVICE" AGENT.
//!
//! Intended content (port of src/gui/*): the window manager, compositor, pointer/key router and coroutine tasks, the
//! `gui` command (a desktop session) and the `NovaGui` function table that the services protocol's `gui` field points to
//! (`libs/libc/include/nova/gui.h`, `nova_sys` GUI structs).
//!
//! Interfaces the rest of the kernel relies on:
//! * `pub fn table() -> *mut core::ffi::c_void`: the `NovaGui` table (null until implemented; `services.rs` publishes it).
//! * `pub fn register()`: registers the `gui` command (`cmd::register_all("gui", ..)`), called from `boot`.
//! * input comes from `console::key_poll` and `tablet::latest()`; the screen is the GOP framebuffer (`display`).
//! * `gui_run_program(path, cmdline)`: clients are started with `exec::spawn_program`.
use core::ffi::c_void;

/// The GUI function table for the services protocol. TODO(phase5): null means "no GUI service in this kernel".
pub fn table() -> *mut c_void { core::ptr::null_mut() }

/// Register the GUI commands. TODO(phase5): none yet.
pub fn register() {}
