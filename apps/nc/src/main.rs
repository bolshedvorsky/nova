//! nc: Nova Commander in Rust (`nc [directory]`). The logic is in `nc-core`; this program plugs in the firmware
//! file system, the services protocol and the software console: in a window when a desktop session runs, otherwise on the
//! whole screen at any resolution.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_gui::uefi::console_window;
use nova_rt::fs::{UefiFs, UefiSpawn};
use nova_rt::nova_main;
use nova_tui::keys::Key;
use nova_tui::platform::Platform;
use nova_tui::uefi::UefiPlatform;
use nova_tui::Console;

fn go<P: Platform>(mut console: Console<P>, args: &[String]) -> usize {
    let mut fs = UefiFs::new();
    let mut spawn = UefiSpawn::new();
    let status = nc_core::run(&mut console, &mut fs, &mut spawn, args);
    console.close();                        // blank framebuffer, firmware cursor on: the shell prompt comes back clean
    status as usize
}

fn main(args: &[String]) -> usize {
    match console_window("Commander", Key::F(10).to_raw()) {
        Some(p) => go(Console::new(p), args),
        None => go(Console::new(UefiPlatform::new()), args),
    }
}

nova_main!(main);
