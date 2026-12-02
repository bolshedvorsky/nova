//! The console as commands see it: the `Io` trait. Everything a command prints or reads goes through it, so commands
//! are host-testable (`testing::TestIo`) and output is captured transparently by pipes/`run_command` (the real
//! implementation, `console::Console`, appends to the capture buffer while one is active).
//!
//! Text is UTF-8; `'\n'` is translated to CR LF by the console. Colours are UEFI attributes (low nibble foreground,
//! bits 4..6 background); `reset_color` returns to the user's base colour.
use crate::keys::Key;
use core::fmt;

pub trait Io {
    fn write_str(&mut self, s: &str);
    fn set_color(&mut self, attr: u8);
    fn reset_color(&mut self);
    /// Non-blocking key read (type-ahead queue first, then the firmware).
    fn key_poll(&mut self) -> Option<Key>;
    /// Blocking key read.
    fn read_key(&mut self) -> Key;
    fn sleep_ms(&mut self, ms: u32);
    /// Is the output being captured (pipe, `>`, `run_command` with a buffer)? Commands print everything then.
    fn capturing(&self) -> bool;
    /// (columns, rows) of the text screen (`more` pages by it).
    fn size(&self) -> (usize, usize) { (80, 25) }
    /// Non-blocking: is Ctrl-C or Esc waiting? (batch files stop with `^C`).
    fn interrupted(&mut self) -> bool { false }
    /// Clear the screen (`cls`).
    fn clear(&mut self) { self.write_str("\u{c}"); }
    /// Change the base colour (`color`): what `reset_color` returns to. The screen is cleared like the C kernel does.
    fn set_base_color(&mut self, _attr: u8) {}

    /// `io.print(format_args!(..))`; the `out!` macro is the usual spelling.
    fn print(&mut self, args: fmt::Arguments) {
        struct W<'a, T: ?Sized>(&'a mut T);
        impl<T: Io + ?Sized> fmt::Write for W<'_, T> {
            fn write_str(&mut self, s: &str) -> fmt::Result { self.0.write_str(s); Ok(()) }
        }
        let _ = fmt::write(&mut W(self), args);
    }
}

/// `out!(io, "x = {}\n", x)`.
#[macro_export]
macro_rules! out { ($io:expr, $($arg:tt)*) => { $crate::io::Io::print(&mut *$io, format_args!($($arg)*)) }; }

/// A fake console for host tests (also used by the integration tests in `tests/`; a few hundred bytes in the kernel).
pub mod testing {
    use super::*;
    use alloc::collections::VecDeque;
    use alloc::format;
    use alloc::string::String;

    /// A fake console: collects output (colours as `<0E>` ... `</>`), serves scripted keys, counts sleeps.
    #[derive(Default)]
    pub struct TestIo { pub out: String, pub keys: VecDeque<Key>, pub polls_before_key: i32, pub sleeps: u32, pub capture: bool,
                        /// Ctrl-C "arrives" once this many `interrupted` calls have said no.
                        pub interrupt_after: Option<u32> }
    impl TestIo {
        pub fn new() -> TestIo { TestIo::default() }
        pub fn typed(text: &str) -> TestIo {
            let mut t = TestIo::new();
            for c in text.chars() { t.keys.push_back(if c == '\n' { Key::ch('\r') } else { Key::ch(c) }); }
            t
        }
    }
    impl Io for TestIo {
        fn write_str(&mut self, s: &str) { self.out.push_str(s); }
        fn set_color(&mut self, a: u8) { self.out.push_str(&format!("<{:02X}>", a)); }
        fn reset_color(&mut self) { self.out.push_str("</>"); }
        fn key_poll(&mut self) -> Option<Key> {
            if self.polls_before_key > 0 { self.polls_before_key -= 1; return None; }
            self.keys.pop_front().or(Some(Key::ch('q')))
        }
        fn read_key(&mut self) -> Key { self.keys.pop_front().expect("test ran out of keys") }
        fn sleep_ms(&mut self, _ms: u32) { self.sleeps += 1; }
        fn capturing(&self) -> bool { self.capture }
        fn interrupted(&mut self) -> bool {
            match &mut self.interrupt_after { Some(0) => true, Some(n) => { *n -= 1; false } None => false }
        }
        fn set_base_color(&mut self, a: u8) { self.out.push_str(&format!("<base {:02X}>", a)); }
    }
}
