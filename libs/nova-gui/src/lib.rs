//! `nova-gui`: the client side of the Nova GUI service in Rust.
//!
//! - `api`: `Event`, the `Gui` trait (the service), `Host` (shell side of the services protocol) and `LogSource`
//! - `surface`: `Surface` (clipped 2D primitives, 5x7 text) and `Buffer` (in-memory surface with pixel hashes)
//! - `look`: the Windows 3.1 widgets of src/gui/gfx.c (bevels, buttons, frames, icons, pointer)
//! - `uefi` (target only): the real backends; `fake` (feature `std`): in-memory service for host tests
//!
//! The bindings of the C table are in `nova_sys::gui` (checked against gui.h by `tests/abi.rs`).
#![cfg_attr(not(feature = "std"), no_std)]
extern crate alloc;

pub mod api;
pub mod console;
pub mod font;
pub mod look;
pub mod surface;
pub mod theme;
pub mod ui;
pub mod uifont;
pub mod widgets;
#[cfg(feature = "std")]
pub mod fake;
#[cfg(target_os = "uefi")]
pub mod uefi;

pub use api::{next_events, Event, Gui, Host, LogRecord, LogSource, WallClock, WinEvent};
pub use look::{ic, Look};
pub use nova_tui::{FieldEvent, Key, TextField};
pub use widgets::{ClickTracker, Confirm, ConfirmOutcome, MenuSystem, Prompt, PromptOutcome, ScrollBar};
pub use nova_sys::gui::{wf, LAUNCH_SINGLE};
pub use surface::{Buffer, Surface, C_BLACK, C_BLUE, C_CYAN, C_DGRAY, C_DGREEN, C_DRED, C_GRAY, C_GREEN, C_NAVY, C_PURPLE, C_RED, C_TEAL, C_WHITE, C_YELLOW};

/// The logical desktop size the service composes (640x400).
pub const GW: i32 = 640;
pub const GH: i32 = 400;
