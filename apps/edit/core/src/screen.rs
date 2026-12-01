//! Drawing: header, text area with optional line numbers, key bars, prompts and the help screens.
use crate::files::visible;
use crate::Editor;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::Fs;
use nova_tui::{Console, Platform};

pub const C_TEXT: u8 = 0x1F; // edit style: white on blue
pub const C_NUM: u8 = 0x13;
pub const C_HEAD: u8 = 0x30;
pub const C_BAR: u8 = 0x30;
pub const C_KEY: u8 = 0x07;
pub const C_ASK: u8 = 0x70;
pub const C_INV: u8 = 0x70; // nano's inverse video
pub const C_PLAIN: u8 = 0x0F;
const C_MSG: u8 = 0x3E;

/// Draw exactly `w` cells at (x,y): the first `n` bytes of `s` shown through `visible`, padded with spaces.
pub fn put<P: Platform>(con: &mut Console<P>, x: usize, y: usize, w: usize, attr: u8, s: &[u8], n: usize) {
    let text: String = (0..w).map(|i| if i < n && i < s.len() { visible(s[i]) } else { ' ' }).collect();
    con.put(x, y, attr, &text);
}

/// `l` at the left, `c` centred (never closer than one cell to `l`), `r` at the right, on a line of `w` cells.
fn fill3(w: usize, l: &str, c: &str, r: &str) -> String {
    let mut out: Vec<char> = alloc::vec![' '; w];
    let (lc, cc, rc): (Vec<char>, Vec<char>, Vec<char>) = (l.chars().collect(), c.chars().collect(), r.chars().collect());
    for (i, ch) in lc.iter().enumerate().take(w) { out[i] = *ch; }
    let cx = (w.saturating_sub(cc.len()) / 2).max(lc.len() + 1);
    for (i, ch) in cc.iter().enumerate() { if cx + i < w { out[cx + i] = *ch; } }
    for (i, ch) in rc.iter().enumerate() { if w >= rc.len() { out[w - rc.len() + i] = *ch; } }
    out.into_iter().collect()
}

const NK1: [(&str, &str); 6] = [("^G", "Help"), ("^O", "Write Out"), ("^W", "Where Is"), ("^K", "Cut"), ("^C", "Cur Pos"), ("^Z", "Undo")];
const NK2: [(&str, &str); 6] = [("^X", "Exit"), ("^R", "Read File"), ("^\\", "Replace"), ("^U", "Paste"), ("^_", "Go To Line"), ("^V", "Next Page")];
const EDIT_BAR: [&str; 10] = ["Help", "Save", "FindNxt", "Find", "Goto", "CutLine", "Paste", "Numbers", "Undo", "Quit"];

pub const FILE_MENU: [&str; 5] = [" New", " Open...", " Save", " Save As...", " Exit"];

/// The File menu drawn over the top left of the text, `sel` highlighted.
pub fn draw_menu<P: Platform, F: Fs>(ed: &mut Editor<'_, P, F>, items: &[&str], sel: usize) {
    let w = 16.min(ed.cols);
    put(ed.con, 0, 1, w, C_HEAD, b" File", 5);
    for (i, it) in items.iter().enumerate() {
        put(ed.con, 0, 2 + i, w, if i == sel { C_HEAD } else { C_ASK }, it.as_bytes(), it.len());
    }
    put(ed.con, 0, 2 + items.len(), w, C_ASK, b" Up/Down Enter Esc", 18);
}

/// Draw the whole editor: scrolls `top` so the cursor line is visible, then header, text, bars, and place the cursor.
pub fn draw<P: Platform, F: Fs>(ed: &mut Editor<'_, P, F>) {
    let (cols, nano) = (ed.cols, ed.nano);
    let b = &ed.doc.b;
    let total = 1 + b.iter().filter(|&&c| c == b'\n').count();
    let ln = b[..ed.cur].iter().filter(|&&c| c == b'\n').count();
    let ls = b[..ed.cur].iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
    let col = ed.cur - ls;
    let nrows = ed.text_rows();
    if ln < ed.top { ed.top = ln; }
    if ln >= ed.top + nrows { ed.top = ln + 1 - nrows; }
    let gut = if !nano && ed.nums { total.to_string_len() + 1 } else { 0 };
    let tw = cols.saturating_sub(gut);
    let hs = if col + 1 >= tw { col + 2 - tw } else { 0 };
    let tattr = if nano { C_PLAIN } else { C_TEXT };
    let modified = ed.doc.modified();

    // header
    if nano {
        let c = if (ed.doc.is_empty() && ed.disklen == 0 && !modified) || ed.fname.is_empty() { "New Buffer" } else { ed.fname.as_str() };
        let h = fill3(cols, "  Nova nano 1.0", c, if modified { "Modified  " } else { "" });
        put(ed.con, 0, 0, cols, C_INV, h.as_bytes(), cols);
    } else {
        let mut h = format!(" {}", if ed.fname.is_empty() { String::from("(untitled)") } else { crate::files::clip(&ed.fname, 60) });
        if modified { h.push_str(" [modified]"); }
        h.push_str(&format!("   Ln {}/{}  Col {}", ln + 1, total, col + 1));
        put(ed.con, 0, 0, cols, C_HEAD, h.as_bytes(), h.len());
        if !ed.msg.is_empty() {
            let ml = ed.msg.len();
            put(ed.con, cols.saturating_sub(ml + 2), 0, ml + 2, C_MSG, ed.msg.as_bytes(), ml);
        }
    }

    // text: skip `top` lines, then one screen row per line
    let b = &ed.doc.b;
    let mut p = 0usize;
    let mut skip = ed.top;
    while skip > 0 && p < b.len() { let c = b[p]; p += 1; if c == b'\n' { skip -= 1; } }
    let mut lines: Vec<(usize, usize)> = Vec::new();                // (start, length) of what is shown
    for _ in 0..nrows {
        if p <= b.len() {
            let n = b[p..].iter().position(|&c| c == b'\n').unwrap_or(b.len() - p);
            lines.push((p, n));
            p += n;
            if p < b.len() { p += 1; } else { p = b.len() + 1; }
        } else { lines.push((usize::MAX, 0)); }
    }
    let top = ed.top;
    for (rr, &(start, n)) in lines.iter().enumerate() {
        let y = 1 + rr;
        if start == usize::MAX {
            if gut > 0 { put(ed.con, 0, y, gut, C_NUM, b"", 0); }
            put(ed.con, gut, y, tw, tattr, b"", 0);
            continue;
        }
        if gut > 0 {
            let g = format!("{:>w$} ", top + rr + 1, w = gut - 1);
            put(ed.con, 0, y, gut, C_NUM, g.as_bytes(), g.len());
        }
        let vis = &ed.doc.b[start..start + n];
        let dn = n.saturating_sub(hs);
        put(ed.con, gut, y, tw, tattr, &vis[n.min(hs)..], dn);
    }

    if nano { nano_bars(ed); } else { edit_bar(ed); }
    ed.con.goto(gut + col - hs, 1 + ln - ed.top);
    ed.con.show_cursor(true);
}

/// Status message row and the two-line key bar of nano.
fn nano_bars<P: Platform, F: Fs>(ed: &mut Editor<'_, P, F>) {
    let (cols, rows) = (ed.cols, ed.rows);
    let sr = rows - 3;
    put(ed.con, 0, sr, cols, 0x07, b"", 0);
    if !ed.msg.is_empty() {
        let t = format!("[ {} ]", crate::files::clip(&ed.msg, 100));
        put(ed.con, cols.saturating_sub(t.len()) / 2, sr, t.len(), C_INV, t.as_bytes(), t.len());
    }
    let cw = cols / 6;
    for (row, items) in [NK1, NK2].iter().enumerate() {
        for (i, (key, label)) in items.iter().enumerate() {
            let x = i * cw;
            let kl = key.len();
            let w = if i == 5 { cols - x } else { cw };
            let y = rows - 2 + row;
            put(ed.con, x, y, kl, C_INV, key.as_bytes(), kl);
            put(ed.con, x + kl, y, w.saturating_sub(kl), 0x07, b" ", 0);
            put(ed.con, x + kl + 1, y, w.saturating_sub(kl + 1), 0x07, label.as_bytes(), label.len());
        }
    }
}

/// The ten-cell function key bar of the blue editor on the last row.
fn edit_bar<P: Platform, F: Fs>(ed: &mut Editor<'_, P, F>) {
    let (cols, rows) = (ed.cols, ed.rows);
    let sw = cols / 10;
    for (i, label) in EDIT_BAR.iter().enumerate() {
        let x = i * sw;
        let w = if i == 9 { cols - x } else { sw };
        let d = format!("{}", i + 1);
        put(ed.con, x, rows - 1, d.len(), C_KEY, d.as_bytes(), d.len());
        put(ed.con, x + d.len(), rows - 1, w.saturating_sub(d.len()), C_BAR, label.as_bytes(), label.len());
    }
}

trait DigitsLen { fn to_string_len(self) -> usize; }
impl DigitsLen for usize { fn to_string_len(self) -> usize { format!("{}", self).len() } }

const HELP_NANO: [&str; 12] = [
    " Nova nano - main shortcuts", "",
    "  ^G  this help               ^X  exit (asks to save)        ^O  write out (save, or save as)",
    "  ^R  read (insert) a file    ^W  where is (search)          ^\\  replace (y/n/a per match)",
    "  ^K  cut line (repeat to collect several lines)             ^U  paste the cut lines",
    "  ^C  show cursor position    ^_  go to line (Ctrl-/ on some keyboards)",
    "  ^Z  undo                    F12 redo                       ^A / ^E  start / end of line",
    "  ^Y / ^V  page up / down     ^D  delete char                ^B ^F ^P ^N  move like the arrows   F4  file menu",
    "  Enter keeps indentation; Tab inserts 4 spaces. F1 = help, F2 = exit, F3 = write out, F5 = read file,",
    "  F6 = where is, F7 / F8 = page up / down, F9 = cut, F10 = paste, F11 = cursor position.", "",
    "  Press any key to return." ];
const HELP_EDIT: [&str; 12] = [
    " Nova editor - keys", "",
    "  Ctrl-S / F2   save                Ctrl-Q / F10 / Esc   quit (asks if modified)",
    "  Ctrl-F / F4   find                Ctrl-N / F3          find next (wraps around)",
    "  Ctrl-G / F5   go to line          Ctrl-L / F8          toggle line numbers",
    "  Ctrl-K / F6   cut line            Ctrl-U / F7          paste the cut line(s)",
    "  Ctrl-Z / F9   undo                F12                  redo",
    "  Ctrl-A / Ctrl-E   start / end of line     Ctrl-O   File menu: New, Open, Save, Save As, Exit",
    "  arrows, Home, End, PgUp, PgDn, Delete, Backspace",
    "  Enter keeps the indentation of the line; Tab inserts 4 spaces.", "",
    "  Press any key to return." ];

/// The key list; any key returns.
pub fn help<P: Platform, F: Fs>(ed: &mut Editor<'_, P, F>) {
    ed.con.reset_color();
    ed.con.clear();
    let (text, head) = if ed.nano { (&HELP_NANO, C_INV) } else { (&HELP_EDIT, C_HEAD) };
    for (i, line) in text.iter().enumerate().take(ed.rows - 1) {
        put(ed.con, 0, i, ed.cols, if i == 0 { head } else { 0x07 }, line.as_bytes(), line.len());
    }
    ed.con.read_key();
    ed.con.clear();
}
