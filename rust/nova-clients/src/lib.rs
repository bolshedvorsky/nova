//! The Nova desktop clients (Clock, Calculator, Terminal, Log Console, Program Manager) as libraries generic over the GUI
//! service (`nova_gui::Gui`) and the shell/log services, so host tests drive them against the fake service and the
//! `apps/r*` programs only plug in the real one. Faithful ports of apps/{clock,calc,terminal,logwin,progman}.
#![no_std]
extern crate alloc;

pub mod app;
pub mod calc;
pub mod clock;
pub mod ini;
pub mod logmodel;
pub mod logwin;
pub mod progman;
pub mod terminal;

pub use app::{run, Client};

/// Message the programs print when they cannot start (same texts as the C clients, with their own name).
pub fn no_service(name: &str) -> alloc::string::String {
    alloc::format!("{}: the GUI service is not available (start the desktop with `gui`)", name)
}
pub fn no_desktop(name: &str) -> alloc::string::String {
    alloc::format!("{}: no desktop session (start it with `gui`)", name)
}
