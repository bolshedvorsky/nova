//! The modern theme's text: an original stroke font, anti-aliased at any size, with proportional advances.
//!
//! Every glyph is a few paths on a grid 20 units tall (baseline 0, cap height 20, x-height 14, descenders down to -6).
//! A path is a list of points "x,y" joined by straight lines; "@cx,cy,rx,ry,s0,s1" adds an elliptical arc in steps of
//! 22.5 degrees (s = 0 east, 4 north, 8 west, 12 south; counter-clockwise when s1 > s0). Paths are separated by ';'.
//! Rendering measures the distance of each pixel centre to the path segments (integers only, no libm) and turns it into
//! coverage with a soft edge; the coverage of overlapping strokes is the maximum, so joints stay clean.
//!
//! This is a font drawn for Nova (no third-party glyph data). Fixed-width cell users (terminal, log) keep the 5x7 bitmap.
use crate::surface::Surface;
use alloc::vec::Vec;

/// (advance in grid units, paths) for printable ASCII 32..=126.
fn glyph(ch: u8) -> (i32, &'static str) {
    match ch {
        b' ' => (8, ""),
        b'!' => (6, "0,20 0,6; 0,0 0,1"),
        b'"' => (9, "0,20 0,14; 5,20 5,14"),
        b'#' => (16, "3,2 5,18; 10,2 12,18; 0,6 14,6; 0,13 14,13"),
        b'$' => (15, "@6,15,6,4,2,12 @6,5,6,5,4,-6; 6,-1 6,21"),
        b'%' => (19, "@3,16,3,3,0,16; @12,4,3,3,0,16; 0,0 15,20"),
        b'&' => (17, "14,1 4,11 4,16 6,20 8,20 10,18 10,14 1,6 1,2 4,0 8,0 14,9"),
        b'\'' => (6, "0,20 0,14"),
        b'(' => (9, "6,21 3,15 2,10 3,5 6,-1"),
        b')' => (9, "0,21 3,15 4,10 3,5 0,-1"),
        b'*' => (12, "5,18 5,8; 0,15 10,11; 0,11 10,15"),
        b'+' => (15, "0,9 12,9; 6,3 6,15"),
        b',' => (6, "1,1 1,0 0,-4"),
        b'-' => (12, "0,8 9,8"),
        b'.' => (6, "0,0 0,1"),
        b'/' => (11, "0,0 8,20"),
        b'0' => (16, "@6,10,6,10,0,16; 6,9 6,11"),            // a dot inside tells it from the letter O
        b'1' => (14, "1,16 6,20 6,0; 1,0 11,0"),
        b'2' => (16, "@6,15,6,5,6,-2 0,0 12,0"),
        b'3' => (16, "@6,15,5,5,6,-4 @6,5,6,5,4,-10"),
        b'4' => (16, "10,0 10,20 0,6 13,6"),
        b'5' => (16, "11,20 1,20 1,11 @6,6,6,6,6,-6"),
        b'6' => (16, "@6,7,6,7,0,16; 11,20 4,15 0,8"),
        b'7' => (16, "0,20 12,20 4,0"),
        b'8' => (16, "@6,15,5,5,0,16; @6,5,6,5,0,16"),
        b'9' => (16, "@6,13,6,7,0,16; 12,13 12,8 8,1 3,0"),
        b':' => (6, "0,0 0,1; 0,12 0,13"),
        b';' => (6, "1,12 1,13; 1,1 1,0 0,-4"),
        b'<' => (14, "10,14 0,8 10,2"),
        b'=' => (15, "0,6 12,6; 0,12 12,12"),
        b'>' => (14, "0,14 10,8 0,2"),
        b'?' => (14, "@6,15,6,5,6,-2 6,7 6,5; 6,0 6,1"),
        b'@' => (22, "@8,9,8,9,0,16; @7,9,3,3,0,16; 10,12 10,6"),
        b'A' => (17, "0,0 7,20 14,0; 3,7 11,7"),
        b'B' => (16, "0,0 0,20 8,20 @8,15,5,5,4,-4 0,10 9,10 @9,5,5,5,4,-4 0,0"),
        b'C' => (17, "@7,10,7,10,2,14"),
        b'D' => (17, "0,0 0,20 6,20 @6,10,8,10,4,-4 0,0"),
        b'E' => (15, "13,20 0,20 0,0 13,0; 0,10 10,10"),
        b'F' => (14, "13,20 0,20 0,0; 0,10 10,10"),
        b'G' => (18, "@7,10,7,10,2,16 8,10"),
        b'H' => (17, "0,0 0,20; 14,0 14,20; 0,10 14,10"),
        b'I' => (11, "4,0 4,20; 1,20 7,20; 1,0 7,0"),
        b'J' => (14, "12,20 12,6 @7,6,5,6,0,-6"),
        b'K' => (16, "0,0 0,20; 13,20 0,8; 4,11 14,0"),
        b'L' => (14, "0,20 0,0 12,0"),
        b'M' => (21, "0,0 0,20 8,7 16,20 16,0"),
        b'N' => (17, "0,0 0,20 14,0 14,20"),
        b'O' => (18, "@7,10,7,10,0,16"),
        b'P' => (15, "0,0 0,20 8,20 @8,14,6,6,4,-4 0,8"),
        b'Q' => (18, "@7,10,7,10,0,16; 9,6 15,-1"),
        b'R' => (16, "0,0 0,20 8,20 @8,14,6,6,4,-4 0,8; 7,8 14,0"),
        b'S' => (15, "@7,15,6,5,2,12 @7,5,7,5,4,-6"),
        b'T' => (15, "0,20 14,20; 7,20 7,0"),
        b'U' => (17, "0,20 0,7 @7,7,7,7,8,16 14,20"),
        b'V' => (16, "0,20 7,0 14,20"),
        b'W' => (23, "0,20 4,0 9,14 14,0 18,20"),
        b'X' => (16, "0,0 14,20; 0,20 14,0"),
        b'Y' => (16, "0,20 7,10 14,20; 7,10 7,0"),
        b'Z' => (15, "0,20 13,20 0,0 13,0"),
        b'[' => (9, "5,21 0,21 0,-1 5,-1"),
        b'\\' => (11, "0,20 8,0"),
        b']' => (9, "0,21 5,21 5,-1 0,-1"),
        b'^' => (14, "0,10 5,18 10,10"),
        b'_' => (15, "0,-2 12,-2"),
        b'`' => (8, "0,20 3,15"),
        b'a' => (15, "@6,7,6,7,0,16; 12,14 12,0"),
        b'b' => (15, "0,20 0,0; @6,7,6,7,0,16"),
        b'c' => (14, "@6,7,6,7,2,14"),
        b'd' => (15, "12,20 12,0; @6,7,6,7,0,16"),
        b'e' => (15, "0,7 12,7 @6,7,6,7,0,14"),
        b'f' => (11, "5,0 5,17 6,19 8,20 10,20; 0,14 9,14"),
        b'g' => (15, "@6,7,6,7,0,16; 12,14 12,-1 @6,-1,6,5,0,-7"),
        b'h' => (15, "0,20 0,0; 0,8 @6,8,6,6,8,0 12,0"),
        b'i' => (6, "0,0 0,14; 0,18 0,20"),
        b'j' => (8, "4,14 4,-2 2,-5 0,-5; 4,18 4,20"),
        b'k' => (14, "0,20 0,0; 11,14 0,5; 3,7 11,0"),
        b'l' => (6, "0,0 0,20 2,0"),
        b'm' => (23, "0,14 0,0; 0,9 @5,9,5,5,8,0 10,0; 10,9 @15,9,5,5,8,0 20,0"),
        b'n' => (15, "0,14 0,0; 0,8 @6,8,6,6,8,0 12,0"),
        b'o' => (15, "@6,7,6,7,0,16"),
        b'p' => (15, "0,14 0,-6; @6,7,6,7,0,16"),
        b'q' => (15, "12,14 12,-6; @6,7,6,7,0,16"),
        b'r' => (11, "0,14 0,0; 0,8 @6,8,6,6,8,2"),
        b's' => (13, "@6,11,5,3,2,12 @6,4,6,4,4,-6"),
        b't' => (12, "4,19 4,3 5,1 7,0 10,0; 0,14 10,14"),
        b'u' => (15, "0,14 0,7 @6,7,6,7,8,16; 12,14 12,0"),
        b'v' => (14, "0,14 6,0 12,14"),
        b'w' => (20, "0,14 4,0 8,10 12,0 16,14"),
        b'x' => (14, "0,14 11,0; 0,0 11,14"),
        b'y' => (14, "0,14 6,1; 12,14 4,-6"),
        b'z' => (13, "0,14 11,14 0,0 11,0"),
        b'{' => (9, "6,21 3,15 2,10 3,5 6,-1"),
        b'|' => (6, "0,22 0,-4"),
        b'}' => (9, "0,21 3,15 4,10 3,5 0,-1"),
        b'~' => (14, "0,8 3,11 6,9 9,12"),
        _ => (14, "@6,10,6,10,0,16; 6,6 6,5"),       // anything else: a circle with a dot
    }
}

const COS: [i32; 16] = [1000, 924, 707, 383, 0, -383, -707, -924, -1000, -924, -707, -383, 0, 383, 707, 924];
const SIN: [i32; 16] = [0, 383, 707, 924, 1000, 924, 707, 383, 0, -383, -707, -924, -1000, -924, -707, -383];

/// One stroke as grid-unit points.
fn parse(paths: &str) -> Vec<Vec<(i32, i32)>> {
    let mut out = Vec::new();
    for path in paths.split(';') {
        let mut pts: Vec<(i32, i32)> = Vec::new();
        for tok in path.split_whitespace() {
            let nums = |t: &str| -> Vec<i32> { t.split(',').map(|n| n.parse::<i32>().unwrap_or(0)).collect() };
            if let Some(a) = tok.strip_prefix('@') {
                let v = nums(a);
                if v.len() == 6 {
                    let (cx, cy, rx, ry, s0, s1) = (v[0], v[1], v[2], v[3], v[4], v[5]);
                    let step = if s1 >= s0 { 1 } else { -1 };
                    let mut s = s0;
                    loop {
                        let k = s.rem_euclid(16) as usize;
                        pts.push((cx + (rx * COS[k] + 500).div_euclid(1000), cy + (ry * SIN[k] + 500).div_euclid(1000)));
                        if s == s1 { break; }
                        s += step;
                    }
                }
            } else {
                let v = nums(tok);
                if v.len() == 2 { pts.push((v[0], v[1])); }
            }
        }
        if !pts.is_empty() { out.push(pts); }
    }
    out
}

/// The cap height the UI uses, in pixels.
pub const UI_SIZE: i32 = 9;
/// Extra space after every glyph, in grid units.
const TRACK: i32 = 2;

/// Advance of a glyph in whole pixels: hinted text keeps every glyph (and so every stem) on the pixel grid.
fn advance_px(adv: i32, size: i32) -> i32 { ((adv + TRACK) * size + 10) / 20 }

/// Width of `s` in pixels at cap height `size` (the 20-unit grid is scaled to `size` pixels).
pub fn text_width(s: &str, size: i32) -> i32 { s.bytes().map(|b| advance_px(glyph(b).0, size)).sum() }

/// Hinted height (in pixel rows above the baseline row, 0 = the row just above the baseline) of a grid height `u`: the
/// baseline, x-height and cap height land on whole rows, everything between is interpolated, so bars of e, t, z, E... are
/// crisp one-pixel lines.
fn hint_y(u: i32, size: i32) -> i32 {
    let xh = (14 * size + 10) / 20;                      // x-height in rows
    let (top, xtop) = (size - 1, xh - 1);
    if u >= 20 { top + ((u - 20) * size).div_euclid(20) }
    else if u >= 14 { xtop + ((u - 14) * (top - xtop) * 2 + 6) / 12 }
    else if u >= 0 { (u * xtop * 2 + 14) / 28 }
    else { (u * size).div_euclid(20) }
}

/// Draw `s` with its baseline at `base_y`, left edge at `x`, cap height `size` pixels (6..=20). Strokes are snapped to pixel
/// centres; `bold` draws the glyph twice, one pixel apart.
pub fn draw<S: Surface + ?Sized>(surf: &mut S, x: i32, base_y: i32, s: &str, size: i32, color: u32, bold: bool) {
    let size = size.clamp(6, 20);
    let (r, big) = (8i64, 13i64);                         // half stroke width 0.5 px, plus a soft edge, in 1/16 px
    let mut pen = x;
    for b in s.bytes() {
        let (adv, paths) = glyph(b);
        let strokes = parse(paths);
        const W: usize = 40;
        const H: usize = 48;
        let mut cov = [0u8; W * H];
        let (ox, oy) = (pen - 3, base_y - size - 6);       // pixel of cov[0][0]
        // snapped coordinates: x on pixel columns, y on pixel rows (centres), in 1/16 px
        let mx = |u: i32| ((pen as i64) * 16) + (((u * size) as i64).div_euclid(20)) * 16 + 8;
        let my = |u: i32| ((base_y - 1 - hint_y(u, size)) as i64) * 16 + 8;
        for st in &strokes {
            let segs: Vec<((i64, i64), (i64, i64))> = if st.len() == 1 {
                alloc::vec![((mx(st[0].0), my(st[0].1)), (mx(st[0].0), my(st[0].1)))]
            } else { st.windows(2).map(|w| ((mx(w[0].0), my(w[0].1)), (mx(w[1].0), my(w[1].1)))).collect() };
            for ((x0, y0), (x1, y1)) in segs {
                let (bx0, bx1) = (((x0.min(x1) - big) / 16) as i32 - 1, ((x0.max(x1) + big) / 16) as i32 + 1);
                let (by0, by1) = (((y0.min(y1) - big) / 16) as i32 - 1, ((y0.max(y1) + big) / 16) as i32 + 1);
                let (dx, dy) = (x1 - x0, y1 - y0);
                let len2 = dx * dx + dy * dy;
                for py in by0..=by1 {
                    for px in bx0..=bx1 {
                        let (ix, iy) = (px - ox, py - oy);
                        if ix < 0 || iy < 0 || ix >= W as i32 || iy >= H as i32 { continue; }
                        let (cx, cy) = (px as i64 * 16 + 8, py as i64 * 16 + 8);
                        let t = if len2 == 0 { 0 } else { (((cx - x0) * dx + (cy - y0) * dy) * 256 / len2).clamp(0, 256) };
                        let (qx, qy) = (x0 + dx * t / 256, y0 + dy * t / 256);
                        let d2 = (cx - qx) * (cx - qx) + (cy - qy) * (cy - qy);
                        let (r2, big2) = (r * r, big * big);
                        if d2 >= big2 { continue; }
                        let c = if d2 <= r2 { 255 } else { ((big2 - d2) * 255 / (big2 - r2)) as u8 };
                        let slot = &mut cov[iy as usize * W + ix as usize];
                        if c > *slot { *slot = c; }
                    }
                }
            }
        }
        for iy in 0..H { for ix in 0..W {
            let c = cov[iy * W + ix];
            if c != 0 {
                surf.put_alpha(ox + ix as i32, oy + iy as i32, color, c as u32);
                if bold { surf.put_alpha(ox + ix as i32 + 1, oy + iy as i32, color, c as u32); }
            }
        } }
        pen += advance_px(adv, size) + bold as i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::{Buffer, C_BLACK, C_WHITE};

    #[test]
    fn every_printable_glyph_parses_and_has_an_advance() {
        for ch in 32u8..=126 {
            let (adv, p) = glyph(ch);
            assert!(adv > 0, "{}", ch as char);
            if ch != b' ' { assert!(!parse(p).is_empty(), "{}", ch as char); }
        }
    }

    #[test]
    fn widths_are_proportional() {
        assert!(text_width("iii", 8) < text_width("WWW", 8));
        assert_eq!(text_width("", 8), 0);
        assert_eq!(text_width("a", 20), 17);
    }

    #[test]
    fn drawing_marks_pixels_inside_the_expected_box_and_antialiases() {
        let mut b = Buffer::new(40, 20);
        b.clear(C_WHITE);
        draw(&mut b, 4, 14, "l", 8, C_BLACK, false);        // a vertical bar 8 px tall in column x = 4
        let col: Vec<u32> = (0..20).map(|y| b.get(4, y)).collect();
        assert!(col[8] < 0x400000 && col[12] < 0x400000, "solid in the middle of the stem: {:x?}", col);
        assert_eq!(col[2], 0xFFFFFF, "nothing above the glyph");
        let hinted_stem = (b.get(4, 11) & 0xFF) < 0x20 && (b.get(3, 11) & 0xFF) > 0xE0 && (b.get(5, 11) & 0xFF) > 0xE0;
        assert!(hinted_stem, "the stem is one crisp pixel column: {:06x} {:06x} {:06x}", b.get(3, 11), b.get(4, 11), b.get(5, 11));
        let mut x = Buffer::new(30, 20);
        x.clear(C_WHITE);
        draw(&mut x, 4, 14, "x", 9, C_BLACK, false);
        let any_grey = (0..30).any(|px| (0..20).any(|py| { let p = x.get(px, py) & 0xFF; p != 0 && p != 0xFF }));
        assert!(any_grey, "diagonals are still anti-aliased");
        assert_eq!(b.get(30, 10), 0xFFFFFF);
    }

    /// `NOVA_DUMP_FONT=<file.ppm> cargo test -p nova-gui specimen` writes a 3x enlarged specimen sheet to look at.
    #[test]
    fn specimen() {
        let Ok(path) = std::env::var("NOVA_DUMP_FONT") else { return };
        let mut b = Buffer::new(330, 130);
        b.clear(0xFAFAFA);
        let lines = ["The quick brown fox jumps over the lazy dog", "THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG", "0123456789 .,:;!? -+=/ ()[] <> @#$%&*",
                     "Program Manager  File  Options  Window  Help", "Calculator  Clock  Terminal  Log Console  Minesweeper"];
        for (i, l) in lines.iter().enumerate() { draw(&mut b, 4, 12 + i as i32 * 12, l, UI_SIZE, 0x000000, false); }
        draw(&mut b, 4, 74, "Bold title text Window Illegal 1l I", UI_SIZE, 0x000000, true);
        draw(&mut b, 4, 96, "Sizes 10 and 12 Hamburgefonstiv", 10, 0x000000, false);
        draw(&mut b, 4, 118, "Size 14: Quick Brown Fox", 14, 0x000000, false);
        let (w, h, k) = (330usize, 130usize, 3usize);
        let mut v = std::format!("P6\n{} {}\n255\n", w * k, h * k).into_bytes();
        for y in 0..h * k { for x in 0..w * k { let p = b.get((x / k) as i32, (y / k) as i32); v.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]); } }
        std::fs::write(path, v).unwrap();
    }
}
