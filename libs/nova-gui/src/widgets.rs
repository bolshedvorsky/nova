//! The GUI layer's behaviour widgets. [`crate::ui`] draws parts (buttons, bars, a scroll track); these own the state and the
//! event handling that every application used to write for itself, so an application states *what* it wants (a prompt, a
//! question, a scrolling list, menus) and the layer does the *how*:
//!
//! - [`ClickTracker`]: double clicks
//! - [`ScrollBar`]: press, page jump, drag and wheel on a vertical scroll bar, plus painting it
//! - [`MenuSystem`]: a menu bar and a right-click popup with the right priority between them
//! - [`Prompt`]: an inline "label: text" box (find, go to, a name) over a [`TextField`]
//! - [`Confirm`]: an inline question with buttons ("Save changes?")
//!
//! They draw into the window's own surface and consume [`Event`]s; the application owns the rest.
use crate::api::Event;
use crate::surface::{ui_text_w, Surface};
use crate::ui::{self, pal, BtnState, MenuItem, MenuOutcome, PopupMenu, Rect};
use alloc::string::String;
use alloc::vec::Vec;
use nova_tui::{FieldEvent, Key, TextField};

impl Event {
    /// The key of a `Key` event, decoded (applications never match on scan codes).
    pub fn key(&self) -> Option<Key> {
        match *self { Event::Key { scan, ch } => Some(Key::from_raw(nova_tui::RawKey { scan, unicode: ch })), _ => None }
    }
}

// ---------------------------------------------------------------- double clicks
/// Two clicks on the same target within this many milliseconds are a double click.
pub const DOUBLE_CLICK_MS: u32 = 400;

/// Remembers the last click. `target` is anything that identifies what was clicked (a row, a text position).
#[derive(Clone, Copy, Debug, Default)]
pub struct ClickTracker { target: i64, ms: u32, armed: bool }
impl ClickTracker {
    pub fn new() -> ClickTracker { ClickTracker::default() }
    /// Register a click; true when it completes a double click (the tracker then starts over).
    pub fn click(&mut self, target: i64, ms: u32) -> bool {
        let double = self.armed && self.target == target && ms.wrapping_sub(self.ms) < DOUBLE_CLICK_MS;
        *self = ClickTracker { target, ms, armed: !double };
        double
    }
}

// ---------------------------------------------------------------- scroll bar
/// State of a vertical scroll bar: only the grab while the thumb is dragged. The position (`top`), the counts and the track
/// are the application's and passed in, so the same bar serves a text, a list and a log.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollBar { grab: Option<i32> }
impl ScrollBar {
    pub fn new() -> ScrollBar { ScrollBar::default() }
    pub fn dragging(&self) -> bool { self.grab.is_some() }
    fn max_top(total: usize, visible: usize) -> usize { total.saturating_sub(visible) }
    /// A left press at (x, y). `None`: not on the track. `Some(top)`: the new first line (a click above or below the thumb
    /// pages by a view minus one line; on the thumb it starts a drag and keeps `top`).
    pub fn press(&mut self, track: Rect, total: usize, visible: usize, top: usize, x: i32, y: i32) -> Option<usize> {
        if !track.contains(x, y) { return None; }
        let (ty, th) = ui::vscroll_thumb(track, total, visible, top);
        if y >= ty && y < ty + th { self.grab = Some(y - ty); return Some(top); }
        let page = visible.saturating_sub(1).max(1);       // one line of overlap, like PgUp / PgDn
        let max = Self::max_top(total, visible);
        Some(if y < ty { top.saturating_sub(page) } else { (top + page).min(max) })
    }
    /// The pointer moved with the thumb grabbed: the new first line.
    pub fn drag(&self, track: Rect, total: usize, visible: usize, y: i32) -> Option<usize> {
        self.grab.map(|g| ui::vscroll_top(track, total, visible, g, y))
    }
    pub fn release(&mut self) { self.grab = None; }
    /// The first line after `delta` wheel notches (positive = down), three lines each.
    pub fn wheel(top: usize, delta: i32, total: usize, visible: usize) -> usize {
        (top as i64 + delta as i64 * 3).clamp(0, Self::max_top(total, visible) as i64) as usize
    }
    pub fn paint(&self, s: &mut dyn Surface, track: Rect, total: usize, visible: usize, top: usize, hover: bool) {
        ui::vscroll(s, track, total, visible, top, hover || self.grab.is_some());
    }
}

// ---------------------------------------------------------------- menus
/// What a [`MenuSystem`] asks the application to do.
pub use ui::MenuOutcome as MenuEvent;

/// An optional menu bar plus the right-click popup. A popup has priority (a tall popup can slide over the bar); opening a bar
/// menu closes the popup. The application builds items when a menu opens and acts on `Chosen(id)`.
#[derive(Clone, Debug)]
pub struct MenuSystem { bar: Option<ui::MenuBar>, popup: Option<PopupMenu> }
impl MenuSystem {
    /// With a bar of these titles.
    pub fn with_bar(titles: &[&'static str]) -> MenuSystem { MenuSystem { bar: Some(ui::MenuBar::new(titles)), popup: None } }
    /// Right-click popups only.
    pub fn popup_only() -> MenuSystem { MenuSystem { bar: None, popup: None } }
    /// Open a popup at (x, y) inside a `bounds` sized surface.
    pub fn open_popup(&mut self, items: &[MenuItem], x: i32, y: i32, bounds: (i32, i32)) {
        if let Some(b) = &mut self.bar { b.close(); }
        self.popup = Some(PopupMenu::open(items, x, y, bounds.0, bounds.1));
    }
    pub fn close(&mut self) { self.popup = None; if let Some(b) = &mut self.bar { b.close(); } }
    pub fn is_open(&self) -> bool { self.popup.is_some() || self.bar.as_ref().is_some_and(|b| b.is_open()) }
    pub fn popup_rect(&self) -> Option<Rect> { self.popup.as_ref().map(|p| p.rect()) }
    pub fn bar_menu_rect(&self) -> Option<Rect> { self.bar.as_ref().and_then(|b| b.menu_rect()) }
    /// Feed an event. `bar_items(i)` makes the items of bar menu `i`. `None`: not a menu event, handle it as usual.
    pub fn event(&mut self, ev: &Event, bar: Rect, bounds: (i32, i32), bar_items: &dyn Fn(usize) -> Vec<MenuItem>) -> Option<MenuOutcome> {
        if let Some(p) = &mut self.popup {
            if let Some(out) = p.event(ev) {
                if out != MenuOutcome::Open { self.popup = None; }
                return Some(out);
            }
        }
        let out = self.bar.as_mut()?.event(ev, bar, bounds, bar_items)?;
        if self.bar.as_ref().is_some_and(|b| b.is_open()) { self.popup = None; }
        Some(out)
    }
    /// Paint last, over everything.
    pub fn paint(&self, s: &mut dyn Surface, bar: Rect) {
        if let Some(b) = &self.bar { b.paint(s, bar); }
        if let Some(p) = &self.popup { p.paint(s); }
    }
}

// ---------------------------------------------------------------- prompt
/// What a [`Prompt`] did with an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptOutcome { Editing, Accepted(String), Cancelled }

/// An inline "label: text" box. The application keeps `Option<Prompt>` and lets it have the keys while it exists.
#[derive(Clone, Debug)]
pub struct Prompt { pub label: &'static str, pub field: TextField }
impl Prompt {
    pub fn new(label: &'static str, initial: &str, max: usize) -> Prompt { Prompt { label, field: TextField::with_text(max, initial) } }
    /// Names: no path separators or characters a FAT volume refuses.
    pub fn name(label: &'static str, initial: &str) -> Prompt {
        Prompt { label, field: TextField::with_text(200, initial).allow(|c| ui_name_char(c)) }
    }
    /// `None` for events that are not keys.
    pub fn event(&mut self, ev: &Event) -> Option<PromptOutcome> {
        let k = ev.key()?;
        Some(match self.field.key(&k) {
            FieldEvent::Accept => PromptOutcome::Accepted(String::from(self.field.text())),
            FieldEvent::Cancel => PromptOutcome::Cancelled,
            FieldEvent::Pending => PromptOutcome::Editing,
        })
    }
    pub fn paint(&self, s: &mut dyn Surface, area: Rect) { ui::input_box(s, area, self.label, self.field.text()); }
}
fn ui_name_char(c: char) -> bool { (' '..='~').contains(&c) && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') }

// ---------------------------------------------------------------- confirm
/// What a [`Confirm`] decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmOutcome { Open, Picked(usize), Cancelled }

/// An inline question with buttons, right-aligned in `area` (Esc cancels, Enter takes the default button, a button's hot key
/// picks it). Hover and press are tracked here.
#[derive(Clone, Debug)]
pub struct Confirm { message: String, buttons: Vec<(&'static str, char)>, default: usize, hover: Option<usize>, pressed: Option<usize> }
impl Confirm {
    /// `buttons`: label and hot key (lower case, '\0' for none); `default`: the button Enter picks.
    pub fn new(message: &str, buttons: &[(&'static str, char)], default: usize) -> Confirm {
        Confirm { message: String::from(message), buttons: buttons.to_vec(), default, hover: None, pressed: None }
    }
    pub fn button_rects(&self, area: Rect) -> Vec<Rect> {
        let mut x = area.right() - 6;
        let mut v: Vec<Rect> = self.buttons.iter().rev().map(|(l, _)| { let w = ui_text_w(l) + 24; x -= w; let r = Rect::new(x, area.y + 4, w, area.h - 8); x -= 6; r }).collect();
        v.reverse();
        v
    }
    pub fn event(&mut self, ev: &Event, area: Rect) -> Option<ConfirmOutcome> {
        let rects = self.button_rects(area);
        let at = |x: i32, y: i32| rects.iter().position(|r| r.contains(x, y));
        match *ev {
            Event::Mouse { x, y, .. } => { self.hover = at(x, y); Some(ConfirmOutcome::Open) }
            Event::Button { x, y, buttons, changed } if changed & 1 != 0 => {
                if buttons & 1 != 0 { self.pressed = at(x, y); return Some(ConfirmOutcome::Open); }
                let p = self.pressed.take();
                Some(match (p, at(x, y)) { (Some(a), Some(b)) if a == b => ConfirmOutcome::Picked(a), _ => ConfirmOutcome::Open })
            }
            Event::Button { .. } | Event::Wheel { .. } => Some(ConfirmOutcome::Open),
            Event::Key { .. } => Some(match ev.key()? {
                Key::Esc | Key::Ctrl('c') => ConfirmOutcome::Cancelled,
                Key::Enter => ConfirmOutcome::Picked(self.default),
                Key::Char(c) => match self.buttons.iter().position(|(_, h)| *h != '\0' && *h == c.to_ascii_lowercase()) { Some(i) => ConfirmOutcome::Picked(i), None => ConfirmOutcome::Open },
                _ => ConfirmOutcome::Open,
            }),
            _ => None,
        }
    }
    pub fn paint(&self, s: &mut dyn Surface, area: Rect) {
        s.rect(area.x, area.y, area.w, area.h, pal::BG_ALT);
        s.frame_box(area.x, area.y, area.w, area.h, pal::ACCENT);
        s.ui_text_clip(area.x + 10, area.y + (area.h - 9) / 2 + 1, (area.w - 20).max(0), &self.message, pal::TEXT);
        for (i, r) in self.button_rects(area).into_iter().enumerate() {
            let label = self.buttons[i].0;
            let primary = i == self.default;
            let st = BtnState { hover: self.hover == Some(i), down: self.pressed == Some(i), primary };
            ui::flat_button(s, r, "", false, st);
            s.ui_text(r.x + (r.w - ui_text_w(label)) / 2, r.y + (r.h - 9) / 2 + 1, label, if primary { pal::WHITE } else { pal::TEXT });
        }
    }
}
