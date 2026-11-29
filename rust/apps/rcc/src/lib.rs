//! Shared start-up of `rcc.efi` (compile only) and `rrun.efi` (compile and run): the firmware console for text, colours and
//! keys (`PlatformHost` on `UefiPlatform`, no software console: the C program printed through the firmware console too),
//! the boot volume for files, the kernel log for milestones.
#![no_std]
extern crate alloc;

use alloc::string::String;
use nova_rt::fs::UefiFs;
use nova_tui::uefi::UefiPlatform;
use rcc_core::{cc_main, PlatformHost};

fn log(level: i32, msg: &str) { nova_rt::svc::log_write("app", level, msg); }

/// Returns the exit status the shell shows as `[exit 0x..]`.
pub fn main(args: &[String], do_run: bool) -> usize {
    let mut host = PlatformHost::new(UefiPlatform::new()).with_logger(log);
    let mut fs = UefiFs::new();
    let status = cc_main(&mut host, &mut fs, args, do_run);
    host.flush();
    status as usize
}
