//! rnc: Nova Commander in Rust (`rnc [directory]`). The logic is in `rnc-core`; this program plugs in the firmware
//! file system, the services protocol and the software console that fills the whole screen at any resolution.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_rt::fs::{UefiFs, UefiSpawn};
use nova_rt::nova_main;
use nova_tui::uefi::UefiPlatform;
use nova_tui::Console;

fn main(args: &[String]) -> usize {
    let mut console = Console::new(UefiPlatform::new());
    let mut fs = UefiFs::new();
    let mut spawn = UefiSpawn::new();
    let status = rnc_core::run(&mut console, &mut fs, &mut spawn, args);
    console.close();                        // blank framebuffer, firmware cursor on: the shell prompt comes back clean
    status as usize
}

nova_main!(main);
