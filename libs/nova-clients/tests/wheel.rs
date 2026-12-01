//! The mouse wheel scrolls the clients that have something to scroll.
mod common;
use common::*;
use nova_clients::logwin::LogWin;
use nova_clients::terminal::Terminal;
use nova_gui::fake::{FakeHost, FakeLog};

#[test]
fn terminal_scrolls_back_with_the_wheel() {
    let mut h = H::new(|g| Terminal::open(g, FakeHost::new()).unwrap());
    for _ in 0..4 { h.text("long\r"); }
    assert_eq!(h.app.scroll(), 0);
    h.wheel(-2);                                       // up: three lines a notch
    assert_eq!(h.app.scroll(), 6);
    h.wheel(1);
    assert_eq!(h.app.scroll(), 3);
    h.wheel(10);
    assert_eq!(h.app.scroll(), 0, "down stops at the bottom");
}

#[test]
fn log_console_scrolls_with_the_wheel_and_stops_following() {
    let mut log = FakeLog::new();
    for i in 0..200u32 { log.add(10 * i, 0, 3, "an entry"); }
    let mut h = H::new(|g| LogWin::open(g, log).ok().unwrap());
    let before = h.app.top;
    assert!(h.app.follow && before > 0);
    h.wheel(-2);
    assert!(!h.app.follow, "scrolling up leaves follow mode");
    assert_eq!(h.app.top, before - 6);
}
