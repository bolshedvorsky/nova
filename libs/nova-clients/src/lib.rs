//! The Nova desktop clients (Clock, Calculator, Terminal, Log Console, Files) as libraries generic over the GUI
//! service (`nova_gui::Gui`) and the shell/log services, so host tests drive them against the fake service and the
//! `apps/r*` programs only plug in the real one. Faithful ports of apps/{clock,calc,terminal,logwin}.
#![no_std]
extern crate alloc;

pub mod activity;
pub mod app;
pub mod calc;
pub mod clock;
pub mod files;
pub mod logmodel;
pub mod logwin;
pub mod terminal;

pub use app::{run, Client};

/// Message the programs print when they cannot start (same texts as the C clients, with their own name).
pub fn no_service(name: &str) -> alloc::string::String {
    alloc::format!("{}: the GUI service is not available (start the desktop with `gui`)", name)
}
pub fn no_desktop(name: &str) -> alloc::string::String {
    alloc::format!("{}: no desktop session (start it with `gui`)", name)
}

/// The whole `main` of a desktop application: connect to the GUI service, open the app's window and run its event loop.
/// `Err` is the message to print (no service, no desktop session, or whatever `open` reports). Every desktop program is
/// `start(UefiGui::connect(), "name", |gui| MyApp::open(gui, ...))`, so they all start, fail and end the same way.
pub fn start<G: nova_gui::Gui, A: Client>(gui: Option<G>, name: &str, open: impl FnOnce(&mut G) -> Result<A, alloc::string::String>) -> Result<(), alloc::string::String> {
    let mut gui = gui.ok_or_else(|| no_service(name))?;
    let mut app = open(&mut gui)?;
    run(&mut gui, &mut app);
    Ok(())
}
