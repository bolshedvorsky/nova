//! The real platform of the GUI service (UEFI only): time from the kernel clock, graphics and input from `display::gfx`,
//! client programs through `services::run_client`, console commands through the shell.
use nova_wm::{Env, Level};
use crate::display::gfx;
use crate::{console, platform};

/// The serial port while the desktop session owns it (the host clipboard bridge).
#[cfg(target_os = "uefi")]
static SERIAL: nova_kbase::Global<Option<nova_rt::devices::SerialPort>> = nova_kbase::Global::new(None);

pub struct KernelEnv;
pub static KERNEL_ENV: KernelEnv = KernelEnv;

impl Env for KernelEnv {
    fn ms(&self) -> u32 { platform::ms64() as u32 }
    #[cfg(target_os = "uefi")]
    fn heap_kb(&self) -> (u32, u32) { let (u, p) = nova_rt::heap_stats(); ((u / 1024) as u32, (p / 1024) as u32) }
    fn sleep(&self, ms: u32) { console::sleep_ms(ms); }
    fn gfx_open(&self) -> bool { gfx::open().is_some() }
    fn gfx_close(&self) { gfx::close(); }
    fn desktop_size(&self) -> (i32, i32) { gfx::desktop_size().unwrap_or((640, 400)) }
    fn present(&self, frame: &[u32]) { gfx::present(frame); }
    fn pointer(&self) -> Option<(i32, i32, u32)> { gfx::pointer() }
    fn wheel(&self) -> i32 { crate::tablet::take_wheel() }
    fn key_poll(&self) -> Option<(u16, u16)> { gfx::key_poll() }
    #[cfg(target_os = "uefi")]
    fn host_attach(&self) -> bool {
        let ports = nova_rt::devices::serial_ports();
        let Some(p) = ports.into_iter().next() else { return false };
        let st = p.take_over();
        if st != 0 { return false; }
        SERIAL.with(|s| *s = Some(p));
        true
    }
    #[cfg(target_os = "uefi")]
    fn host_detach(&self) { SERIAL.with(|s| if let Some(p) = s.take() { p.give_back(); }); }
    #[cfg(target_os = "uefi")]
    fn host_read(&self, buf: &mut [u8]) -> usize { SERIAL.with(|s| s.as_ref().and_then(|p| p.read(buf).ok()).unwrap_or(0)) }
    #[cfg(target_os = "uefi")]
    fn host_write(&self, data: &[u8]) {
        SERIAL.with(|s| if let Some(p) = s.as_ref() {
            let mut d = data;
            let mut tries = 0;
            while !d.is_empty() && tries < 200 {
                match p.write(d) { Ok(n) if n > 0 => d = &d[n.min(d.len())..], _ => tries += 1 }
            }
        });
    }
    fn run_program(&self, path: &str, cmdline: &str) -> i32 { crate::services::run_client(path, cmdline) }
    fn console_run(&self, cmd: &str) -> i32 { crate::boot::run_command_ex(cmd, None, false).0 }
    fn console_print(&self, s: &str) { console::puts(s); }
    fn console_wait_key(&self) { console::read_key(); }
    fn log(&self, level: Level, msg: core::fmt::Arguments) { super::log_to_klog(level, msg); }
    fn log_flush(&self) { crate::klog::global().flush(); }
}
