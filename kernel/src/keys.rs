//! Keys and the type-ahead queue. A key is what the firmware reports: a scan code (0 for plain characters) and a UCS-2
//! character (0 for function keys). The queue holds keys that `interrupted()` had to read while looking for Ctrl-C/Esc,
//! so typed-ahead input is never lost (63 keys, FIFO, like the C kernel).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Key { pub scan: u16, pub ch: u16 }

pub const SCAN_UP: u16 = 1;
pub const SCAN_DOWN: u16 = 2;
pub const SCAN_ESC: u16 = 0x17;
pub const CTRL_C: u16 = 3;

impl Key {
    pub const fn ch(c: char) -> Key { Key { scan: 0, ch: c as u16 } }
    pub const fn scan(s: u16) -> Key { Key { scan: s, ch: 0 } }
    /// Ctrl-C or Esc: what `interrupted` looks for.
    pub fn is_interrupt(self) -> bool { self.ch == CTRL_C || self.scan == SCAN_ESC }
}

const N: usize = 64;

pub struct KeyQueue { keys: [Key; N], head: usize, tail: usize }

impl KeyQueue {
    pub const fn new() -> KeyQueue { KeyQueue { keys: [Key { scan: 0, ch: 0 }; N], head: 0, tail: 0 } }
    /// Queue a key; false (key dropped) when full.
    pub fn push(&mut self, k: Key) -> bool {
        if (self.tail + 1) % N == self.head { return false; }
        self.keys[self.tail] = k; self.tail = (self.tail + 1) % N; true
    }
    pub fn pop(&mut self) -> Option<Key> {
        if self.head == self.tail { return None; }
        let k = self.keys[self.head]; self.head = (self.head + 1) % N; Some(k)
    }
    pub fn len(&self) -> usize { (self.tail + N - self.head) % N }
    pub fn is_empty(&self) -> bool { self.head == self.tail }
}
impl Default for KeyQueue { fn default() -> Self { KeyQueue::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fifo_and_capacity() {
        let mut q = KeyQueue::new();
        assert!(q.pop().is_none() && q.is_empty());
        for i in 0..63 { assert!(q.push(Key::ch((b'a' + (i % 26) as u8) as char))); }
        assert!(!q.push(Key::ch('x')));                       // full: dropped, nothing overwritten
        assert_eq!(q.len(), 63);
        assert_eq!(q.pop(), Some(Key::ch('a')));
        assert!(q.push(Key::scan(SCAN_UP)));                  // wraps around
        for _ in 0..62 { q.pop(); }
        assert_eq!(q.pop(), Some(Key::scan(SCAN_UP)));
        assert!(q.pop().is_none());
    }
    #[test]
    fn interrupt_keys() {
        assert!(Key { scan: 0, ch: 3 }.is_interrupt() && Key::scan(SCAN_ESC).is_interrupt() && !Key::ch('c').is_interrupt());
    }
}
