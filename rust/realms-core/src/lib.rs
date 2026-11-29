//! realms-core: Nova Realms in Rust. Platform independent (`#![no_std]` + alloc): game rules (`game`), the computer
//! opponent (`ai`), the 640x400 software renderer (`render`) and the UI state machine (`app`), driven through the
//! small `Platform` trait. The `rrealms` program supplies the UEFI platform; the host tests supply a scripted one.
#![no_std]
extern crate alloc;

pub mod ai;
pub mod app;
pub mod font;
pub mod game;
pub mod render;

pub use app::{App, Input};

/// The seam between the game and the machine: pixels out, input in, a clock.
pub trait Platform {
    /// Monotonic milliseconds.
    fn ms(&mut self) -> u32;
    /// Pointer position in logical 640x400 pixels, buttons (bit0 left, bit1 right) and the key presses since the last poll.
    fn poll(&mut self, input: &mut Input);
    /// Show a 640x400 0x00RRGGBB frame.
    fn present(&mut self, fb: &[u32]);
    /// Sleep between frames.
    fn sleep_ms(&mut self, ms: u32);
}

/// The main loop of the program: poll, frame, present, sleep, until the player quits.
pub fn run(p: &mut dyn Platform) {
    let mut app = App::new();
    let mut input = Input::default();
    loop {
        p.poll(&mut input);
        let now = p.ms();
        let quit = app.frame(&input, now);
        p.present(app.fb());
        if quit { break; }
        p.sleep_ms(8);
    }
}
