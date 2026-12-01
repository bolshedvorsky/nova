//! Nova text editors, ported from apps/edit/edit.c: full screen, two key styles on one core (buffer, undo history,
//! search, clipboard).
//!
//!   edit  (blue)   Ctrl-S save   Ctrl-Q quit   Ctrl-F find   Ctrl-N next   Ctrl-G go to line
//!                  Ctrl-K cut line   Ctrl-U paste   Ctrl-L line numbers   F1 help, F2..F8 as the bar shows
//!   nano  (black)  the familiar nano keys: ^G help  ^O write out  ^X exit  ^W where is  ^K cut  ^U paste
//!                  ^C cur pos  ^R read file  ^\ replace  ^_ go to line  ^Y/^V page up/down  and a two-line key bar
//!
//!   both: Ctrl-Z undo, F12 redo, Ctrl-A / Ctrl-E line start / end, arrows, Home, End, PgUp, PgDn, Del, Backspace;
//!   Enter keeps the indentation of the current line; Tab inserts 4 spaces.
//!
//! The editor is generic over the screen (`nova_tui::Console<P>`) and the file system (`nova_fs::Fs`): the `edit` and
//! `nano` programs plug in the firmware, the host tests real temp directories and a fake screen. The viewport follows
//! `Console::size()`, so the editor uses the whole screen at any resolution (the C program stopped at 200 columns).
#![cfg_attr(not(test), no_std)]
extern crate alloc;

pub mod doc;
pub mod files;
mod screen;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use doc::{Doc, FILESZ};
use files::{clip, parent_ok, same_name, slurp, store, ReadError};
use nova_fs::Fs;
use nova_tui::{Console, Key, Platform};

/// Clipboard size: consecutive cut lines collect up to this many bytes.
const CLIPSZ: usize = 16384;
/// Smallest screen the editor runs on.
pub const MIN_COLS: usize = 40;
pub const MIN_ROWS: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style { Edit, Nano }

/// What the program should do after the editor returns: the exit status and a line for the shell (printed after the
/// screen is given back; empty for a normal exit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit { pub status: i32, pub message: String }

impl Exit {
    fn ok() -> Exit { Exit { status: 0, message: String::new() } }
    fn fail(m: &str) -> Exit { Exit { status: 1, message: m.to_string() } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    None, Save, WriteOut, Quit, Menu, Find, Next, Goto, Cut, Paste, Nums, Help, Undo, Redo, Read, Replace, CurPos,
    PgUp, PgDn, DelCh, Left, Right, Up, Down, Home, End, Refresh,
}

/// The editor state (the C program's file-level variables).
pub struct Editor<'a, P: Platform, F: Fs> {
    con: &'a mut Console<P>,
    fs: &'a mut F,
    nano: bool,
    /// the file being edited, as the user typed it (changes on "write out" to a new name)
    fname: String,
    /// bytes in that file on the disk (0 for one that does not exist yet)
    disklen: usize,
    doc: Doc,
    cur: usize,
    top: usize,
    nums: bool,
    last_cut: bool,
    msg: String,
    find_str: String,
    clip: Vec<u8>,
    cols: usize,
    rows: usize,
}

/// `edit <file>` / `nano <file>`: the two commands are this same code with a different key style. `args[0]` is the program
/// name, `args[1]` the file.
pub fn run<P: Platform, F: Fs>(con: &mut Console<P>, fs: &mut F, args: &[String], style: Style) -> Exit {
    let nano = style == Style::Nano;
    // no file name: an untitled buffer, named by its first save
    let name = args.get(1).map(|a| a.as_str()).unwrap_or("");
    if !name.is_empty() && fs.stat(name).map(|s| s.is_dir).unwrap_or(false) { return Exit::fail("that is a directory"); }
    let (cols, rows) = con.size();
    if cols < MIN_COLS || rows < MIN_ROWS { return Exit::fail("screen too small for the editor (need 40x10)"); }
    // a new file is only created by its first save: one that is never saved leaves nothing behind
    let is_new = name.is_empty() || fs.stat(name).is_err();
    let text = if is_new { Vec::new() } else {
        match slurp(fs, name) {
            Ok(t) => t,
            Err(ReadError::IsDir) => return Exit::fail("that is a directory"),
            Err(ReadError::TooBig) => return Exit::fail("that file is too large to edit"),
            Err(_) => return Exit::fail("cannot read that file"),
        }
    };
    if is_new && !name.is_empty() && !parent_ok(fs, name) { return Exit::fail("cannot create file (bad name, missing directory, or disk full)"); }
    let mut ed = Editor {
        con, fs, nano, fname: clip(name, 259), disklen: text.len(), doc: Doc::new(text), cur: 0, top: 0, nums: false,
        last_cut: false, msg: String::new(), find_str: String::new(), clip: Vec::new(), cols, rows,
    };
    if nano {
        if is_new { ed.msg = "New File".to_string(); }
        else { let n = ed.count_lines(); ed.say("Read ", Some(n), if ed.doc.len() == 1 { " line" } else { " lines" }); }
    }
    ed.session();
    Exit::ok()
}

// ---------------------------------------------------------------- small helpers
fn lowc(c: u8) -> u8 { c.to_ascii_lowercase() }

impl<'a, P: Platform, F: Fs> Editor<'a, P, F> {
    fn b(&self) -> &[u8] { &self.doc.b }
    fn len(&self) -> usize { self.doc.len() }
    fn ask_row(&self) -> usize { if self.nano { self.rows - 3 } else { self.rows - 1 } }
    fn text_rows(&self) -> usize { if self.nano { self.rows - 4 } else { self.rows - 2 } }

    fn count_lines(&self) -> usize {
        let b = self.b();
        b.iter().filter(|&&c| c == b'\n').count() + usize::from(!b.is_empty() && b[b.len() - 1] != b'\n')
    }

    /// "Read 12 lines" style message.
    fn say(&mut self, a: &str, n: Option<usize>, z: &str) {
        self.msg = clip(a, 40);
        if let Some(n) = n { self.msg.push_str(&n.to_string()); }
        self.msg.push_str(z);
    }

    /// Start of the line the position is in, and the end of that line (before its newline).
    fn line_bounds(&self, pos: usize) -> (usize, usize) {
        let b = self.b();
        let ls = b[..pos].iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
        let le = b[pos..].iter().position(|&c| c == b'\n').map_or(b.len(), |i| pos + i);
        (ls, le)
    }

    /// Case-insensitive forward search in [from, to).
    fn find_pos(&self, pat: &str, from: usize, to: usize) -> Option<usize> {
        let p = pat.as_bytes();
        if p.is_empty() { return None; }
        let b = self.b();
        (from..b.len()).take_while(|&i| i + p.len() <= b.len() && i < to)
            .find(|&i| b[i..i + p.len()].iter().zip(p).all(|(x, y)| lowc(*x) == lowc(*y)))
    }

    // ---------------------------------------------------------------- prompts on the prompt row
    fn prompt_attr(&self) -> u8 { if self.nano { screen::C_INV } else { screen::C_ASK } }

    /// One-line input on the prompt row. Enter accepts, Esc / Ctrl-C cancels (false).
    fn ask(&mut self, label: &str, buf: &mut String, max: usize) -> bool {
        let mut f = nova_tui::TextField::with_text(max - 1, buf);
        loop {
            let t = format!("{}{}_", clip(label, 70), clip(f.text(), 120));
            screen::put(self.con, 0, self.ask_row(), self.cols, self.prompt_attr(), t.as_bytes(), t.len());
            match f.key(&self.con.read_key()) {
                nova_tui::FieldEvent::Cancel => return false,
                nova_tui::FieldEvent::Accept => { *buf = String::from(f.text()); return true; }
                nova_tui::FieldEvent::Pending => {}
            }
        }
    }

    /// y / n / (a) / cancel on the prompt row. Returns 'y', 'n', 'a' or None.
    fn yesno(&mut self, q: &str, allow_all: bool) -> Option<char> {
        screen::put(self.con, 0, self.ask_row(), self.cols, self.prompt_attr(), q.as_bytes(), q.len());
        loop {
            match self.con.read_key() {
                Key::Char('y' | 'Y') => return Some('y'),
                Key::Char('n' | 'N') => return Some('n'),
                Key::Char('a' | 'A') if allow_all => return Some('a'),
                Key::Esc | Key::Ctrl('c') => return None,
                _ => {}
            }
        }
    }

    // ---------------------------------------------------------------- files
    /// Write the buffer to `name`.
    fn store_as(&mut self, name: &str) -> bool {
        if !store(self.fs, name, &self.doc.b) { self.msg = "DISK WRITE FAILED".to_string(); return false; }
        self.doc.mark_saved();
        self.disklen = self.len();
        true
    }

    /// nano's "File Name to Write": may save under a new name (and keep editing that one). True if written.
    fn write_out(&mut self) -> bool {
        let mut name = self.fname.clone();
        if !self.ask("File Name to Write: ", &mut name, 260) || name.is_empty() { self.msg = "Cancelled".to_string(); return false; }
        let st = self.fs.stat(&name).ok();
        if st.is_some_and(|s| s.is_dir) { self.msg = "Cannot write to a directory".to_string(); return false; }
        if st.is_some() && !same_name(&name, &self.fname) {
            if self.yesno("File exists, OVERWRITE ?  (y/n)", false) != Some('y') { self.msg = "Cancelled".to_string(); return false; }
        }
        if st.is_none() && !parent_ok(self.fs, &name) { self.msg = "Cannot create that file".to_string(); return false; }
        if st.is_some_and(|s| s.size > FILESZ as u64) { self.msg = "That is a large file: not overwritten".to_string(); return false; }
        if !self.store_as(&name) { return false; }
        self.fname = name;
        let n = self.count_lines();
        self.say("Wrote ", Some(n), " lines");
        true
    }

    /// Save under the current name; an untitled buffer asks for one first. True when written.
    fn save_current(&mut self) -> bool {
        if self.fname.is_empty() { return self.write_out(); }
        let n = self.fname.clone();
        let ok = self.store_as(&n);
        if ok { self.msg = "saved".to_string(); }
        ok
    }

    /// Before the buffer is replaced: true when nothing is lost (unmodified, saved, or the user chose to discard).
    fn discard_ok(&mut self) -> bool {
        if !self.doc.modified() { return true; }
        match self.yesno("Save changes?  y = save   n = discard   Esc = cancel", false) {
            Some('n') => true,
            Some('y') => self.save_current(),
            _ => false,
        }
    }

    /// File > New: an empty untitled buffer.
    fn new_file(&mut self) {
        if !self.discard_ok() { return; }
        self.load("", Vec::new());
        self.msg = "New file: saving asks for a name".to_string();
    }

    /// File > Open: replace the buffer with another file.
    fn open_file(&mut self) {
        if !self.discard_ok() { return; }
        let mut name = String::new();
        if !self.ask("Open file: ", &mut name, 260) || name.is_empty() { self.msg = "Cancelled".to_string(); return; }
        match slurp(self.fs, &name) {
            Ok(t) => { self.load(&name, t); let n = self.count_lines(); self.say("Opened ", Some(n), " lines"); }
            Err(ReadError::Missing) => self.msg = format!("{}: no such file (File > New, then Save As)", clip(&name, 40)),
            Err(ReadError::IsDir) => self.msg = "That is a directory".to_string(),
            Err(ReadError::TooBig) => self.msg = "That file is too large to edit".to_string(),
            Err(ReadError::Other) => self.msg = "Cannot read that file".to_string(),
        }
    }

    fn load(&mut self, name: &str, text: Vec<u8>) {
        self.disklen = text.len();
        self.doc = Doc::new(text);
        self.fname = clip(name, 259);
        self.cur = 0; self.top = 0; self.last_cut = false;
    }

    /// The File menu (Ctrl-O in the blue editor, F4 in nano): New, Open, Save, Save As, Exit. True when the editor ends.
    fn file_menu(&mut self) -> bool {
        let mut sel = 0usize;
        loop {
            screen::draw(self);
            screen::draw_menu(self, &screen::FILE_MENU, sel);
            match self.con.read_key() {
                Key::Esc | Key::Ctrl('c') | Key::F(4) | Key::F(10) => return false,
                Key::Up => sel = (sel + screen::FILE_MENU.len() - 1) % screen::FILE_MENU.len(),
                Key::Down => sel = (sel + 1) % screen::FILE_MENU.len(),
                Key::Enter => break,
                Key::Char(c) => match lowc(c as u8) { b'n' => { sel = 0; break; } b'o' => { sel = 1; break; } b's' => { sel = 2; break; } b'a' => { sel = 3; break; } b'x' | b'q' => { sel = 4; break; } _ => {} },
                _ => {}
            }
        }
        match sel {
            0 => self.new_file(),
            1 => self.open_file(),
            2 => { self.save_current(); }
            3 => { self.write_out(); }
            _ => return self.quit(),
        }
        false
    }

    // ---------------------------------------------------------------- the key tables
    fn translate(&self, key: Key) -> Act {
        let common = match key {
            Key::F(1) => Act::Help, Key::F(12) => Act::Redo,
            Key::F(11) if self.nano => Act::CurPos, Key::F(11) => Act::None,
            _ => Act::None,
        };
        if common != Act::None || matches!(key, Key::F(11)) { return common; }
        let style = if self.nano { Self::nano_key(key) } else { Self::edit_key(key) };
        if style != Act::None { return style; }
        match key {                                                      // movement keys are common to both styles
            Key::Left => Act::Left, Key::Right => Act::Right, Key::Up => Act::Up, Key::Down => Act::Down,
            Key::PgUp => Act::PgUp, Key::PgDn => Act::PgDn, Key::Home | Key::Ctrl('a') => Act::Home,
            Key::End | Key::Ctrl('e') => Act::End, Key::Delete => Act::DelCh,
            _ => Act::None,
        }
    }

    fn nano_key(key: Key) -> Act {
        match key {
            Key::F(2) => Act::Quit, Key::F(3) => Act::WriteOut, Key::F(4) => Act::Menu, Key::F(5) => Act::Read, Key::F(6) => Act::Find,
            Key::F(7) => Act::PgUp, Key::F(8) => Act::PgDn, Key::F(9) => Act::Cut, Key::F(10) => Act::Paste,
            Key::Ctrl('g') => Act::Help, Key::Ctrl('x') => Act::Quit, Key::Ctrl('o') => Act::WriteOut,
            Key::Ctrl('w') => Act::Find, Key::Ctrl('k') => Act::Cut, Key::Ctrl('u') => Act::Paste,
            Key::Ctrl('c') => Act::CurPos, Key::Ctrl('r') => Act::Read, Key::Ctrl('\\') => Act::Replace,
            Key::Ctrl('_') => Act::Goto, Key::Ctrl('y') => Act::PgUp, Key::Ctrl('v') => Act::PgDn,
            Key::Ctrl('d') => Act::DelCh, Key::Ctrl('z') => Act::Undo, Key::Ctrl('l') => Act::Refresh,
            Key::Ctrl('b') => Act::Left, Key::Ctrl('f') => Act::Right, Key::Ctrl('p') => Act::Up, Key::Ctrl('n') => Act::Down,
            _ => Act::None,
        }
    }

    fn edit_key(key: Key) -> Act {
        match key {
            Key::F(2) => Act::Save, Key::F(3) => Act::Next, Key::F(4) => Act::Find, Key::F(5) => Act::Goto,
            Key::F(6) => Act::Cut, Key::F(7) => Act::Paste, Key::F(8) => Act::Nums, Key::F(9) => Act::Undo,
            Key::F(10) | Key::Esc => Act::Quit,
            Key::Ctrl('s') => Act::Save, Key::Ctrl('o') => Act::Menu, Key::Ctrl('q') => Act::Quit, Key::Ctrl('f') => Act::Find, Key::Ctrl('n') => Act::Next,
            Key::Ctrl('g') => Act::Goto, Key::Ctrl('k') => Act::Cut, Key::Ctrl('u') => Act::Paste, Key::Ctrl('l') => Act::Nums,
            Key::Ctrl('z') => Act::Undo,
            _ => Act::None,
        }
    }

    // ---------------------------------------------------------------- the main loop
    /// Run until the user quits.
    fn session(&mut self) {
        self.con.reset_color();
        self.con.clear();
        self.con.show_cursor(true);
        loop {
            let (c, r) = self.con.size();                                 // the viewport follows the screen
            self.cols = c; self.rows = r;
            screen::draw(self);
            self.msg.clear();
            let key = self.con.read_key();
            let act = self.translate(key);
            let was_cut = act == Act::Cut;
            if self.act(act, key) { break; }
            self.last_cut = was_cut;
            self.cur = self.cur.min(self.len());
        }
        self.con.show_cursor(false);
        self.con.reset_color();
        self.con.clear();
    }

    /// Perform one action. True when the editor should end.
    fn act(&mut self, act: Act, key: Key) -> bool {
        let (ls, le) = self.line_bounds(self.cur);
        let nrows = self.text_rows();
        match act {
            Act::Help => screen::help(self),
            Act::Refresh => self.con.clear(),
            Act::Undo => match self.doc.undo() { Some(c) => { self.cur = c; self.msg = "Undid edit".to_string(); }
                                                 None => self.msg = "Nothing to undo".to_string() },
            Act::Redo => match self.doc.redo() { Some(c) => { self.cur = c; self.msg = "Redid edit".to_string(); }
                                                 None => self.msg = "Nothing to redo".to_string() },
            Act::Save => { self.save_current(); }
            Act::Menu => return self.file_menu(),
            Act::WriteOut => { self.write_out(); }
            Act::Quit => return self.quit(),
            Act::Find | Act::Next => self.find(act),
            Act::Replace => self.replace(),
            Act::Goto => self.goto_line(),
            Act::Read => self.read_file(),
            Act::CurPos => self.cur_pos(ls, le),
            Act::Nums => self.nums = !self.nums,
            Act::Cut => self.cut(ls, le),
            Act::Paste => {
                if !self.clip.is_empty() {
                    let clip = self.clip.clone();
                    if self.insert(ls, &clip, self.cur, false) { self.cur = ls + clip.len(); }
                }
            }
            Act::Left => self.cur = self.cur.saturating_sub(1),
            Act::Right => { if self.cur < self.len() { self.cur += 1; } }
            Act::Home => self.cur = ls,
            Act::End => self.cur = le,
            Act::Up | Act::PgUp => for _ in 0..(if act == Act::PgUp { nrows - 1 } else { 1 }) { if !self.line_up() { break; } },
            Act::Down | Act::PgDn => for _ in 0..(if act == Act::PgDn { nrows - 1 } else { 1 }) { if !self.line_down() { break; } },
            Act::DelCh => { if self.cur < self.len() { self.doc.del(self.cur, 1, self.cur, self.cur, true); } }
            Act::None => self.typed(key, ls),
        }
        false
    }

    /// Insert text; "File is too big" when the limit would be passed.
    fn insert(&mut self, pos: usize, t: &[u8], cb: usize, merge: bool) -> bool {
        let ok = self.doc.ins(pos, t, cb, merge);
        if !ok { self.msg = "File is too big".to_string(); }
        ok
    }

    /// Backspace, Enter, Tab and printable characters.
    fn typed(&mut self, key: Key, ls: usize) {
        match key {
            Key::Backspace => { if self.cur > 0 { self.doc.del(self.cur - 1, 1, self.cur, self.cur - 1, true); self.cur -= 1; } }
            Key::Enter => {                                                // newline + same indentation
                let mut ins = alloc::vec![b'\n'];
                for &c in &self.b()[ls..self.cur] { if c != b' ' || ins.len() >= 70 { break; } ins.push(b' '); }
                if self.insert(self.cur, &ins, self.cur, false) { self.cur += ins.len(); }
            }
            Key::Tab => { if self.insert(self.cur, b"    ", self.cur, false) { self.cur += 4; } }
            Key::Char(c) if (' '..'\u{7f}').contains(&c) => { if self.insert(self.cur, &[c as u8], self.cur, true) { self.cur += 1; } }
            _ => {}
        }
    }

    /// Quit: asks to save when modified. True when the editor ends.
    fn quit(&mut self) -> bool {
        if !self.doc.modified() { return true; }
        let q = if self.nano { "Save modified buffer?  (Answering \"No\" will DISCARD changes.)   Y Yes   N No   ^C Cancel" }
                else { "Save changes?  y = save   n = discard   Esc = keep editing" };
        match self.yesno(q, false) {
            Some('n') => true,
            Some('y') => if self.nano || self.fname.is_empty() { self.write_out() } else { let n = self.fname.clone(); self.store_as(&n) },
            _ => false,
        }
    }

    fn find(&mut self, act: Act) {
        if act == Act::Find {
            let mut t = clip(&self.find_str, 63);
            if !self.ask(if self.nano { "Search: " } else { "Find: " }, &mut t, 64) { self.msg = "Cancelled".to_string(); return; }
            if !t.is_empty() { self.find_str = t; }
        }
        if self.find_str.is_empty() { return; }
        let pat = self.find_str.clone();
        let (mut hit, mut wrapped) = (self.find_pos(&pat, self.cur + 1, self.len()), false);
        if hit.is_none() { hit = self.find_pos(&pat, 0, self.cur + 1); wrapped = true; }
        match hit {
            Some(h) => { self.cur = h; self.msg = (if wrapped { "Search Wrapped" } else { "found" }).to_string(); }
            None => self.msg = format!("\"{}\" not found", clip(&pat, 39)),
        }
    }

    fn replace(&mut self) {
        let (mut pat, mut rep) = (String::new(), String::new());
        if !self.ask("Search (to replace): ", &mut pat, 64) || pat.is_empty() { self.msg = "Cancelled".to_string(); return; }
        if !self.ask("Replace with: ", &mut rep, 64) { self.msg = "Cancelled".to_string(); return; }
        self.find_str = pat.clone();
        let (pl, rl) = (pat.len(), rep.len());
        let (mut from, mut count, mut all) = (self.cur, 0usize, false);
        while let Some(hit) = self.find_pos(&pat, from, self.len()) {
            self.cur = hit;
            if !all {
                screen::draw(self);
                match self.yesno("Replace this instance?   Y Yes   N No   A All   ^C Cancel", true) {
                    None => break,
                    Some('n') => { from = hit + 1; continue; }
                    Some('a') => all = true,
                    _ => {}
                }
            }
            self.doc.del(hit, pl, hit, hit, false);
            if rl > 0 && !self.insert(hit, rep.as_bytes(), hit, false) { break; }
            from = hit + rl; count += 1; self.cur = from;
        }
        self.say("Replaced ", Some(count), if count == 1 { " occurrence" } else { " occurrences" });
    }

    fn goto_line(&mut self) {
        let mut num = String::new();
        if !self.ask(if self.nano { "Enter line number: " } else { "Go to line: " }, &mut num, 24) { return; }
        let want = num.chars().take_while(|c| c.is_ascii_digit()).fold(0usize, |a, c| a.saturating_mul(10).saturating_add(c as usize - '0' as usize)).max(1);
        let (mut pos, mut l) = (0, 1);
        while l < want && pos < self.len() { if self.b()[pos] == b'\n' { l += 1; } pos += 1; }
        self.cur = pos;
    }

    /// ^R: insert a file at the cursor.
    fn read_file(&mut self) {
        let mut name = String::new();
        if !self.ask("File to insert: ", &mut name, 260) || name.is_empty() { self.msg = "Cancelled".to_string(); return; }
        let Ok(data) = slurp(self.fs, &name) else { self.msg = format!("Error reading {}", clip(&name, 59)); return; };
        if self.insert(self.cur, &data, self.cur, false) {
            self.cur += data.len();
            let lines = data.iter().filter(|&&c| c == b'\n').count();
            self.say("Read ", Some(lines), " lines");
        }
    }

    /// ^C: "line 2/3 (66%), col 5/9, char 14/30".
    fn cur_pos(&mut self, ls: usize, le: usize) {
        let b = self.b();
        let total = 1 + b.iter().filter(|&&c| c == b'\n').count();
        let ln = b[..self.cur].iter().filter(|&&c| c == b'\n').count();
        let (col, lastcol) = (self.cur - ls + 1, le - ls + 1);
        self.msg = format!("line {}/{} ({}%), col {}/{}, char {}/{}", ln + 1, total, (ln + 1) * 100 / total, col, lastcol, self.cur + 1, self.len() + 1);
    }

    /// Cut the whole current line (with its newline); consecutive cuts collect into one clipboard.
    fn cut(&mut self, ls: usize, le: usize) {
        let e = if le < self.len() { le + 1 } else { le };
        if e <= ls { return; }
        if !self.last_cut { self.clip.clear(); }
        let room = CLIPSZ.saturating_sub(self.clip.len());
        let part = &self.doc.b[ls..e.min(ls + room)];
        self.clip.extend_from_slice(part);
        self.doc.del(ls, e - ls, self.cur, ls, false);
        self.cur = ls.min(self.len());
    }

    /// One line up keeping the column (false at the first line).
    fn line_up(&mut self) -> bool {
        let (s, _) = self.line_bounds(self.cur);
        if s == 0 { return false; }
        let cc = self.cur - s;
        let (ps, _) = self.line_bounds(s - 1);
        let pl = s - 1 - ps;
        self.cur = ps + cc.min(pl);
        true
    }

    /// One line down keeping the column (false at the last line).
    fn line_down(&mut self) -> bool {
        let (s, e) = self.line_bounds(self.cur);
        if e >= self.len() { return false; }
        let cc = self.cur - s;
        let (ns, ne) = (e + 1, self.line_bounds(e + 1).1);
        self.cur = ns + cc.min(ne - ns);
        true
    }
}
