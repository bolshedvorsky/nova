//! terminal: the windowed Terminal as a client of the GUI service (Rust). The logic is in `nova-clients`.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_clients::terminal::Terminal;
use nova_clients::{no_desktop, no_service, run};
use nova_gui::uefi::{UefiGui, UefiHost};
use nova_rt::{nova_main, println};

fn main(args: &[String]) -> usize {
    let Some(mut gui) = UefiGui::connect() else { println!("{}", no_service("terminal")); return 1 };
    let Ok(mut app) = Terminal::open(&mut gui, UefiHost::new()) else { println!("{}", no_desktop("terminal")); return 1 };
    if args.len() > 1 { app.start_command(&mut gui, &args[1..].join(" ")); }    // `terminal <command>`: run it, stay open
    run(&mut gui, &mut app);
    0
}

nova_main!(main);
