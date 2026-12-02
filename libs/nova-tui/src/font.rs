//! Glyph rendering for the software console, in Terminus on an 8x16 grid (see `terminus`): a cell is 8x16 times the
//! scale. Even scales use the 16x32 face, so 2x text has its own pixels rather than doubled ones. Box-drawing
//! characters, block elements and a few arrows are drawn procedurally so that neighbouring cells join without gaps.
use crate::terminus;

pub const CELL_W: usize = 8;
pub const CELL_H: usize = 16;

/// Cell size in pixels at a scale: (8*scale, 16*scale).
pub fn cell_px(scale: usize) -> (usize, usize) { (CELL_W * scale, CELL_H * scale) }

/// The pixel rows of an ASCII character at a scale, and how many times each pixel is repeated.
fn glyph_rows(c: char, scale: usize) -> Option<(&'static [u16], usize)> {
    let i = (c as u32).checked_sub(32).filter(|&i| i < 95)? as usize;
    Some(if scale % 2 == 0 { (&terminus::N32[i][..], scale / 2) } else { (&terminus::N16[i][..], scale) })
}

/// Can `draw_cell` draw this character with something better than the "?" fallback?
pub fn has_glyph(c: char) -> bool { (' '..='~').contains(&c) || box_arms(c).is_some() || is_block(c) }

fn fill_rect(buf: &mut [u32], stride: usize, x0: usize, y0: usize, x1: usize, y1: usize, color: u32) {
    for y in y0..y1 { for x in x0..x1 { buf[y * stride + x] = color; } }
}

/// Draw character `c` into a cell of `cell_px(scale)` pixels (`buf` rows are `stride` pixels apart).
pub fn draw_cell(buf: &mut [u32], stride: usize, scale: usize, c: char, fg: u32, bg: u32) {
    let (w, h) = cell_px(scale);
    fill_rect(buf, stride, 0, 0, w, h, bg);
    if let Some(arms) = box_arms(c) { draw_box(buf, stride, scale, arms, fg); return; }
    if is_block(c) { draw_block(buf, stride, scale, c, fg); return; }
    let Some((rows, k)) = glyph_rows(c, scale).or_else(|| glyph_rows('?', scale)) else { return };
    for (y, bits) in rows.iter().enumerate() {
        for x in 0..w / k { if bits & (0x8000 >> x) != 0 { fill_rect(buf, stride, x * k, y * k, (x + 1) * k, (y + 1) * k, fg); } }
    }
}

// ---------------------------------------------------------------- box drawing
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum St { N, S, D }

/// (up, down, left, right) line styles of a box-drawing character.
fn box_arms(c: char) -> Option<[St; 4]> {
    use St::*;
    Some(match c as u32 {
        0x2500 => [N, N, S, S], 0x2502 => [S, S, N, N], 0x250C => [N, S, N, S], 0x2510 => [N, S, S, N],
        0x2514 => [S, N, N, S], 0x2518 => [S, N, S, N], 0x251C => [S, S, N, S], 0x2524 => [S, S, S, N],
        0x252C => [N, S, S, S], 0x2534 => [S, N, S, S], 0x253C => [S, S, S, S],
        0x2550 => [N, N, D, D], 0x2551 => [D, D, N, N], 0x2554 => [N, D, N, D], 0x2557 => [N, D, D, N],
        0x255A => [D, N, N, D], 0x255D => [D, N, D, N], 0x2560 => [D, D, N, D], 0x2563 => [D, D, D, N],
        0x2566 => [N, D, D, D], 0x2569 => [D, N, D, D], 0x256C => [D, D, D, D],
        _ => return None,
    })
}

/// The strokes of one arm that runs along an axis of length `along` to the LOW edge (0), as (perp0, perp1, end): each
/// stroke covers perp0..perp1 across and 0..end along. `lo`/`hi` are the styles of the arms crossing this one.
fn arm_strokes(along: usize, perp: usize, t: usize, style: St, lo: St, hi: St) -> ([(usize, usize, usize); 2], usize) {
    let (c, ca) = (perp / 2, along / 2);
    let single_end = ca - t / 2 + t;
    let end_for = |crossed: bool| -> usize {
        match lo.max(hi) {
            St::N => if style == St::D { ca } else { single_end },
            St::S => single_end,
            St::D => if style == St::S { ca + t } else if crossed { ca - t } else { ca + 2 * t },
        }
    };
    match style {
        St::N => ([(0, 0, 0); 2], 0),
        St::S => ([(c - t / 2, c - t / 2 + t, end_for(true)), (0, 0, 0)], 1),
        St::D => ([(c - 2 * t, c - t, end_for(lo != St::N)), (c + t, c + 2 * t, end_for(hi != St::N))], 2),
    }
}

fn draw_box(buf: &mut [u32], stride: usize, scale: usize, arms: [St; 4], fg: u32) {
    let (w, h) = cell_px(scale);
    let t = scale;
    let [up, down, left, right] = arms;
    // vertical arms (along y, across x); the arms crossing them are left (lo) and right (hi)
    for (style, from_bottom) in [(up, false), (down, true)] {
        let (s, n) = arm_strokes(h, w, t, style, left, right);
        for &(x0, x1, end) in &s[..n] {
            // at odd heights the lower arm reaches one pixel further to meet the upper one
            let (y0, y1) = if from_bottom { (h - end - h % 2, h) } else { (0, end) };
            fill_rect(buf, stride, x0, y0, x1, y1, fg);
        }
    }
    // horizontal arms (along x, across y); crossing arms are up (lo) and down (hi)
    for (style, from_right) in [(left, false), (right, true)] {
        let (s, n) = arm_strokes(w, h, t, style, up, down);
        for &(y0, y1, end) in &s[..n] {
            let (x0, x1) = if from_right { (w - end, w) } else { (0, end) };
            fill_rect(buf, stride, x0, y0, x1, y1, fg);
        }
    }
}

// ---------------------------------------------------------------- blocks, shades, arrows
fn is_block(c: char) -> bool {
    matches!(c as u32, 0x2580 | 0x2584 | 0x2588 | 0x258C | 0x2590 | 0x2591 | 0x2592 | 0x2593 | 0x25B2 | 0x25BA | 0x25BC | 0x25C4 | 0x2022)
}

fn draw_block(buf: &mut [u32], stride: usize, scale: usize, c: char, fg: u32) {
    let (w, h) = cell_px(scale);
    match c as u32 {
        0x2588 => fill_rect(buf, stride, 0, 0, w, h, fg),
        0x2580 => fill_rect(buf, stride, 0, 0, w, h / 2, fg),
        0x2584 => fill_rect(buf, stride, 0, h / 2, w, h, fg),
        0x258C => fill_rect(buf, stride, 0, 0, w / 2, h, fg),
        0x2590 => fill_rect(buf, stride, w / 2, 0, w, h, fg),
        0x2591 | 0x2592 | 0x2593 => {
            for uy in 0..h / scale { for ux in 0..w / scale {
                let on = match c as u32 { 0x2591 => ux % 2 == 0 && uy % 2 == 0, 0x2592 => (ux + uy) % 2 == 0, _ => !(ux % 2 == 1 && uy % 2 == 1) };
                if on { fill_rect(buf, stride, ux * scale, uy * scale, (ux + 1) * scale, (uy + 1) * scale, fg); }
            } }
        }
        0x2022 => fill_rect(buf, stride, w / 3, h / 2 - scale, w - w / 3, h / 2 + scale, fg),
        // triangles: apex and base as integer geometry inside the glyph box (an eighth in from each end)
        _ => {
            let (up, vertical) = match c as u32 { 0x25B2 => (true, true), 0x25BC => (false, true), 0x25C4 => (true, false), _ => (false, false) };
            let (along, across) = if vertical { (h, w) } else { (w, h) };
            let (a0, a1) = (along / 8 + 1, along - along / 8 - 2);    // apex .. base along the axis
            let half = across / 2 - scale;
            for a in a0..=a1 {
                let k = if up { a - a0 } else { a1 - a };              // distance from the apex
                let hw = (k * half) / (a1 - a0).max(1);
                for d in 0..=hw {
                    for side in [across / 2 - 1 - d + 1, across / 2 + d] {
                        let (x, y) = if vertical { (side.min(across - 1), a) } else { (a, side.min(across - 1)) };
                        if x < w && y < h { buf[y * stride + x] = fg; }
                    }
                }
            }
        }
    }
}
