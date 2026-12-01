//! winmine-core: Minesweeper in Rust (`#![no_std]` + alloc). `gui` is the desktop window (a client of the GUI service, drawn
//! with `nova_gui::ui`); `app`/`render` are the original full-screen Windows 3.1 rendition (kept as the pixel-hash oracle). Board logic (`mine`), the Windows 3.1 look (`render`) and
//! the application (`app`: mouse/keyboard state machines, menus, dialogs, best times through `nova_fs::Fs`), driven
//! through the small `Platform` trait. `winmine` supplies the UEFI platform; the host tests a scripted one.
#![no_std]
extern crate alloc;

pub mod app;
pub mod font;
pub mod gui;
pub mod mine;
pub mod render;

pub use app::{App, Input, APP_QUIT, APP_REDRAW};
pub use gui::Mines;

/// The seam between the game and the machine.
pub trait Platform {
    /// Monotonic milliseconds.
    fn ms(&mut self) -> u32;
    /// Entropy for the mine placement.
    fn seed(&mut self) -> u32;
    /// Pointer (logical 640x400 pixels), buttons (bit0 left, bit1 right, bit2 middle) and key presses since the last poll.
    fn poll(&mut self, input: &mut Input);
    /// Show a 640x400 0x00RRGGBB frame.
    fn present(&mut self, fb: &[u32]);
    fn sleep_ms(&mut self, ms: u32);
}

/// The main loop of the program; best times live in `winmine.ini` through `fs`.
pub fn run(p: &mut dyn Platform, fs: &mut dyn nova_fs::Fs) {
    let seed = p.seed();
    let mut app = App::new(seed, "winmine.ini", fs);
    let mut input = Input::default();
    loop {
        p.poll(&mut input);
        let now = p.ms();
        let r = app.frame(&input, now, fs);
        if r & APP_REDRAW != 0 { p.present(&app.fb); }
        if r & APP_QUIT != 0 { break; }
        p.sleep_ms(20);
    }
}
