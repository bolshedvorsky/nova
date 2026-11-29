//! The full-screen file viewer (F3) and the line splitting shared with the quick-view panel.
use crate::{clip, vis_byte, Nc, A_BAR, A_HEAD, A_TEXT, FILESZ};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::path::base_of;
use nova_fs::{Fs, Spawn};
use nova_tui::{Key, Platform};

/// The lines of a file: split at '\n', a trailing '\r' removed, no empty last line after a final newline.
pub fn lines(data: &[u8]) -> Vec<&[u8]> {
    let mut v: Vec<&[u8]> = data.split(|&b| b == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l)).collect();
    if data.last().map_or(true, |&b| b == b'\n') { v.pop(); }
    v
}

impl<'a, P: Platform, F: Fs, S: Spawn> Nc<'a, P, F, S> {
    /// F3: the whole file (up to FILESZ bytes), scrolling with the cursor keys.
    pub(crate) fn view(&mut self, path: &str) {
        let Ok(data) = nova_fs::read_file(self.fs, path, FILESZ) else { self.msg = String::from("cannot read that file"); return };
        let ls = lines(&data);
        let (cols, rows) = (self.cols, self.rows);
        let nrows = rows - 2;
        let nl = ls.len();
        let maxtop = nl.saturating_sub(nrows) as isize;
        let mut top: isize = 0;
        self.con.reset_color();
        self.con.clear();
        loop {
            let head = format!("  View: {}   line {}/{}", clip(base_of(path), 29), top + 1, nl);
            self.line(0, 0, cols, A_HEAD, &head);
            for r in 0..nrows {
                let text: String = ls.get(top as usize + r).map(|l| l.iter().map(|&b| vis_byte(b)).collect()).unwrap_or_default();
                self.line(0, 1 + r, cols, A_TEXT, &text);
            }
            self.line(0, rows - 1, cols - 1, A_BAR, " Up/Down/PgUp/PgDn/Home/End scroll    Esc, F3 or F10 closes");
            match self.con.read_key() {
                Key::Esc | Key::F(3) | Key::F(10) | Key::Char('q') => break,
                Key::Up => top -= 1,
                Key::Down => top += 1,
                Key::PgUp => top -= nrows as isize - 1,
                Key::PgDn => top += nrows as isize - 1,
                Key::Home => top = 0,
                Key::End => top = maxtop,
                _ => {}
            }
            top = top.clamp(0, maxtop);
        }
        self.con.reset_color();
        self.con.clear();
    }
}
