//! The lines `rprobe` and `rgopmodes` print, as pure functions (the C programs used printf; the formats are kept byte for byte).
#![no_std]
extern crate alloc;
use alloc::format;
use alloc::string::String;

/// `  usb 046d:c52b  interface class 3 sub 1 proto 1  (HID boot keyboard)`
pub fn usb_line(vid: u16, pid: u16, class: u8, sub: u8, proto: u8) -> String {
    let note = if class == 3 { match proto { 1 => "  (HID boot keyboard)", 2 => "  (HID boot mouse)", _ => "  (HID, no boot protocol)" } } else { "" };
    format!("  usb {:04x}:{:04x}  interface class {} sub {} proto {}{}", vid, pid, class, sub, proto, note)
}

/// `  report #3 len 4: 00 01 ff 00`
pub fn report_line(n: usize, bytes: &[u8]) -> String {
    let mut s = format!("  report #{} len {}:", n, bytes.len());
    for b in bytes { s.push_str(&format!(" {:02x}", b)); }
    s
}

/// Is the report number worth printing (the first 12, then every 100th)?
pub fn report_shown(n: usize) -> bool { n <= 12 || n % 100 == 0 }

/// `tablet: endpoint 0x81 maxpkt 8 interval 10; reading reports for 8 s (move the mouse)`
pub fn tablet_header(addr: u8, maxpkt: u16, interval: u8) -> String {
    format!("tablet: endpoint 0x{:02x} maxpkt {} interval {}; reading reports for 8 s (move the mouse)", addr, maxpkt, interval)
}

/// Header of `rgopmodes`: `3 graphics modes, current 0 (1920x1200, framebuffer 9000 KB)`
pub fn gop_header(max: u32, cur: u32, h: u32, v: u32, fb_kb: u64) -> String {
    format!("{} graphics modes, current {} ({}x{}, framebuffer {} KB)", max, cur, h, v, fb_kb)
}

/// `   1: 1280 x 800   format 1   <-- current`
pub fn gop_mode_line(i: u32, h: u32, v: u32, format: u32, current: bool) -> String {
    format!("  {:2}: {:4} x {:<4}  format {}{}", i, h, v, format, if current { "   <-- current" } else { "" })
}

/// `SetMode(2) -> status 0x0; now 1280x800`
pub fn set_mode_line(n: u32, status: u64, h: u32, v: u32) -> String { format!("SetMode({}) -> status 0x{:x}; now {}x{}", n, status, h, v) }

/// Decimal parse like `atoi` (stops at the first non-digit, optional sign, 0 for text).
pub fn atoi(s: &str) -> i64 {
    let b = s.trim_start().as_bytes();
    let (neg, mut i) = match b.first() { Some(b'-') => (true, 1), Some(b'+') => (false, 1), _ => (false, 0) };
    let mut n: i64 = 0;
    while i < b.len() && b[i].is_ascii_digit() { n = n.wrapping_mul(10).wrapping_add((b[i] - b'0') as i64); i += 1; }
    if neg { -n } else { n }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines_match_the_c_printf_formats() {
        assert_eq!(usb_line(0x80ee, 0x21, 3, 0, 0), "  usb 80ee:0021  interface class 3 sub 0 proto 0  (HID, no boot protocol)");
        assert_eq!(usb_line(0x46d, 0xc52b, 3, 1, 1), "  usb 046d:c52b  interface class 3 sub 1 proto 1  (HID boot keyboard)");
        assert_eq!(usb_line(1, 2, 8, 6, 80), "  usb 0001:0002  interface class 8 sub 6 proto 80");
        assert_eq!(report_line(3, &[0, 1, 0xff]), "  report #3 len 3: 00 01 ff");
        assert!(report_shown(12) && !report_shown(13) && report_shown(200));
        assert_eq!(gop_mode_line(1, 1280, 800, 1, true), "   1: 1280 x 800   format 1   <-- current");
        assert_eq!(gop_mode_line(12, 640, 480, 0, false), "  12:  640 x 480   format 0");
        assert_eq!(gop_header(4, 1, 1280, 800, 4000), "4 graphics modes, current 1 (1280x800, framebuffer 4000 KB)");
        assert_eq!(set_mode_line(2, 0, 800, 600), "SetMode(2) -> status 0x0; now 800x600");
        assert_eq!((atoi("12x"), atoi("-3"), atoi("x")), (12, -3, 0));
    }
}
