//! `TextField`: the one single-line text editor every program uses for a typed name, a search string or a command line
//! (the GUI prompts, the Terminal's input line, the text editors' prompt row). It owns the text and the cursor and turns
//! [`Key`]s into edits, so an application only decides what Enter and Esc mean.
use crate::keys::Key;
use alloc::string::String;

/// What a key did to the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldEvent {
    /// editing continues (the text or cursor may have changed, or the key was ignored)
    Pending,
    /// Enter: the caller reads `text()`
    Accept,
    /// Esc or Ctrl-C
    Cancel,
}

#[derive(Clone, Debug)]
pub struct TextField {
    text: String,
    /// cursor as a byte index (the field only holds ASCII-sized characters the filter lets through)
    cur: usize,
    max: usize,
    allow: fn(char) -> bool,
}

/// Printable ASCII.
pub fn printable(c: char) -> bool { (' '..='~').contains(&c) }

impl TextField {
    /// An empty field holding at most `max` characters.
    pub fn new(max: usize) -> TextField { TextField { text: String::new(), cur: 0, max, allow: printable } }
    pub fn with_text(max: usize, text: &str) -> TextField { let mut f = TextField::new(max); f.set_text(text); f }
    /// Only characters for which `f` is true can be typed (names that may not contain '/', ...).
    pub fn allow(mut self, f: fn(char) -> bool) -> TextField { self.allow = f; self }

    pub fn text(&self) -> &str { &self.text }
    pub fn cursor(&self) -> usize { self.cur }
    pub fn len(&self) -> usize { self.text.len() }
    pub fn is_empty(&self) -> bool { self.text.is_empty() }
    pub fn clear(&mut self) { self.text.clear(); self.cur = 0; }
    /// Replace the text (cut to the limit and the filter); the cursor goes to the end.
    pub fn set_text(&mut self, s: &str) {
        self.text.clear();
        for c in s.chars() { if (self.allow)(c) && self.text.len() < self.max { self.text.push(c); } }
        self.cur = self.text.len();
    }
    /// Insert at the cursor: line breaks and tabs become spaces, characters the filter refuses are dropped.
    pub fn insert_str(&mut self, s: &str) {
        for c in s.chars() {
            let c = if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c };
            if (self.allow)(c) && self.text.len() < self.max { self.text.insert(self.cur, c); self.cur += 1; }
        }
    }
    /// Apply one key.
    pub fn key(&mut self, k: &Key) -> FieldEvent {
        match *k {
            Key::Enter => return FieldEvent::Accept,
            Key::Esc | Key::Ctrl('c') => return FieldEvent::Cancel,
            Key::Char(c) => self.insert_str(c.encode_utf8(&mut [0; 4])),
            Key::Backspace => if self.cur > 0 { self.cur -= 1; self.text.remove(self.cur); },
            Key::Delete => if self.cur < self.text.len() { self.text.remove(self.cur); },
            Key::Left => self.cur = self.cur.saturating_sub(1),
            Key::Right => self.cur = (self.cur + 1).min(self.text.len()),
            Key::Home | Key::Ctrl('a') => self.cur = 0,
            Key::End | Key::Ctrl('e') => self.cur = self.text.len(),
            _ => {}
        }
        FieldEvent::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing_editing_limits_and_filter() {
        let mut f = TextField::new(5);
        for c in "abcdefg".chars() { f.key(&Key::Char(c)); }
        assert_eq!(f.text(), "abcde", "limit");
        f.key(&Key::Left); f.key(&Key::Left); f.key(&Key::Backspace);
        assert_eq!((f.text(), f.cursor()), ("abde", 2));
        f.key(&Key::Char('X'));
        assert_eq!(f.text(), "abXde");
        f.key(&Key::Home); f.key(&Key::Delete);
        assert_eq!(f.text(), "bXde");
        f.key(&Key::End);
        assert_eq!(f.cursor(), 4);
        assert_eq!(f.key(&Key::Enter), FieldEvent::Accept);
        assert_eq!(f.key(&Key::Esc), FieldEvent::Cancel);
        let mut n = TextField::new(20).allow(|c| c != '/');
        n.insert_str("a/b\nc");
        assert_eq!(n.text(), "ab c", "refused characters are dropped, a newline becomes a space");
    }
}
