//! redit: the blue editor (`redit <file>`: Ctrl-S save, Ctrl-Q quit, F1 help). The logic is in `redit-core`.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_rt::fs::UefiFs;
use nova_rt::nova_main;
use nova_tui::uefi::UefiPlatform;
use nova_tui::Console;

fn main(args: &[String]) -> usize {
    let mut console = Console::new(UefiPlatform::new());
    let mut fs = UefiFs::new();
    let exit = redit_core::run(&mut console, &mut fs, args, redit_core::Style::Edit);
    console.close();                         // blank framebuffer, firmware cursor on: the shell prompt comes back clean
    if !exit.message.is_empty() { nova_rt::println!("{}", exit.message); }
    exit.status as usize
}

nova_main!(main);
