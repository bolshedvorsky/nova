//! rclock: the Clock as a client of the GUI service (Rust). The logic is in `nova-clients`; this plugs in the real service.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_clients::clock::Clock;
use nova_clients::{no_desktop, no_service, run};
use nova_gui::uefi::UefiGui;
use nova_rt::{nova_main, println};

fn main(_args: &[String]) -> usize {
    let Some(mut gui) = UefiGui::connect() else { println!("{}", no_service("rclock")); return 1 };
    let Ok(mut app) = Clock::open(&mut gui) else { println!("{}", no_desktop("rclock")); return 1 };
    run(&mut gui, &mut app);
    0
}

nova_main!(main);
