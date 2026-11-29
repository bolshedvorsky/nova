//! What the compiler core needs from its surroundings: the console hooks of `apps/cc/cc.h`, as a trait. The `rcc` / `rrun`
//! programs plug in the firmware console (`PlatformHost`); the host tests record output and script the keys.
use alloc::string::String;
use alloc::vec::Vec;
use nova_tui::{Platform, RawKey};

/// Colour used for compile and runtime errors (light red, the C program's `0x0C`).
pub const ERROR_ATTR: i32 = 0x0C;

pub trait Host {
    /// One output byte (what the MiniC program printed; `\n` starts a new line).
    fn putc(&mut self, c: u8);
    /// A text for the user (driver messages, numbers).
    fn puts(&mut self, s: &str) { for b in s.bytes() { self.putc(b); } }
    /// A UEFI text attribute for what is printed next; -1 restores the colour the program started with.
    fn color(&mut self, attr: i32);
    /// Non-blocking: did the user press Ctrl-C or Esc? (Other keys are kept for `getchar`.)
    fn interrupted(&mut self) -> bool;
    /// One input key, blocking; Enter arrives as `\n`.
    fn getchar(&mut self) -> i64;
    /// A line for the kernel log (level 1 error, 3 info), facility "app". Default: nothing.
    fn log(&mut self, _level: i32, _msg: &str) {}
}

/// The firmware console as a `Host`: text out through `Platform::print` (buffered per line), colours through
/// `text_attr`, keys through `poll_raw` / `wait_raw` (the C program's os_interrupted / os_readkey pair).
pub struct PlatformHost<P: Platform> {
    pub platform: P,
    out: Vec<u8>,
    /// keys read ahead by `interrupted`, in order
    ahead: alloc::collections::VecDeque<RawKey>,
    logger: Option<fn(i32, &str)>,
}

impl<P: Platform> PlatformHost<P> {
    pub fn new(platform: P) -> Self { PlatformHost { platform, out: Vec::new(), ahead: Default::default(), logger: None } }
    /// Where `Host::log` goes (the program passes the kernel log service).
    pub fn with_logger(mut self, f: fn(i32, &str)) -> Self { self.logger = Some(f); self }

    /// Send the buffered bytes to the console (each byte is one character, Latin-1 like the C library did).
    pub fn flush(&mut self) {
        if self.out.is_empty() { return; }
        let s: String = self.out.iter().map(|&b| b as char).collect();
        self.out.clear();
        self.platform.print(&s);
    }
}

impl<P: Platform> Host for PlatformHost<P> {
    fn putc(&mut self, c: u8) {
        self.out.push(c);
        if c == b'\n' || self.out.len() >= 256 { self.flush(); }
    }
    fn color(&mut self, attr: i32) {
        self.flush();                                    // text printed so far keeps its old colour
        let a = if attr < 0 { self.platform.base_attr() } else { attr as u8 };
        self.platform.text_attr(a);
    }
    fn interrupted(&mut self) -> bool {
        self.flush();
        let mut hit = false;
        while let Some(k) = self.platform.poll_raw() {
            if k.unicode == 3 || k.scan == nova_tui::keys::scan::ESC { hit = true; } else { self.ahead.push_back(k); }
        }
        hit
    }
    fn getchar(&mut self) -> i64 {
        self.flush();                                    // a prompt must be visible before we wait for the key
        loop {
            let k = match self.ahead.pop_front().or_else(|| self.platform.poll_raw()) {
                Some(k) => k,
                None => { self.platform.wait_raw(); continue; }
            };
            if k.unicode == 0 { continue; }              // function keys: ignored
            return if k.unicode == 13 { 10 } else { k.unicode as i64 };
        }
    }
    fn log(&mut self, level: i32, msg: &str) { if let Some(f) = self.logger { f(level, msg); } }
}
