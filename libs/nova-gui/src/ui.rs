//! The standard widgets of Nova's desktop applications: one palette and a few pixel-drawn parts (flat toolbar buttons, a
//! status bar, a vertical scroll bar, an inline input box, a tab) that every client draws with, so applications look and
//! behave alike. The parts are pure drawing and geometry (no state): the application keeps the state (hover, pressed,
//! scroll position) and passes it in, and uses [`Rect::contains`] to hit-test the same rectangles it drew.
use crate::surface::{ui_text_w, Surface};

/// The application palette (a light, flat look; the window frame around it is the desktop's).
pub mod pal {
    pub const BG: u32 = 0xFAFAFA;          // editing / content area
    pub const BG_ALT: u32 = 0xEFEFEF;      // tab strip, panels, input boxes
    pub const BG_BAR: u32 = 0xE4E4E4;      // toolbars
    pub const BG_LINE: u32 = 0xE9EFF8;     // the current line
    pub const BORDER: u32 = 0xCCCCCC;
    pub const HOVER: u32 = 0xD4D4D4;
    pub const PRESSED: u32 = 0xC9DFF5;     // a pressed or selected button
    pub const SELECT: u32 = 0x1F6FB5;      // a selected list row (text on it is white)
    pub const TEXT_SEL: u32 = 0xADD6FF;    // selected text in an editor
    pub const TEXT: u32 = 0x1E1E1E;
    pub const MUTED: u32 = 0x6B6B6B;
    pub const ACCENT: u32 = 0x007ACC;      // status bar, active tab line, focus
    pub const BUSY: u32 = 0xCA5100;        // status bar while a long job runs
    pub const GOOD: u32 = 0x2EA043;        // the primary action (Run)
    pub const GOOD_HOVER: u32 = 0x3FB950;
    pub const ERROR: u32 = 0xC42B1C;
    pub const OK: u32 = 0x1A7F37;
    pub const WHITE: u32 = 0xFFFFFF;
    pub const SB_THUMB: u32 = 0xC4C4C4;
    pub const SB_THUMB_HOVER: u32 = 0xA0A0A0;
}

/// A rectangle in client pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect { Rect { x, y, w, h } }
    pub fn contains(&self, px: i32, py: i32) -> bool { px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h }
    pub fn right(&self) -> i32 { self.x + self.w }
    pub fn bottom(&self) -> i32 { self.y + self.h }
}

/// Look of one button right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct BtnState { pub hover: bool, pub down: bool, pub primary: bool }

/// Width a toolbar button needs for its label (`icon` = room for a leading icon).
pub fn button_width(label: &str, icon: bool) -> i32 { ui_text_w(label) + 20 + if icon { 16 } else { 0 } }

/// A flat button: a plain label that lights up under the pointer; a `primary` one is filled in the good colour.
/// Returns the x where its label starts (so the caller can draw an icon in front of it).
pub fn flat_button(s: &mut dyn Surface, r: Rect, label: &str, icon: bool, st: BtnState) -> i32 {
    let bg = if st.primary { if st.hover || st.down { pal::GOOD_HOVER } else { pal::GOOD } }
             else if st.down { pal::PRESSED } else if st.hover { pal::HOVER } else { pal::BG_BAR };
    s.rrect(r.x, r.y, r.w, r.h, 3, bg, 15);
    let tx = r.x + 10 + if icon { 16 } else { 0 };
    s.ui_text(tx, r.y + (r.h - 9) / 2 + 1, label, if st.primary { pal::WHITE } else { pal::TEXT });
    tx
}

/// A small "play" triangle of height `h` with its top-left at (x, y).
pub fn play_icon(s: &mut dyn Surface, x: i32, y: i32, h: i32, c: u32) {
    for i in 0..h / 2 + 1 { s.rect(x + i, y + i, 1, h - 2 * i, c); s.rect(x + i + 1, y + i, 1, h - 2 * i, c); }
}

/// A thin vertical separator for a toolbar.
pub fn separator(s: &mut dyn Surface, x: i32, y: i32, h: i32) { s.rect(x, y, 1, h, pal::BORDER); }

/// The status bar: `left` and `right` text on the accent colour (`busy`: the working colour).
pub fn status_bar(s: &mut dyn Surface, r: Rect, left: &str, right: &str, busy: bool) {
    s.rect(r.x, r.y, r.w, r.h, if busy { pal::BUSY } else { pal::ACCENT });
    let ty = r.y + (r.h - 9) / 2 + 1;
    let rw = ui_text_w(right);
    s.ui_text(r.x + 10, ty, left, pal::WHITE);
    s.ui_text(r.right() - rw - 10, ty, right, pal::WHITE);
}

/// The tab strip with one tab: `modified` shows a dot where a close button would be.
pub fn tab_strip(s: &mut dyn Surface, strip: Rect, title: &str, modified: bool) {
    s.rect(strip.x, strip.y, strip.w, strip.h, pal::BG_ALT);
    let tw = ui_text_w(title) + 40;
    s.rect(strip.x, strip.y, tw, strip.h, pal::BG);
    s.rect(strip.x, strip.y, tw, 2, pal::ACCENT);
    s.ui_text(strip.x + 12, strip.y + (strip.h - 9) / 2 + 2, title, pal::TEXT);
    if modified { s.disc(strip.x + tw - 14, strip.y + strip.h / 2 + 1, 3, pal::TEXT); }
}

/// Where the thumb of a scroll bar is: (y, height) for `total` lines of which `visible` show, the first being `top`.
pub fn vscroll_thumb(track: Rect, total: usize, visible: usize, top: usize) -> (i32, i32) {
    let total = total.max(visible).max(1);
    let th = ((track.h as i64 * visible as i64 / total as i64) as i32).clamp(24.min(track.h), track.h);
    let range = (total - visible).max(1) as i64;
    let ty = track.y + ((track.h - th) as i64 * top.min(total - visible) as i64 / range) as i32;
    (ty, th)
}

/// The first line for a thumb grabbed `grab` pixels below its top and dragged to pointer height `py`.
pub fn vscroll_top(track: Rect, total: usize, visible: usize, grab: i32, py: i32) -> usize {
    let total = total.max(visible).max(1);
    let (_, th) = vscroll_thumb(track, total, visible, 0);
    let room = (track.h - th).max(1) as i64;
    let pos = (py - grab - track.y).clamp(0, room as i32) as i64;
    (pos * (total - visible) as i64 / room) as usize
}

pub fn vscroll(s: &mut dyn Surface, track: Rect, total: usize, visible: usize, top: usize, hover: bool) {
    s.rect(track.x, track.y, track.w, track.h, pal::BG);
    if total <= visible { return; }
    let (ty, th) = vscroll_thumb(track, total, visible, top);
    s.rrect(track.x + 2, ty, track.w - 4, th, 2, if hover { pal::SB_THUMB_HOVER } else { pal::SB_THUMB }, 15);
}

/// An inline input box (find, go to, name): outlined in the accent colour, `label` then the text and a caret.
pub fn input_box(s: &mut dyn Surface, r: Rect, label: &str, text: &str) {
    s.rect(r.x, r.y, r.w, r.h, pal::BG_ALT);
    s.frame_box(r.x, r.y, r.w, r.h, pal::ACCENT);
    let ty = r.y + (r.h - 9) / 2 + 1;
    s.ui_text(r.x + 10, ty, label, pal::MUTED);
    let tx = r.x + 10 + ui_text_w(label) + 8;
    s.ui_text_clip(tx, ty, r.right() - tx - 14, text, pal::TEXT);
    let cx = tx + ui_text_w(text).min(r.right() - tx - 14) + 1;
    s.rect(cx, r.y + 6, 1, r.h - 12, pal::TEXT);
}

// ---------------------------------------------------------------- popup (context) menu

/// One row of a [`PopupMenu`]. `id` is what the application gets back; an empty `label` is a separator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuItem { pub id: u8, pub label: &'static str, pub hint: &'static str, pub enabled: bool }
impl MenuItem {
    pub const fn new(id: u8, label: &'static str, hint: &'static str, enabled: bool) -> MenuItem { MenuItem { id, label, hint, enabled } }
    pub const SEP: MenuItem = MenuItem { id: 0, label: "", hint: "", enabled: false };
    fn is_sep(&self) -> bool { self.label.is_empty() }
}

const MENU_ROW: i32 = 22;
const MENU_SEP: i32 = 7;

/// The "Window" menu every resizable client offers: preset sizes (ids for [`crate::api::apply_window_size`]).
pub const WINDOW_SIZE_IDS: [u8; 4] = [90, 91, 92, 93];
pub fn window_size_items() -> alloc::vec::Vec<MenuItem> {
    alloc::vec![MenuItem::new(90, "Small", "", true), MenuItem::new(91, "Medium", "", true), MenuItem::new(92, "Large", "", true),
                MenuItem::SEP, MenuItem::new(93, "Fill Screen", "", true)]
}

/// What became of an event given to an open [`PopupMenu`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuOutcome { Open, Closed, Chosen(u8) }

/// A context menu: the application opens one at the pointer on a right click, forwards pointer moves and presses to it and
/// acts on the item id it returns. It is drawn into the window's own surface (so it stays inside the window; it moves to fit).
#[derive(Clone, Debug)]
pub struct PopupMenu { items: alloc::vec::Vec<MenuItem>, rect: Rect, hover: Option<usize> }

impl PopupMenu {
    /// Open at (x, y) inside a `bounds_w` x `bounds_h` surface; the menu slides left/up when it would not fit.
    pub fn open(items: &[MenuItem], x: i32, y: i32, bounds_w: i32, bounds_h: i32) -> PopupMenu {
        let w = items.iter().map(|i| ui_text_w(i.label) + if i.hint.is_empty() { 0 } else { 24 + ui_text_w(i.hint) }).max().unwrap_or(0) + 32;
        let h = items.iter().map(|i| if i.is_sep() { MENU_SEP } else { MENU_ROW }).sum::<i32>() + 8;
        let rx = if x + w > bounds_w { (x - w).max(0) } else { x };
        let ry = if y + h > bounds_h { (y - h).max(0) } else { y };
        PopupMenu { items: items.to_vec(), rect: Rect::new(rx, ry, w, h), hover: None }
    }
    pub fn rect(&self) -> Rect { self.rect }
    pub fn contains(&self, px: i32, py: i32) -> bool { self.rect.contains(px, py) }
    fn row_rect(&self, idx: usize) -> Rect {
        let mut y = self.rect.y + 4;
        for (i, it) in self.items.iter().enumerate() {
            let h = if it.is_sep() { MENU_SEP } else { MENU_ROW };
            if i == idx { return Rect::new(self.rect.x + 3, y, self.rect.w - 6, h); }
            y += h;
        }
        Rect::default()
    }
    fn index_at(&self, px: i32, py: i32) -> Option<usize> {
        (0..self.items.len()).find(|&i| !self.items[i].is_sep() && self.row_rect(i).contains(px, py))
    }
    /// The pointer moved; true when the highlight changed (repaint).
    pub fn hover_at(&mut self, px: i32, py: i32) -> bool {
        let h = self.index_at(px, py).filter(|&i| self.items[i].enabled);
        let changed = h != self.hover;
        self.hover = h;
        changed
    }
    /// The item id under the pointer when it is enabled (a press or release there chooses it).
    pub fn pick(&self, px: i32, py: i32) -> Option<u8> {
        self.index_at(px, py).map(|i| self.items[i]).filter(|i| i.enabled).map(|i| i.id)
    }
    /// Move the highlight to the next (or previous) enabled row.
    pub fn key_down(&mut self, forward: bool) {
        let n = self.items.len();
        let mut i = self.hover.map_or(if forward { n - 1 } else { 0 }, |h| h);
        for _ in 0..n {
            i = if forward { (i + 1) % n } else { (i + n - 1) % n };
            if self.items[i].enabled && !self.items[i].is_sep() { self.hover = Some(i); return; }
        }
    }
    /// Feed one window event to the open menu. `None`: not an input event (resize, close, focus...), handle it as usual;
    /// otherwise the menu consumed it and says what became of it.
    pub fn event(&mut self, ev: &crate::api::Event) -> Option<MenuOutcome> {
        use crate::api::Event;
        match *ev {
            Event::Mouse { x, y, .. } => { self.hover_at(x, y); Some(MenuOutcome::Open) }
            Event::Button { x, y, buttons, changed } if changed & 3 != 0 && buttons & 3 != 0 => {
                Some(match self.pick(x, y) {
                    Some(id) if buttons & 1 != 0 => MenuOutcome::Chosen(id),
                    _ if self.contains(x, y) => MenuOutcome::Open,
                    _ => MenuOutcome::Closed,
                })
            }
            Event::Button { .. } | Event::Wheel { .. } => Some(MenuOutcome::Open),
            Event::Key { scan, ch } => Some(match (scan, ch) {
                (0x17, _) => MenuOutcome::Closed,
                (1, _) => { self.key_down(false); MenuOutcome::Open }
                (2, _) => { self.key_down(true); MenuOutcome::Open }
                (_, 13) | (_, 10) => self.pick_highlighted().map_or(MenuOutcome::Closed, MenuOutcome::Chosen),
                _ => MenuOutcome::Open,
            }),
            _ => None,
        }
    }
    pub fn pick_highlighted(&self) -> Option<u8> { self.hover.map(|i| self.items[i].id) }
    pub fn paint(&self, s: &mut dyn Surface) {
        let r = self.rect;
        s.rect(r.x + 2, r.y + 2, r.w, r.h, 0xBDBDBD);          // a hard shadow
        s.rect(r.x, r.y, r.w, r.h, pal::BG);
        s.frame_box(r.x, r.y, r.w, r.h, pal::BORDER);
        for (i, it) in self.items.iter().enumerate() {
            let rr = self.row_rect(i);
            if it.is_sep() { s.rect(rr.x + 4, rr.y + rr.h / 2, rr.w - 8, 1, pal::BORDER); continue; }
            let on = self.hover == Some(i);
            if on { s.rrect(rr.x, rr.y, rr.w, rr.h, 3, pal::PRESSED, 15); }
            let c = if it.enabled { pal::TEXT } else { 0xA8A8A8 };
            let ty = rr.y + (rr.h - 9) / 2 + 1;
            s.ui_text(rr.x + 10, ty, it.label, c);
            if !it.hint.is_empty() { s.ui_text(rr.right() - 10 - ui_text_w(it.hint), ty, it.hint, if it.enabled { pal::MUTED } else { 0xA8A8A8 }); }
        }
    }
}

// ---------------------------------------------------------------- menu bar

/// A row of menu titles (File, Edit...) across the top of a window. Clicking a title drops its menu (a [`PopupMenu`]); while
/// one is open the pointer moving over another title switches to it, Left/Right switch with the keyboard. The application owns
/// the item lists: it passes a function that makes the items of menu `i` (so enabled flags are current when it opens) and
/// acts on the [`MenuOutcome::Chosen`] id.
#[derive(Clone, Debug)]
pub struct MenuBar { titles: alloc::vec::Vec<&'static str>, open: Option<(usize, PopupMenu)>, hover: Option<usize> }

/// Height of the bar.
pub const MENUBAR_H: i32 = 24;

impl MenuBar {
    pub fn new(titles: &[&'static str]) -> MenuBar { MenuBar { titles: titles.to_vec(), open: None, hover: None } }
    pub fn is_open(&self) -> bool { self.open.is_some() }
    /// The open menu's rectangle (tests click its rows).
    pub fn menu_rect(&self) -> Option<Rect> { self.open.as_ref().map(|(_, m)| m.rect()) }
    pub fn close(&mut self) { self.open = None; }
    /// Rectangle of title `i` in a bar occupying `bar`.
    pub fn title_rect(&self, bar: Rect, i: usize) -> Rect {
        let x = bar.x + 4 + self.titles[..i].iter().map(|t| ui_text_w(t) + 20).sum::<i32>();
        Rect::new(x, bar.y, ui_text_w(self.titles[i]) + 20, bar.h)
    }
    fn title_at(&self, bar: Rect, px: i32, py: i32) -> Option<usize> { (0..self.titles.len()).find(|&i| self.title_rect(bar, i).contains(px, py)) }
    fn open_menu(&mut self, i: usize, bar: Rect, bounds: (i32, i32), items_of: &dyn Fn(usize) -> alloc::vec::Vec<MenuItem>) {
        let t = self.title_rect(bar, i);
        self.open = Some((i, PopupMenu::open(&items_of(i), t.x, bar.bottom(), bounds.0, bounds.1)));
    }
    /// Open menu `i` from the keyboard (an accelerator such as Alt-F).
    pub fn open_at(&mut self, i: usize, bar: Rect, bounds: (i32, i32), items_of: &dyn Fn(usize) -> alloc::vec::Vec<MenuItem>) {
        if i < self.titles.len() { self.open_menu(i, bar, bounds, items_of); }
    }
    /// Feed one window event. `None`: not for the bar, handle it as usual; otherwise the bar consumed it.
    pub fn event(&mut self, ev: &crate::api::Event, bar: Rect, bounds: (i32, i32), items_of: &dyn Fn(usize) -> alloc::vec::Vec<MenuItem>) -> Option<MenuOutcome> {
        use crate::api::Event;
        let n = self.titles.len();
        match *ev {
            Event::Mouse { x, y, .. } => {
                let t = self.title_at(bar, x, y);
                self.hover = t;
                match (&mut self.open, t) {
                    (Some((cur, _)), Some(j)) if *cur != j => { self.open_menu(j, bar, bounds, items_of); Some(MenuOutcome::Open) }
                    (Some((_, m)), _) => { m.hover_at(x, y); Some(MenuOutcome::Open) }
                    (None, _) => None,
                }
            }
            Event::Button { x, y, buttons, changed } if changed & 3 != 0 && buttons & 3 != 0 => {
                if let Some(j) = self.title_at(bar, x, y) {
                    if matches!(&self.open, Some((cur, _)) if *cur == j) { self.open = None; return Some(MenuOutcome::Closed); }
                    self.open_menu(j, bar, bounds, items_of);
                    return Some(MenuOutcome::Open);
                }
                let (_, m) = self.open.as_ref()?;
                let out = match m.pick(x, y) {
                    Some(id) if buttons & 1 != 0 => MenuOutcome::Chosen(id),
                    _ if m.contains(x, y) => return Some(MenuOutcome::Open),
                    _ => MenuOutcome::Closed,
                };
                self.open = None;
                Some(out)
            }
            Event::Button { .. } | Event::Wheel { .. } if self.open.is_some() => Some(MenuOutcome::Open),
            Event::Key { scan, ch } if self.open.is_some() => {
                let cur = self.open.as_ref().map_or(0, |(i, _)| *i);
                match (scan, ch) {
                    (0x17, _) => { self.open = None; Some(MenuOutcome::Closed) }
                    (3, _) if n > 0 => { self.open_menu((cur + 1) % n, bar, bounds, items_of); Some(MenuOutcome::Open) }
                    (4, _) if n > 0 => { self.open_menu((cur + n - 1) % n, bar, bounds, items_of); Some(MenuOutcome::Open) }
                    _ => {
                        let out = self.open.as_mut().and_then(|(_, m)| m.event(ev));
                        if let Some(MenuOutcome::Chosen(_) | MenuOutcome::Closed) = out { self.open = None; }
                        out
                    }
                }
            }
            _ => None,
        }
    }
    pub fn paint(&self, s: &mut dyn Surface, bar: Rect) {
        s.rect(bar.x, bar.y, bar.w, bar.h, pal::BG_BAR);
        s.rect(bar.x, bar.bottom() - 1, bar.w, 1, pal::BORDER);
        for (i, t) in self.titles.iter().enumerate() {
            let r = self.title_rect(bar, i);
            let open = matches!(&self.open, Some((c, _)) if *c == i);
            if open { s.rect(r.x, r.y + 2, r.w, r.h - 3, pal::PRESSED); }
            else if self.hover == Some(i) { s.rect(r.x, r.y + 2, r.w, r.h - 3, pal::HOVER); }
            s.ui_text(r.x + 10, r.y + (r.h - 9) / 2 + 1, t, pal::TEXT);
        }
        if let Some((_, m)) = &self.open { m.paint(s); }
    }
}
