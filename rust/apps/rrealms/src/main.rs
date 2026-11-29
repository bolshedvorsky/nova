//! rrealms: Nova Realms in Rust. The game is in `realms-core`; this program supplies the UEFI platform (GOP Blt with
//! integer scaling, ConIn keys, mouse, ARM timer) and returns to the shell with a clean screen.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_game::uefi::GameHw;
use nova_rt::nova_main;
use realms_core::{Input, Platform};

struct Uefi(GameHw);

impl Platform for Uefi {
    fn ms(&mut self) -> u32 { self.0.ms() }
    fn poll(&mut self, input: &mut Input) {
        input.keys.clear();
        self.0.poll_keys(&mut input.keys, 32);
        let (x, y, b) = self.0.poll_pointer();
        input.mx = x; input.my = y; input.buttons = b & 3;       // the game knows left and right
    }
    fn present(&mut self, fb: &[u32]) { self.0.present(fb); }
    fn sleep_ms(&mut self, ms: u32) { self.0.sleep_ms(ms); }
}

fn main(_args: &[String]) -> usize {
    let hw = match GameHw::new(640, 400) {
        Ok(h) => h,
        Err(e) => { nova_rt::println!("realms: {}", e); return 1; }
    };
    let mut p = Uefi(hw);
    realms_core::run(&mut p);
    p.0.restore();
    0
}

nova_main!(main);
