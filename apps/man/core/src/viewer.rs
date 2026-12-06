//! The full-screen viewer: the index of all pages (grouped, searchable), and one page at a time.
//!
//!   Index   Up Down PgUp PgDn Home End  move     Enter  open     /  search names and summaries     n  next hit     Tab  next group
//!           Esc  show everything again (after a search)     q  quit
//!   Page    Up Down PgUp PgDn Home End Space  scroll     /  search the page     n / N  next / previous hit     q Esc  back
use crate::{render, search, all, Group, Page, Row};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_tui::{Console, Key, Platform};

const A_HEAD: u8 = 0x1F;   // white on blue
const A_FOOT: u8 = 0x70;   // black on grey
const A_SEL: u8 = 0x70;
const A_TITLE: u8 = 0x0B;  // cyan: group and section headings
const A_HIT: u8 = 0x1F;
const A_TEXT: u8 = 0x07;
const PROMPT_MAX: usize = 40;
pub const MIN_COLS: usize = 40;
pub const MIN_ROWS: usize = 6;

/// A line of the index: a group heading, or a page (its position in `list`).
enum Line { Group(Group), Entry(usize) }

struct Viewer<'a, P: Platform> {
    con: &'a mut Console<P>,
    cols: usize,
    rows: usize,
    filter: String,
    list: Vec<&'static Page>,
    lines: Vec<Line>,
    sel: usize,
    top: usize,
    /// the open page, its layout, the first row shown and the page search
    page: Option<&'static Page>,
    text: Vec<Row>,
    ptop: usize,
    find: String,
    note: String,
}

/// Run the viewer until the user quits. `first`: a page to open at once (it goes back to the index with Esc).
pub fn run<P: Platform>(con: &mut Console<P>, first: Option<&'static Page>, sleep: &mut dyn FnMut()) -> i32 {
    let (cols, rows) = con.size();
    if cols < MIN_COLS || rows < MIN_ROWS { return 1; }
    let mut v = Viewer { con, cols, rows, filter: String::new(), list: Vec::new(), lines: Vec::new(), sel: 0, top: 0, page: None, text: Vec::new(),
                         ptop: 0, find: String::new(), note: String::new() };
    v.relist();
    if let Some(p) = first { v.open(p); }
    v.main_loop(sleep);
    0
}

impl<'a, P: Platform> Viewer<'a, P> {
    fn body_rows(&self) -> usize { self.rows - 2 }

    fn put_row(&mut self, row: usize, s: &str, attr: u8) {
        let text: String = s.chars().map(|c| if (c as u32) < 32 { '.' } else { c }).chain(core::iter::repeat(' ')).take(self.cols).collect();
        self.con.put(0, row, attr, &text);
    }

    /// The index for the current filter.
    fn relist(&mut self) {
        self.list = if self.filter.is_empty() { all() } else { search(&self.filter) };
        self.lines.clear();
        if self.filter.is_empty() {
            for g in Group::ALL {
                let mut first = true;
                for (i, p) in self.list.iter().enumerate() {
                    if p.group != g { continue; }
                    if first { self.lines.push(Line::Group(g)); first = false; }
                    self.lines.push(Line::Entry(i));
                }
            }
        } else { for i in 0..self.list.len() { self.lines.push(Line::Entry(i)); } }
        self.sel = self.sel.min(self.list.len().saturating_sub(1));
    }

    fn open(&mut self, p: &'static Page) {
        self.page = Some(p);
        self.text = render(p, self.cols);
        self.ptop = 0;
    }

    fn sel_line(&self) -> usize { self.lines.iter().position(|l| matches!(l, Line::Entry(i) if *i == self.sel)).unwrap_or(0) }

    fn draw_index(&mut self) {
        let vr = self.body_rows();
        let at = self.sel_line();
        if at < self.top { self.top = at.saturating_sub(usize::from(at > 0 && matches!(self.lines.get(at - 1), Some(Line::Group(_))))); }
        else if at >= self.top + vr { self.top = at + 1 - vr; }
        let head = if self.filter.is_empty() { format!(" Nova manual   {} commands and programs", self.list.len()) }
                   else { format!(" Nova manual   {} matches for \"{}\"", self.list.len(), self.filter) };
        let head = if self.note.is_empty() { head } else { format!("{}   {}", head, self.note) };
        self.put_row(0, &head, A_HEAD);
        for r in 0..vr {
            match self.lines.get(self.top + r) {
                None => self.put_row(1 + r, "", A_TEXT),
                Some(Line::Group(g)) => { let t = format!(" {}", g.title()); self.put_row(1 + r, &t, A_TITLE) }
                Some(Line::Entry(i)) => {
                    let p = self.list[*i];
                    let t = format!("   {:<12}{}", p.name, p.summary);
                    self.put_row(1 + r, &t, if *i == self.sel { A_SEL } else { A_TEXT });
                }
            }
        }
        self.put_row(self.rows - 1, " Enter open  / search  n next  Tab group  Esc all  q quit", A_FOOT);
    }

    fn draw_page(&mut self) {
        let vr = self.body_rows();
        let n = self.text.len();
        self.ptop = self.ptop.min(n.saturating_sub(vr));
        let name = self.page.map_or("", |p| p.name);
        let head = format!(" man {}   line {}-{} of {}{}", name, self.ptop + 1, (self.ptop + vr).min(n), n,
                           if self.note.is_empty() { String::new() } else { format!("   {}", self.note) });
        self.put_row(0, &head, A_HEAD);
        for r in 0..vr {
            match self.text.get(self.ptop + r) {
                None => self.put_row(1 + r, "", A_TEXT),
                Some(row) => {
                    let hit = !self.find.is_empty() && row.text.to_ascii_lowercase().contains(&self.find);
                    let attr = if hit { A_HIT } else if row.heading { A_TITLE } else { A_TEXT };
                    let t = row.text.clone();
                    self.put_row(1 + r, &t, attr);
                }
            }
        }
        self.put_row(self.rows - 1, " Up Down PgUp PgDn scroll  / search  n next  q back", A_FOOT);
    }

    /// "/": read a word on the bottom row. None when Esc ended it.
    fn prompt(&mut self, start: &str) -> Option<String> {
        let mut t = String::from(start);
        loop {
            let line = format!(" Search: {}_", t);
            self.put_row(self.rows - 1, &line, A_FOOT);
            match self.con.read_key() {
                Key::Enter => return Some(t),
                Key::Esc => return None,
                Key::Backspace => { t.pop(); }
                Key::Char(c) if (' '..'\u{7f}').contains(&c) && t.len() < PROMPT_MAX => t.push(c),
                _ => {}
            }
        }
    }

    /// The next row of the page with the search word, after (or before) the first shown row.
    fn goto_hit(&mut self, dir: isize) {
        let n = self.text.len() as isize;
        if self.find.is_empty() || n == 0 { return; }
        for step in 1..=n {
            let i = (self.ptop as isize + dir * step).rem_euclid(n) as usize;
            if self.text[i].text.to_ascii_lowercase().contains(&self.find) { self.ptop = i; return; }
        }
        self.note = format!("not found: {}", self.find);
    }

    /// One key in the index. True to quit.
    fn index_key(&mut self, key: Key) -> bool {
        let vr = self.body_rows();
        let last = self.list.len().saturating_sub(1);
        match key {
            Key::Char('q' | 'Q') => return true,
            Key::Esc => { if self.filter.is_empty() { return true; } self.filter.clear(); self.relist(); }
            Key::Up => self.sel = self.sel.saturating_sub(1),
            Key::Down => self.sel = (self.sel + 1).min(last),
            Key::PgUp => self.sel = self.sel.saturating_sub(vr - 1),
            Key::PgDn => self.sel = (self.sel + vr - 1).min(last),
            Key::Home => self.sel = 0,
            Key::End => self.sel = last,
            Key::Tab if self.filter.is_empty() => {
                let g = self.list[self.sel].group;
                if let Some(p) = self.list.iter().position(|p| p.group != g) { self.sel = p; } else { self.sel = 0; }
            }
            Key::Enter => { if let Some(p) = self.list.get(self.sel).copied() { self.open(p); } }
            Key::Char('/') => {
                if let Some(w) = self.prompt(&self.filter.clone()) { self.filter = w.trim().to_ascii_lowercase(); self.sel = 0; self.top = 0; self.relist();
                                                                      if self.list.is_empty() { self.note = String::from("nothing found"); } }
            }
            Key::Char('n') => {
                // the next entry that matches the filter is simply the next one in the list
                self.sel = if self.sel < last { self.sel + 1 } else { 0 };
            }
            _ => {}
        }
        false
    }

    fn page_key(&mut self, key: Key) {
        let vr = self.body_rows();
        match key {
            Key::Char('q' | 'Q') | Key::Esc | Key::Left | Key::Backspace => { self.page = None; self.find.clear(); }
            Key::Up => self.ptop = self.ptop.saturating_sub(1),
            Key::Down | Key::Enter => self.ptop += 1,
            Key::PgUp => self.ptop = self.ptop.saturating_sub(vr - 1),
            Key::PgDn | Key::Char(' ') => self.ptop += vr - 1,
            Key::Home => self.ptop = 0,
            Key::End => self.ptop = self.text.len(),
            Key::Char('/') => { if let Some(w) = self.prompt(&self.find.clone()) { self.find = w.trim().to_ascii_lowercase(); self.goto_hit(1); } }
            Key::Char('n') => self.goto_hit(1),
            Key::Char('N') => self.goto_hit(-1),
            _ => {}
        }
    }

    fn main_loop(&mut self, sleep: &mut dyn FnMut()) {
        self.con.show_cursor(false);
        self.con.reset_color();
        self.con.clear();
        let mut dirty = true;
        loop {
            let (c, r) = self.con.size();
            if (c, r) != (self.cols, self.rows) {
                self.cols = c; self.rows = r; self.con.clear(); dirty = true;
                if let Some(p) = self.page { self.text = render(p, self.cols); }
            }
            if dirty { if self.page.is_some() { self.draw_page(); } else { self.draw_index(); } dirty = false; }
            match self.con.poll_key_watched() {
                Some(k) => {
                    self.note.clear();
                    if self.page.is_some() { self.page_key(k); } else if self.index_key(k) { break; }
                    dirty = true;
                }
                None => sleep(),
            }
        }
        self.con.reset_color();
        self.con.clear();
        self.con.show_cursor(true);
    }
}
