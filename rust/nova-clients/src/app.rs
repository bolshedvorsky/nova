//! The shape every client shares: draw when dirty, wait for events, handle them, tick, repeat until done.
use nova_gui::{next_events, Gui, WinEvent};

pub trait Client {
    /// Handle one event.
    fn event(&mut self, gui: &mut dyn Gui, e: &WinEvent);
    /// After every wait round (poll clocks, logs...).
    fn tick(&mut self, _gui: &mut dyn Gui) {}
    /// Repaint into the window surface and present it.
    fn draw(&mut self, gui: &mut dyn Gui);
    fn dirty(&self) -> bool;
    fn done(&self) -> bool;
    /// wait_event timeout in milliseconds (< 0 = block).
    fn timeout(&self) -> i32;
    /// The window to destroy at the end.
    fn win(&self) -> i32;
}

/// The event loop. Ends when the client is done or the service reports an error (no windows, session over).
pub fn run(gui: &mut dyn Gui, app: &mut dyn Client) {
    loop {
        if app.dirty() { app.draw(gui); }
        if app.done() { break; }
        match next_events(gui, app.timeout()) {
            Err(_) => break,
            Ok(events) => for e in events { if app.done() { break; } app.event(gui, &e); },
        }
        app.tick(gui);
        if app.done() { break; }
    }
    gui.destroy_window(app.win());
}
