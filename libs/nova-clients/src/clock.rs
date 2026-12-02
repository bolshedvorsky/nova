//! Clock (apps/clock): analogue face with hands, digital time and date; redrawn when the second changes.
use crate::app::Client;
use alloc::format;
use nova_gui::surface::ui_text_w;
use nova_gui::ui::pal;
use nova_gui::{ic, Event, Gui, Surface, WallClock, WinEvent};

pub const CW: i32 = 164;
pub const CH: i32 = 162;

/// sin(6 degrees * i) * 1000, from a quarter table.
fn sin60(i: i32) -> i32 {
    const Q: [i32; 16] = [0, 105, 208, 309, 407, 500, 588, 669, 743, 809, 866, 914, 951, 978, 995, 1000];
    let i = ((i % 60) + 60) % 60;
    let (quad, r) = (i / 15, (i % 15) as usize);
    match quad { 0 => Q[r], 1 => Q[15 - r], 2 => -Q[r], _ => -Q[15 - r] }
}

fn hand(s: &mut dyn Surface, cx: i32, cy: i32, idx: i32, len: i32, col: u32, thick: bool) {
    let (x, y) = (cx + len * sin60(idx) / 1000, cy - len * sin60(idx + 15) / 1000);
    s.line(cx, cy, x, y, col);
    if thick { s.line(cx + 1, cy, x + 1, y, col); s.line(cx, cy + 1, x, y + 1, col); }
}

/// Paint the clock face for `t` into any surface (pure: used by the program and by the pixel tests).
pub fn draw_face(s: &mut dyn Surface, t: &WallClock) {
    let cw = s.width();
    let h = s.height();
    s.rect(0, 0, cw, h, pal::BG);
    let (mx, my) = (cw / 2, 64);
    s.disc(mx, my, 62, pal::BG_ALT);
    s.circle(mx, my, 62, pal::BORDER);
    for i in 0..60 {
        let (px, py) = (mx + 56 * sin60(i) / 1000, my - 56 * sin60(i + 15) / 1000);
        if i % 15 == 0 { s.rect(px - 1, py - 1, 3, 3, pal::TEXT); }
        else if i % 5 == 0 { s.rect(px, py, 2, 2, pal::TEXT); }
        else { s.rect(px, py, 1, 1, pal::MUTED); }
    }
    hand(s, mx, my, (t.hour % 12) * 5 + t.min / 12, 30, pal::TEXT, true);
    hand(s, mx, my, t.min, 44, pal::TEXT, true);
    hand(s, mx, my, t.sec, 50, pal::ERROR, false);
    s.rect(mx - 1, my - 1, 3, 3, pal::ACCENT);
    let time = format!("{:02}:{:02}:{:02}", t.hour % 100, t.min % 100, t.sec % 100);
    let date = format!("{:04}-{:02}-{:02}", t.year % 10000, t.month % 100, t.day % 100);
    s.rrect(12, 128, cw - 24, 32, 4, pal::BG_ALT, 15);
    s.ui_text_bold((cw - ui_text_w(&time)) / 2, 131, &time, pal::TEXT);
    s.ui_text((cw - ui_text_w(&date)) / 2, 146, &date, pal::MUTED);
}

pub struct Clock { win: i32, t: WallClock, dirty: bool, quit: bool }

impl Clock {
    /// Create the window (420,60, clock icon). Errors carry the errno of create_window.
    pub fn open(gui: &mut dyn Gui) -> Result<Clock, i32> {
        let win = gui.create_window("Clock", CW, CH, 0)?;
        gui.move_window(win, 420, 60);
        gui.set_icon(win, ic::CLOCK);
        let mut c = Clock { win, t: WallClock::default(), dirty: true, quit: false };
        c.refresh(gui);
        Ok(c)
    }
    /// Read the RTC; true when the displayed time changed.
    fn refresh(&mut self, gui: &mut dyn Gui) -> bool {
        let Some(t) = gui.wallclock() else { return false };
        let changed = t.sec != self.t.sec || t.min != self.t.min || t.hour != self.t.hour;
        self.t = t;
        changed
    }
    /// "hh:mm:ss" as shown.
    pub fn time_text(&self) -> alloc::string::String { format!("{:02}:{:02}:{:02}", self.t.hour, self.t.min, self.t.sec) }
}

impl Client for Clock {
    fn event(&mut self, _gui: &mut dyn Gui, e: &WinEvent) {
        match e.ev {
            Event::Close | Event::Key { scan: 0x17, .. } => self.quit = true,        // close gadget, Esc
            Event::Resize { .. } | Event::Focus(_) => self.dirty = true,
            _ => {}
        }
    }
    fn tick(&mut self, gui: &mut dyn Gui) { if self.refresh(gui) { self.dirty = true; } }
    fn draw(&mut self, gui: &mut dyn Gui) {
        if let Some(s) = gui.surface(self.win) { draw_face(s, &self.t); }
        gui.present_all(self.win);
        self.dirty = false;
    }
    fn dirty(&self) -> bool { self.dirty }
    fn done(&self) -> bool { self.quit }
    fn timeout(&self) -> i32 { 200 }
    fn win(&self) -> i32 { self.win }
}
