//! Keys: what ConIn's ReadKeyStroke delivers (scan code + unicode) and the enum programs use.

/// A key as the firmware reports it: the C programs' `os_readkey` pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RawKey { pub scan: u16, pub unicode: u16 }

/// UEFI scan codes (EFI_INPUT_KEY.ScanCode), the same numbers libs/tui's TK_* use.
pub mod scan {
    pub const UP: u16 = 1; pub const DOWN: u16 = 2; pub const RIGHT: u16 = 3; pub const LEFT: u16 = 4;
    pub const HOME: u16 = 5; pub const END: u16 = 6; pub const INSERT: u16 = 7; pub const DELETE: u16 = 8;
    pub const PGUP: u16 = 9; pub const PGDN: u16 = 10; pub const F1: u16 = 11; pub const F10: u16 = 20;
    pub const F11: u16 = 21; pub const F12: u16 = 22; pub const ESC: u16 = 0x17;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// a printable character (space and above)
    Char(char),
    Enter, Tab, Backspace, Esc,
    Up, Down, Left, Right, Home, End, PgUp, PgDn, Insert, Delete,
    /// F1..F12
    F(u8),
    /// Ctrl plus a letter, lower case ('c' = Ctrl-C); also Ctrl-\ (28) and Ctrl-_ (31)
    Ctrl(char),
    /// anything else (the raw scan code)
    Other(u16),
}

impl Key {
    pub fn from_raw(r: RawKey) -> Key {
        if r.scan != 0 {
            return match r.scan {
                scan::UP => Key::Up, scan::DOWN => Key::Down, scan::RIGHT => Key::Right, scan::LEFT => Key::Left,
                scan::HOME => Key::Home, scan::END => Key::End, scan::INSERT => Key::Insert, scan::DELETE => Key::Delete,
                scan::PGUP => Key::PgUp, scan::PGDN => Key::PgDn, scan::ESC => Key::Esc,
                s @ scan::F1..=scan::F10 => Key::F((s - scan::F1 + 1) as u8),
                s @ (scan::F11 | scan::F12) => Key::F((s - scan::F11 + 11) as u8),
                s => Key::Other(s),
            };
        }
        match r.unicode {
            13 => Key::Enter, 9 => Key::Tab, 8 | 127 => Key::Backspace, 27 => Key::Esc,
            u @ 1..=26 => Key::Ctrl((b'a' + (u as u8 - 1)) as char),
            28 => Key::Ctrl('\\'), 31 => Key::Ctrl('_'),
            u if u >= 32 => char::from_u32(u as u32).map(Key::Char).unwrap_or(Key::Other(0)),
            _ => Key::Other(0),
        }
    }

    /// The inverse of `from_raw` (used by test harnesses that script keys).
    pub fn to_raw(self) -> RawKey {
        let s = |scan| RawKey { scan, unicode: 0 };
        let u = |unicode| RawKey { scan: 0, unicode };
        match self {
            Key::Char(c) => u(c as u32 as u16), Key::Enter => u(13), Key::Tab => u(9), Key::Backspace => u(8),
            Key::Esc => s(scan::ESC), Key::Up => s(scan::UP), Key::Down => s(scan::DOWN), Key::Left => s(scan::LEFT),
            Key::Right => s(scan::RIGHT), Key::Home => s(scan::HOME), Key::End => s(scan::END), Key::Insert => s(scan::INSERT),
            Key::Delete => s(scan::DELETE), Key::PgUp => s(scan::PGUP), Key::PgDn => s(scan::PGDN),
            Key::F(n) if n <= 10 => s(scan::F1 + n as u16 - 1), Key::F(n) => s(scan::F11 + n as u16 - 11),
            Key::Ctrl('\\') => u(28), Key::Ctrl('_') => u(31),
            Key::Ctrl(c) => u((c as u8).wrapping_sub(b'a').wrapping_add(1) as u16), Key::Other(c) => s(c),
        }
    }
}
