//! Line editor with history for the shell prompt: printable ASCII, Backspace, Enter, Up/Down recall (history of 16,
//! consecutive duplicates collapsed) — the behaviour of the C kernel's `readline`. Pure: output goes to an `Io`.
use crate::io::Io;
use crate::keys::{Key, SCAN_DOWN, SCAN_UP};
use alloc::string::String;
use alloc::vec::Vec;

pub const HIST_N: usize = 16;
pub const LINE_MAX: usize = 255;

#[derive(Default)]
pub struct History { items: Vec<String> }

impl History {
    pub const fn new() -> History { History { items: Vec::new() } }
    /// Remember a line (empty lines and a repeat of the previous line are ignored; the oldest falls off after 16).
    pub fn push(&mut self, line: &str) {
        if line.is_empty() || self.items.last().is_some_and(|l| l == line) { return; }
        if self.items.len() == HIST_N { self.items.remove(0); }
        self.items.push(String::from(line));
    }
    pub fn len(&self) -> usize { self.items.len() }
    pub fn is_empty(&self) -> bool { self.items.is_empty() }
    pub fn get(&self, i: usize) -> Option<&str> { self.items.get(i).map(|s| s.as_str()) }
}

/// Erase `n` characters on screen.
fn erase(io: &mut dyn Io, n: usize) { for _ in 0..n { io.write_str("\u{8} \u{8}"); } }

/// Read one line: echoes, edits and (when `hist` is given) recalls history. Returns on Enter; the caller decides
/// whether to remember the line.
pub fn read_line(io: &mut dyn Io, hist: Option<&History>, max: usize) -> String {
    let mut buf = String::new();
    let mut hpos = hist.map_or(0, |h| h.len());          // == len means "the line being typed"
    loop {
        let Key { scan, ch } = io.read_key();
        if ch == b'\r' as u16 || ch == b'\n' as u16 { io.write_str("\n"); return buf; }
        if ch == 8 { if buf.pop().is_some() { io.write_str("\u{8} \u{8}"); } continue; }
        if let (Some(h), true) = (hist, scan == SCAN_UP || scan == SCAN_DOWN) {
            let np = if scan == SCAN_UP { hpos.checked_sub(1) } else { Some(hpos + 1) };
            let Some(np) = np.filter(|&n| n <= h.len()) else { continue };
            erase(io, buf.len());
            buf.clear(); hpos = np;
            if let Some(line) = h.get(np) { buf.push_str(&line[..line.len().min(max - 1)]); io.write_str(&buf); }
            continue;
        }
        if (32..127).contains(&ch) && buf.len() < max - 1 {
            let c = ch as u8 as char;
            buf.push(c);
            let mut tmp = [0u8; 4];
            io.write_str(c.encode_utf8(&mut tmp));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::testing::TestIo;

    fn keys(io: &mut TestIo, ks: &[Key]) { for k in ks { io.keys.push_back(*k); } }

    #[test]
    fn typing_backspace_enter() {
        let mut io = TestIo::typed("helo");
        keys(&mut io, &[Key::ch('\u{8}'), Key::ch('l'), Key::ch('o'), Key::ch('\r')]);
        assert_eq!(read_line(&mut io, None, 256), "hello");
        assert_eq!(io.out, "helo\u{8} \u{8}lo\n");
    }
    #[test]
    fn backspace_on_empty_and_limits() {
        let mut io = TestIo::new();
        keys(&mut io, &[Key::ch('\u{8}'), Key::ch('a'), Key::ch('b'), Key::ch('c'), Key::scan(0x30), Key::ch('\u{1}'), Key::ch('\r')]);
        assert_eq!(read_line(&mut io, None, 3), "ab");        // max 3 = two characters + terminator, like the C buffer
    }
    #[test]
    fn history_recall() {
        let mut h = History::new();
        for l in ["one", "two", "two", "", "three"] { h.push(l); }
        assert_eq!(h.len(), 3);
        let mut io = TestIo::new();
        keys(&mut io, &[Key::scan(SCAN_UP), Key::scan(SCAN_UP), Key::scan(SCAN_DOWN), Key::scan(SCAN_DOWN), Key::scan(SCAN_DOWN), Key::ch('x'), Key::ch('\r')]);
        assert_eq!(read_line(&mut io, Some(&h), 256), "x");
        let mut io = TestIo::new();
        keys(&mut io, &[Key::scan(SCAN_UP), Key::scan(SCAN_UP), Key::scan(SCAN_UP), Key::scan(SCAN_UP), Key::ch('!'), Key::ch('\r')]);
        assert_eq!(read_line(&mut io, Some(&h), 256), "one!");  // stops at the oldest entry
        let mut io = TestIo::new();
        keys(&mut io, &[Key::scan(SCAN_UP), Key::ch('\r')]);
        assert_eq!(read_line(&mut io, Some(&h), 256), "three");
        let mut io = TestIo::new();
        keys(&mut io, &[Key::scan(SCAN_UP), Key::ch('\r')]);
        assert_eq!(read_line(&mut io, None, 256), "");         // history off: arrows do nothing
    }
    #[test]
    fn history_is_capped() {
        let mut h = History::new();
        for i in 0..20 { h.push(&alloc::format!("c{i}")); }
        assert_eq!((h.len(), h.get(0), h.get(15)), (16, Some("c4"), Some("c19")));
    }
    #[test]
    fn recall_erases_what_was_typed() {
        let mut h = History::new(); h.push("dir");
        let mut io = TestIo::typed("ab");
        keys(&mut io, &[Key::scan(SCAN_UP), Key::ch('\r')]);
        assert_eq!(read_line(&mut io, Some(&h), 256), "dir");
        assert_eq!(io.out, "ab\u{8} \u{8}\u{8} \u{8}dir\n");
    }
}
