//! nova-tui: the software text console of Nova's Rust programs.
//!
//! The firmware's text console only covers about 1280x800 pixels of a bigger framebuffer. This crate draws the character
//! grid itself: the cell grid is derived from the GOP size and an integer glyph scale (Terminus, 16x32 cells with one
//! unit of line leading at 1920x1200 = 160x66 characters, the grid centred and the remainder blank), a shadow grid remembers what is on screen and only the changed cells are sent to the
//! framebuffer (one Blt per run of changed cells in a row). Without a GOP it falls back to the firmware text console.
//!
//! Layers: [`Console`] holds the grid, colours, cursor, key queue and the diffing; it is generic over a [`Platform`]
//! (pixels out, keys in). The UEFI platform lives in `uefi` (only for the UEFI target); `testing::MemPlatform`
//! (feature `std`) is a fake screen with scripted keys for host tests.
#![cfg_attr(not(feature = "std"), no_std)]
extern crate alloc;

pub mod field;
pub mod font;
pub mod terminus;
pub mod keys;
pub mod platform;
#[cfg(feature = "std")]
pub mod testing;
#[cfg(target_os = "uefi")]
pub mod uefi;

pub use field::{FieldEvent, TextField};
pub use keys::{Key, RawKey};
pub use platform::Platform;

use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

/// A text attribute like UEFI's: low nibble foreground 0..15, bits 4..6 background 0..7.
pub type Attr = u8;
pub const DEFAULT_ATTR: Attr = 0x07;

/// The 16 colours as 0x00RRGGBB: the firmware console's palette (EDK2), so colours look as they did before.
pub const PALETTE: [u32; 16] = [
    0x000000, 0x000098, 0x009800, 0x009898, 0x980000, 0x980098, 0x989800, 0x989898,
    0x303030, 0x0000FF, 0x00FF00, 0x00FFFF, 0xFF0000, 0xFF00FF, 0xFFFF00, 0xFFFFFF,
];

pub fn fg_color(attr: Attr) -> u32 { PALETTE[(attr & 0x0F) as usize] }
pub fn bg_color(attr: Attr) -> u32 { PALETTE[((attr >> 4) & 0x07) as usize] }

/// Glyph scale for a screen height: 1x only for tiny screens, then 2x (1280x800, 1920x1200), 3x (4K), 4x (5K+). It is
/// reduced when the grid would get smaller than 64x24 (the file manager needs 60x12).
pub fn choose_scale(width: u32, height: u32) -> u32 {
    let mut s = if height < 480 { 1 } else if height < 1800 { 2 } else if height < 2880 { 3 } else { 4 };
    while s > 1 && { let (w, h) = font::cell_px(s as usize); width / (w as u32) < 64 || height / (h as u32) < 24 } { s -= 1; }
    s
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Cell { ch: char, attr: Attr, inverse: bool }
const BLANK: Cell = Cell { ch: ' ', attr: DEFAULT_ATTR, inverse: false };
/// Never equal to a real cell: marks the shadow grid as "unknown, redraw".
const UNKNOWN: Cell = Cell { ch: '\u{ffff}', attr: 0xff, inverse: true };

#[derive(Clone, Copy)]
enum Mode {
    /// software console on a framebuffer: scale, cell size in pixels, screen size in pixels, and the pixel offset of the
    /// grid (centred: the remainder of the screen is blank on all sides, so the last row is never cut by the screen edge)
    Pixels { scale: usize, cw: usize, chh: usize, width: u32, height: u32, ox: usize, oy: usize },
    /// the firmware text console (no GOP)
    Text,
}

pub struct Console<P: Platform> {
    p: P,
    mode: Mode,
    cols: usize,
    rows: usize,
    cells: Vec<Cell>,
    shown: Vec<Cell>,
    x: usize,
    y: usize,
    attr: Attr,
    cursor_on: bool,
    keys: VecDeque<Key>,
    scratch: Vec<u32>,
    closed: bool,
    /// Rows scrolled since the last flush.
    scrolled: usize,
}

impl<P: Platform> Console<P> {
    /// Console on the whole screen: the glyph scale is chosen from the screen height.
    pub fn new(p: P) -> Console<P> { Console::build(p, None) }

    /// Console with a fixed glyph scale (tests, or a program that wants bigger text).
    pub fn with_scale(p: P, scale: u32) -> Console<P> { Console::build(p, Some(scale.max(1))) }

    fn build(p: P, forced: Option<u32>) -> Console<P> {
        let (mode, cols, rows) = match p.pixel_size() {
            Some((w, h)) if w as usize >= font::CELL_W && h as usize >= font::CELL_H => {
                let s = forced.unwrap_or_else(|| choose_scale(w, h)) as usize;
                let (cw, chh) = font::cell_px(s);
                let (cols, rows) = ((w as usize / cw).max(1), (h as usize / chh).max(1));
                let (ox, oy) = ((w as usize).saturating_sub(cols * cw) / 2, (h as usize).saturating_sub(rows * chh) / 2);
                (Mode::Pixels { scale: s, cw, chh, width: w, height: h, ox, oy }, cols, rows)
            }
            _ => { let (c, r) = p.text_size(); (Mode::Text, c.max(1), r.max(1)) }
        };
        let attr = p.base_attr();
        let mut c = Console { p, mode, cols, rows, cells: vec![BLANK; cols * rows], shown: vec![UNKNOWN; cols * rows],
                              x: 0, y: 0, attr, cursor_on: false, keys: VecDeque::new(), scratch: Vec::new(), closed: false, scrolled: 0 };
        c.p.reclaim();
        c.blank_screen();
        c
    }

    /// Text columns and rows.
    pub fn size(&self) -> (usize, usize) { (self.cols, self.rows) }
    pub fn scale(&self) -> usize { match self.mode { Mode::Pixels { scale, .. } => scale, Mode::Text => 0 } }
    pub fn is_text_mode(&self) -> bool { matches!(self.mode, Mode::Text) }
    pub fn platform(&self) -> &P { &self.p }
    pub fn platform_mut(&mut self) -> &mut P { &mut self.p }

    // ---------------------------------------------------------------- state
    /// Move the drawing position (and the cursor).
    pub fn goto(&mut self, col: usize, row: usize) { self.x = col.min(self.cols); self.y = row.min(self.rows - 1); }
    pub fn pos(&self) -> (usize, usize) { (self.x, self.y) }
    pub fn set_color(&mut self, attr: Attr) { self.attr = attr & 0x7F; }
    pub fn color(&self) -> Attr { self.attr }
    /// Back to the colour the program was started with.
    pub fn reset_color(&mut self) { self.attr = self.p.base_attr(); }
    pub fn show_cursor(&mut self, on: bool) { self.cursor_on = on; }
    pub fn cursor_visible(&self) -> bool { self.cursor_on }

    /// Blank the grid with the current background and home the cursor.
    pub fn clear(&mut self) {
        let blank = Cell { ch: ' ', attr: self.attr, inverse: false };
        self.cells.iter_mut().for_each(|c| *c = blank);
        self.x = 0; self.y = 0;
    }

    // ---------------------------------------------------------------- drawing
    /// Draw `s` at the drawing position in the current colour; the text is clipped at the right edge (no wrapping).
    pub fn draw(&mut self, s: &str) {
        for ch in s.chars() { self.put_cell(self.x, self.y, ch, self.attr); if self.x < self.cols { self.x += 1; } }
    }

    /// Draw `s` at (col,row) in `attr` without touching the drawing position or the current colour. Clipped.
    pub fn put(&mut self, col: usize, row: usize, attr: Attr, s: &str) {
        for (i, ch) in s.chars().enumerate() { self.put_cell(col + i, row, ch, attr); }
    }

    fn put_cell(&mut self, col: usize, row: usize, ch: char, attr: Attr) {
        if col < self.cols && row < self.rows { self.cells[row * self.cols + col] = Cell { ch, attr: attr & 0x7F, inverse: false }; }
    }

    /// The character in a cell (' ' outside the grid).
    pub fn char_at(&self, col: usize, row: usize) -> char { if col < self.cols && row < self.rows { self.cells[row * self.cols + col].ch } else { ' ' } }
    pub fn attr_at(&self, col: usize, row: usize) -> Attr { if col < self.cols && row < self.rows { self.cells[row * self.cols + col].attr } else { 0 } }

    /// The grid as text, one line per row, trailing spaces trimmed (for tests).
    pub fn text(&self) -> Vec<alloc::string::String> {
        (0..self.rows).map(|r| {
            let mut s: alloc::string::String = (0..self.cols).map(|c| self.char_at(c, r)).collect();
            s.truncate(s.trim_end().len());
            s
        }).collect()
    }

    /// Terminal-style output at the drawing position: '\n' starts a new line, '\r' returns to column 0, text wraps at the
    /// right edge and the grid scrolls up when the bottom is passed.
    pub fn print(&mut self, s: &str) {
        for ch in s.chars() {
            match ch {
                '\r' => self.x = 0,
                '\n' => { self.x = 0; self.line_feed(); }
                _ => {
                    if self.x >= self.cols { self.x = 0; self.line_feed(); }
                    self.put_cell(self.x, self.y, ch, self.attr);
                    self.x += 1;
                }
            }
        }
    }

    fn line_feed(&mut self) { if self.y + 1 >= self.rows { self.scroll_up(1); } else { self.y += 1; } }

    /// Scroll the grid up by `n` rows; the new rows at the bottom are blank in the current background.
    pub fn scroll_up(&mut self, n: usize) {
        let n = n.min(self.rows);
        self.scrolled = self.scrolled.saturating_add(n);
        self.cells.drain(0..n * self.cols);
        let blank = Cell { ch: ' ', attr: self.attr, inverse: false };
        self.cells.extend(core::iter::repeat(blank).take(n * self.cols));
    }

    // ---------------------------------------------------------------- output to the platform
    /// Paint the whole screen black and forget what was shown: the next `flush` redraws everything.
    fn blank_screen(&mut self) {
        if let Mode::Pixels { width, height, .. } = self.mode { self.p.fill(0, 0, width, height, 0); }
        self.shown.iter_mut().for_each(|c| *c = UNKNOWN);
    }

    /// The cell as it must appear on screen (the cursor is the cell in inverse video).
    fn effective(&self, i: usize) -> Cell {
        let mut c = self.cells[i];
        if self.cursor_on && self.y * self.cols + self.x == i && self.x < self.cols { c.inverse = true; }
        c
    }

    /// Send what changed since the last flush to the screen. Returns the number of cells redrawn.
    pub fn flush(&mut self) -> usize {
        match self.mode {
            Mode::Pixels { scale, cw, chh, ox, oy, .. } => self.flush_pixels((scale, cw, chh), (ox, oy)),
            Mode::Text => self.flush_text(),
        }
    }

    /// After a scroll, move the pixels already on screen instead of drawing every cell again.
    fn move_scrolled(&mut self, (_, cw, chh): (usize, usize, usize), (ox, oy): (usize, usize)) {
        let n = core::mem::take(&mut self.scrolled);
        if n == 0 || n >= self.rows || self.shown.iter().all(|&c| c == UNKNOWN) { return; }
        if !self.p.move_up(ox as u32, (oy + n * chh) as u32, oy as u32, (self.cols * cw) as u32, ((self.rows - n) * chh) as u32) { return; }
        self.shown.copy_within(n * self.cols.., 0);
        let keep = (self.rows - n) * self.cols;
        self.shown[keep..].iter_mut().for_each(|c| *c = UNKNOWN);
    }

    fn flush_pixels(&mut self, cell: (usize, usize, usize), origin: (usize, usize)) -> usize {
        self.move_scrolled(cell, origin);
        let mut redrawn = 0;
        for row in 0..self.rows {
            let mut col = 0;
            while col < self.cols {
                if self.effective(row * self.cols + col) == self.shown[row * self.cols + col] { col += 1; continue; }
                let start = col;
                while col < self.cols && self.effective(row * self.cols + col) != self.shown[row * self.cols + col] { col += 1; }
                self.draw_run(row, start, col, cell, origin);
                redrawn += col - start;
            }
        }
        redrawn
    }

    /// Render cells start..end of a row into one pixel buffer and send it with a single blit.
    fn draw_run(&mut self, row: usize, start: usize, end: usize, (scale, cw, chh): (usize, usize, usize), (ox, oy): (usize, usize)) {
        let n = end - start;
        let stride = n * cw;
        self.scratch.clear();
        self.scratch.resize(stride * chh, 0);
        for i in 0..n {
            let idx = row * self.cols + start + i;
            let c = self.effective(idx);
            let (fg, bg) = if c.inverse { (bg_color(c.attr), fg_color(c.attr)) } else { (fg_color(c.attr), bg_color(c.attr)) };
            font::draw_cell(&mut self.scratch[i * cw..], stride, scale, c.ch, fg, bg);
            self.shown[idx] = c;
        }
        self.p.blit((ox + start * cw) as u32, (oy + row * chh) as u32, stride as u32, chh as u32, &self.scratch);
    }

    /// Text mode: runs of equal attribute go to the firmware console.
    fn flush_text(&mut self) -> usize {
        let mut redrawn = 0;
        for row in 0..self.rows {
            let mut col = 0;
            while col < self.cols {
                let i = row * self.cols + col;
                if self.cells[i] == self.shown[i] { col += 1; continue; }
                let attr = self.cells[i].attr;
                let start = col;
                let mut text: Vec<char> = Vec::new();
                while col < self.cols && self.cells[row * self.cols + col] != self.shown[row * self.cols + col] && self.cells[row * self.cols + col].attr == attr {
                    text.push(self.cells[row * self.cols + col].ch);
                    self.shown[row * self.cols + col] = self.cells[row * self.cols + col];
                    col += 1;
                }
                self.p.text_put(start, row, attr, &text);
                redrawn += col - start;
            }
        }
        self.p.text_cursor(self.x.min(self.cols - 1), self.y, self.cursor_on);
        redrawn
    }

    // ---------------------------------------------------------------- keys
    /// Non-blocking: the next key if one is waiting. Typed-ahead keys are never lost.
    pub fn poll_key(&mut self) -> Option<Key> {
        if let Some(k) = self.keys.pop_front() { return Some(k); }
        self.p.poll_raw().map(Key::from_raw)
    }

    /// Test hook: show the grid (text and first-cell colours) to a platform that wants snapshots.
    fn snapshot(&mut self) {
        if !self.p.wants_snapshots() { return; }
        let attrs: Vec<u8> = (0..self.rows).map(|r| self.attr_at(0, r)).collect();
        self.p.idle_attrs(&attrs);
        let t = self.text();
        self.p.idle(&t);
    }

    /// Non-blocking, for programs that poll while they animate (a live log): shows the pending changes, lets a test
    /// platform take its snapshots, and returns the next key if one is waiting.
    pub fn poll_key_watched(&mut self) -> Option<Key> {
        self.flush();
        self.snapshot();
        self.poll_key()
    }

    /// Blocking: shows the pending changes, then waits for a key.
    pub fn read_key(&mut self) -> Key {
        self.flush();
        loop {
            self.snapshot();
            if let Some(k) = self.poll_key() { return k; }
            self.p.wait_raw();
        }
    }

    /// Non-blocking: is Esc or Ctrl-C waiting? Those keys are consumed; every other key stays queued for `read_key`.
    pub fn interrupted(&mut self) -> bool {
        let mut hit = false;
        while let Some(r) = self.p.poll_raw() {
            match Key::from_raw(r) {
                Key::Esc | Key::Ctrl('c') => hit = true,
                k => self.keys.push_back(k),
            }
        }
        hit
    }

    // ---------------------------------------------------------------- handing the screen to other programs
    /// Give the screen back to the firmware console (blank framebuffer, text cursor on, normal colour) so another
    /// program or plain text output can use it. `resume` takes it again.
    pub fn suspend(&mut self) {
        self.p.restore();
        self.shown.iter_mut().for_each(|c| *c = UNKNOWN);
    }

    /// Firmware text output while suspended (the "Running ..." screen of a file manager).
    pub fn firmware_print(&mut self, s: &str) { self.p.print(s); }
    /// Colour of the firmware text output while suspended.
    pub fn firmware_color(&mut self, attr: Attr) { self.p.text_attr(attr); }

    /// Wait for a key without drawing the grid (the screen belongs to the firmware while suspended).
    pub fn wait_key_unflushed(&mut self) -> Key {
        loop {
            if let Some(k) = self.poll_key() { return k; }
            self.p.wait_raw();
        }
    }

    /// Take the screen back after `suspend` or after a child program drew on it: everything is redrawn at the next flush.
    pub fn resume(&mut self) {
        self.p.reclaim();
        self.blank_screen();
    }

    /// Leave the screen clean for the shell: framebuffer blank, firmware cursor and colour restored.
    pub fn close(&mut self) {
        if !self.closed { self.closed = true; self.p.restore(); }
    }
}

impl<P: Platform> Drop for Console<P> {
    fn drop(&mut self) { self.close(); }
}
