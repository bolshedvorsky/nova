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
