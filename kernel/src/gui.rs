//! The GUI service of the Rust kernel (phase 5C; port of src/gui/{wm,task,gui}.c). A system service, not an app: the
//! desktop clients (Program Manager, Clock, Calculator, Terminal, Log Console; C and Rust) are separate programs that talk
//! to it through the `NovaGui` table of `Services.gui` (`libs/libc/include/nova/gui.h`).
//!
//! * `wm`      window manager + compositor + pointer/keyboard router (pure; frames drawn with `nova_gui::Look`, the same
//!             Win 3.1 code the Rust clients use, so there is no third copy of the 2D layer; the 5x7 font is nova-tui's)
//! * `task`    AArch64 coroutines (2 MiB stacks) so clients can block in `wait_event`
//! * `service` the table, the client tasks, the session loop, the `gui` command, the `Env` platform seam
//! * `kenv`    (UEFI) the real platform: `display::gfx`, console, `services::run_client`
//!
//! Interfaces for the rest of the kernel: `table()` (services `gui` field), `register()` (boot), `screen_owned()` (exec
//! must not touch the screen while the desktop owns it).
pub mod task;
pub mod wm;
pub mod service;
#[cfg(target_os = "uefi")]
pub mod kenv;
#[cfg(test)]
mod tests;

pub use service::{install_env, screen_owned, table, Env};

/// Register the `gui` command and install the real platform (boot step).
pub fn register() {
    #[cfg(target_os = "uefi")]
    install_env(&kenv::KERNEL_ENV);
    service::register_command();
}
