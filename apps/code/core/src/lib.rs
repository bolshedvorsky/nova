//! code: Nova's code editor, a small VS Code for the Rust subset that `nrc` compiles.
//!
//! Syntax colours, line numbers, auto-indent, an output panel and one-key build and run:
//!
//!   F5 / Ctrl-R  save, build with `nrc`, run the program, show its output     F6 / Ctrl-B  save and build only
//!   F7           output panel: hidden / small / large                         F8           jump to the line of the last error
//!   F2 / Ctrl-S  save                F3 / Ctrl-N  find next    F4 / Ctrl-F  find    Ctrl-G  go to line
//!   Ctrl-K cut line   Ctrl-U paste   Ctrl-D duplicate line   Ctrl-T toggle // comment
//!   Ctrl-Z / Ctrl-Y (F12) undo / redo      F1 help      F10 / Ctrl-Q quit
//!
//! The editor is generic over the screen (`nova_tui::Console`), the file system (`nova_fs::Fs`) and the command runner
//! ([`Runner`], which the program backs with the shell's `run_command`), so the host tests drive all of it with a fake
//! screen, a temp directory and a canned compiler. The text buffer and its undo history are `edit-core`'s.
#![cfg_attr(not(test), no_std)]
extern crate alloc;

pub mod syntax;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use edit_core::doc::{Doc, FILESZ};
use edit_core::files::{clip, parent_ok, slurp, store, visible, ReadError};
use nova_fs::Fs;
use nova_tui::{Console, Key, Platform};
use syntax::State;

pub const MIN_COLS: usize = 50;
pub const MIN_ROWS: usize = 12;

/// Runs a shell command line to the end and returns its exit status and console output.
pub trait Runner {
    fn exec(&mut self, line: &str) -> (i32, Vec<u8>);
}

/// What a new untitled buffer starts with: a program nrc accepts (it wants `main(argc, argv)` and has only `putchar`).
pub const TEMPLATE: &str = "#![no_main]\n\nextern \"C\" {\n    fn putchar(c: i32) -> i32;\n}\n\n#[no_mangle]\npub unsafe extern \"C\" fn main(argc: i32, argv: *mut *mut u8) -> i32 {\n    let s = b\"Hello from Nova!\\n\\0\";\n    let mut i = 0;\n    while s[i] != 0 {\n        putchar(s[i] as i32);\n        i += 1;\n    }\n    0\n}\n";

/// What the program does after the editor returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit { pub status: i32, pub message: String }

impl Exit {
    fn ok() -> Exit { Exit { status: 0, message: String::new() } }
    fn fail(m: &str) -> Exit { Exit { status: 1, message: m.to_string() } }
}

// colours (UEFI attributes: background in bits 4..6, foreground in the low nibble)
const BG: u8 = 0x00;
const C_TEXT: u8 = BG | 0x07;
const C_HEAD: u8 = 0x30;
const C_GUTTER: u8 = BG | 0x03;
const C_GUTTER_NOW: u8 = BG | 0x0E;
const C_PANEL_HEAD: u8 = 0x1F;
const C_PANEL_ERR: u8 = BG | 0x0C;
const C_PANEL_OK: u8 = BG | 0x0A;
const C_ASK: u8 = 0x70;
const C_TOOLBAR: u8 = 0x70;                 // black on light grey
const C_CHIP: u8 = 0x30;                    // black on cyan
const C_CHIP_RUN: u8 = 0x20;                // black on green
const C_TABS: u8 = 0x70;
const C_TAB: u8 = 0x1F;                     // white on blue: the active tab
const C_STATUS: u8 = 0x1F;                  // white on blue, like an IDE status bar

fn class_attr(class: u8) -> u8 {
    BG | match class {
        syntax::KEYWORD => 0x0D, syntax::TYPE => 0x0B, syntax::STRING => 0x0A, syntax::NUMBER => 0x06,
        syntax::COMMENT => 0x02, syntax::FUNC => 0x0E, syntax::MACRO => 0x0E, syntax::ATTR => 0x05,
        _ => 0x0F,
    }
}


/// Panel height choices (output lines): hidden, small, large (a fraction of the screen).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel { Hidden, Small, Large }

struct Code<'a, P: Platform, F: Fs, R: Runner> {
    con: &'a mut Console<P>,
    fs: &'a mut F,
    runner: &'a mut R,
    /// the file as typed ("" until the first save of an untitled buffer)
    fname: String,
    doc: Doc,
    cur: usize,
    top: usize,
    msg: String,
    find_str: String,
    clip: Vec<u8>,
    cols: usize,
    rows: usize,
    panel: Panel,
    /// panel title and its lines (the compiler's or the program's output)
    out_title: String,
    out: Vec<(String, bool)>,
    /// line (1-based) the last build error pointed at
    err_line: Option<usize>,
}

/// `code <file.rs>` (or no file: an untitled buffer, named at the first save). `args[0]` is the program name.
pub fn run<P: Platform, F: Fs, R: Runner>(con: &mut Console<P>, fs: &mut F, runner: &mut R, args: &[String]) -> Exit {
    let (cols, rows) = con.size();
    if cols < MIN_COLS || rows < MIN_ROWS { return Exit::fail("screen too small for the editor (need 50x12)"); }
    let name = args.get(1).cloned().unwrap_or_default();
    let mut text = Vec::new();
    if name.is_empty() { text = TEMPLATE.as_bytes().to_vec(); }
    if !name.is_empty() {
        if fs.stat(&name).map(|s| s.is_dir).unwrap_or(false) { return Exit::fail("that is a directory"); }
        if fs.stat(&name).is_ok() {
            text = match slurp(fs, &name) {
                Ok(t) => t,
                Err(ReadError::IsDir) => return Exit::fail("that is a directory"),
                Err(ReadError::TooBig) => return Exit::fail("that file is too large to edit"),
                Err(_) => return Exit::fail("cannot read that file"),
            };
        } else if !parent_ok(fs, &name) { return Exit::fail("cannot create file (bad name or missing directory)"); }
    }
    let mut ed = Code {
        con, fs, runner, fname: clip(&name, 259), doc: Doc::new(text), cur: 0, top: 0, msg: String::new(), find_str: String::new(),
        clip: Vec::new(), cols, rows, panel: Panel::Hidden, out_title: String::new(), out: Vec::new(), err_line: None,
    };
    ed.session();
    Exit::ok()
}

/// `foo.rs` builds to `foo.efi` next to it; any other name gets `.efi` appended.
pub fn exe_name(src: &str) -> String {
    let b = src.as_bytes();
    if b.len() > 3 && src[b.len() - 3..].eq_ignore_ascii_case(".rs") { format!("{}.efi", &src[..b.len() - 3]) } else { format!("{}.efi", src) }
}

/// "(line 12, foo.rs)" in nrc's error text: the line number, when the file is `name` (or no file is named).
/// An error that names no file (nrc's own runtime) only counts when the line exists in this file (`max_line`).
pub fn error_line(text: &str, name: &str, max_line: usize) -> Option<usize> {
    let i = text.find("(line ")? + 6;
    let rest = &text[i..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let n: usize = digits.parse().ok()?;
    let after = rest[digits.len()..].trim_start_matches([',', ' ']);
    let file = after.split(')').next().unwrap_or("");
    let base = |p: &str| p.rsplit(['/', '\\']).next().unwrap_or(p).to_ascii_lowercase();
    if (file.is_empty() && n <= max_line) || (!file.is_empty() && base(file) == base(name)) { Some(n) } else { None }
}

impl<'a, P: Platform, F: Fs, R: Runner> Code<'a, P, F, R> {
    fn b(&self) -> &[u8] { &self.doc.b }
    fn len(&self) -> usize { self.doc.len() }

    fn panel_rows(&self) -> usize {
        match self.panel { Panel::Hidden => 0, Panel::Small => (self.rows / 4).clamp(3, 8), Panel::Large => (self.rows / 2).max(4) }
    }
    /// Rows for the text: all but the header, the key bar and the panel (separator + lines).
    fn text_rows(&self) -> usize {
        let p = self.panel_rows();
        self.rows - 3 - if p > 0 { p + 1 } else { 0 }
    }
    fn ask_row(&self) -> usize { self.rows - 1 }

    fn line_bounds(&self, pos: usize) -> (usize, usize) {
        let b = self.b();
        let ls = b[..pos].iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
        let le = b[pos..].iter().position(|&c| c == b'\n').map_or(b.len(), |i| pos + i);
        (ls, le)
    }

    fn line_of(&self, pos: usize) -> usize { self.b()[..pos].iter().filter(|&&c| c == b'\n').count() }

    // ---------------------------------------------------------------- prompts
    fn put(&mut self, x: usize, y: usize, w: usize, attr: u8, s: &str) {
        let text: String = (0..w).map(|i| s.chars().nth(i).unwrap_or(' ')).collect();
        self.con.put(x, y, attr, &text);
    }

    fn ask(&mut self, label: &str, buf: &mut String, max: usize) -> bool {
        loop {
            let t = format!("{}{}_", clip(label, 40), clip(buf, 120));
            let (w, y) = (self.cols, self.ask_row());
            self.put(0, y, w, C_ASK, &t);
            match self.con.read_key() {
                Key::Esc | Key::Ctrl('c') => return false,
                Key::Enter => return true,
                Key::Backspace => { buf.pop(); }
                Key::Char(c) if (' '..'\u{7f}').contains(&c) && buf.len() < max - 1 => buf.push(c),
                _ => {}
            }
        }
    }

    fn yesno(&mut self, q: &str) -> Option<char> {
        let (w, y) = (self.cols, self.ask_row());
        self.put(0, y, w, C_ASK, q);
        loop {
            match self.con.read_key() {
                Key::Char('y' | 'Y') => return Some('y'),
                Key::Char('n' | 'N') => return Some('n'),
                Key::Esc | Key::Ctrl('c') => return None,
                _ => {}
            }
        }
    }

    // ---------------------------------------------------------------- files, build, run
    /// Save under the current name; an untitled buffer asks for one first.
    fn save(&mut self) -> bool {
        if self.fname.is_empty() {
            let mut n = String::new();
            if !self.ask("Save as: ", &mut n, 260) || n.is_empty() { self.msg = "Cancelled".to_string(); return false; }
            if n.contains(' ') { self.msg = "Names with spaces cannot be built".to_string(); return false; }
            if self.fs.stat(&n).map(|s| s.is_dir).unwrap_or(false) { self.msg = "That is a directory".to_string(); return false; }
            if !parent_ok(self.fs, &n) { self.msg = "Cannot create that file".to_string(); return false; }
            self.fname = n;
        }
        if !store(self.fs, &self.fname, &self.doc.b) { self.msg = "DISK WRITE FAILED".to_string(); return false; }
        self.doc.mark_saved();
        true
    }

    /// Show text in the panel (opening it when hidden).
    fn show(&mut self, title: &str, bytes: &[u8], status: Option<i32>) {
        self.out_title = title.to_string();
        self.out.clear();
        let text: String = bytes.iter().map(|&c| if c == b'\n' || c == b'\r' { c as char } else { visible(c) }).collect();
        for l in text.replace('\r', "").split('\n') {
            let bad = l.contains("error") || l.contains("panic") || l.contains("FAILED");
            self.out.push((l.to_string(), bad));
        }
        while self.out.last().is_some_and(|(l, _)| l.is_empty()) { self.out.pop(); }
        if let Some(s) = status { self.out.push((format!("[exit status {}]", s), s != 0)); }
        if self.panel == Panel::Hidden { self.panel = Panel::Small; }
    }

    /// Draw the screen with a status message and push it out before a long blocking step.
    fn busy(&mut self, m: &str) {
        self.msg = m.to_string();
        self.draw();
        self.con.flush();
    }

    /// Save and compile. The executable's name when it worked.
    fn build(&mut self) -> Option<String> {
        if !self.save() { return None; }
        if self.fname.contains(' ') { self.msg = "Names with spaces cannot be built".to_string(); return None; }
        let exe = exe_name(&self.fname);
        self.busy(&format!("Building {} ...", clip(&self.fname, 40)));
        let (st, out) = self.runner.exec(&format!("nrc {} -o {}", self.fname, exe));
        let text = String::from_utf8_lossy(&out).into_owned();
        self.err_line = if st != 0 { error_line(&text, &self.fname, 1 + self.b().iter().filter(|&&c| c == b'\n').count()) } else { None };
        if st != 0 {
            self.show(&format!("BUILD FAILED  (nrc exit {})", st), &out, None);
            match self.err_line {
                Some(l) => { self.goto(l); self.msg = format!("Build failed: line {}", l); }
                None => self.msg = "Build failed".to_string(),
            }
            return None;
        }
        self.show("BUILD OK", &out, None);
        self.msg = format!("Built {}", exe);
        Some(exe)
    }

    fn build_and_run(&mut self) {
        let Some(exe) = self.build() else { return };
        self.busy(&format!("Running {} ...", clip(&exe, 40)));
        let (st, out) = self.runner.exec(&exe);
        self.show(&format!("RUN {}", exe), &out, Some(st));
        self.msg = format!("{} exited with {}", clip(&exe, 40), st);
    }

    fn goto(&mut self, line: usize) {
        let (mut pos, mut l) = (0, 1);
        while l < line.max(1) && pos < self.len() { if self.b()[pos] == b'\n' { l += 1; } pos += 1; }
        self.cur = pos;
    }

    // ---------------------------------------------------------------- drawing
    fn draw(&mut self) {
        let (c, r) = self.con.size();
        self.cols = c; self.rows = r;
        let (cols, nrows) = (self.cols, self.text_rows());
        let total = 1 + self.b().iter().filter(|&&c| c == b'\n').count();
        let ln = self.line_of(self.cur);
        let (ls, _) = self.line_bounds(self.cur);
        let col = self.cur - ls;
        if ln < self.top { self.top = ln; }
        if ln >= self.top + nrows { self.top = ln + 1 - nrows; }
        let gut = total.to_string().len().max(3) + 1;
        let tw = cols.saturating_sub(gut);
        let hs = if col + 1 >= tw { col + 2 - tw } else { 0 };

        // toolbar (action chips with their keys), then the tab strip with the open file
        let tb = [(" > Run F5 ", C_CHIP_RUN), (" Build F6 ", C_CHIP), (" Save F2 ", C_CHIP), (" Output F7 ", C_CHIP), (" Help F1 ", C_CHIP)];
        self.put(0, 0, cols, C_TOOLBAR, "");
        let mut x = 1;
        for (label, attr) in tb {
            if x + label.len() >= cols { break; }
            self.put(x, 0, label.len(), attr, label);
            x += label.len() + 1;
        }
        let tab = format!(" {}{} ", if self.fname.is_empty() { "untitled".to_string() } else { clip(&self.fname, 50) }, if self.doc.modified() { " *" } else { "" });
        self.put(0, 1, cols, C_TABS, "");
        self.put(1, 1, tab.chars().count(), C_TAB, &tab);

        // text: colour state at the top line, then the visible lines
        let b = &self.doc.b;
        let mut st = State::Normal;
        let mut scratch: Vec<u8> = Vec::new();
        let mut p = 0usize;
        for _ in 0..self.top {
            let n = b[p..].iter().position(|&c| c == b'\n').unwrap_or(b.len() - p);
            scratch.clear(); scratch.resize(n, 0);
            syntax::scan(&b[p..p + n], &mut st, &mut scratch);
            p += n + 1;
        }
        let mut rowsout: Vec<(usize, String, Vec<u8>)> = Vec::new();      // (line number, text, colour classes)
        for rr in 0..nrows {
            if p > b.len() { rowsout.push((0, String::new(), Vec::new())); continue; }
            let n = b[p..].iter().position(|&c| c == b'\n').unwrap_or(b.len() - p);
            let mut cls = alloc::vec![0u8; n];
            syntax::scan(&b[p..p + n], &mut st, &mut cls);
            let text: String = b[p..p + n].iter().map(|&c| visible(c)).collect();
            rowsout.push((self.top + rr + 1, text, cls));
            p += n + 1;
        }
        for (rr, (num, text, cls)) in rowsout.iter().enumerate() {
            let y = 2 + rr;
            if *num == 0 { self.put(0, y, gut, C_GUTTER, ""); self.put(gut, y, tw, C_TEXT, ""); continue; }
            let g = format!("{:>w$} ", num, w = gut - 1);
            self.put(0, y, gut, if *num == ln + 1 { C_GUTTER_NOW } else { C_GUTTER }, &g);
            // the visible part of the line, drawn in runs of one colour
            let chars: Vec<char> = text.chars().collect();
            let mut x = 0;
            while x < tw {
                let i = hs + x;
                if i >= chars.len() { self.put(gut + x, y, tw - x, C_TEXT, ""); break; }
                let k = cls[i];
                let mut e = i;
                while e < chars.len() && cls[e] == k && e - hs < tw { e += 1; }
                let run: String = chars[i..e].iter().collect();
                self.con.put(gut + x, y, class_attr(k), &run);
                x += e - i;
            }
        }

        // output panel
        let pr = self.panel_rows();
        if pr > 0 {
            let y0 = 2 + nrows;
            let head = format!(" {}", self.out_title);
            self.put(0, y0, cols, C_PANEL_HEAD, &head);
            let skip = self.out.len().saturating_sub(pr);
            for i in 0..pr {
                let y = y0 + 1 + i;
                match self.out.get(skip + i) {
                    Some((l, bad)) => {
                        let a = if *bad { C_PANEL_ERR } else if l.starts_with("[exit status 0]") { C_PANEL_OK } else { C_TEXT };
                        self.put(0, y, cols, a, &format!(" {}", l));
                    }
                    None => self.put(0, y, cols, C_TEXT, ""),
                }
            }
        }

        // status bar: message on the left, position and language on the right
        let sy = self.rows - 1;
        let left = format!(" {}", if self.msg.is_empty() { "Ready" } else { self.msg.as_str() });
        let right = format!("Ln {}, Col {}   Rust   Spaces: 4 ", ln + 1, col + 1);
        let gap = cols.saturating_sub(left.chars().count() + right.len());
        let line = format!("{}{}{}", clip(&left, cols.saturating_sub(right.len())), " ".repeat(gap), right);
        self.put(0, sy, cols, C_STATUS, &line);
        self.con.goto(gut + col - hs, 2 + ln - self.top);
        self.con.show_cursor(true);
    }

    fn help(&mut self) {
        const LINES: [&str; 17] = [
            " code - keys", "",
            "  F5 / Ctrl-R   save, build with nrc and run          F6 / Ctrl-B   save and build only",
            "  F7            output panel: hidden, small, large    F8            jump to the line of the last build error",
            "  F2 / Ctrl-S   save (asks for a name when untitled)  F10 / Ctrl-Q  quit (asks when modified)",
            "  F4 / Ctrl-F   find     F3 / Ctrl-N  find next       Ctrl-G        go to line",
            "  Ctrl-K cut line        Ctrl-U paste                 Ctrl-D        duplicate line",
            "  Ctrl-T toggle // comment on the line                Ctrl-Z undo   Ctrl-Y / F12 redo",
            "  Ctrl-A / Ctrl-E line start / end   arrows, Home, End, PgUp, PgDn, Delete, Backspace",
            "  Enter keeps the indentation and adds a level after '{'; '}' steps back; Tab indents to the next multiple of 4.",
            "", "  A program is built to <name>.efi next to its source and run; its output (and nrc's errors) show in the panel.",
            "  The panel shows the end of the output. Programs run to the end here, so they cannot read the keyboard:",
            "  run interactive programs from the Terminal (build with F6, then type the name).", "",
            "  Press any key to return.", "" ];
        self.con.reset_color();
        self.con.clear();
        let w = self.cols;
        for (i, l) in LINES.iter().enumerate().take(self.rows - 1) { self.put(0, i, w, if i == 0 { C_HEAD } else { C_TEXT }, l); }
        self.con.read_key();
        self.con.clear();
    }

    // ---------------------------------------------------------------- the loop
    fn session(&mut self) {
        self.con.reset_color();
        self.con.clear();
        self.con.show_cursor(true);
        loop {
            self.draw();
            self.msg.clear();
            let key = self.con.read_key();
            if self.act(key) { break; }
            self.cur = self.cur.min(self.len());
        }
        self.con.show_cursor(false);
        self.con.reset_color();
        self.con.clear();
    }

    /// One key. True when the editor should end.
    fn act(&mut self, key: Key) -> bool {
        let (ls, le) = self.line_bounds(self.cur);
        let page = self.text_rows().saturating_sub(1).max(1);
        match key {
            Key::F(1) => self.help(),
            Key::F(2) | Key::Ctrl('s') => { if self.save() { self.msg = "saved".to_string(); } }
            Key::F(3) | Key::Ctrl('n') => self.find(false),
            Key::F(4) | Key::Ctrl('f') => self.find(true),
            Key::F(5) | Key::Ctrl('r') => self.build_and_run(),
            Key::F(6) | Key::Ctrl('b') => { self.build(); }
            Key::F(7) => self.panel = match self.panel { Panel::Hidden => Panel::Small, Panel::Small => Panel::Large, Panel::Large => Panel::Hidden },
            Key::F(8) => match self.err_line { Some(l) => self.goto(l), None => self.msg = "No build error".to_string() },
            Key::F(9) | Key::Ctrl('z') => match self.doc.undo() { Some(c) => { self.cur = c; self.msg = "Undid edit".to_string(); } None => self.msg = "Nothing to undo".to_string() },
            Key::F(12) | Key::Ctrl('y') => match self.doc.redo() { Some(c) => { self.cur = c; self.msg = "Redid edit".to_string(); } None => self.msg = "Nothing to redo".to_string() },
            Key::F(10) | Key::Ctrl('q') | Key::Esc => return self.quit(),
            Key::Ctrl('g') => self.goto_line(),
            Key::Ctrl('k') => self.cut(ls, le),
            Key::Ctrl('u') => { if !self.clip.is_empty() { let c = self.clip.clone(); if self.insert(ls, &c, self.cur, false) { self.cur = ls + c.len(); } } }
            Key::Ctrl('d') => self.duplicate(ls, le),
            Key::Ctrl('t') => self.toggle_comment(ls, le),
            Key::Left => self.cur = self.cur.saturating_sub(1),
            Key::Right => { if self.cur < self.len() { self.cur += 1; } }
            Key::Home | Key::Ctrl('a') => self.cur = ls,
            Key::End | Key::Ctrl('e') => self.cur = le,
            Key::Up | Key::PgUp => for _ in 0..(if key == Key::PgUp { page } else { 1 }) { if !self.line_up() { break; } },
            Key::Down | Key::PgDn => for _ in 0..(if key == Key::PgDn { page } else { 1 }) { if !self.line_down() { break; } },
            Key::Delete => { if self.cur < self.len() { self.doc.del(self.cur, 1, self.cur, self.cur, true); } }
            _ => self.typed(key, ls),
        }
        false
    }

    fn insert(&mut self, pos: usize, t: &[u8], cb: usize, merge: bool) -> bool {
        let ok = self.doc.ins(pos, t, cb, merge);
        if !ok { self.msg = format!("File is too big (limit {} KB)", FILESZ / 1024); }
        ok
    }

    fn typed(&mut self, key: Key, ls: usize) {
        match key {
            Key::Backspace => { if self.cur > 0 { self.doc.del(self.cur - 1, 1, self.cur, self.cur - 1, true); self.cur -= 1; } }
            Key::Enter => self.enter(ls),
            Key::Tab => {
                let n = 4 - (self.cur - ls) % 4;
                let sp = alloc::vec![b' '; n];
                if self.insert(self.cur, &sp, self.cur, false) { self.cur += n; }
            }
            Key::Char('}') => {                       // a closing brace alone on its line steps back one level
                let before = &self.b()[ls..self.cur];
                if before.len() >= 4 && before.iter().all(|&c| c == b' ') {
                    self.doc.del(self.cur - 4, 4, self.cur, self.cur - 4, false);
                    self.cur -= 4;
                }
                if self.insert(self.cur, b"}", self.cur, false) { self.cur += 1; }
            }
            Key::Char(c) if (' '..'\u{7f}').contains(&c) => { if self.insert(self.cur, &[c as u8], self.cur, true) { self.cur += 1; } }
            _ => {}
        }
    }

    /// Enter: keep the indentation, one level deeper after an opening bracket; between `{` and `}` open a block.
    fn enter(&mut self, ls: usize) {
        let ind = self.b()[ls..self.cur].iter().take_while(|&&c| c == b' ').count();
        let prev = self.b()[ls..self.cur].iter().rev().find(|&&c| c != b' ').copied();
        let next = self.b().get(self.cur).copied();
        let opens = matches!(prev, Some(b'{') | Some(b'(') | Some(b'['));
        let mut t = alloc::vec![b'\n'];
        t.extend(core::iter::repeat(b' ').take(ind + if opens { 4 } else { 0 }));
        let at = t.len();
        let split = opens && matches!((prev, next), (Some(b'{'), Some(b'}')) | (Some(b'('), Some(b')')) | (Some(b'['), Some(b']')));
        if split { t.push(b'\n'); t.extend(core::iter::repeat(b' ').take(ind)); }
        if self.insert(self.cur, &t, self.cur, false) { self.cur += at; }
    }

    fn quit(&mut self) -> bool {
        if !self.doc.modified() { return true; }
        match self.yesno("Save changes?  y = save   n = discard   Esc = keep editing") {
            Some('n') => true,
            Some('y') => self.save(),
            _ => false,
        }
    }

    fn find(&mut self, ask: bool) {
        if ask || self.find_str.is_empty() {
            let mut t = clip(&self.find_str, 63);
            if !self.ask("Find: ", &mut t, 64) { self.msg = "Cancelled".to_string(); return; }
            if !t.is_empty() { self.find_str = t; }
        }
        if self.find_str.is_empty() { return; }
        let pat = self.find_str.clone();
        let (mut hit, mut wrapped) = (self.find_pos(&pat, self.cur + 1, self.len()), false);
        if hit.is_none() { hit = self.find_pos(&pat, 0, self.cur + 1); wrapped = true; }
        match hit {
            Some(h) => { self.cur = h; self.msg = (if wrapped { "Search wrapped" } else { "found" }).to_string(); }
            None => self.msg = format!("\"{}\" not found", clip(&pat, 39)),
        }
    }

    fn find_pos(&self, pat: &str, from: usize, to: usize) -> Option<usize> {
        let p = pat.as_bytes();
        let b = self.b();
        if p.is_empty() { return None; }
        (from..b.len()).take_while(|&i| i + p.len() <= b.len() && i < to)
            .find(|&i| b[i..i + p.len()].iter().zip(p).all(|(x, y)| x.eq_ignore_ascii_case(y)))
    }

    fn goto_line(&mut self) {
        let mut num = String::new();
        if !self.ask("Go to line: ", &mut num, 24) { return; }
        let want = num.chars().take_while(|c| c.is_ascii_digit()).fold(0usize, |a, c| a.saturating_mul(10).saturating_add(c as usize - '0' as usize));
        self.goto(want);
    }

    fn cut(&mut self, ls: usize, le: usize) {
        let e = if le < self.len() { le + 1 } else { le };
        if e <= ls { return; }
        self.clip = self.doc.b[ls..e].to_vec();
        if *self.clip.last().unwrap_or(&b'\n') != b'\n' { self.clip.push(b'\n'); }
        self.doc.del(ls, e - ls, self.cur, ls, false);
        self.cur = ls.min(self.len());
    }

    fn duplicate(&mut self, ls: usize, le: usize) {
        let mut t = alloc::vec![b'\n'];
        t.extend_from_slice(&self.b()[ls..le]);
        let col = self.cur - ls;
        if self.insert(le, &t, self.cur, false) { self.cur = le + 1 + col; }
    }

    /// Ctrl-T: add or remove `// ` at the indentation of the line.
    fn toggle_comment(&mut self, ls: usize, le: usize) {
        let ind = self.b()[ls..le].iter().take_while(|&&c| c == b' ').count();
        let at = ls + ind;
        if self.b()[at..le].starts_with(b"//") {
            let n = if self.b()[at..le].starts_with(b"// ") { 3 } else { 2 };
            self.doc.del(at, n, self.cur, self.cur.saturating_sub(n).max(ls), false);
            self.cur = self.cur.saturating_sub(n).max(ls);
        } else if self.insert(at, b"// ", self.cur, false) { self.cur += 3; }
    }

    fn line_up(&mut self) -> bool {
        let (s, _) = self.line_bounds(self.cur);
        if s == 0 { return false; }
        let cc = self.cur - s;
        let (ps, _) = self.line_bounds(s - 1);
        self.cur = ps + cc.min(s - 1 - ps);
        true
    }

    fn line_down(&mut self) -> bool {
        let (s, e) = self.line_bounds(self.cur);
        if e >= self.len() { return false; }
        let cc = self.cur - s;
        let (ns, ne) = (e + 1, self.line_bounds(e + 1).1);
        self.cur = ns + cc.min(ne - ns);
        true
    }
}
