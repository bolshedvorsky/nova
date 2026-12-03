//! `nova-wm`: the Nova window system, free of kernel dependencies. The kernel hosts it today (`kernel/src/gui` is only the
//! glue: the real `Env`, the `gui` command, the boot hook); the aim is a standalone resident image that registers itself.
//! Client programs (Program Manager, Clock, ...) talk to it through the `NovaGui` table of `Services.gui`
//! (`libs/libc/include/nova/gui.h`).
//!
//! * `wm`      window manager + compositor + pointer/keyboard router (pure; frames drawn with `nova_gui::Look`)
//! * `service` the table, the client tasks, the session loop and the `Env` platform seam (time, graphics, input, running
//!             programs, console, log, host serial port) that the host implements
//! * `bridge`  the host clipboard bridge protocol (pure; carried over the serial port by the `Env`)
#![cfg_attr(not(test), no_std)]
extern crate alloc;
#[cfg(test)]
extern crate std;

/// `wm_log!(Debug, "fmt", args)`: a log record through the installed `Env`.
macro_rules! wm_log {
    ($lvl:ident, $($a:tt)*) => { $crate::service::log($crate::service::Level::$lvl, format_args!($($a)*)) };
}

pub mod wm;
pub mod service;
pub mod bridge;

pub use service::{abort_current_task, current_task, kill_task, env, install_env, screen_owned, session, table, table_ref, with_wm, Env, Level, MAXTASK};
