//! winmine: Minesweeper, a desktop window (a client of the GUI service, Rust). The game is in `winmine-core::gui`; this
//! program connects to the service and supplies the firmware file system for `winmine.ini` (the best times).
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_clients::{no_desktop, start};
use nova_gui::uefi::UefiGui;
use nova_rt::fs::UefiFs;
use nova_rt::{nova_main, println};
use winmine_core::Mines;

fn main(_args: &[String]) -> usize {
    match start(UefiGui::connect(), "winmine", |gui| Mines::open(gui, UefiFs::new()).map_err(|_| no_desktop("winmine"))) {
        Ok(()) => 0,
        Err(m) => { println!("{}", m); 1 }
    }
}

nova_main!(main);
