//! rprogman: Program Manager as a client of the GUI service (Rust). Logic in `nova-clients`; reads /progman.ini.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_clients::progman::ProgMan;
use nova_clients::{no_desktop, no_service, run};
use nova_gui::uefi::{UefiGui, UefiHost};
use nova_rt::{nova_main, println};

fn main(_args: &[String]) -> usize {
    let Some(mut gui) = UefiGui::connect() else { println!("{}", no_service("rprogman")); return 1 };
    let Ok(mut app) = ProgMan::open(&mut gui, UefiHost::new()) else { println!("{}", no_desktop("rprogman")); return 1 };
    run(&mut gui, &mut app);
    0
}

nova_main!(main);
