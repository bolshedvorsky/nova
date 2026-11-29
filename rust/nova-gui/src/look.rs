//! The Windows 3.1 look of src/gui/gfx.c: bevels, buttons, inset fields, program icons, the pointer and window frames.
use crate::surface::*;

pub const TITLE_H: i32 = 17;
/// `gfx_frame` flags.
pub const FR_ACTIVE: u32 = 1;
pub const FR_MIN: u32 = 2;
pub const FR_MAX: u32 = 4;
pub const FR_RESTORE: u32 = 8;
pub const FR_DOWN_MIN: u32 = 16;
pub const FR_DOWN_MAX: u32 = 32;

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
    /// 3D edge: light top/left, dark bottom/right (and a second inner line when raised).
    fn bevel(&mut self, x: i32, y: i32, w: i32, h: i32, raised: bool) {
        let (hi, lo) = if raised { (C_WHITE, C_DGRAY) } else { (C_DGRAY, C_WHITE) };
        self.hline(x, y, w - 1, hi); self.vline(x, y, h - 1, hi);
        self.hline(x + 1, y + h - 1, w - 1, lo); self.vline(x + w - 1, y + 1, h - 1, lo);
        if raised { self.hline(x + 1, y + h - 2, w - 2, lo); self.vline(x + w - 2, y + 1, h - 2, lo); }
    }
    /// Gray face, black outline, bevel.
    fn button(&mut self, x: i32, y: i32, w: i32, h: i32, pressed: bool) {
        self.rect(x, y, w, h, C_GRAY);
        self.frame_box(x, y, w, h, C_BLACK);
        self.bevel(x + 1, y + 1, w - 2, h - 2, !pressed);
    }
    /// Inset field.
    fn sunken(&mut self, x: i32, y: i32, w: i32, h: i32, face: u32) {
        self.rect(x, y, w, h, face);
        self.hline(x, y, w, C_DGRAY); self.vline(x, y, h, C_DGRAY);
        self.hline(x, y + h - 1, w, C_WHITE); self.vline(x + w - 1, y, h, C_WHITE);
    }
    /// The arrow pointer (12x19).
    fn cursor(&mut self, x: i32, y: i32) {
        for (j, row) in ARROW.iter().enumerate() {
            for (i, ch) in row.bytes().enumerate() {
                match ch { b'X' => self.put(x + i as i32, y + j as i32, C_BLACK), b'.' => self.put(x + i as i32, y + j as i32, C_WHITE), _ => {} }
            }
        }
    }
    /// System-menu gadget of a title bar.
    fn sys_button(&mut self, bx: i32, by: i32) {
        self.rect(bx, by, 17, 17, C_GRAY); self.bevel(bx, by, 17, 17, true);
        self.rect(bx + 3, by + 7, 10, 4, C_WHITE); self.frame_box(bx + 3, by + 7, 10, 4, C_BLACK);
        self.vline(bx + 17, by, 18, C_BLACK);
    }
    /// kind: 0 minimise, 1 maximise, 2 restore.
    fn arrow_button(&mut self, bx: i32, by: i32, kind: i32, down: bool) {
        self.vline(bx - 1, by, 18, C_BLACK);
        self.rect(bx, by, 17, 17, C_GRAY); self.bevel(bx, by, 17, 17, !down);
        let o = down as i32;
        match kind {
            0 => tri_down(self, bx + 5 + o, by + 6 + o, 4),
            1 => tri_up(self, bx + 5 + o, by + 6 + o, 4),
            _ => { tri_up(self, bx + 5 + o, by + 3 + o, 4); tri_down(self, bx + 5 + o, by + 9 + o, 4); }
        }
    }
    /// Frame and title bar; the client area is (x+4, y+22, w-8, h-26).
    fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, title: &str, fl: u32) {
        let active = fl & FR_ACTIVE != 0;
        self.rect(x, y, w, h, C_GRAY);
        self.frame_box(x, y, w, h, C_BLACK);
        self.hline(x + 1, y + 1, w - 2, C_WHITE); self.vline(x + 1, y + 1, h - 2, C_WHITE);
        self.hline(x + 1, y + h - 2, w - 2, C_DGRAY); self.vline(x + w - 2, y + 1, h - 2, C_DGRAY);
        self.frame_box(x + 3, y + 3, w - 6, h - 6, C_BLACK);
        let (tx, ty, tw) = (x + 4, y + 4, w - 8);
        self.rect(tx, ty, tw, TITLE_H, if active { C_NAVY } else { C_WHITE });
        self.hline(tx, ty + TITLE_H, tw, C_BLACK);
        self.sys_button(tx, ty);
        let left = tx + 18;
        let mut right = tx + tw;
        if fl & FR_MAX != 0 {
            self.arrow_button(tx + tw - 18, ty, if fl & FR_RESTORE != 0 { 2 } else { 1 }, fl & FR_DOWN_MAX != 0); right -= 19;
            if fl & FR_MIN != 0 { self.arrow_button(tx + tw - 36, ty, 0, fl & FR_DOWN_MIN != 0); right -= 18; }
        } else if fl & FR_MIN != 0 { self.arrow_button(tx + tw - 18, ty, 0, fl & FR_DOWN_MIN != 0); right -= 19; }
        let avail = right - left;
        let tl = (title.len() as i32 * 6 + 1).min(avail);
        let col = if active { C_WHITE } else { C_BLACK };
        self.text_clip(left + (avail - tl) / 2, ty + 5, avail, title, col);
        self.text_clip(left + (avail - tl) / 2 + 1, ty + 5, avail, title, col);
    }
    /// 32x32 program icon (`ic::*`).
    fn icon(&mut self, kind: i32, x: i32, y: i32) {
        match kind {
            ic::FILES => {                                           // file cabinet
                self.rect(x + 6, y + 3, 20, 26, C_GRAY); self.frame_box(x + 6, y + 3, 20, 26, C_BLACK);
                self.bevel(x + 7, y + 4, 18, 24, true);
                for d in 0..3 { self.frame_box(x + 9, y + 6 + d * 8, 14, 6, C_BLACK); self.rect(x + 10, y + 7 + d * 8, 12, 4, C_WHITE); self.rect(x + 14, y + 8 + d * 8, 4, 2, C_NAVY); }
            }
            ic::PROMPT => {                                          // MS-DOS prompt window
                self.rect(x + 2, y + 5, 28, 22, C_GRAY); self.frame_box(x + 2, y + 5, 28, 22, C_BLACK);
                self.rect(x + 4, y + 11, 24, 14, C_BLACK); self.rect(x + 3, y + 6, 26, 4, C_NAVY);
                self.text(x + 6, y + 14, ">_", C_WHITE);
            }
            ic::NOTEPAD => {
                self.rect(x + 7, y + 4, 18, 25, C_WHITE); self.frame_box(x + 7, y + 4, 18, 25, C_BLACK);
                self.rect(x + 7, y + 4, 18, 5, C_TEAL);
                for i in 0..4 { self.hline(x + 10, y + 13 + i * 4, 12, C_BLUE); }
                for i in 0..4 { self.rect(x + 10 + i * 4, y + 2, 2, 4, C_BLACK); }
            }
            ic::CLOCK => {
                self.disc(x + 16, y + 16, 13, C_WHITE); self.circle(x + 16, y + 16, 13, C_BLACK); self.circle(x + 16, y + 16, 12, C_DGRAY);
                self.line(x + 16, y + 16, x + 16, y + 8, C_BLACK); self.line(x + 16, y + 16, x + 22, y + 19, C_BLACK);
                self.rect(x + 15, y + 15, 3, 3, C_RED);
                let (dx, dy) = ([16, 27, 16, 5], [5, 16, 27, 16]);
                for i in 0..4 { self.rect(x + dx[i] - 1, y + dy[i] - 1, 2, 2, C_BLACK); }
            }
            ic::CALC => {
                self.rect(x + 7, y + 3, 18, 26, C_DGRAY); self.frame_box(x + 7, y + 3, 18, 26, C_BLACK);
                self.rect(x + 9, y + 5, 14, 6, C_GREEN);
                for r in 0..4 { for c in 0..3 { self.rect(x + 9 + c * 5, y + 13 + r * 4, 4, 3, if r == 3 && c == 2 { C_RED } else { C_WHITE }); } }
            }
            ic::DOOM => {
                self.rect(x + 3, y + 3, 26, 26, C_DRED); self.frame_box(x + 3, y + 3, 26, 26, C_BLACK);
                self.disc(x + 16, y + 14, 8, C_WHITE); self.rect(x + 11, y + 20, 10, 5, C_WHITE);
                self.rect(x + 11, y + 11, 3, 4, C_BLACK); self.rect(x + 18, y + 11, 3, 4, C_BLACK); self.rect(x + 15, y + 17, 2, 3, C_BLACK);
                for i in 0..4 { self.vline(x + 12 + i * 3, y + 21, 3, C_BLACK); }
            }
            ic::NATIVE => {                                          // chip
                self.rect(x + 6, y + 6, 20, 20, C_DGRAY); self.frame_box(x + 6, y + 6, 20, 20, C_BLACK);
                for i in 0..4 {
                    self.rect(x + 9 + i * 4, y + 3, 2, 3, C_DGRAY); self.rect(x + 9 + i * 4, y + 26, 2, 3, C_DGRAY);
                    self.rect(x + 3, y + 9 + i * 4, 3, 2, C_DGRAY); self.rect(x + 26, y + 9 + i * 4, 3, 2, C_DGRAY);
                }
                self.text(x + 8, y + 12, "ARM", C_YELLOW);
            }
            ic::GROUP => {
                self.rect(x + 3, y + 6, 26, 20, C_WHITE); self.frame_box(x + 3, y + 6, 26, 20, C_BLACK);
                self.rect(x + 4, y + 7, 24, 4, C_NAVY);
                for r in 0..2 { for c in 0..3 { self.rect(x + 6 + c * 8, y + 13 + r * 6, 5, 4, if c == 1 { C_TEAL } else { C_DGRAY }); } }
            }
            ic::HELP => {
                self.disc(x + 16, y + 16, 12, C_YELLOW); self.circle(x + 16, y + 16, 12, C_BLACK); self.text_bold(x + 12, y + 12, "?", C_BLACK);
            }
            ic::C => {
                self.rect(x + 7, y + 3, 18, 26, C_WHITE); self.frame_box(x + 7, y + 3, 18, 26, C_BLACK);
                self.text_bold(x + 12, y + 8, "C", C_NAVY);
                for i in 0..3 { self.hline(x + 10, y + 19 + i * 3, 12, C_DGRAY); }
            }
            ic::MINE => {
                self.rect(x + 2, y + 2, 28, 28, C_GRAY); self.frame_box(x + 2, y + 2, 28, 28, C_BLACK);
                self.bevel(x + 3, y + 3, 26, 26, true);
                self.disc(x + 12, y + 19, 6, C_BLACK);
                self.hline(x + 4, y + 19, 17, C_BLACK); self.vline(x + 12, y + 11, 17, C_BLACK);
                self.line(x + 6, y + 13, x + 18, y + 25, C_BLACK); self.line(x + 18, y + 13, x + 6, y + 25, C_BLACK);
                self.rect(x + 10, y + 17, 2, 2, C_WHITE);
                self.rect(x + 21, y + 7, 5, 4, C_RED); self.vline(x + 21, y + 7, 12, C_BLACK); self.hline(x + 19, y + 19, 7, C_BLACK);
            }
            _ => {                                                   // generic program: an application window
                self.rect(x + 3, y + 6, 26, 20, C_WHITE); self.frame_box(x + 3, y + 6, 26, 20, C_BLACK);
                self.rect(x + 4, y + 7, 24, 5, C_NAVY); self.rect(x + 5, y + 8, 3, 3, C_GRAY);
                self.hline(x + 6, y + 16, 18, C_DGRAY); self.hline(x + 6, y + 20, 12, C_DGRAY);
            }
        }
    }
}
impl<T: Surface + ?Sized> Look for T {}

fn tri_down<S: Surface + ?Sized>(s: &mut S, x: i32, y: i32, n: i32) { for r in 0..n { s.hline(x + r, y + r, 2 * (n - r) - 1, C_BLACK); } }
fn tri_up<S: Surface + ?Sized>(s: &mut S, x: i32, y: i32, n: i32) { for r in 0..n { s.hline(x + n - 1 - r, y + r, 2 * r + 1, C_BLACK); } }

const ARROW: [&str; 19] = [
    "X           ", "XX          ", "X.X         ", "X..X        ", "X...X       ", "X....X      ", "X.....X     ",
    "X......X    ", "X.......X   ", "X........X  ", "X.....XXXXX ", "X..X..X     ", "X.X X..X    ", "XX  X..X    ",
    "X    X..X   ", "     X..X   ", "      X..X  ", "      X..X  ", "       XX   ",
];
