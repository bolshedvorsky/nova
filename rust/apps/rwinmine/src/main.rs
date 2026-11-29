//! rwinmine: Minesweeper in Rust. The game is in `winmine-core`; this program supplies the UEFI platform (GOP Blt with
//! integer scaling, ConIn keys, mouse, ARM timer) and the firmware file system for `winmine.ini`, and returns to the
//! shell with a clean screen. Quit: Esc (nothing open), Game > Exit, or a click on the window's close box.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_game::uefi::GameHw;
use nova_rt::fs::UefiFs;
use nova_rt::nova_main;
use winmine_core::{Input, Platform};

struct Uefi(GameHw);

impl Platform for Uefi {
    fn ms(&mut self) -> u32 { self.0.ms() }
    fn seed(&mut self) -> u32 { self.0.seed() }
    fn poll(&mut self, input: &mut Input) {
        input.keys.clear();
        self.0.poll_keys(&mut input.keys, 32);
        let (x, y, b) = self.0.poll_pointer();
        input.mx = x; input.my = y; input.buttons = b;
    }
    fn present(&mut self, fb: &[u32]) { self.0.present(fb); }
    fn sleep_ms(&mut self, ms: u32) { self.0.sleep_ms(ms); }
}

fn main(_args: &[String]) -> usize {
    let hw = match GameHw::new(640, 400) {
        Ok(h) => h,
        Err(e) => { nova_rt::println!("winmine: {}", e); return 1; }
    };
    let mut p = Uefi(hw);
    let mut fs = UefiFs::new();
    winmine_core::run(&mut p, &mut fs);
    p.0.restore();
    0
}

nova_main!(main);
