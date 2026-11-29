//! Log Console window (apps/logwin): the kernel log with scrollback, a level and a facility filter.
//!   Mouse: [Level] [Facility] buttons (left = next, right = previous), [Follow] check box, [Clear], click the scroll bar
//!          above / below the thumb to page.
//!   Keys:  1..6 level, f / F facility, Space follow, c clear, Up Down PgUp PgDn Home End scroll (End = follow), Esc close.
use crate::app::Client;
use crate::logmodel::{level_name, LogModel, LEVELS};
use alloc::format;
use nova_gui::{ic, wf, Event, Gui, Look, LogSource, Surface, WinEvent};
use nova_gui::{C_BLACK, C_DGRAY, C_DRED, C_GRAY, C_RED, C_TEAL, C_WHITE};

pub const CW: i32 = 560;
pub const CH: i32 = 300;
const ROW_H: i32 = 9;
const BAR_H: i32 = 22;
const STAT_H: i32 = 12;
const SB_W: i32 = 12;

type Rect = (i32, i32, i32, i32);
const B_LEVEL: Rect = (4, 3, 112, 16);
const B_FAC: Rect = (120, 3, 124, 16);
const B_FOLLOW: Rect = (248, 3, 78, 16);
const B_CLEAR: Rect = (330, 3, 48, 16);

fn inside(r: Rect, x: i32, y: i32) -> bool { x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3 }

fn level_fg(l: u8) -> u32 {
    match l { 0 => C_WHITE, 1 => C_RED, 2 => 0x906000, 3 => C_BLACK, 4 => C_TEAL, _ => C_DGRAY }
}

pub struct LogWin<L: LogSource> {
    pub src: L,
    pub model: LogModel,
    win: i32,
    pub follow: bool,
    pub top: i32,
    w: i32,
    h: i32,
    dirty: bool,
    quit: bool,
}

impl<L: LogSource> LogWin<L> {
    /// `Err(msg)` when the kernel has no log service or no desktop session is running (the message the C client prints).
    pub fn open(gui: &mut dyn Gui, mut src: L) -> Result<LogWin<L>, &'static str> {
        if !src.available() { return Err("logwin: this kernel has no log service"); }
        let win = gui.create_window("Log Console", CW, CH, wf::RESIZABLE).map_err(|_| "logwin: no desktop session (start it with `gui`)")?;
        gui.move_window(win, 40, 30);
        gui.set_icon(win, ic::NOTEPAD);
        let mut l = LogWin::new(win, src);
        l.model.refilter();
        Ok(l)
    }
    pub fn new(win: i32, mut src: L) -> LogWin<L> {
        let model = LogModel::new(&mut src);
        LogWin { src, model, win, follow: true, top: 0, w: CW, h: CH, dirty: true, quit: false }
    }

    fn rows_visible(&self) -> i32 { ((self.h - BAR_H - STAT_H - 4) / ROW_H).max(1) }
    fn nvis(&self) -> i32 { self.model.vis.len() as i32 }
    fn clamp_top(&mut self) {
        let r = self.rows_visible();
        let max = if self.nvis() > r { self.nvis() - r } else { 0 };
        if self.follow { self.top = max; }
        self.top = self.top.min(max).max(0);
    }
    /// The status the C host tests print: "level=verbose facility=all follow=1 shown=62 total=62 top=33".
    pub fn state(&mut self) -> alloc::string::String {
        self.clamp_top();
        format!("level={} facility={} follow={} shown={} total={} top={}", level_name(self.model.maxlvl),
                if self.model.fac < 0 { "all" } else { self.model.fac_name(self.model.fac) }, self.follow as i32, self.nvis(), self.model.entries.len(), self.top)
    }

    fn button(s: &mut dyn Surface, r: Rect, label: &str) {
        s.button(r.0, r.1, r.2, r.3, false);
        s.text_clip(r.0 + 6, r.1 + 5, r.2 - 8, label, C_BLACK);
    }

    /// Paint into a surface (also records its size for paging).
    pub fn paint(&mut self, s: &mut dyn Surface) {
        self.w = s.width(); self.h = s.height();
        let (w, h) = (self.w, self.h);
        s.rect(0, 0, w, h, C_GRAY);
        self.clamp_top();
        Self::button(s, B_LEVEL, &format!("Level: {}", level_name(self.model.maxlvl)));
        Self::button(s, B_FAC, &format!("Facility: {}", if self.model.fac < 0 { "all" } else { self.model.fac_name(self.model.fac) }));
        Self::button(s, B_FOLLOW, if self.follow { "[x] Follow" } else { "[ ] Follow" });
        Self::button(s, B_CLEAR, "Clear");
        let (ly, lh, lw) = (BAR_H, h - BAR_H - STAT_H, w - SB_W - 4);
        s.sunken(2, ly, lw, lh, C_WHITE);
        let r = self.rows_visible();
        for i in 0..r {
            let idx = self.top + i;
            if idx >= self.nvis() { break; }
            let e = &self.model.entries[self.model.vis[idx as usize]];
            let y = ly + 3 + i * ROW_H;
            let t = self.model.line(e);
            if e.level == 0 { s.rect(3, y - 1, lw - 2, ROW_H, C_DRED); }
            s.text_clip(5, y, lw - 6, &t, level_fg(e.level));
        }
        // scroll bar: track, thumb
        let (tx, tl) = (w - SB_W - 2, lh);
        s.sunken(tx, ly, SB_W, tl, C_GRAY);
        if self.nvis() > r {
            let th = (tl * r / self.nvis()).max(8);
            let (span, max) = (tl - th, self.nvis() - r);
            let ty = ly + if max != 0 { span * self.top / max } else { 0 };
            s.button(tx, ty, SB_W, th, false);
        }
        let t = format!("{} of {} entries{}{}", self.nvis(), self.model.entries.len(), if self.model.lost != 0 { "  (some lost)" } else { "" },
                        if self.follow { "  - following" } else { "" });
        s.text(6, h - STAT_H + 3, &t, C_BLACK);
    }

    fn filters_changed(&mut self) { self.model.refilter(); self.dirty = true; }
    fn scroll_by(&mut self, d: i32) { self.follow = false; self.top += d; self.clamp_top(); self.dirty = true; }
    fn clear(&mut self) { self.model.clear(&mut self.src); self.top = 0; self.dirty = true; }

    pub fn on_key(&mut self, sc: u16, c: u16) {
        let r = self.rows_visible();
        let ch = c as u8;
        match (sc, ch) {
            (1, _) => self.scroll_by(-1),
            (2, _) => self.scroll_by(1),
            (9, _) => self.scroll_by(-(r - 1)),
            (10, _) => self.scroll_by(r - 1),
            (5, _) => { self.follow = false; self.top = 0; self.dirty = true; }
            (6, _) => { self.follow = true; self.dirty = true; }
            (_, b' ') if c < 128 => { self.follow = !self.follow; self.dirty = true; }
            (_, b'1'..=b'6') if c < 128 => { self.model.maxlvl = (ch - b'1') as i32; self.filters_changed(); }
            (_, b'f') if c < 128 => { let n = self.model.nfac(); self.model.fac = if self.model.fac + 1 >= n { -1 } else { self.model.fac + 1 }; self.filters_changed(); }
            (_, b'F') if c < 128 => { let n = self.model.nfac(); self.model.fac = if self.model.fac < 0 { n - 1 } else { self.model.fac - 1 }; self.filters_changed(); }
            (_, b'c') | (_, b'C') if c < 128 => self.clear(),
            _ => {}
        }
    }

    pub fn on_click(&mut self, x: i32, y: i32, right: bool) {
        let dir = if right { -1 } else { 1 };
        if inside(B_LEVEL, x, y) { self.model.maxlvl = (self.model.maxlvl + dir + LEVELS) % LEVELS; self.filters_changed(); }
        else if inside(B_FAC, x, y) {
            let n = self.model.nfac();
            self.model.fac += dir;
            if self.model.fac >= n { self.model.fac = -1; }
            if self.model.fac < -1 { self.model.fac = n - 1; }
            self.filters_changed();
        }
        else if inside(B_FOLLOW, x, y) { self.follow = !self.follow; self.dirty = true; }
        else if inside(B_CLEAR, x, y) { self.clear(); }
        else if x >= self.w - SB_W - 2 && y >= BAR_H && y < self.h - STAT_H {            // the scroll bar: page towards the click
            let r = self.rows_visible();
            let lh = self.h - BAR_H - STAT_H;
            let th = if self.nvis() > r { lh * r / self.nvis() } else { lh }.max(8);
            let max = if self.nvis() > r { self.nvis() - r } else { 0 };
            let ty = BAR_H + if max != 0 { (lh - th) * self.top / max } else { 0 };
            if y < ty { self.scroll_by(-(r - 1)); } else if y >= ty + th { self.scroll_by(r - 1); }
        }
    }
}

impl<L: LogSource> Client for LogWin<L> {
    fn event(&mut self, _gui: &mut dyn Gui, e: &WinEvent) {
        match e.ev {
            Event::Close | Event::Key { scan: 0x17, .. } => self.quit = true,
            Event::Key { scan, ch } => self.on_key(scan, ch),
            Event::Button { x, y, buttons, changed } if buttons & changed & 1 != 0 => self.on_click(x, y, false),
            Event::Button { x, y, buttons, changed } if buttons & changed & 2 != 0 => self.on_click(x, y, true),
            Event::Resize { .. } | Event::Focus(_) => self.dirty = true,
            _ => {}
        }
    }
    fn tick(&mut self, _gui: &mut dyn Gui) { if self.model.poll(&mut self.src) > 0 { self.dirty = true; } }
    fn draw(&mut self, gui: &mut dyn Gui) {
        self.dirty = false;
        // temporarily take the surface out of the borrow of gui by painting through a closure-free path
        if let Some(s) = gui.surface(self.win) { self.paint(s); }
        gui.present_all(self.win);
    }
    fn dirty(&self) -> bool { self.dirty }
    fn done(&self) -> bool { self.quit }
    fn timeout(&self) -> i32 { 200 }
    fn win(&self) -> i32 { self.win }
}
