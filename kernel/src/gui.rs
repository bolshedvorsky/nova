//! The kernel's side of the desktop. The window system is not part of the kernel: it is the program `/bin/desktop`
//! (`apps/desktop`, built on the `nova-wm` crate). The kernel provides the hooks (`nova_sys::desktop::Host`), the `gui`
//! command that runs the program, and passes the window service it publishes on to client programs.
//!
//! * `host`  (UEFI) the hook table: graphics, input, programs, console, log, host serial port
//!
//! Interfaces for the rest of the kernel: `register()` (boot), `screen_owned()` (exec must not touch the screen while
//! the desktop owns it).
#[cfg(target_os = "uefi")]
pub mod host;
#[cfg(test)]
mod tests;

use crate::klog::Fac;
use crate::klog_err;
use core::sync::atomic::{AtomicBool, Ordering};

static SCREEN_OWNED: AtomicBool = AtomicBool::new(false);
pub fn screen_owned() -> bool { SCREEN_OWNED.load(Ordering::Relaxed) }

/// A desktop log record (level 0 debug .. 3 error) as a `klog` record of facility `Gui`.
pub fn log_to_klog(level: u32, msg: core::fmt::Arguments) {
    use crate::klog::{global, Level as K};
    let k = match level { 0 => K::Debug, 1 => K::Info, 2 => K::Warning, _ => K::Error };
    let l = global();
    if l.on(Fac::Gui, k) { l.emit(Fac::Gui, k, msg); }
}

fn c_gui(cx: &mut crate::cmd::Cx, _args: &str) {
    use crate::out;
    #[cfg(target_os = "uefi")]
    if let Err(why) = host::run_desktop() {
        klog_err!(Fac::Gui, "the desktop did not run: {}", why);
        out!(cx.io, "gui: {}\n", why); cx.status = 1;
    }
    #[cfg(not(target_os = "uefi"))]
    { klog_err!(Fac::Gui, "no desktop on the host"); out!(cx.io, "gui: no graphics output on this machine\n"); cx.status = 1; }
}

/// Register the `gui` command and publish the desktop hooks (boot step).
pub fn register() {
    #[cfg(target_os = "uefi")]
    host::install();
    use crate::cmd::{self, Command};
    cmd::register_all("gui", &[Command { name: "gui", group: Some("System"), usage: "gui",
        help: "open the desktop: taskbar, Nova menu and windows (mouse + keyboard)", run: c_gui }]);
}
