//! `MemPlatform`: a fake screen and scripted keys, so programs built on `Console` run unchanged on the host.
//!
//! Script syntax (same as the C harness, tests/host_tui.c): literal characters are typed; tokens `<up> <down> <left>
//! <right> <home> <end> <pgup> <pgdn> <ins> <del> <esc> <enter> <bs> <tab> <f1>..<f12>`, `<^s>` (Ctrl-S) and `<dump>`
//! (when the program next waits for a key, the screen is appended to `out`). When the script has run out and the
//! program still reads keys, F10, Ctrl-X and then 'n' are fed (to quit whichever program runs) and after 12 reads the
//! harness panics.
use crate::keys::{Key, RawKey};
use crate::platform::Platform;
use std::collections::VecDeque;

pub struct MemPlatform {
    pub width: u32,
    pub height: u32,
    /// the framebuffer, 0x00RRGGBB, `width` * `height`
    pub fb: Vec<u32>,
    /// every blit as (x, y, w, h), in order; `fills` the same for fills
    pub blits: Vec<(u32, u32, u32, u32)>,
    pub fills: Vec<(u32, u32, u32, u32, u32)>,
    pub restored: usize,
    pub reclaimed: usize,
    /// text shown through `print` (the firmware console while suspended) and dumps, in order
    pub out: String,
    /// text in `dump` is shown with this string replaced by "~" (the temp directory)
    pub substitute: String,
    /// text mode instead of pixels: (cols, rows) and the firmware screen as it was written
    pub text_mode: Option<(usize, usize)>,
    pub text_screen: Vec<Vec<(char, u8)>>,
    pub text_cursor_state: (usize, usize, bool),
    script: Vec<char>,
    pos: usize,
    queue: VecDeque<RawKey>,
    fallback_reads: usize,
    /// attribute of the first cell of every row, for `<dumpc>` (set by the console before `idle`)
    first_attrs: Vec<u8>,
    /// polling programs (a live log viewer) also get the quit keys when the script has run out
    pub poll_fallback: bool,
    /// scrolling by copying pixels (off by default, so the blit lists of other tests do not change)
    pub can_move: bool,
    pub moves: usize,
    /// when set, dumps go here instead of `out` (so a fake kernel can write into the same stream)
    pub sink: Option<std::rc::Rc<std::cell::RefCell<String>>>,
}

impl MemPlatform {
    pub fn new(width: u32, height: u32) -> MemPlatform {
        MemPlatform { width, height, fb: vec![0; (width * height) as usize], blits: Vec::new(), fills: Vec::new(), restored: 0,
                      reclaimed: 0, out: String::new(), substitute: String::new(), text_mode: None, text_screen: Vec::new(),
                      text_cursor_state: (0, 0, false), script: Vec::new(), pos: 0, queue: VecDeque::new(), fallback_reads: 0,
                      first_attrs: Vec::new(), poll_fallback: false, can_move: false, moves: 0, sink: None }
    }

    /// A platform without graphics (the firmware text console fallback).
    pub fn text_only(cols: usize, rows: usize) -> MemPlatform {
        let mut p = MemPlatform::new(0, 0);
        p.text_mode = Some((cols, rows));
        p.text_screen = vec![vec![(' ', 0); cols]; rows];
        p
    }

    pub fn with_script(mut self, script: &str) -> MemPlatform { self.set_script(script); self }
    pub fn set_script(&mut self, script: &str) { self.script = script.chars().collect(); self.pos = 0; }

    pub fn pixel(&self, x: u32, y: u32) -> u32 { self.fb[(y * self.width + x) as usize] }

    /// Text shown on the (fake) screen output: `out`, or the shared sink when there is one.
    fn emit(&mut self, s: &str) {
        match &self.sink { Some(k) => k.borrow_mut().push_str(s), None => self.out.push_str(s) }
    }

    /// The script has run out and the program still reads: feed the keys that quit whichever program runs (F10, Ctrl-X,
    /// then 'n' to a save prompt); after 12 reads the harness panics.
    fn feed_fallback(&mut self) {
        if self.queue.is_empty() && self.pos >= self.script.len() {
            self.fallback_reads += 1;
            match self.fallback_reads {
                1 => self.queue.push_back(Key::F(10).to_raw()),
                2 => self.queue.push_back(Key::Ctrl('x').to_raw()),
                3..=12 => self.queue.push_back(Key::Char('n').to_raw()),
                _ => panic!("harness: the script ended and the program would not quit"),
            }
        }
    }

    fn take_token(&mut self, tok: &str) -> bool {
        let t: Vec<char> = tok.chars().collect();
        if self.script[self.pos..].starts_with(&t) { self.pos += t.len(); true } else { false }
    }

    /// Is the next script token `<dump>` or `<dumpc>` (the same with each row's colour attribute)? Consumes it and says
    /// which one it was.
    fn take_dump(&mut self) -> Option<bool> {
        if self.take_token("<dump>") { Some(false) } else if self.take_token("<dumpc>") { Some(true) } else { None }
    }

    /// The next script key, if any (`<dump>` tokens in front are skipped: they only act when the program waits). The
    /// token `<idle>` is a poll that finds no key (a program that polls sleeps once).
    fn next_scripted(&mut self) -> Option<RawKey> {
        while self.pos < self.script.len() {
            if self.take_dump().is_some() { continue; }
            if self.take_token("<idle>") { return None; }
            let rest: String = self.script[self.pos..].iter().take(8).collect();
            if rest.starts_with('<') {
                if let Some((len, key)) = parse_token(&rest) { self.pos += len; return Some(key.to_raw()); }
            }
            let c = self.script[self.pos];
            self.pos += 1;
            return Some(Key::Char(c).to_raw());
        }
        None
    }


    /// Same, with `colors`: `%2d [%02X] text`, the attribute of the first cell of the row (the C harness's `<dumpc>`).
    pub fn format_dump_c(&self, rows: &[String], colors: bool) -> String {
        let mut s = String::new();
        for (y, row) in rows.iter().enumerate() {
            let mut line: String = row.chars().map(|c| match c as u32 {
                0x2551 => '|', 0x2550 => '=', 0x2554..=0x255D => '+', _ if (c as u32) < 128 => c, _ => '?' }).collect();
            if !self.substitute.is_empty() { line = line.replace(&self.substitute, "~"); }
            if colors { s.push_str(&format!("{:2} [{:02X}] {}\n", y, self.first_attrs.get(y).copied().unwrap_or(0), line.trim_end())); }
            else { s.push_str(&format!("{:2} {}\n", y, line.trim_end())); }
        }
        s.push_str("-----\n");
        s
    }
}

fn parse_token(s: &str) -> Option<(usize, Key)> {
    const NAMES: [(&str, Key); 19] = [
        ("<up>", Key::Up), ("<down>", Key::Down), ("<right>", Key::Right), ("<left>", Key::Left), ("<home>", Key::Home),
        ("<end>", Key::End), ("<del>", Key::Delete), ("<ins>", Key::Insert), ("<pgup>", Key::PgUp), ("<pgdn>", Key::PgDn),
        ("<esc>", Key::Esc), ("<enter>", Key::Enter), ("<bs>", Key::Backspace), ("<tab>", Key::Tab),
        ("<f1>", Key::F(1)), ("<f2>", Key::F(2)), ("<f3>", Key::F(3)), ("<f4>", Key::F(4)), ("<f5>", Key::F(5)),
    ];
    for (n, k) in NAMES { if s.starts_with(n) { return Some((n.len(), k)); } }
    for f in (6..=12u8).rev() {
        let n = format!("<f{}>", f);
        if s.starts_with(&n) { return Some((n.len(), Key::F(f))); }
    }
    let b = s.as_bytes();
    if b.len() >= 4 && b[0] == b'<' && b[1] == b'^' && b[3] == b'>' && (b[2].is_ascii_lowercase() || b[2] == b'\\' || b[2] == b'_') {
        return Some((4, Key::Ctrl(b[2] as char)));
    }
    None
}

impl Platform for MemPlatform {
    fn move_up(&mut self, x: u32, src_y: u32, dst_y: u32, w: u32, h: u32) -> bool {
        if !self.can_move { return false; }
        self.moves += 1;
        for row in 0..h {
            let from = ((src_y + row) * self.width + x) as usize;
            self.fb.copy_within(from..from + w as usize, ((dst_y + row) * self.width + x) as usize);
        }
        true
    }
    fn pixel_size(&self) -> Option<(u32, u32)> { if self.text_mode.is_some() { None } else { Some((self.width, self.height)) } }

    fn blit(&mut self, x: u32, y: u32, w: u32, h: u32, pixels: &[u32]) {
        assert!(x + w <= self.width && y + h <= self.height, "blit outside the screen: {x},{y} {w}x{h}");
        assert_eq!(pixels.len(), (w * h) as usize);
        for row in 0..h {
            let d = ((y + row) * self.width + x) as usize;
            self.fb[d..d + w as usize].copy_from_slice(&pixels[(row * w) as usize..((row + 1) * w) as usize]);
        }
        self.blits.push((x, y, w, h));
    }

    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32) {
        for row in y..y + h { for col in x..x + w { self.fb[(row * self.width + col) as usize] = color; } }
        self.fills.push((x, y, w, h, color));
    }

    fn poll_raw(&mut self) -> Option<RawKey> {
        if let Some(k) = self.queue.pop_front() { return Some(k); }
        if let Some(k) = self.next_scripted() { return Some(k); }
        if self.poll_fallback { self.feed_fallback(); return self.queue.pop_front(); }
        None
    }

    fn wait_raw(&mut self) { self.feed_fallback(); }

    fn wants_snapshots(&self) -> bool { true }
    fn idle_attrs(&mut self, first_cells: &[u8]) { self.first_attrs = first_cells.to_vec(); }
    fn idle(&mut self, screen: &[String]) {
        while self.queue.is_empty() && self.pos < self.script.len() {
            let Some(colors) = self.take_dump() else { break };
            let d = self.format_dump_c(screen, colors);
            self.emit(&d);
        }
    }

    fn text_size(&self) -> (usize, usize) { self.text_mode.unwrap_or((80, 25)) }
    fn text_put(&mut self, col: usize, row: usize, attr: u8, text: &[char]) {
        for (i, c) in text.iter().enumerate() { self.text_screen[row][col + i] = (*c, attr); }
    }
    fn text_cursor(&mut self, col: usize, row: usize, visible: bool) { self.text_cursor_state = (col, row, visible); }
    fn print(&mut self, s: &str) { self.emit(s); }
    fn restore(&mut self) {
        self.restored += 1;
        if self.text_mode.is_none() { let (w, h) = (self.width, self.height); self.fill(0, 0, w, h, 0); }
    }
    fn reclaim(&mut self) { self.reclaimed += 1; }
}
