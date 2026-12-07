//! Boot sequence of the kernel (port of `efi_main` in kernel.c), in the same order and with the same log messages:
//! klog init, watchdog off, console, disk, volume census, log file (nova.ini keys, rotation), USB tablet, saved resolution,
//! banner, command registration, services protocol, autoexec hook, "boot complete", then the shell loop.
//! `store::fs()` (the RAM store mirrored to the volume) is the `Fs` the shell hands to commands.
use crate::cmd::Cx;
use crate::console::{self, Console};
use crate::io::Io;
use crate::klog::{self, Fac};
use crate::lineedit::History;
use crate::{cmd, disk, display, dos, logfile, platform, services, shell, store, tablet, version};
use crate::{klog_info, klog_warn};
use nova_sys::Handle;

fn banner(io: &mut dyn Io) {
    io.set_color(0x0B);
    io.write_str("\n _   _   ___  __     __    _    \n| \\ | | / _ \\ \\ \\   / /   / \\   \n|  \\| || | | | \\ \\ / /   / _ \\  \n| |\\  || |_| |  \\ V /   / ___ \\ \n|_| \\_| \\___/    \\_/   /_/   \\_\\\n\n");
    io.reset_color();
    io.write_str(&version::banner_line());
    io.write_str("\n\n");
}

/// Run one command line on the real console and the store (the `run_command` service): optional stdin text, output
/// captured when `capture` (returned), else printed. Also runs `f` with the store as `Fs` (cwd checks of the services).
pub fn run_command_ex(line: &str, input: Option<&[u8]>, capture: bool) -> (i32, alloc::vec::Vec<u8>) {
    let (mut io, mut fs) = (Console, store::fs());
    let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 };
    let (status, mut text) = dos::run_ex(&mut cx, line, input, capture);
    store::sync();                                       // commands of programs and the desktop reach the disk too
    if let Some(t) = store::new_warning() {
        if capture { text.extend_from_slice(t.as_bytes()); } else { cx.io.write_str(&t); }
    }
    (status, text)
}

/// Run `f` with the shell's volume (the store): what the services use for path checks.
pub fn with_fs<R>(f: impl FnOnce(&mut dyn nova_fs::Fs) -> R) -> R { let mut fs = store::fs(); f(&mut fs) }

/// Where the kernel itself is loaded.
fn image_range(image: Handle) -> (u64, u64) {
    let mut p: *mut core::ffi::c_void = core::ptr::null_mut();
    // SAFETY: the loaded-image protocol of our own image.
    unsafe {
        if (nova_rt::boot_services().handle_protocol)(image, &nova_sys::LOADED_IMAGE_GUID, &mut p) != nova_sys::SUCCESS || p.is_null() { return (0, 0); }
        let li = &*(p as *const nova_sys::LoadedImage);
        (li.image_base as u64, li.image_size as u64)
    }
}

/// The kernel: boot, then the shell until `exit`. The return value is the status handed back to the firmware.
pub fn run(image: Handle) -> usize {
    let boot_t0 = platform::ms64();
    let log = klog::global();
    log.init(Some(platform::ms64));                          // first thing: every later step can log
    let st = nova_rt::system_table();
    klog_info!(Fac::Kernel, "{}", version::start_message(st.hdr.revision));
    // SAFETY: SetWatchdogTimer(0, 0, 0, NULL) disables the firmware's 5 minute reboot timer.
    unsafe { (nova_rt::boot_services().set_watchdog_timer)(0, 0, 0, core::ptr::null()); }
    console::cursor(true);
    console::clear();
    let have_disk = disk::init(image);
    store::load();
    store::ensure_layout();                                  // /bin /etc /root /tmp /usr /var/log: before the log file and nova.ini are used
    let ini = store::read_ini();
    logfile::global().init(log, platform::system_volume(), &ini, logfile::sink);   // /etc/nova.ini log keys, /var/log/nova.log rotation, first flush
    store::seed();                                           // sample files (hello.rs, fib.rs, demo.bat ...), the user's versions win
    // the firmware reads the serial port as a second keyboard: whatever the Mac sends (the clipboard daemon's pings) would
    // be typed into the shell. Take the port for good; the desktop's bridge and `sertx` use it directly.
    if let Some(port) = nova_rt::devices::serial_ports().into_iter().next() {
        if port.take_over() == 0 { klog_info!(Fac::Kernel, "serial port taken from the firmware console"); }
    }
    console::install_ctrl_c();
    crate::cpu::install();                                    // privilege level and power control of this machine
    crate::fault::install();                                 // a faulting program ends, the system stays
    crate::guard::install();                                 // stray writes into the kernel fault instead of breaking it
    crate::turn::install();                                  // a program that sleeps in the desktop lets the others run
    crate::preempt::install();                               // a program that never lets go can still be stopped
    crate::smp::install();                                   // the other cores, for computing
    tablet::start();                                         // USB tablet: read it ourselves, programs get it via the services protocol
    display::apply_saved(&ini);                              // the resolution chosen with `mode`, before anything is drawn
    crate::textcon::install(&ini);                           // our own ConOut: the whole screen at any resolution
    console::cursor(true);
    let mut io = Console;
    banner(&mut io);
    if !have_disk { io.set_color(0x0E); io.write_str("note: no writable disk found - files are RAM only.\n\n"); io.reset_color(); }
    // registration in the C kernel's module order (core, dos, exec, display, gui, log): `help` and `mods` list them so
    crate::builtins::register();
    dos::register();
    display::register();
    crate::gui::register();
    crate::logcmd::register();
    crate::registry::register_command();
    crate::ps::register_command();
    crate::trace::register_command();
    store::register_command();
    store::apply_cache_setting(&ini);
    dos::set_runner(crate::exec::device_runner);
    klog_info!(Fac::Kernel, "{} modules, {} commands registered", cmd::module_count(), cmd::count());
    crate::entropy::install();
    crate::trace::configure(&ini);
    let (base, size) = image_range(image);
    crate::trace::start(base, size);
    services::install();
    crate::reclaim::install();                               // what a killed program held is given back
    let mut fs = store::fs();
    dos::set_cwd("/root"); dos::setenv("HOME", "/root"); dos::setenv("USER", "root"); dos::setenv("PATH", "/bin");   // the one user is root: the shell starts in its home
    dos::profile(&mut Cx { io: &mut io, fs: &mut fs, status: 0 });         // runs /etc/profile when it exists
    dos::run_startup(&mut Cx { io: &mut io, fs: &mut fs, status: 0 }, &ini);   // /etc/nova.ini startup=<command>
    store::sync();
    store::rescan();                                         // a startup program (the desktop) may have changed files
    klog_info!(Fac::Kernel, "boot complete after {} ms, shell ready", platform::ms64() - boot_t0);
    log.flush();
    let mut hist = History::new();
    shell::run_loop(&mut io, &mut fs, &mut hist);
    klog_warn!(Fac::Kernel, "shell exited: returning to the firmware");
    log.flush();
    store::sync();
    crate::textcon::uninstall();
    crate::smp::uninstall();
    crate::preempt::uninstall();
    0
}
