//! rlogwin: the Log Console window as a client of the GUI service (Rust, services v4 log API). Logic in `nova-clients`.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_clients::logwin::LogWin;
use nova_clients::{no_service, run};
use nova_gui::uefi::{UefiGui, UefiLog};
use nova_rt::{nova_main, println};

fn main(_args: &[String]) -> usize {
    let Some(mut gui) = UefiGui::connect() else { println!("{}", no_service("rlogwin")); return 1 };
    let mut app = match LogWin::open(&mut gui, UefiLog) { Ok(a) => a, Err(msg) => { println!("{}", msg); return 1 } };
    run(&mut gui, &mut app);
    0
}

nova_main!(main);
