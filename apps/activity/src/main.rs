//! activity: the Activity Monitor, a client of the GUI service (Rust). The logic is in `nova-clients`.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_clients::activity::Monitor;
use nova_clients::{no_desktop, no_service, run};
use nova_gui::uefi::UefiGui;
use nova_rt::{nova_main, println};

fn main(_args: &[String]) -> usize {
    let Some(mut gui) = UefiGui::connect() else { println!("{}", no_service("activity")); return 1 };
    let Ok(mut app) = Monitor::open(&mut gui) else { println!("{}", no_desktop("activity")); return 1 };
    run(&mut gui, &mut app);
    0
}

nova_main!(main);
