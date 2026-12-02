//! Nova Commander (nc): the Norton-Commander-style file manager, ported from the C program apps/nc.
//!
//!   left panel: files on disk        right panel: quick view of the selected file (p)
//!   F3 view  F4 edit  F5 copy  F6 rename  F7 new dir  F8 delete  F9 run  F10 quit
//!   (the letters v e c r n m d x q also work, for keyboards where F-keys need Fn)
//!
//! The logic is generic over the screen (`nova_tui::Console<P>`), the file system (`nova_fs::Fs`) and the program launcher
//! (`nova_fs::Spawn`): the `nc` program plugs in the UEFI implementations, the host tests real temp directories and a fake
//! screen. Behaviour (keys, messages, safety rules) follows the C program; the panels and lists use the whole text grid.
#![cfg_attr(not(test), no_std)]
extern crate alloc;

pub mod ops;
mod view;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use nova_fs::path::{self, base_of, cmp_ci, ends_with_ci, eq_ci, is_inside, join, parent_of};
use nova_fs::{Fs, OpenMode, Spawn};
use nova_tui::{Console, Key, Platform};

pub const A_PANEL: u8 = 0x0B; // light cyan on black
pub const A_SEL: u8 = 0x30; // black on cyan
pub const A_BAR: u8 = 0x30;
pub const A_NUM: u8 = 0x07;
pub const A_TEXT: u8 = 0x07; // light grey on black
pub const A_HEAD: u8 = 0x30;
pub const A_PROMPT: u8 = 0x70;
pub const A_MSG: u8 = 0x0E;
pub const A_STAT: u8 = 0x07;

pub const PATHMAX: usize = 260; // absolute paths (the firmware's limit)
pub const NAMEMAX: usize = 128; // one name in a listing: longer ones are not shown
pub const MAXENT: usize = 512; // entries listed per directory
pub const FILESZ: usize = 256 * 1024; // the viewer and the editor handle files up to this size
pub const QMAX: usize = 16384; // bytes of a file read for the quick-view panel

/// A character of a name, as shown: printable ASCII as is, tab as a space, other control characters as '.'.
/// Non-ASCII characters are passed on (the font shows '?').
pub(crate) fn vis(c: char) -> char { if (c as u32) >= 32 && c != '\u{7f}' { c } else if c == '\t' { ' ' } else { '.' } }
/// A byte of file content, as shown (non-ASCII bytes as '.').
pub(crate) fn vis_byte(b: u8) -> char { if (32..127).contains(&b) { b as char } else if b == b'\t' { ' ' } else { '.' } }

/// `s` cut to at most `max` characters.
pub(crate) fn clip(s: &str, max: usize) -> String { s.chars().take(max).collect() }

#[derive(Clone)]
pub struct Ent { pub name: String, pub is_dir: bool, pub up: bool, pub size: u64 }

#[derive(Clone, Default)]
pub struct Panel { pub cwd: String, pub sel: isize, pub top: isize, pub quick: bool, pub ents: Vec<Ent> }

impl Panel {
    fn n(&self) -> isize { self.ents.len() as isize }
    pub fn cur_ent(&self) -> Option<&Ent> { if self.ents.is_empty() { None } else { self.ents.get(self.sel.clamp(0, self.n() - 1) as usize) } }
    pub fn cur_file(&self) -> Option<&Ent> { self.cur_ent().filter(|e| !e.up) }
    fn ent_path(&self, e: &Ent) -> String { join(&self.cwd, &e.name) }
}

/// Cached start of the selected file for the quick-view panel.
#[derive(Default)]
struct Quick { path: String, data: Vec<u8>, kind: u8, valid: bool } // kind: 0 text, 1 directory, 2 too large

pub struct Nc<'a, P: Platform, F: Fs, S: Spawn> {
    pub con: &'a mut Console<P>,
    pub fs: &'a mut F,
    pub sp: &'a mut S,
    pub panels: [Panel; 2],
    pub act: usize,
    pub msg: String,
    quick: Quick,
    cols: usize,
    rows: usize,
}

/// The entries a panel shows for a directory: ".." first (except at the root), then directories before files, each group
/// sorted by name ignoring case. At most `MAXENT` entries in all (the ".." counts); names of 128 bytes or more are skipped.
pub fn list_entries<F: Fs>(fs: &mut F, cwd: &str) -> Vec<Ent> {
    let mut ents: Vec<Ent> = Vec::new();
    if cwd != "/" { ents.push(Ent { name: String::new(), is_dir: true, up: true, size: 0 }); }
    let start = ents.len();
    if let Ok(list) = fs.list(cwd, 4 * MAXENT) {
        for e in list {
            if ents.len() >= MAXENT { break; }
            if e.name.len() >= NAMEMAX || e.name == "." || e.name == ".." { continue; }
            ents.push(Ent { size: if e.is_dir { 0 } else { e.size }, name: e.name, is_dir: e.is_dir, up: false });
        }
    }
    ents[start..].sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| cmp_ci(&a.name, &b.name)));
    ents
}

/// Entry point used by the `nc` program and the tests: `nc [directory]`. Returns the exit status.
pub fn run<P: Platform, F: Fs, S: Spawn>(con: &mut Console<P>, fs: &mut F, sp: &mut S, args: &[String]) -> i32 {
    let (cols, rows) = con.size();
    if cols < 60 || rows < 12 {
        con.suspend();
        con.firmware_print("screen too small for nc (need 60x12)\n");
        return 1;
    }
    let mut start = fs.cwd();
    if let Some(a) = args.get(1) {
        if let Some(t) = path::normalize(&start, a, PATHMAX) { if fs.stat(&t).map(|s| s.is_dir).unwrap_or(false) { start = t; } }
    }
    let mut nc = Nc { con, fs, sp, panels: [Panel::default(), Panel::default()], act: 0, msg: String::new(), quick: Quick::default(), cols, rows };
    for p in nc.panels.iter_mut() { p.cwd = start.clone(); }
    nc.main_loop();
    0
}

impl<'a, P: Platform, F: Fs, S: Spawn> Nc<'a, P, F, S> {
    // ---------------------------------------------------------------- drawing primitives
    /// Exactly `w` cells at (x,y): `s` shown through `vis`, padded with spaces.
    fn line(&mut self, x: usize, y: usize, w: usize, attr: u8, s: &str) {
        let t: String = s.chars().map(vis).chain(core::iter::repeat(' ')).take(w).collect();
        self.con.put(x, y, attr, &t);
    }

    fn frame(&mut self, x: usize, y: usize, w: usize, top: bool, title: Option<&str>) {
        let mut v: Vec<char> = alloc::vec!['\u{2550}'; w];
        v[0] = if top { '\u{2554}' } else { '\u{255A}' };
        v[w - 1] = if top { '\u{2557}' } else { '\u{255D}' };
        if let Some(t) = title {
            let mut i = 2;
            v[i] = ' '; i += 1;
            for c in t.chars() { if i >= w - 3 { break; } v[i] = vis(c); i += 1; }
            v[i] = ' ';
        }
        let s: String = v.into_iter().collect();
        self.con.put(x, y, A_PANEL, &s);
    }

    /// A panel row: border, `text` from cell 1 (already `vis`ed), border; the selected row is repainted in the bar colour.
    fn prow(&mut self, x: usize, y: usize, w: usize, text: &str, hl: bool) {
        let inner: String = text.chars().chain(core::iter::repeat(' ')).take(w - 2).collect();
        let row = format!("\u{2551}{}\u{2551}", inner);
        self.con.put(x, y, A_PANEL, &row);
        if hl { self.con.put(x + 1, y, A_SEL, &inner); }
    }

    fn draw_list(&mut self, pi: usize, x: usize, w: usize, nvis: usize) {
        let inner = w - 2;
        for r in 0..nvis {
            let i = self.panels[pi].top + r as isize;
            let p = &self.panels[pi];
            let mut text = String::new();
            let hl = pi == self.act && i == p.sel && i >= 0 && i < p.n();
            if i >= 0 && i < p.n() {
                let e = &p.ents[i as usize];
                let nm = if e.up { ".." } else { e.name.as_str() };
                let right = if e.up { "<UP-DIR>".to_string() } else if e.is_dir { "<DIR>".to_string() } else { e.size.to_string() };
                let at = (inner as isize - 1 - right.len() as isize).max(14) as usize;
                text.push(' ');
                let name: String = clip(nm, at.saturating_sub(3)).chars().map(vis).collect();
                text.push_str(&name);
                while text.chars().count() < at { text.push(' '); }
                text.push_str(&right);
            }
            self.prow(x, 1 + r, w, &text, hl);
        }
    }

    fn quick_load(&mut self, path: &str, e: &Ent) {
        if self.quick.valid && self.quick.path == path { return; }
        self.quick = Quick { path: path.to_string(), data: Vec::new(), kind: 0, valid: true };
        if e.is_dir { self.quick.kind = 1; return; }
        if e.size > FILESZ as u64 { self.quick.kind = 2; return; }
        if let Ok(d) = nova_fs::read_file(self.fs, path, QMAX) { self.quick.data = d; }
    }

    fn draw_quick(&mut self, src: usize, x: usize, w: usize, nvis: usize) {
        let cur = self.panels[src].cur_file().cloned();
        if let Some(c) = &cur { let p = self.panels[src].ent_path(c); self.quick_load(&p, c); }
        let lines: Vec<String> = match &cur {
            Some(_) if self.quick.kind == 0 => view::lines(&self.quick.data).iter().take(nvis).map(|l| l.iter().take(w - 2).map(|&b| vis_byte(b)).collect()).collect(),
            _ => Vec::new(),
        };
        for r in 0..nvis {
            let text = if let Some(l) = lines.get(r) { l.clone() }
                else if r == 0 && cur.is_some() && self.quick.kind == 1 { String::from(" (directory)") }
                else if r == 0 && cur.is_some() && self.quick.kind == 2 { String::from(" (large file - not loaded)") }
                else { String::new() };
            self.prow(x, 1 + r, w, &text, false);
        }
    }

    fn draw_all(&mut self) {
        let (cols, rows) = (self.cols, self.rows);
        let (lw, nvis) = (cols / 2, rows - 4);
        for pi in 0..2 {
            let (x, w) = if pi == 1 { (lw, cols - lw) } else { (0, lw) };
            if self.panels[pi].quick {
                let title = match self.panels[1 - pi].cur_file() { Some(q) => format!("View: {}", clip(&q.name, 39)), None => String::from("View: ") };
                self.frame(x, 0, w, true, Some(&title));
                self.draw_quick(1 - pi, x, w, nvis);
            } else {
                let title = self.panels[pi].cwd.clone();
                self.frame(x, 0, w, true, Some(&title));
                self.draw_list(pi, x, w, nvis);
            }
            self.frame(x, rows - 3, w, false, None);
        }
        let stat = if !self.msg.is_empty() { None } else {
            Some(match self.panels[self.act].cur_ent() {
                Some(e) if !e.up => if e.is_dir { format!("{}  <DIR>", clip(&e.name, 39)) } else { format!("{}  {} bytes", clip(&e.name, 39), e.size) },
                Some(_) => String::from("up one directory"),
                None => String::from("(empty)"),
            })
        };
        match stat {
            None => { let m = self.msg.clone(); self.line(0, rows - 2, cols - 1, A_MSG, &m) }
            Some(s) => self.line(0, rows - 2, cols - 1, A_STAT, &s),
        }
        const FL: [&str; 10] = ["Help", "NewFile", "View", "Edit", "Copy", "RenMov", "MkDir", "Delete", "Run", "Quit"];
        let sw = cols / 10;
        for (i, label) in FL.iter().enumerate() {
            let x = i * sw;
            let w = if i == 9 { cols - 1 - x } else { sw };
            let d = (i + 1).to_string();
            self.line(x, rows - 1, d.len(), A_NUM, &d);
            self.line(x + d.len(), rows - 1, w - d.len(), A_BAR, label);
        }
    }

    // ---------------------------------------------------------------- bottom-line dialogs
    /// Prompt on the status line; `buf` is the prefilled text. false = cancelled (Esc).
    fn prompt(&mut self, label: &str, buf: &mut String, max: usize) -> bool {
        let rows = self.rows;
        let mut f = nova_tui::TextField::with_text(max - 1, buf).allow(|c| c > ' ' && c <= '~' && !"/\\:*?\"<>|".contains(c));
        loop {
            let t = format!("{}{}_", clip(label, 59), f.text());
            let w = self.cols - 1;
            self.line(0, rows - 2, w, A_PROMPT, &t);
            match f.key(&self.con.read_key()) {
                nova_tui::FieldEvent::Cancel => return false,
                nova_tui::FieldEvent::Accept => { if !f.is_empty() { *buf = String::from(f.text()); return true; } }
                nova_tui::FieldEvent::Pending => {}
            }
        }
    }

    fn confirm(&mut self, q: &str) -> bool {
        let t = format!("{} (y/n)", clip(q, 90));
        let (rows, w) = (self.rows, self.cols - 1);
        self.line(0, rows - 2, w, A_PROMPT, &t);
        matches!(self.con.read_key(), Key::Char('y' | 'Y'))
    }

    // ---------------------------------------------------------------- panels
    /// Fill a panel's entry list from the disk: ".." first (except at the root), then the sorted entries (directories
    /// first, names case-insensitive). A fresh listing every time.
    fn build(&mut self, pi: usize) {
        while self.panels[pi].cwd != "/" && !self.fs.stat(&self.panels[pi].cwd).map(|s| s.is_dir).unwrap_or(false) {
            self.panels[pi].cwd = parent_of(&self.panels[pi].cwd);        // the directory vanished: go up
        }
        let cwd = self.panels[pi].cwd.clone();
        let ents = list_entries(self.fs, &cwd);
        let p = &mut self.panels[pi];
        p.ents = ents;
        p.sel = p.sel.min(p.n() - 1).max(0);
    }

    fn go_up(&mut self, pi: usize) -> String {
        let left = base_of(&self.panels[pi].cwd).to_string();
        self.panels[pi].cwd = parent_of(&self.panels[pi].cwd);
        left
    }

    // ---------------------------------------------------------------- other programs
    /// F4: the editor is its own program (edit.efi on the PATH).
    fn edit_path(&mut self, p: &str) {
        self.con.suspend();
        let cwd = self.fs.cwd();
        if self.sp.spawn("edit", &[p], &cwd).is_err() { self.msg = String::from("cannot start the editor (edit.efi is not on the PATH)"); }
        self.back_to_commander();
    }

    /// After a program ran: take the screen back, clean.
    fn back_to_commander(&mut self) {
        self.con.resume();
        self.con.reset_color();
        self.con.show_cursor(false);
        self.con.clear();
    }

    /// F9 / Enter: run a .c file (the shell's `run`), a native program, or a batch file, in the file's own directory.
    fn run_file(&mut self, p: &str, dir: &str) {
        let name = base_of(p).to_string();
        self.con.suspend();
        self.con.firmware_color(0x0F);
        self.con.firmware_print(&format!("Running {}  (Ctrl-C / Esc stops)\n\n", name));
        let r = if ends_with_ci(&name, ".efi") {
            self.sp.spawn(p, &[], dir).unwrap_or(-1)
        } else {
            let line = if ends_with_ci(&name, ".bat") { name.clone() } else { format!("run {}", name) };
            self.sp.command(&line, dir).unwrap_or(-1)
        };
        self.con.firmware_color(A_MSG);
        self.con.firmware_print(&format!("\n[exit {}]\n", r));
        self.con.firmware_color(0x07);
        self.con.firmware_print("\nPress any key to return to the commander...");
        self.con.wait_key_unflushed();
        self.back_to_commander();
    }

    fn help(&mut self) {
        self.con.reset_color();
        self.con.clear();
        self.con.show_cursor(false);
        let cols = self.cols;
        self.line(0, 0, cols, A_HEAD, "  Nova Commander - help");
        const T: [&str; 19] = [
            "",
            "  Up/Down PgUp/PgDn Home/End   move the selection bar;  Tab switches panel",
            "  Enter / Backspace            open a directory / go up one level",
            "  p                            show a preview of the selected file in the other panel",
            "  Enter                        run a .c, .efi or .bat file, view anything else",
            "  F3  (v)  View    full-screen viewer (Esc closes)",
            "  F4  (e)  Edit    full-screen editor: F2 saves, Esc exits",
            "  F2  (n)  NewFile create a file in this panel's directory and edit it",
            "  F5  (c)  Copy    copy file or directory to the other panel's directory (or type a path)",
            "  F6  (r)  RenMov  move or rename (directories too)",
            "  F7  (m)  MkDir   create a directory",
            "  F8  (d)  Delete  delete a file or an empty directory (asks first)",
            "  F9  (x)  Run     run a C program, a native .efi program or a batch file",
            "  F10 (q)  Quit    back to the shell (Esc also quits)",
            "",
            "  Letters in () work as shortcuts - handy when F-keys need the Fn key.",
            "  All changes are written to the disk immediately.",
            "",
            "  Press any key to return.",
        ];
        for (i, t) in T.iter().enumerate() { if i + 1 < self.rows - 1 { self.line(0, 1 + i, cols - 1, 0x07, t); } }
        self.con.read_key();
        self.con.clear();
    }

    // ---------------------------------------------------------------- operations on the selection
    /// Ask for a destination (prefilled with the other panel's directory) and work out the final path.
    fn ask_dest(&mut self, label: &str, src: &str) -> Option<String> {
        let mut input = self.panels[1 - self.act].cwd.clone();
        if !self.prompt(label, &mut input, PATHMAX) { return None; }
        let Some(r) = path::normalize(&self.panels[self.act].cwd, &input, PATHMAX) else { self.msg = String::from("invalid path"); return None };
        Some(if self.is_dir(&r) { join(&r, base_of(src)) } else { r })
    }

    fn is_dir(&mut self, p: &str) -> bool { self.fs.stat(p).map(|s| s.is_dir).unwrap_or(false) }
    fn exists(&mut self, p: &str) -> bool { self.fs.stat(p).is_ok() }

    /// F5 / F6 on the selected entry. `want` is the name to select afterwards.
    fn copy_or_move(&mut self, copy: bool, src: &str, want: &mut String) {
        let Some(dst) = self.ask_dest(if copy { "Copy to: " } else { "Move/rename to: " }, src) else { return };
        let same = eq_ci(src, &dst);                                 // the same entry, only the letter case differs
        if src == dst || (same && copy) { self.msg = String::from("same name - nothing done"); return; }
        if !same && self.exists(&dst) { self.msg = String::from("destination already exists"); return; }
        let src_is_dir = self.is_dir(src);
        let ok = if same { !src_is_dir && ops::case_rename(self.fs, src, &dst) }
            else if is_inside(&dst, src) && src_is_dir { false }     // a directory into itself
            else if copy { ops::copy_tree(self.fs, src, &dst, 0) } else { ops::move_path(self.fs, src, &dst) };
        if !ok { self.msg = String::from("failed (bad destination, or a directory into itself)"); }
        else {
            self.msg = String::from(if copy { "copied" } else { "moved" });
            if !copy { *want = base_of(&dst).to_string(); }
        }
        self.fs.rescan();
    }

    /// F8
    fn delete_entry(&mut self, pi: usize, cur: &Ent) {
        let q = format!("{}{}", if cur.is_dir { "Delete directory " } else { "Delete " }, clip(&cur.name, 39));
        if !self.confirm(&q) { return; }
        let p = self.panels[pi].ent_path(cur);
        let ok = if cur.is_dir { self.fs.remove_dir(&p).is_ok() } else { self.fs.remove_file(&p).is_ok() };
        self.msg = if ok { format!("deleted {}", clip(&cur.name, 39)) }
            else { String::from(if cur.is_dir { "directory is not empty" } else { "cannot delete that file" }) };
        self.fs.rescan();
    }

    /// F2: create an empty file in the active panel's directory and edit it.
    fn new_file(&mut self, pi: usize, want: &mut String) {
        let mut nm = String::new();
        if !self.prompt("New file name: ", &mut nm, PATHMAX) { return; }
        let p = join(&self.panels[pi].cwd, &nm);
        let fd = if self.is_dir(&p) { None } else { self.fs.open(&p, OpenMode::Create).ok() };
        let Some(fd) = fd else { self.msg = String::from("cannot create file (bad name or disk full)"); return };
        let _ = self.fs.close(fd);
        self.fs.rescan();
        *want = nm;
        self.edit_path(&p);
    }

    /// F7
    fn make_dir(&mut self, pi: usize, want: &mut String) {
        let mut nm = String::new();
        if !self.prompt("Make directory: ", &mut nm, PATHMAX) { return; }
        let p = join(&self.panels[pi].cwd, &nm);
        if self.exists(&p) || self.fs.create_dir(&p).is_err() { self.msg = String::from("cannot create directory (exists, bad name or disk full)"); }
        else { *want = nm; }
        self.fs.rescan();
    }

    // ---------------------------------------------------------------- main loop
    fn main_loop(&mut self) {
        let mut want = String::new();
        let mut need_build = true;             // the disk is only read again after something may have changed
        self.msg.clear();
        self.con.reset_color();
        self.con.show_cursor(false);
        self.con.clear();
        loop {
            let nvis = (self.rows - 4) as isize;
            if need_build { for i in 0..2 { self.build(i); } self.quick.valid = false; need_build = false; }
            for i in 0..2 {
                if i == self.act && !want.is_empty() {
                    if let Some(k) = self.panels[i].ents.iter().position(|e| !e.up && eq_ci(&e.name, &want)) { self.panels[i].sel = k as isize; }
                    want.clear();
                }
                let p = &mut self.panels[i];
                if p.sel < p.top { p.top = p.sel; }
                if p.sel >= p.top + nvis { p.top = p.sel - nvis + 1; }
            }
            let pa = self.act;
            self.draw_all();
            self.msg.clear();
            let ce_up = self.panels[pa].cur_ent().map(|e| e.up).unwrap_or(false);
            let cur = self.panels[pa].cur_file().cloned();

            let key = self.con.read_key();
            let mut a = '\0';
            let last = self.panels[pa].n() - 1;
            match key {
                Key::Up => self.panels[pa].sel -= 1,
                Key::Down => self.panels[pa].sel += 1,
                Key::PgUp => self.panels[pa].sel -= nvis,
                Key::PgDn => self.panels[pa].sel += nvis,
                Key::Home => self.panels[pa].sel = 0,
                Key::End => self.panels[pa].sel = last,
                Key::Tab => self.act ^= 1,                                   // switch panel
                Key::Backspace => {
                    if self.panels[pa].cwd != "/" { want = self.go_up(pa); self.panels[pa].sel = 0; self.panels[pa].top = 0; need_build = true; }
                }
                Key::F(1) => a = 'h', Key::F(2) => a = 'n', Key::F(3) => a = 'v', Key::F(4) => a = 'e', Key::F(5) => a = 'c',
                Key::F(6) => a = 'r', Key::F(7) => a = 'm', Key::F(8) => a = 'd', Key::F(9) => a = 'x',
                Key::F(10) | Key::Esc => a = 'q',
                Key::Enter => {
                    if ce_up { want = self.go_up(pa); self.panels[pa].sel = 0; self.panels[pa].top = 0; need_build = true; }
                    else if let Some(c) = cur.as_ref().filter(|c| c.is_dir) {
                        let t = self.panels[pa].ent_path(c);
                        let p = &mut self.panels[pa];
                        p.cwd = t; p.sel = 0; p.top = 0; need_build = true;
                    } else {
                        a = match &cur { Some(c) if [".c", ".efi", ".bat"].iter().any(|e| ends_with_ci(&c.name, e)) => 'x', _ => 'v' };
                    }
                }
                Key::Char(c) if c.is_ascii_alphabetic() => a = c.to_ascii_lowercase(),
                _ => {}
            }
            // the selection never leaves the list (the C program relied on the next rebuild for that)
            { let p = &mut self.panels[pa]; p.sel = p.sel.clamp(0, (p.n() - 1).max(0)); }

            if a == 'q' { break; }
            if a == 'h' { self.help(); continue; }
            if a == 'p' { self.panels[1 - self.act].quick ^= true; continue; }
            if a == 'n' { self.new_file(pa, &mut want); need_build = true; continue; }
            if a == 'm' { self.make_dir(pa, &mut want); need_build = true; continue; }
            let Some(cur) = cur else { continue };
            let path = self.panels[pa].ent_path(&cur);
            match a {
                'v' | 'e' | 'x' => {
                    if cur.is_dir { self.msg = String::from("that is a directory - press Enter to open it"); continue; }
                    if cur.size > FILESZ as u64 && a != 'x' { self.msg = String::from("large file: it can be run (F9) or deleted, not viewed or edited"); continue; }
                    let dir = self.panels[pa].cwd.clone();
                    match a { 'v' => self.view(&path), 'e' => self.edit_path(&path), _ => self.run_file(&path, &dir) }
                    need_build = true;
                }
                'd' => { self.delete_entry(pa, &cur); need_build = true; }
                'c' | 'r' => { self.copy_or_move(a == 'c', &path, &mut want); need_build = true; }
                _ => {}
            }
        }
        self.con.reset_color();
        self.con.show_cursor(true);
        self.con.clear();
    }
}
