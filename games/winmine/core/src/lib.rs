//! winmine-core: Minesweeper in Rust (`#![no_std]` + alloc). `mine` is the board logic and the best-times file format;
//! `gui` is the desktop window (a client of the GUI service, drawn with `nova_gui::ui`). The `winmine` program connects the
//! window to the real service and the firmware file system; the host tests drive it through the fake service.
#![no_std]
extern crate alloc;

pub mod gui;
pub mod mine;

pub use gui::Mines;
