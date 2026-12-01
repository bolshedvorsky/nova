//! code: the Nova code editor, a client of the GUI service (`code <file.rs>`; Run builds with nrc and runs). The logic is in `code-core`.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use code_core::{CodeApp, Runner};
use nova_clients::start;
use nova_gui::uefi::UefiGui;
use nova_rt::fs::UefiFs;
use nova_rt::{nova_main, println};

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

fn main(args: &[String]) -> usize {
    let name = args.get(1).cloned().unwrap_or_default();
    match start(UefiGui::connect(), "code", |gui| CodeApp::open(gui, UefiFs::new(), ShellRunner, &name)) {
        Ok(()) => 0,
        Err(m) => { println!("code: {}", m); 1 }
    }
}

nova_main!(main);
