//! The Windows 2000 look of the Nova GUI: two-layer 3D edges, raised buttons, inset fields, gradient title bars, window
//! frames with small title buttons, and the pointer. Every widget the clients draw goes through here.
use crate::surface::*;
use crate::theme::{blend, W_DARK, W_FACE, W_HILIGHT, W_SHADOW, W_TITLE_L, W_TITLE_OFF_L, W_TITLE_OFF_R, W_TITLE_R};

pub const TITLE_H: i32 = 17;
/// `gfx_frame` flags.
pub const FR_ACTIVE: u32 = 1;
pub const FR_MIN: u32 = 2;
pub const FR_MAX: u32 = 4;
pub const FR_RESTORE: u32 = 8;
pub const FR_DOWN_MIN: u32 = 16;
pub const FR_DOWN_MAX: u32 = 32;
/// The close button is held down.
pub const FR_DOWN_CLOSE: u32 = 64;

/// Icon numbers (src/gui/gfx.h IC_*); also what `set_icon` takes.
pub mod ic {
    pub const FILES: i32 = 0;
    pub const PROMPT: i32 = 1;
    pub const NOTEPAD: i32 = 2;
    pub const CLOCK: i32 = 3;
    pub const CALC: i32 = 4;
    pub const DOOM: i32 = 5;
    pub const PROGRAM: i32 = 6;
    pub const NATIVE: i32 = 7;
    pub const GROUP: i32 = 8;
    pub const HELP: i32 = 9;
    pub const C: i32 = 10;
    pub const MINE: i32 = 11;
}

/// The widget primitives, available on every `Surface`.
pub trait Look: Surface {
    /// 3D edge (two layers), no fill.
    fn bevel(&mut self, x: i32, y: i32, w: i32, h: i32, raised: bool) { self.w2k_edge(x, y, w, h, raised); }
    /// A raised (or pressed) push button.
    fn button(&mut self, x: i32, y: i32, w: i32, h: i32, pressed: bool) {
        self.rect(x, y, w, h, W_FACE);
        self.w2k_edge(x, y, w, h, !pressed);
    }
    /// Inset field.
    fn sunken(&mut self, x: i32, y: i32, w: i32, h: i32, face: u32) {
        self.rect(x, y, w, h, face);
        self.w2k_edge(x, y, w, h, false);
    }
    /// The arrow pointer (12x19).
    fn cursor(&mut self, x: i32, y: i32) {
        for (j, row) in ARROW.iter().enumerate() {
            for (i, ch) in row.bytes().enumerate() {
                match ch { b'X' => self.put(x + i as i32, y + j as i32, C_BLACK), b'.' => self.put(x + i as i32, y + j as i32, C_WHITE), _ => {} }
            }
        }
    }
    /// System-menu gadget of a title bar (the small window icon).
    fn sys_button(&mut self, bx: i32, by: i32) { self.w2k_sys_icon(bx, by); }
    /// kind: 0 minimise, 1 maximise, 2 restore.
    fn arrow_button(&mut self, bx: i32, by: i32, kind: i32, down: bool) { self.w2k_title_button(bx, by, kind, down); }
    /// Frame and title bar; the client area is (x+4, y+22, w-8, h-26).
    fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, title: &str, fl: u32) { self.w2k_frame(x, y, w, h, title, fl); }

    // ---- the pieces
    /// Two-layer 3D edge (outer + inner), no fill. Raised: face/dark outside, white/shadow inside; sunken: the reverse.
    fn w2k_edge(&mut self, x: i32, y: i32, w: i32, h: i32, raised: bool) {
        if w < 4 || h < 4 { return; }
        let (otl, obr, itl, ibr) = if raised { (W_FACE, W_DARK, W_HILIGHT, W_SHADOW) } else { (W_SHADOW, W_HILIGHT, W_DARK, W_FACE) };
        self.hline(x, y + h - 1, w, obr); self.vline(x + w - 1, y, h, obr);
        self.hline(x, y, w - 1, otl); self.vline(x, y, h - 1, otl);
        self.hline(x + 1, y + h - 2, w - 2, ibr); self.vline(x + w - 2, y + 1, h - 2, ibr);
        self.hline(x + 1, y + 1, w - 3, itl); self.vline(x + 1, y + 1, h - 3, itl);
    }
    /// A title bar background: the gradient from navy to light blue (grey when inactive).
    fn title_fill(&mut self, x: i32, y: i32, w: i32, h: i32, active: bool) {
        let (c0, c1) = if active { (W_TITLE_L, W_TITLE_R) } else { (W_TITLE_OFF_L, W_TITLE_OFF_R) };
        for i in 0..w { let a = if w > 1 { (i * 255 / (w - 1)) as u32 } else { 0 }; self.vline(x + i, y, h, blend(c0, c1, a)); }
    }
    /// 16x14 raised button in an 18 px title-bar cell at (bx, by). kind: 0 minimise, 1 maximise, 2 restore, 3 close.
    fn w2k_title_button(&mut self, bx: i32, by: i32, kind: i32, down: bool) {
        let (x, y) = (bx + 1, by + 1);
        self.rect(x, y, 16, 14, W_FACE);
        self.w2k_edge(x, y, 16, 14, !down);
        let (o, k) = (down as i32, C_BLACK);
        match kind {
            0 => self.rect(x + 4 + o, y + 9 + o, 6, 2, k),
            1 => { self.frame_box(x + 3 + o, y + 3 + o, 9, 8, k); self.hline(x + 3 + o, y + 4 + o, 9, k); }
            2 => {
                self.frame_box(x + 5 + o, y + 3 + o, 7, 6, k); self.hline(x + 5 + o, y + 4 + o, 7, k);
                self.rect(x + 3 + o, y + 5 + o, 7, 6, W_FACE); self.frame_box(x + 3 + o, y + 5 + o, 7, 6, k); self.hline(x + 3 + o, y + 6 + o, 7, k);
            }
            _ => { for d in 0..2 { self.line(x + 4 + o + d, y + 3 + o, x + 10 + o + d, y + 9 + o, k); self.line(x + 4 + o + d, y + 9 + o, x + 10 + o + d, y + 3 + o, k); } }
        }
    }
    /// The small window icon at the left of a title bar (the system-menu gadget).
    fn w2k_sys_icon(&mut self, bx: i32, by: i32) {
        self.rect(bx + 2, by + 1, 14, 14, C_WHITE); self.frame_box(bx + 2, by + 1, 14, 14, W_DARK);
        self.rect(bx + 3, by + 2, 12, 3, W_TITLE_L);
    }
    /// Windows 2000 window frame; same geometry as the classic frame (client at (x+4, y+22)), gadgets in 18 px cells.
    fn w2k_frame(&mut self, x: i32, y: i32, w: i32, h: i32, title: &str, fl: u32) {
        let active = fl & FR_ACTIVE != 0;
        self.rect(x, y, w, h, W_FACE);
        self.w2k_edge(x, y, w, h, true);
        let (tx, ty, tw) = (x + 4, y + 4, w - 8);
        self.title_fill(tx, ty, tw, TITLE_H, active);
        self.w2k_sys_icon(tx, ty);
        let mut right = tx + tw;
        self.w2k_title_button(right - 18, ty, 3, fl & FR_DOWN_CLOSE != 0); right -= 18;
        if fl & FR_MAX != 0 {
            self.w2k_title_button(right - 18, ty, if fl & FR_RESTORE != 0 { 2 } else { 1 }, fl & FR_DOWN_MAX != 0); right -= 18;
        }
        if fl & FR_MIN != 0 { self.w2k_title_button(right - 18, ty, 0, fl & FR_DOWN_MIN != 0); right -= 18; }
        let left = tx + 20;
        let avail = right - left - 2;
        let mut t = alloc::string::String::from(title);
        while !t.is_empty() && ui_text_w(&t) > avail { t.pop(); }
        self.ui_text_bold(left, ty + 5, &t, if active { C_WHITE } else { W_FACE });
    }
}
impl<T: Surface + ?Sized> Look for T {}


const ARROW: [&str; 19] = [
    "X           ", "XX          ", "X.X         ", "X..X        ", "X...X       ", "X....X      ", "X.....X     ",
    "X......X    ", "X.......X   ", "X........X  ", "X.....XXXXX ", "X..X..X     ", "X.X X..X    ", "XX  X..X    ",
    "X    X..X   ", "     X..X   ", "      X..X  ", "      X..X  ", "       XX   ",
];
