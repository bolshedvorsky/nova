//! edit: the blue editor (`edit <file>`: Ctrl-S save, Ctrl-Q quit, F1 help). The logic is in `edit-core`.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_rt::fs::UefiFs;
use nova_rt::nova_main;
use nova_gui::uefi::console_window;
use nova_tui::keys::Key;
use nova_tui::platform::Platform;
use nova_tui::uefi::UefiPlatform;
use nova_tui::Console;

fn go<P: Platform>(mut console: Console<P>, args: &[String]) -> usize {
    let mut fs = UefiFs::new();
    let exit = edit_core::run(&mut console, &mut fs, args, edit_core::Style::Edit);
    console.close();                         // blank framebuffer, firmware cursor on: the shell prompt comes back clean
    if !exit.message.is_empty() { nova_rt::println!("{}", exit.message); }
    exit.status as usize
}

fn main(args: &[String]) -> usize {
    match console_window("Editor", Key::F(10).to_raw()) {
        Some(p) => go(Console::new(p), args),
        None => go(Console::new(UefiPlatform::new()), args),
    }
}

nova_main!(main);
