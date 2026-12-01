//! Test harness: a client plus the fake GUI service; events go through the service's queue exactly as the run loop sees them.
#![allow(dead_code)]
use nova_clients::Client;
use nova_gui::fake::FakeGui;
use nova_gui::Gui;
use std::collections::BTreeMap;

pub struct H<A: Client> { pub gui: FakeGui, pub app: A }

impl<A: Client> H<A> {
    pub fn new(open: impl FnOnce(&mut FakeGui) -> A) -> H<A> {
        let mut gui = FakeGui::new();
        let app = open(&mut gui);
        let mut h = H { gui, app };
        h.pump();
        h
    }
    pub fn win(&self) -> i32 { self.app.win() }
    /// Deliver every queued event, tick, redraw when the client asks for it.
    pub fn pump(&mut self) {
        if self.app.dirty() { self.app.draw(&mut self.gui); }
        while let Some(e) = self.gui.wait_event(0).unwrap_or(None) { self.app.event(&mut self.gui, &e); }
        self.app.tick(&mut self.gui);
        if self.app.dirty() { self.app.draw(&mut self.gui); }
    }
    pub fn key(&mut self, c: char) { let w = self.win(); self.gui.key(w, c); self.pump(); }
    pub fn text(&mut self, s: &str) { let w = self.win(); self.gui.type_text(w, s); self.pump(); }
    pub fn scan(&mut self, sc: u16) { let w = self.win(); self.gui.scan(w, sc); self.pump(); }
    pub fn click(&mut self, x: i32, y: i32) { let w = self.win(); self.gui.click(w, x, y); self.pump(); }
    pub fn rclick(&mut self, x: i32, y: i32) { let w = self.win(); self.gui.rclick(w, x, y); self.pump(); }
    pub fn mv(&mut self, x: i32, y: i32, b: i32) { let w = self.win(); self.gui.mv(w, x, y, b); self.pump(); }
    pub fn press(&mut self, x: i32, y: i32) { let w = self.win(); self.gui.press(w, x, y, 1); self.pump(); }
    pub fn release(&mut self, x: i32, y: i32) { let w = self.win(); self.gui.release(w, x, y, 1); self.pump(); }
    pub fn hash(&self) -> u64 { self.gui.hash(self.win()) }
    /// Replay one script token (mouse, key, wait, time); state/text/png tokens are the caller's business.
    pub fn feed(&mut self, t: &script::Tok) {
        use script::Tok::*;
        let w = self.win();
        match *t {
            Mouse(x, y, b) => self.gui.mv(w, x, y, b),
            Key(scan, ch) => self.gui.push(w, nova_gui::Event::Key { scan, ch }),
            Wait(ms) => self.gui.now += ms as u32,
            Time(h, m, s) => { self.gui.clock.hour = h; self.gui.clock.min = m; self.gui.clock.sec = s; }
            _ => {}
        }
        self.pump();
    }
}

pub mod script;

/// "name hash" lines (tests/reference/pixel_hashes.txt; regenerate with NOVA_UPDATE_GOLDEN=1).
pub fn pixel_hashes() -> BTreeMap<String, u64> {
    let p = format!("{}/tests/reference/pixel_hashes.txt", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(p).unwrap().lines().filter_map(|l| {
        let mut it = l.split_whitespace();
        Some((it.next()?.to_string(), u64::from_str_radix(it.next()?, 16).ok()?))
    }).collect()
}

/// Assert that a Rust rendering equals what the C client drew for the same state.
/// `NOVA_UPDATE_GOLDEN=1 cargo test`: write the hash instead of comparing (the look changed on purpose; review the diff).
pub fn same_as_golden(name: &str, rust: u64) {
    if std::env::var("NOVA_UPDATE_GOLDEN").is_ok() { update_hash(name, rust); return; }
    let c = *pixel_hashes().get(name).unwrap_or_else(|| panic!("no golden hash named {}", name));
    assert_eq!(rust, c, "pixels of {} differ from the reference: rust {:016x} reference {:016x}", name, rust, c);
}

fn update_hash(name: &str, rust: u64) {
    let path = format!("{}/tests/reference/pixel_hashes.txt", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut out = String::new();
    let mut done = false;
    for l in text.lines() {
        if l.split_whitespace().next() == Some(name) { out += &format!("{} {:016x}\n", name, rust); done = true; } else { out += l; out.push('\n'); }
    }
    if !done { out += &format!("{} {:016x}\n", name, rust); }
    std::fs::write(path, out).unwrap();
}

impl<A: Client> H<A> {
    pub fn wheel(&mut self, delta: i32) { let w = self.win(); self.gui.wheel(w, 50, 50, delta); self.pump(); }
}
