//! code: the Nova code editor (`code <file.rs>`: F5 builds with nrc and runs, F6 builds, F1 help). The logic is in `code-core`.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use code_core::Runner;
use nova_gui::uefi::console_window;
use nova_rt::fs::UefiFs;
use nova_rt::nova_main;
use nova_tui::keys::Key;
use nova_tui::platform::Platform;
use nova_tui::uefi::UefiPlatform;
use nova_tui::Console;

/// Commands go to the shell's `run_command` with their console output captured.
struct ShellRunner;

impl Runner for ShellRunner {
    fn exec(&mut self, line: &str) -> (i32, Vec<u8>) {
        match nova_rt::svc::run_command(line, None, None, None, true) {
            Some(o) => (o.status, o.out),
            None => (127, b"cannot run commands here (no kernel services)\n".to_vec()),
        }
    }
}

fn go<P: Platform>(mut console: Console<P>, args: &[String]) -> usize {
    let mut fs = UefiFs::new();
    let exit = code_core::run(&mut console, &mut fs, &mut ShellRunner, args);
    console.close();
    if !exit.message.is_empty() { nova_rt::println!("{}", exit.message); }
    exit.status as usize
}

fn main(args: &[String]) -> usize {
    match console_window("Code", Key::F(10).to_raw()) {
        Some(p) => go(Console::new(p), args),
        None => go(Console::new(UefiPlatform::new()), args),
    }
}

nova_main!(main);
