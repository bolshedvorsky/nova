//! The look of the Nova GUI: flat 1 px edges, light buttons, inset fields, solid accent title bars, window
//! frames with flat title buttons, and the pointer. Every widget the clients draw goes through here.
use crate::surface::*;
use crate::theme::{blend, W_BORDER, W_BORDER_IN, W_DARK, W_FACE, W_HILIGHT, W_TITLE_L, W_TITLE_OFF_L, W_TITLE_OFF_R, W_TITLE_R};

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
        self.rect(x, y, w, h, if pressed { 0xDCDCDC } else { W_HILIGHT });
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
        self.frame_box(x, y, w, h, if raised { W_BORDER } else { W_BORDER_IN });
    }
    /// A title bar background: the gradient from navy to light blue (grey when inactive).
    fn title_fill(&mut self, x: i32, y: i32, w: i32, h: i32, active: bool) {
        let (c0, c1) = if active { (W_TITLE_L, W_TITLE_R) } else { (W_TITLE_OFF_L, W_TITLE_OFF_R) };
        for i in 0..w { let a = if w > 1 { (i * 255 / (w - 1)) as u32 } else { 0 }; self.vline(x + i, y, h, blend(c0, c1, a)); }
    }
    /// 16x14 flat title button in an 18 px title-bar cell at (bx, by). kind: 0 minimise, 1 maximise, 2 restore, 3 close.
    /// Drawn for an active (accent) title bar: white glyphs; pressed buttons get a lighter (close: red) square.
    fn w2k_title_button(&mut self, bx: i32, by: i32, kind: i32, down: bool) {
        let (x, y) = (bx + 1, by + 1);
        if down { self.rect(x, y, 16, 14, if kind == 3 { 0xC42B1C } else { blend(W_TITLE_L, W_HILIGHT, 70) }); }
        let k = C_WHITE;
        match kind {
            0 => self.hline(x + 4, y + 9, 8, k),
            1 => self.frame_box(x + 4, y + 3, 8, 8, k),
            2 => { self.frame_box(x + 6, y + 3, 6, 6, k); self.frame_box(x + 4, y + 5, 6, 6, k); self.rect(x + 5, y + 6, 4, 4, W_TITLE_L); }
            _ => { self.line(x + 4, y + 3, x + 11, y + 10, k); self.line(x + 4, y + 10, x + 11, y + 3, k); }
        }
    }
    /// The small window icon at the left of a title bar (the system-menu gadget): a white tile with an accent stripe.
    fn w2k_sys_icon(&mut self, bx: i32, by: i32) {
        self.rect(bx + 3, by + 2, 12, 12, C_WHITE);
        self.rect(bx + 3, by + 2, 12, 3, W_TITLE_R);
    }
    /// Window frame: 1 px border (accent when active), face-coloured margin, flat solid title bar. Same geometry as the
    /// classic frame (client at (x+4, y+22)), gadgets in 18 px cells.
    fn w2k_frame(&mut self, x: i32, y: i32, w: i32, h: i32, title: &str, fl: u32) {
        let active = fl & FR_ACTIVE != 0;
        self.rect(x, y, w, h, W_FACE);
        // a soft shadow below and to the right
        self.hline(x + 2, y + h, w, 0xB8B8C0); self.vline(x + w, y + 2, h, 0xB8B8C0);
        self.frame_box(x, y, w, h, if active { W_TITLE_L } else { W_BORDER_IN });
        let (tx, ty, tw) = (x + 4, y + 4, w - 8);
        self.title_fill(tx, ty, tw, TITLE_H, active);
        if active { self.w2k_sys_icon(tx, ty); } else { self.rect(tx + 3, ty + 2, 12, 12, W_BORDER_IN); }
        let mut right = tx + tw;
        if active {
            self.w2k_title_button(right - 18, ty, 3, fl & FR_DOWN_CLOSE != 0); right -= 18;
            if fl & FR_MAX != 0 {
                self.w2k_title_button(right - 18, ty, if fl & FR_RESTORE != 0 { 2 } else { 1 }, fl & FR_DOWN_MAX != 0); right -= 18;
            }
            if fl & FR_MIN != 0 { self.w2k_title_button(right - 18, ty, 0, fl & FR_DOWN_MIN != 0); right -= 18; }
        } else {
            // inactive: dark glyphs on the light bar
            let n = 1 + (fl & FR_MAX != 0) as i32 + (fl & FR_MIN != 0) as i32;
            right -= 18 * n;
            for c in 0..n { let (cx, cy) = (right + 18 * c + 1, ty + 1); let k = W_DARK;
                if c == n - 1 { self.line(cx + 4, cy + 3, cx + 11, cy + 10, k); self.line(cx + 4, cy + 10, cx + 11, cy + 3, k); }
                else if c == n - 2 && fl & FR_MAX != 0 { self.frame_box(cx + 4, cy + 3, 8, 8, k); }
                else { self.hline(cx + 4, cy + 9, 8, k); } }
        }
        let left = tx + 20;
        let avail = right - left - 2;
        let mut t = alloc::string::String::from(title);
        while !t.is_empty() && ui_text_w(&t) > avail { t.pop(); }
        self.ui_text_bold(left, ty + 5, &t, if active { C_WHITE } else { W_DARK });
    }
}
impl<T: Surface + ?Sized> Look for T {}


const ARROW: [&str; 19] = [
    "X           ", "XX          ", "X.X         ", "X..X        ", "X...X       ", "X....X      ", "X.....X     ",
    "X......X    ", "X.......X   ", "X........X  ", "X.....XXXXX ", "X..X..X     ", "X.X X..X    ", "XX  X..X    ",
    "X    X..X   ", "     X..X   ", "      X..X  ", "      X..X  ", "       XX   ",
];
