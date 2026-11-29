//! Key codes shared by the games and the mapping from UEFI ConIn keys.
pub const K_ENTER: i32 = 13;
pub const K_ESC: i32 = 27;
pub const K_BACKSPACE: i32 = 8;
pub const K_TAB: i32 = 9;
pub const K_UP: i32 = 0x101;
pub const K_DOWN: i32 = 0x102;
pub const K_RIGHT: i32 = 0x103;
pub const K_LEFT: i32 = 0x104;
pub const K_F1: i32 = 0x110;
pub const K_F2: i32 = 0x111;
pub const K_F10: i32 = 0x119;

/// UEFI SIMPLE_INPUT scan code + unicode to a game key (letters lower-case, 0 = ignore). Presses only: UEFI has no
/// key-release or modifier events.
pub fn map_scan(scan: u16, uni: u16) -> i32 {
    match scan {
        1 => return K_UP, 2 => return K_DOWN, 3 => return K_RIGHT, 4 => return K_LEFT, 0x17 => return K_ESC, 8 => return K_BACKSPACE,
        _ => {}
    }
    if (0x0B..=0x14).contains(&scan) { return K_F1 + (scan as i32 - 0x0B); }
    match uni {
        13 => K_ENTER, 27 => K_ESC, 9 => K_TAB, 8 => K_BACKSPACE,
        0x41..=0x5A => uni as i32 + 32,
        32..=126 => uni as i32,
        _ => 0,
    }
}
