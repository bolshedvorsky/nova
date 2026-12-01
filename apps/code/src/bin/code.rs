//! code: the Nova code editor, a client of the GUI service (`code <file.rs>`; Run builds with nrc and runs). The logic is in `code-core`.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use code_core::{CodeApp, Runner};
use nova_clients::{no_service, run};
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
    let Some(mut gui) = UefiGui::connect() else { println!("{}", no_service("code")); return 1 };
    let name = args.get(1).map(String::as_str).unwrap_or("");
    let mut app = match CodeApp::open(&mut gui, UefiFs::new(), ShellRunner, name) {
        Ok(a) => a,
        Err(m) => { println!("code: {}", m); return 1 }
    };
    run(&mut gui, &mut app);
    0
}

nova_main!(main);
