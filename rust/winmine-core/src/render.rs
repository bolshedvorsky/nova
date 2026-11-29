//! The Windows 3.1 look of Minesweeper (port of games/minesweeper/render.c). Everything is drawn into a caller-supplied
//! surface in surface-local coordinates (the window rectangle, or a dialog rectangle), never into "the screen".
use crate::font::FONT5X7;
use crate::mine::*;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub const SCR_W: i32 = 640;
pub const SCR_H: i32 = 400;
const C_BLACK: u32 = 0x000000; const C_WHITE: u32 = 0xFFFFFF; const C_GRAY: u32 = 0xC0C0C0; const C_DGRAY: u32 = 0x808080;
const C_NAVY: u32 = 0x000080; const C_RED: u32 = 0xFF0000; const C_YELLOW: u32 = 0xFFFF00;

pub struct Surf { pub px: Vec<u32>, pub w: i32, pub h: i32 }

impl Surf {
    pub fn new(w: i32, h: i32) -> Surf { Surf { px: vec![0; (w * h) as usize], w, h } }
    /// Change the logical size (pixels are expected to be repainted completely afterwards).
    pub fn resize(&mut self, w: i32, h: i32) { self.w = w; self.h = h; self.px.resize((w * h) as usize, 0); }
    pub fn pixel(&mut self, x: i32, y: i32, c: u32) { if x >= 0 && y >= 0 && x < self.w && y < self.h { let i = (y * self.w + x) as usize; self.px[i] = c; } }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) { for j in 0..h { for i in 0..w { self.pixel(x + i, y + j, c); } } }
    pub fn hline(&mut self, x: i32, y: i32, w: i32, c: u32) { self.rect(x, y, w, 1, c); }
    pub fn vline(&mut self, x: i32, y: i32, h: i32, c: u32) { self.rect(x, y, 1, h, c); }
    pub fn boxr(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) { self.hline(x, y, w, c); self.hline(x, y + h - 1, w, c); self.vline(x, y, h, c); self.vline(x + w - 1, y, h, c); }
    fn bevel(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32, hi: u32, lo: u32) {
        for i in 0..t {
            self.hline(x + i, y + i, w - 2 * i, hi); self.vline(x + i, y + i, h - 2 * i, hi);
            self.hline(x + i, y + h - 1 - i, w - 2 * i, lo); self.vline(x + w - 1 - i, y + i, h - 2 * i, lo);
        }
    }
    fn raised(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32) { self.rect(x, y, w, h, C_GRAY); self.bevel(x, y, w, h, t, C_WHITE, C_DGRAY); }
    fn sunken(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32) { self.bevel(x, y, w, h, t, C_DGRAY, C_WHITE); }
    fn glyph(&mut self, x: i32, y: i32, ch: u8, c: u32) {
        let ch = if !(32..=126).contains(&ch) { b'?' } else { ch };
        let g = FONT5X7[(ch - 32) as usize];
        for col in 0..5 { for row in 0..8 { if g[col as usize] & (1 << row) != 0 { self.pixel(x + col, y + row, c); } } }
    }
    pub fn text(&mut self, x: i32, y: i32, t: &str, c: u32) { let mut x = x; for b in t.bytes() { self.glyph(x, y, b, c); x += 6; } }
    fn text_bold(&mut self, x: i32, y: i32, t: &str, c: u32) { self.text(x, y, t, c); self.text(x + 1, y, t, c); }
    fn bitmap(&mut self, x: i32, y: i32, rows: &[&str], c: u32) {
        for (j, r) in rows.iter().enumerate() { for (i, ch) in r.bytes().enumerate() { if ch == b'#' { self.pixel(x + i as i32, y + j as i32, c); } } }
    }
    pub fn fill(&mut self, c: u32) { for p in self.px.iter_mut() { *p = c; } }
    pub fn blit(&mut self, src: &Surf, x: i32, y: i32) {
        for j in 0..src.h {
            let dy = y + j; if dy < 0 || dy >= self.h { continue; }
            for i in 0..src.w { let dx = x + i; if dx >= 0 && dx < self.w { self.px[(dy * self.w + dx) as usize] = src.px[(j * src.w + i) as usize]; } }
        }
    }
}

pub fn text_w(t: &str) -> i32 { t.len() as i32 * 6 }

const DIGIT: [[&str; 9]; 8] = [
    ["...##..", "..###..", ".####..", "...##..", "...##..", "...##..", "...##..", "...##..", ".######"],
    [".#####.", "##...##", ".....##", "....##.", "...##..", "..##...", ".##....", "##.....", "#######"],
    [".#####.", "##...##", ".....##", "..####.", ".....##", ".....##", ".....##", "##...##", ".#####."],
    ["....##.", "...###.", "..####.", ".##.##.", "##..##.", "#######", "....##.", "....##.", "....##."],
    ["#######", "##.....", "##.....", "######.", ".....##", ".....##", ".....##", "##...##", ".#####."],
    [".#####.", "##.....", "##.....", "######.", "##...##", "##...##", "##...##", "##...##", ".#####."],
    ["#######", ".....##", ".....##", "....##.", "...##..", "..##...", "..##...", "..##...", "..##..."],
    [".#####.", "##...##", "##...##", ".#####.", "##...##", "##...##", "##...##", "##...##", ".#####."],
];
const QMARK: [&str; 9] = [".#####.", "##...##", ".....##", "....##.", "...##..", "...##..", ".......", "...##..", "...##.."];
const NUMCOL: [u32; 9] = [0, 0x0000FF, 0x008000, 0xFF0000, 0x000080, 0x800000, 0x008080, 0x000000, 0x808080];

// ---- cells ----
fn cell_flat(s: &mut Surf, x: i32, y: i32, bg: u32) { s.rect(x, y, 16, 16, bg); s.hline(x, y, 16, C_DGRAY); s.vline(x, y, 16, C_DGRAY); }
fn cell_raised(s: &mut Surf, x: i32, y: i32) { s.raised(x, y, 16, 16, 2); }
/// (x,y) = cell origin; ball centred on (x+8,y+8).
fn draw_mine(s: &mut Surf, x: i32, y: i32) {
    let (cx, cy) = (x + 8, y + 8);
    for dy in -5i32..=5 { for dx in -5i32..=5 {
        let d2 = dx * dx + dy * dy; let (ax, ay) = (dx.abs(), dy.abs());
        if d2 <= 17 || ((ax == 0 || ay == 0) && ax + ay <= 5) || (ax == ay && ax <= 4) { s.pixel(cx + dx, cy + dy, C_BLACK); }
    } }
    s.rect(cx - 2, cy - 2, 2, 2, C_WHITE);
}
fn draw_flag(s: &mut Surf, x: i32, y: i32) {
    const FW: [i32; 7] = [1, 3, 4, 5, 4, 3, 1];
    for r in 0..7 { s.hline(x + 8 - FW[r], y + 3 + r as i32, FW[r], C_RED); }
    s.vline(x + 8, y + 3, 9, C_BLACK);
    s.rect(x + 6, y + 11, 5, 1, C_BLACK); s.rect(x + 4, y + 12, 9, 2, C_BLACK);
}
fn draw_cross(s: &mut Surf, x: i32, y: i32) {
    for i in 0..10 {
        s.pixel(x + 3 + i, y + 3 + i, C_RED); s.pixel(x + 4 + i, y + 3 + i, C_RED);
        s.pixel(x + 12 - i, y + 3 + i, C_RED); s.pixel(x + 13 - i, y + 3 + i, C_RED);
    }
}

pub const FACE_NORMAL: i32 = 0; pub const FACE_SURPRISED: i32 = 1; pub const FACE_DEAD: i32 = 2; pub const FACE_COOL: i32 = 3;

/// What the window shows besides the board.
pub struct View<'a> {
    pub b: &'a Board,
    pub level: i32, pub marks: bool,
    pub time: i32,
    pub face_down: bool,
    pub menu: i32,            // open menu: -1, 0 = Game, 1 = Help
    pub menu_sel: i32,        // highlighted item of the open menu (-1 none); with menu < 0: -2 - m = menu bar focus
    pub press_x: i32, pub press_y: i32, pub press_chord: bool,   // cell(s) held down (-1 = none); chord = 3x3 area
    pub cur_x: i32, pub cur_y: i32,                              // keyboard cursor (-1 = hidden)
    pub active: bool,
}

fn draw_cell(s: &mut Surf, x: i32, y: i32, v: &View, cx: i32, cy: i32) {
    let b = v.b; let i = b.idx(cx, cy); let st = b.st[i];
    let over = b.state == GS_LOST; let mut held = false;
    if v.press_x >= 0 && b.state != GS_WON && b.state != GS_LOST {
        held = if v.press_chord { cx >= v.press_x - 1 && cx <= v.press_x + 1 && cy >= v.press_y - 1 && cy <= v.press_y + 1 } else { cx == v.press_x && cy == v.press_y };
    }
    if st == CS_OPEN {
        if b.mine[i] != 0 { cell_flat(s, x, y, if i as i32 == b.hit { C_RED } else { C_GRAY }); draw_mine(s, x, y); return; }
        cell_flat(s, x, y, C_GRAY);
        let n = b.adj(cx, cy);
        if n != 0 { s.bitmap(x + 5, y + 4, &DIGIT[n as usize - 1], NUMCOL[n as usize]); }
        return;
    }
    if over {
        if b.mine[i] != 0 && st != CS_FLAG { cell_flat(s, x, y, C_GRAY); draw_mine(s, x, y); return; }
        if b.mine[i] == 0 && st == CS_FLAG { cell_flat(s, x, y, C_GRAY); draw_mine(s, x, y); draw_cross(s, x, y); return; }
    }
    if st == CS_FLAG { cell_raised(s, x, y); draw_flag(s, x, y); return; }
    if held { cell_flat(s, x, y, C_GRAY); } else { cell_raised(s, x, y); }
    if st == CS_QUESTION { s.bitmap(x + if held { 5 } else { 4 }, y + if held { 4 } else { 3 }, &QMARK, C_BLACK); }
}

// ---- LED counters ----
fn hbar(s: &mut Surf, x: i32, y: i32, c: u32) { s.hline(x + 3, y, 7, c); s.hline(x + 2, y + 1, 9, c); s.hline(x + 3, y + 2, 7, c); }
fn vbar(s: &mut Surf, x: i32, y: i32, c: u32) { s.vline(x, y + 1, 7, c); s.vline(x + 1, y, 9, c); s.vline(x + 2, y + 1, 7, c); }
/// d: 0-9, 10 = minus, 11 = blank
fn led_digit(s: &mut Surf, x: i32, y: i32, d: i32) {
    const SEG: [u32; 10] = [0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F];
    let m = if d < 10 { SEG[d as usize] } else if d == 10 { 0x40 } else { 0 };
    let on = C_RED;
    if m & 1 != 0 { hbar(s, x, y, on); } if m & 2 != 0 { vbar(s, x + 10, y + 2, on); } if m & 4 != 0 { vbar(s, x + 10, y + 12, on); }
    if m & 8 != 0 { hbar(s, x, y + 20, on); } if m & 16 != 0 { vbar(s, x, y + 12, on); } if m & 32 != 0 { vbar(s, x, y + 2, on); }
    if m & 64 != 0 { hbar(s, x, y + 10, on); }
}
fn led(s: &mut Surf, x: i32, y: i32, v: i32) {
    s.rect(x, y, 45, 27, C_BLACK); s.sunken(x, y, 45, 27, 1);
    let mut v = v.min(999);
    let d = if v < 0 { if v < -99 { v = -99; } [10, (-v) / 10, (-v) % 10] } else { [v / 100, v / 10 % 10, v % 10] };
    for i in 0..3 { led_digit(s, x + 2 + i as i32 * 14, y + 2, d[i]); }
}

// ---- the smiley ----
fn face(s: &mut Surf, x: i32, y: i32, kind: i32, down: bool) {
    s.raised(x, y, 26, 26, 2);
    if down { s.rect(x, y, 26, 26, C_GRAY); s.boxr(x, y, 26, 26, C_DGRAY); s.boxr(x + 1, y + 1, 24, 24, C_DGRAY); }
    let (cx, cy) = (x + 12 + down as i32, y + 12 + down as i32);
    for dy in -9i32..=9 { for dx in -9i32..=9 { let d2 = dx * dx + dy * dy; if d2 <= 70 { s.pixel(cx + dx, cy + dy, if d2 >= 56 { C_BLACK } else { C_YELLOW }); } } }
    s.pixel(cx - 4, cy - 4, 0xFFFF80); s.pixel(cx - 5, cy - 3, 0xFFFF80);
    const SMILE: [i32; 9] = [2, 3, 4, 4, 4, 4, 4, 3, 2]; const FROWN: [i32; 9] = [5, 4, 3, 3, 3, 3, 3, 4, 5];
    match kind {
        FACE_SURPRISED => {
            s.rect(cx - 4, cy - 4, 2, 2, C_BLACK); s.rect(cx + 2, cy - 4, 2, 2, C_BLACK);
            s.boxr(cx - 2, cy + 2, 4, 5, C_BLACK); s.rect(cx - 1, cy + 3, 2, 3, C_BLACK);
        }
        FACE_DEAD => {
            for e in 0..2 {
                let (ex, ey) = (cx + if e != 0 { 2 } else { -5 }, cy - 5);
                for k in 0..4 { s.pixel(ex + k, ey + k, C_BLACK); s.pixel(ex + 3 - k, ey + k, C_BLACK); }
            }
            for k in 0..9 { s.pixel(cx - 4 + k, cy + FROWN[k as usize], C_BLACK); }
        }
        FACE_COOL => {
            s.rect(cx - 7, cy - 5, 15, 2, C_BLACK);
            s.rect(cx - 6, cy - 5, 5, 4, C_BLACK); s.rect(cx + 1, cy - 5, 5, 4, C_BLACK);
            s.pixel(cx - 7, cy - 4, C_BLACK); s.pixel(cx + 7, cy - 4, C_BLACK);
            s.pixel(cx - 5, cy - 4, C_WHITE); s.pixel(cx + 2, cy - 4, C_WHITE);
            for k in 0..9 { s.pixel(cx - 4 + k, cy + SMILE[k as usize], C_BLACK); }
        }
        _ => {
            s.rect(cx - 4, cy - 4, 2, 2, C_BLACK); s.rect(cx + 2, cy - 4, 2, 2, C_BLACK);
            for k in 0..9 { s.pixel(cx - 4 + k, cy + SMILE[k as usize], C_BLACK); }
        }
    }
}
pub fn face_kind(b: &Board, surprised: bool) -> i32 {
    if b.state == GS_LOST { FACE_DEAD } else if b.state == GS_WON { FACE_COOL } else if surprised { FACE_SURPRISED } else { FACE_NORMAL }
}

// ---- layout ----
#[derive(Clone, Copy, Default, Debug)]
pub struct Layout {
    pub ww: i32, pub wh: i32,
    pub menu_x: [i32; 2], pub menu_w: [i32; 2], pub menu_y: i32, pub menu_h: i32,
    pub hdr_x: i32, pub hdr_y: i32, pub hdr_w: i32, pub hdr_h: i32,
    pub led1_x: i32, pub led2_x: i32, pub led_y: i32,
    pub face_x: i32, pub face_y: i32,
    pub bd_x: i32, pub bd_y: i32,
    pub sys_x: i32, pub sys_y: i32, pub min_x: i32,
}
pub fn layout(bw: i32, bh: i32) -> Layout {
    let mut l = Layout { ww: bw * 16 + 26, wh: bh * 16 + 107, ..Layout::default() };
    l.sys_x = 4; l.sys_y = 4; l.min_x = l.ww - 22;
    l.menu_y = 22; l.menu_h = 18;
    l.menu_x = [4, 40]; l.menu_w = [36, 36];
    l.hdr_x = 10; l.hdr_y = 47; l.hdr_w = bw * 16 + 6; l.hdr_h = 38;
    l.led_y = l.hdr_y + 5; l.led1_x = l.hdr_x + 6; l.led2_x = l.hdr_x + l.hdr_w - 6 - 45;
    l.face_x = l.hdr_x + (l.hdr_w - 26) / 2; l.face_y = l.hdr_y + 6;
    l.bd_x = 10 + 3; l.bd_y = 91 + 3;
    l
}

// ---- menus ----
/// id 0 = separator.
pub struct MenuItem { pub label: &'static str, pub accel: &'static str, pub id: i32, pub mnem: usize }
pub const MI_NEW: i32 = 1; pub const MI_BEGINNER: i32 = 2; pub const MI_INTERMEDIATE: i32 = 3; pub const MI_EXPERT: i32 = 4;
pub const MI_MARKS: i32 = 5; pub const MI_BEST: i32 = 6; pub const MI_EXIT: i32 = 7; pub const MI_ABOUT: i32 = 8;
const fn mi(label: &'static str, accel: &'static str, id: i32, mnem: usize) -> MenuItem { MenuItem { label, accel, id, mnem } }
static GAME_MENU: [MenuItem; 11] = [
    mi("New", "F2", MI_NEW, 0), mi("", "", 0, 0),
    mi("Beginner", "", MI_BEGINNER, 0), mi("Intermediate", "", MI_INTERMEDIATE, 0), mi("Expert", "", MI_EXPERT, 0), mi("", "", 0, 0),
    mi("Marks (?)", "", MI_MARKS, 0), mi("", "", 0, 0),
    mi("Best Times...", "", MI_BEST, 5), mi("", "", 0, 0), mi("Exit", "", MI_EXIT, 1),
];
static HELP_MENU: [MenuItem; 1] = [mi("About Minesweeper...", "", MI_ABOUT, 0)];
pub fn menu_count(menu: i32) -> usize { if menu == 0 { GAME_MENU.len() } else { 1 } }
pub fn menu_item(menu: i32, i: usize) -> &'static MenuItem { if menu == 0 { &GAME_MENU[i] } else { &HELP_MENU[i] } }
fn menu_width(menu: i32) -> i32 { if menu == 0 { 136 } else { 150 } }
/// (x, y, w, h) of an item.
pub fn menu_item_rect(l: &Layout, menu: i32, i: usize) -> (i32, i32, i32, i32) {
    let mut yy = l.menu_y + l.menu_h + 2;
    for k in 0..i { yy += if menu_item(menu, k).id != 0 { 16 } else { 9 }; }
    (l.menu_x[menu as usize] + 2, yy, menu_width(menu) - 4, if menu_item(menu, i).id != 0 { 16 } else { 9 })
}
/// Item index under (x,y) or -1 (separators too).
pub fn menu_hit(l: &Layout, menu: i32, mx: i32, my: i32) -> i32 {
    for i in 0..menu_count(menu) {
        let (x, y, w, h) = menu_item_rect(l, menu, i);
        if mx >= x && mx < x + w && my >= y && my < y + h { return i as i32; }
    }
    -1
}
/// -1, 0 or 1.
pub fn menubar_hit(l: &Layout, mx: i32, my: i32) -> i32 {
    if my < l.menu_y || my >= l.menu_y + l.menu_h { return -1; }
    for m in 0..2 { if mx >= l.menu_x[m] && mx < l.menu_x[m] + l.menu_w[m] { return m as i32; } }
    -1
}
fn underline(s: &mut Surf, x: i32, y: i32, idx: usize, c: u32) { s.hline(x + idx as i32 * 6, y + 9, 5, c); }
fn tick(s: &mut Surf, x: i32, y: i32, c: u32) { s.bitmap(x, y, &["......#", ".....##", "#...##.", "##.##..", ".###...", "..#....", "......."], c); }
fn draw_menus(s: &mut Surf, l: &Layout, v: &View) {
    const TITLES: [&str; 2] = ["Game", "Help"];
    s.rect(4, l.menu_y, l.ww - 8, l.menu_h, C_WHITE); s.hline(4, l.menu_y + l.menu_h - 1, l.ww - 8, C_BLACK);
    for m in 0..2usize {
        let sel = v.menu == m as i32 || (v.menu < 0 && v.menu_sel == -2 - m as i32);
        if sel { s.rect(l.menu_x[m], l.menu_y, l.menu_w[m], l.menu_h - 1, C_NAVY); }
        let c = if sel { C_WHITE } else { C_BLACK };
        s.text(l.menu_x[m] + 6, l.menu_y + 5, TITLES[m], c); underline(s, l.menu_x[m] + 6, l.menu_y + 5, 0, c);
    }
    if v.menu < 0 { return; }
    let m = v.menu; let n = menu_count(m); let (x0, y0) = (l.menu_x[m as usize], l.menu_y + l.menu_h);
    let mut h = 4; for i in 0..n { h += if menu_item(m, i).id != 0 { 16 } else { 9 }; }
    s.rect(x0, y0, menu_width(m), h, C_WHITE); s.boxr(x0, y0, menu_width(m), h, C_BLACK);
    for i in 0..n {
        let it = menu_item(m, i); let (x, y, w, hh) = menu_item_rect(l, m, i);
        if it.id == 0 { s.hline(x, y + 4, w, C_DGRAY); continue; }
        let hot = i as i32 == v.menu_sel;
        if hot { s.rect(x, y, w, hh, C_NAVY); }
        let c = if hot { C_WHITE } else { C_BLACK };
        s.text(x + 16, y + 4, it.label, c); underline(s, x + 16, y + 4, it.mnem, c);
        if !it.accel.is_empty() { s.text(x + w - 6 - text_w(it.accel), y + 4, it.accel, c); }
        let checked = (it.id == MI_BEGINNER && v.level == 0) || (it.id == MI_INTERMEDIATE && v.level == 1) || (it.id == MI_EXPERT && v.level == 2) || (it.id == MI_MARKS && v.marks);
        if checked { tick(s, x + 4, y + 4, c); }
    }
}

// ---- frames ----
fn frame(s: &mut Surf, w: i32, h: i32) { s.rect(0, 0, w, h, C_GRAY); s.boxr(0, 0, w, h, C_BLACK); s.bevel(1, 1, w - 2, h - 2, 1, C_WHITE, C_DGRAY); }
fn caption(s: &mut Surf, w: i32, title: &str, active: bool, sysbox: bool, minbtn: bool) {
    let (bg, fg) = if active { (C_NAVY, C_WHITE) } else { (C_WHITE, C_BLACK) };
    s.rect(4, 4, w - 8, 18, bg);
    if !active { s.hline(4, 21, w - 8, C_BLACK); }
    let tw = text_w(title) + 1;
    s.text_bold((w - tw) / 2, 4 + 5, title, fg);
    if sysbox { s.raised(4, 4, 18, 18, 1); s.boxr(4, 4, 18, 18, C_BLACK); s.raised(5, 5, 16, 16, 1); s.rect(8, 11, 10, 3, C_WHITE); s.boxr(8, 11, 10, 3, C_BLACK); }
    if minbtn {
        let x = w - 22;
        s.raised(x, 4, 18, 18, 1); s.boxr(x, 4, 18, 18, C_BLACK); s.raised(x + 1, 5, 16, 16, 1);
        for r in 0..4 { s.hline(x + 5 + r, 9 + r, 8 - 2 * r, C_BLACK); }
    }
}

pub fn draw_window(s: &mut Surf, l: &Layout, v: &View) {
    frame(s, l.ww, l.wh);
    caption(s, l.ww, "Minesweeper", v.active, true, true);
    let cy0 = l.menu_y + l.menu_h;                                   // client starts here
    s.rect(4, cy0, l.ww - 8, l.wh - 4 - cy0, C_GRAY);
    s.bevel(4, cy0, l.ww - 8, l.wh - 4 - cy0, 3, C_WHITE, C_DGRAY);
    s.rect(l.hdr_x, l.hdr_y, l.hdr_w, l.hdr_h, C_GRAY); s.sunken(l.hdr_x, l.hdr_y, l.hdr_w, l.hdr_h, 2);
    led(s, l.led1_x, l.led_y, v.b.left());
    led(s, l.led2_x, l.led_y, v.time);
    let surprised = v.press_x >= 0 && v.b.state <= GS_PLAY;
    face(s, l.face_x, l.face_y, face_kind(v.b, surprised), v.face_down);
    let (bw, bh) = (v.b.w, v.b.h);
    s.rect(l.bd_x - 3, l.bd_y - 3, bw * 16 + 6, bh * 16 + 6, C_GRAY); s.sunken(l.bd_x - 3, l.bd_y - 3, bw * 16 + 6, bh * 16 + 6, 3);
    for cy in 0..bh { for cx in 0..bw { draw_cell(s, l.bd_x + cx * 16, l.bd_y + cy * 16, v, cx, cy); } }
    if v.cur_x >= 0 && v.cur_x < bw && v.cur_y >= 0 && v.cur_y < bh {      // keyboard cursor: a dotted frame
        let (x, y) = (l.bd_x + v.cur_x * 16 + 2, l.bd_y + v.cur_y * 16 + 2);
        let mut i = 0;
        while i < 12 { s.pixel(x + i, y, C_BLACK); s.pixel(x + i, y + 11, C_BLACK); s.pixel(x, y + i, C_BLACK); s.pixel(x + 11, y + i, C_BLACK); i += 2; }
    }
    draw_menus(s, l, v);
}

// ---- dialogs ----
pub const DLG_ABOUT: i32 = 0; pub const DLG_BEST: i32 = 1; pub const DLG_NAME: i32 = 2;
pub const DLG_W: i32 = 244;
pub fn dlg_height(dlg: i32) -> i32 { if dlg == DLG_ABOUT { 150 } else if dlg == DLG_BEST { 152 } else { 140 } }
/// (x, y, w, h); which 0 = OK, 1 = Reset Scores.
pub fn dlg_button(dlg: i32, which: i32) -> (i32, i32, i32, i32) {
    let dh = dlg_height(dlg); let (h, y) = (24, dh - 24 - 14);
    if dlg == DLG_BEST { if which == 0 { (DLG_W - 14 - 70, y, 70, h) } else { (14, y, 96, h) } } else { ((DLG_W - 70) / 2, y, 70, h) }
}
fn button(s: &mut Surf, x: i32, y: i32, w: i32, h: i32, label: &str, down: bool, def: bool) {
    s.rect(x, y, w, h, C_GRAY); s.boxr(x, y, w, h, C_BLACK);
    if down { s.boxr(x + 1, y + 1, w - 2, h - 2, C_DGRAY); }
    else if def { s.boxr(x + 1, y + 1, w - 2, h - 2, C_BLACK); s.bevel(x + 2, y + 2, w - 4, h - 4, 1, C_WHITE, C_DGRAY); }
    else { s.bevel(x + 1, y + 1, w - 2, h - 2, 1, C_WHITE, C_DGRAY); }
    s.text_bold(x + (w - text_w(label)) / 2 + down as i32, y + (h - 8) / 2 + down as i32, label, C_BLACK);
}
fn dlg_open(s: &mut Surf, title: &str) { let w = s.w; let h = s.h; frame(s, w, h); caption(s, w, title, true, true, false); }
/// 32x32.
pub fn draw_mine_icon(s: &mut Surf, x: i32, y: i32) {
    s.raised(x + 2, y + 2, 28, 28, 2); s.boxr(x + 1, y + 1, 30, 30, C_BLACK);
    draw_mine(s, x + 4, y + 12); draw_flag(s, x + 14, y + 2);
}
pub fn draw_about(s: &mut Surf, ok_down: bool) {
    dlg_open(s, "About Minesweeper");
    draw_mine_icon(s, 20, 36);
    s.text_bold(68, 38, "Minesweeper", C_BLACK);
    s.text(68, 54, "Version 1.0 for Nova", C_BLACK);
    s.text(68, 68, "A WINMINE-style game.", C_BLACK);
    s.text(68, 82, "Original code and art.", C_BLACK);
    let (x, y, w, h) = dlg_button(DLG_ABOUT, 0); button(s, x, y, w, h, "OK", ok_down, true);
}
fn num3(v: i32) -> String { alloc::format!("{}", v.min(999)) }
pub fn draw_best(s: &mut Surf, t: &Best, ok_down: bool, reset_down: bool) {
    dlg_open(s, "Fastest Mine Sweepers");
    for i in 0..LV_COUNT {
        let y = 40 + i as i32 * 20;
        let lab = alloc::format!("{}:", LEVEL_NAMES[i]); let tm = alloc::format!("{} seconds", num3(t.time[i]));
        let nm: String = t.name[i].chars().take(15).collect();
        s.text_bold(14, y, &lab, C_BLACK); s.text(100 + (11 - tm.len() as i32) * 6, y, &tm, C_BLACK); s.text(178, y, &nm, C_BLACK);
    }
    let (x, y, w, h) = dlg_button(DLG_BEST, 1); button(s, x, y, w, h, "Reset Scores", reset_down, false);
    let (x, y, w, h) = dlg_button(DLG_BEST, 0); button(s, x, y, w, h, "OK", ok_down, true);
}
pub fn draw_name(s: &mut Surf, level: i32, name: &str, caret: bool, ok_down: bool) {
    dlg_open(s, "Fastest Time");
    s.text(16, 34, "You have the fastest time for", C_BLACK);
    s.text(16, 46, &alloc::format!("{} level.", LEVEL_NAMES[level as usize]), C_BLACK);
    s.text(16, 62, "Please type your name:", C_BLACK);
    s.rect(16, 78, DLG_W - 32, 18, C_WHITE); s.sunken(16, 78, DLG_W - 32, 18, 1);
    s.text(21, 83, name, C_BLACK);
    if caret { s.vline(21 + text_w(name), 81, 11, C_BLACK); }
    let (x, y, w, h) = dlg_button(DLG_NAME, 0); button(s, x, y, w, h, "OK", ok_down, true);
}

const ARROW: [&str; 19] = [
    "#           ", "##          ", "#.#         ", "#..#        ", "#...#       ", "#....#      ", "#.....#     ", "#......#    ",
    "#.......#   ", "#........#  ", "#.....#####.", "#..#..#     ", "#.# #..#    ", "##  #..#    ", "#    #..#   ", "     #..#   ",
    "      #..#  ", "      #..#  ", "       ##   "];
pub fn draw_cursor(s: &mut Surf, x: i32, y: i32) {
    for (j, row) in ARROW.iter().enumerate() { for (i, c) in row.bytes().enumerate() {
        if c == b'#' { s.pixel(x + i as i32, y + j as i32, C_BLACK); } else if c == b'.' { s.pixel(x + i as i32, y + j as i32, C_WHITE); }
    } }
}
