//! The GUI service in the kernel: glue only. The window system itself is the `nova-wm` crate (window manager,
//! compositor, client tasks, `NovaGui` table, session loop); this module supplies the real platform and the shell command.
//!
//! * `kenv`  (UEFI) the real platform (`Env`): `display::gfx`, console, `services::run_client`, `klog`
//! * the `gui` command and the boot hook (`register`)
//!
//! Interfaces for the rest of the kernel: `table()` (services `gui` field), `register()` (boot), `screen_owned()` (exec
//! must not touch the screen while the desktop owns it).
#[cfg(target_os = "uefi")]
pub mod kenv;
#[cfg(test)]
mod tests;

pub use nova_wm::{install_env, screen_owned, table, Env};
use crate::klog::Fac;
use crate::klog_err;

/// Map the window system's log level to a `klog` record of facility `Gui`.
pub fn log_to_klog(level: nova_wm::Level, msg: core::fmt::Arguments) {
    use crate::klog::{global, Level as K};
    let k = match level {
        nova_wm::Level::Debug => K::Debug, nova_wm::Level::Info => K::Info,
        nova_wm::Level::Warn => K::Warning, nova_wm::Level::Err => K::Error,
    };
    let l = global();
    if l.on(Fac::Gui, k) { l.emit(Fac::Gui, k, msg); }
}

fn c_gui(cx: &mut crate::cmd::Cx, _args: &str) {
    use crate::out;
    let present = matches!(cx.fs.stat("/apps/progman.efi"), Ok(st) if !st.is_dir);
    if !present {
        klog_err!(Fac::Gui, "/apps/progman.efi not found: the desktop cannot start");
        out!(cx.io, "gui: /apps/progman.efi not found (run make disk)\n"); cx.status = 1; return;
    }
    let Some(e) = nova_wm::env() else { out!(cx.io, "gui: no graphics output on this machine\n"); cx.status = 1; return };
    if !e.gfx_open() {
        klog_err!(Fac::Gui, "no graphics output: the desktop cannot start");
        out!(cx.io, "gui: no graphics output on this machine\n"); cx.status = 1; return;
    }
    if nova_wm::session("/apps/progman", "progman") < 0 { out!(cx.io, "gui: could not start Program Manager\n"); cx.status = 1; }
    e.gfx_close();
    crate::klog::global().flush();
}

/// Register the `gui` command and install the real platform (boot step).
pub fn register() {
    #[cfg(target_os = "uefi")]
    install_env(&kenv::KERNEL_ENV);
    use crate::cmd::{self, Command};
    cmd::register_all("gui", &[Command { name: "gui", group: Some("System"), usage: "gui",
        help: "open the desktop: Program Manager + windows (mouse + keyboard)", run: c_gui }]);
}
