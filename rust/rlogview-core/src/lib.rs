//! rlogview: the text-mode log console, ported from apps/logview. A full-screen, scrollable view of the kernel log with
//! live follow, level and facility filters, search and clear. The log comes from a `LogSource` (the services protocol on
//! the real system); drawing and keys use `nova_tui::Console`, so the viewer fills the whole screen at any resolution.
//!
//!   Up Down PgUp PgDn Home End   move (End = latest entry and follow)     Left Right   scroll sideways
//!   Space   follow new entries on / off     1..6   show critical .. everything     f / F   next / previous facility
//!   /       search                          n / N  next / previous match            c      clear the kernel log
//!   q  Esc  F10   quit
#![cfg_attr(not(test), no_std)]
extern crate alloc;

pub mod model;

use alloc::format;
use alloc::string::{String, ToString};
use model::{level_name, LogModel, LogSource};

/// Longest text typed at the search prompt.
const PROMPT_MAX: usize = 40;
use nova_tui::{Console, Key, Platform};

const A_HEAD: u8 = 0x1F; // white on blue
const A_FOOT: u8 = 0x70; // black on grey
const A_SEL: u8 = 0x70;
const A_HIT: u8 = 0x1F;

pub const MIN_COLS: usize = 40;
pub const MIN_ROWS: usize = 6;

/// Colour of a line by level: critical white on red, error red, warning yellow, info grey, debug cyan, verbose dark grey.
pub fn level_attr(level: u8) -> u8 {
    match level { 0 => 0x4F, 1 => 0x0C, 2 => 0x0E, 3 => 0x07, 4 => 0x0B, _ => 0x08 }
}

/// The message the program prints after the screen is given back (empty on a normal exit) and the exit status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit { pub status: i32, pub message: String }

struct Viewer<'a, P: Platform, S: LogSource> {
    con: &'a mut Console<P>,
    src: &'a mut S,
    m: LogModel,
    cols: usize,
    rows: usize,
    sel: isize,
    top: isize,
    hoff: usize,
    follow: bool,
    /// one-line message shown in the header until the next key
    note: String,
}

/// Run the viewer until the user quits.
pub fn run<P: Platform, S: LogSource>(con: &mut Console<P>, src: &mut S) -> Exit {
    if src.facility(0).is_none() {
        return Exit { status: 1, message: "logview: this kernel has no log service (needs Nova services version 4)".to_string() };
    }
    let (cols, rows) = con.size();
    if cols < MIN_COLS || rows < MIN_ROWS {
        return Exit { status: 1, message: "screen too small for logview (need 40x6)".to_string() };
    }
    let m = LogModel::new(src);
    let mut v = Viewer { con, src, m, cols, rows, sel: 0, top: 0, hoff: 0, follow: true, note: String::new() };
    v.main_loop();
    Exit { status: 0, message: String::new() }
}

impl<'a, P: Platform, S: LogSource> Viewer<'a, P, S> {
    fn visible_rows(&self) -> isize { self.rows as isize - 2 }

    /// Write `s` (from character `skip`) at (0,row), padded or cut to the screen width.
    fn put_row(&mut self, row: usize, s: &str, skip: usize, attr: u8) {
        let text: String = s.chars().skip(skip).map(|c| if (c as u32) < 32 { '.' } else { c })
            .chain(core::iter::repeat(' ')).take(self.cols).collect();
        self.con.put(0, row, attr, &text);
    }

    fn fac_label(&self) -> &str { match self.m.fac { None => "all", Some(f) => self.m.fac_name(f) } }

    fn draw(&mut self) {
        let vr = self.visible_rows();
        let nvis = self.m.nvis() as isize;
        if self.follow && nvis > 0 { self.sel = nvis - 1; }
        if self.sel >= nvis { self.sel = nvis - 1; }
        if self.sel < 0 { self.sel = 0; }
        if self.follow { self.top = (nvis - vr).max(0); }
        else if self.sel < self.top { self.top = self.sel; }
        else if self.sel >= self.top + vr { self.top = self.sel - vr + 1; }
        let mut head = format!(" Nova log   level: {}   facility: {}   {}   {} of {} entries{}{}", level_name(self.m.maxlvl), self.fac_label(),
                               if self.follow { "FOLLOW" } else { "paused" }, nvis, self.m.n(),
                               if self.m.lost > 0 { "   (some lost)" } else { "" }, if self.note.is_empty() { "" } else { "   " });
        head.push_str(&self.note);
        self.put_row(0, &head, 0, A_HEAD);
        for r in 0..vr {
            let i = self.top + r;
            if i >= nvis { self.put_row(1 + r as usize, "", 0, 0x07); continue; }
            let e = &self.m.e[self.m.vis[i as usize]];
            let line = self.m.line(e);
            let mut a = level_attr(e.level);
            if self.m.is_match(e) { a = A_HIT; }
            if !self.follow && i == self.sel { a = A_SEL; }
            self.put_row(1 + r as usize, &line, self.hoff, a);
        }
        self.put_row(self.rows - 1, " 1-6 level  f/F facility  / search  n/N next  Space follow  c clear  q quit", 0, A_FOOT);
    }

    fn filters_changed(&mut self) {
        self.m.refilter();
        let n = self.m.nvis() as isize;
        if self.sel >= n { self.sel = n - 1; }
        if self.sel < 0 { self.sel = 0; }
    }

    /// "/": read the search text on the bottom row. True if Enter ended it.
    fn prompt_search(&mut self) -> bool {
        let mut t = self.m.search.clone();
        loop {
            let line = format!(" Search: {}_", t);
            self.put_row(self.rows - 1, &line, 0, A_FOOT);
            match self.con.read_key() {
                Key::Enter => { self.m.search = t; return true; }
                Key::Esc => return false,
                Key::Backspace => { t.pop(); }
                Key::Char(c) if (' '..'\u{7f}').contains(&c) && t.len() < PROMPT_MAX => t.push(c),
                _ => {}
            }
        }
    }

    fn goto_match(&mut self, dir: isize) {
        let nvis = self.m.nvis() as isize;
        let cur = if self.follow { nvis } else { self.sel };                  // following: search backwards from the end
        let mut i = self.m.find(if dir > 0 && self.follow { -1 } else { cur }, dir);
        if i.is_none() { i = self.m.find(if dir > 0 { -1 } else { nvis }, dir); }   // wrap around
        match i {
            None => self.note = format!("not found: {}", self.m.search),
            Some(i) => { self.follow = false; self.sel = i as isize; }
        }
    }

    /// One key. True to quit.
    fn on_key(&mut self, key: Key) -> bool {
        let vr = self.visible_rows();
        let nvis = self.m.nvis() as isize;
        self.note.clear();
        match key {
            Key::Char('q' | 'Q') | Key::Esc | Key::F(10) => return true,
            Key::Up => { self.follow = false; self.sel -= 1; }
            Key::Down => { self.follow = false; self.sel += 1; }
            Key::PgUp => { self.follow = false; self.sel -= vr - 1; }
            Key::PgDn => { self.follow = false; self.sel += vr - 1; }
            Key::Home => { self.follow = false; self.sel = 0; }
            Key::End => { self.follow = true; self.sel = nvis - 1; }
            Key::Left => self.hoff = self.hoff.saturating_sub(8),
            Key::Right => self.hoff += 8,
            Key::Char(' ') => self.follow = !self.follow,
            Key::Char(c @ '1'..='6') => { self.m.maxlvl = c as u8 - b'1'; self.filters_changed(); }
            Key::Char('f') => { self.m.fac = match self.m.fac { Some(f) if f + 1 < self.m.nfac => Some(f + 1), Some(_) => None, None if self.m.nfac > 0 => Some(0), None => None }; self.filters_changed(); }
            Key::Char('F') => { self.m.fac = match self.m.fac { None => self.m.nfac.checked_sub(1), Some(0) => None, Some(f) => Some(f - 1) }; self.filters_changed(); }
            Key::Char('/') => { if self.prompt_search() && !self.m.search.is_empty() { self.goto_match(1); } }
            Key::Char('n') => self.goto_match(1),
            Key::Char('N') => self.goto_match(-1),
            Key::Char('c' | 'C') => { self.m.clear(self.src); self.sel = 0; self.top = 0; self.note = "log cleared".to_string(); }
            _ => {}
        }
        let nvis = self.m.nvis() as isize;
        if nvis > 0 && self.sel >= nvis { self.sel = nvis - 1; }
        if self.sel < 0 { self.sel = 0; }
        false
    }

    fn main_loop(&mut self) {
        self.con.show_cursor(false);
        self.con.reset_color();
        self.con.clear();
        self.m.refilter();
        let mut dirty = true;
        loop {
            let (c, r) = self.con.size();
            if (c, r) != (self.cols, self.rows) { self.cols = c; self.rows = r; self.con.clear(); dirty = true; }
            if self.m.poll(self.src) > 0 { dirty = true; }
            if dirty { self.draw(); dirty = false; }
            match self.con.poll_key_watched() {
                Some(k) => { if self.on_key(k) { break; } dirty = true; }
                None => self.src.sleep(),
            }
        }
        self.con.reset_color();
        self.con.clear();
        self.con.show_cursor(true);
    }
}
