//! All drawing (port of games/realms/render.c): procedural terrain textures, pixel-art unit bitmaps, buildings, effects,
//! fog, minimap, UI art, into a 640x400 0x00RRGGBB framebuffer. Everything is generated in code; nothing is loaded.
use nova_tui::terminus;
use crate::game::*;
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

pub const SCR_W: i32 = 640;
pub const SCR_H: i32 = 400;
pub const VIEW_W: i32 = 480;
pub const VIEW_H: i32 = 368;
pub const SIDE_X: i32 = 480;

pub const COL_PANEL: u32 = 0x2a2f3c;
pub const COL_PANEL_HI: u32 = 0x5a6378;
pub const COL_PANEL_LO: u32 = 0x14171f;
pub const COL_TEXT: u32 = 0xe8e4d4;
pub const COL_GOLD: u32 = 0xf0c040;
pub const COL_WOOD: u32 = 0x6dbf5a;

pub const IC_MOVE: i32 = 0; pub const IC_STOP: i32 = 1; pub const IC_ATTACK: i32 = 2; pub const IC_BUILD: i32 = 3; pub const IC_CANCEL: i32 = 4;
pub const IC_PEASANT: i32 = 5; pub const IC_FOOTMAN: i32 = 6; pub const IC_ARCHER: i32 = 7; pub const IC_HALL: i32 = 8; pub const IC_FARM: i32 = 9;
pub const IC_BARRACKS: i32 = 10; pub const IC_TOWER: i32 = 11; pub const IC_RALLY: i32 = 12; pub const IC_GOLD: i32 = 13; pub const IC_WOOD: i32 = 14; pub const IC_FOOD: i32 = 15;
pub const IC_KNIGHT: i32 = 16; pub const IC_CATAPULT: i32 = 17; pub const IC_CLERIC: i32 = 18; pub const IC_MILL: i32 = 19; pub const IC_SMITH: i32 = 20;
pub const IC_STABLE: i32 = 21; pub const IC_CHURCH: i32 = 22; pub const IC_REPAIR: i32 = 23;
/// The last three follow the RS_* order.
pub const IC_WEAPON: i32 = 24; pub const IC_ARMOR: i32 = 25; pub const IC_ARROW: i32 = 26;

/// a/8 darker.
fn dim(c: u32, a: i32) -> u32 {
    let a = a as u32;
    let r = (c >> 16 & 255) * (8 - a) / 8; let g = (c >> 8 & 255) * (8 - a) / 8; let b = (c & 255) * (8 - a) / 8;
    r << 16 | g << 8 | b
}
/// t8/8 of b.
fn mix(a: u32, b: u32, t8: i32) -> u32 {
    let t = t8 as u32;
    let r = ((a >> 16 & 255) * (8 - t) + (b >> 16 & 255) * t) / 8;
    let g = ((a >> 8 & 255) * (8 - t) + (b >> 8 & 255) * t) / 8;
    let bl = ((a & 255) * (8 - t) + (b & 255) * t) / 8;
    r << 16 | g << 8 | bl
}
fn hash2(x: u32, y: u32) -> u32 {
    let mut h = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^ (h >> 16)
}
pub fn r_team(owner: i32, shade: usize) -> u32 {
    const K: [u32; 3] = [0x3a6fe0, 0x1f3f94, 0x8fb4ff]; const M: [u32; 3] = [0xd23c34, 0x7e1d1a, 0xff9078];
    if owner == 1 { M[shade] } else { K[shade] }
}
pub fn text_w(s: &str) -> i32 { s.len() as i32 * 8 }

const B_PEASANT: [&[u8; 16]; 13] = [
    b"................", b".....kkkkkk.....", b"....k111111k....", b"...k11311112k...", b"...kkkkkkkkkk...", b"....kssssssk....", b"....kssssssk....",
    b"....kSssssSk....", b".....kkssskk....", b"...kkbbbbbbkk...", b"..kssbbBBbbssk..", b"..kssbbbbbbssk..", b"...kkbbBBbbkk..." ];
const B_FOOTMAN: [&[u8; 16]; 13] = [
    b"................", b"......kkkk......", b"....kkggggkk....", b"...kgggggggGk...", b"...kggggggGGk...", b"...kgsssssgGk...", b"...kgsssssgGk...",
    b"....kssSSsGk....", b"...kkgggggGkk...", b"..kgg1111112Gk..", b".kgg111331112ggk", b".kgg111111112ggk", b"..kkgg2222ggkk.." ];
const B_ARCHER: [&[u8; 16]; 13] = [
    b"................", b".....kkkkkk.....", b"....kGGGGGGk....", b"...kGGGGGGGGk...", b"...kGGssssGGk...", b"...kGGssssGGk...", b"....kGsSSsGk....",
    b"....kkGGGGkk....", b"...kkaaaaaakk...", b"..kssaa11aassk..", b"..kssaa11aassk..", b"...kkaa11aakk...", b"....kaaaaaak...." ];

const B_CLERIC: [&[u8; 16]; 13] = [
    b"................", b".....kkkkkk.....", b"....kwwwwwwk....", b"...kwwwwwwwwk...", b"...kwssssssk....", b"...kwsSssSsk....", b"....kwssssk.....",
    b"....kkwwwwkk....", b"...kwww11wwwk...", b"..kwwww33wwwwk..", b"..kwwww11wwwwk..", b"..kwwww11wwwwk..", b"..kkwwwwwwwwkk.." ];

const MINI_T: [u32; 5] = [0x3d7a2e, 0x1d4a22, 0x2a5fa8, 0x808088, 0x3d7a2e];

const ARROW: [&[u8; 12]; 19] = [
    b"X           ", b"XX          ", b"X.X         ", b"X..X        ", b"X...X       ", b"X....X      ", b"X.....X     ", b"X......X    ", b"X.......X   ", b"X........X  ",
    b"X.....XXXXX ", b"X..X..X     ", b"X.X X..X    ", b"XX  X..X    ", b"X    X..X   ", b"     X..X   ", b"      X..X  ", b"      X..X  ", b"       XX   " ];

pub struct Renderer {
    pub fb: Vec<u32>,
    cx0: i32, cy0: i32, cx1: i32, cy1: i32,
    t_grass: [[u32; 256]; 4], t_tree: [[u32; 256]; 4], t_water: [[u32; 256]; 4], t_rock: [[u32; 256]; 4], t_stump: [u32; 256],
}

fn tput(t: &mut [u32; 256], x: i32, y: i32, c: u32) { if (x as u32) < 16 && (y as u32) < 16 { t[(y * 16 + x) as usize] = c; } }
fn tdisc(t: &mut [u32; 256], cx: i32, cy: i32, r: i32, c: u32) {
    for y in -r..=r { for x in -r..=r { if x * x + y * y <= r * r + r / 2 { tput(t, cx + x, cy + y, c); } } }
}
fn make_grass(t: &mut [u32; 256], v: i32) {
    for y in 0..16 { for x in 0..16 {
        let h = hash2((x + v * 31) as u32, (y + v * 17) as u32); let mut c = 0x4b8d3b;
        if h & 15 == 0 { c = 0x3f7d32; } else if h & 15 == 1 { c = 0x5a9c46; } else if h & 63 == 2 { c = 0x6aaa52; }
        t[(y * 16 + x) as usize] = c;
    } }
    if v == 1 { for (x, y) in [(4, 5), (5, 4), (5, 5), (11, 11), (12, 10)] { tput(t, x, y, 0x3a7030); } }
    if v == 2 { tput(t, 10, 4, 0xe8e060); tput(t, 3, 12, 0xf0f0f0); }
}
fn make_tree(t: &mut [u32; 256], v: i32) {
    for y in 0..16 { for x in 0..16 { t[(y * 16 + x) as usize] = if hash2(x as u32, y as u32) & 7 == 0 { 0x2c6428 } else { 0x356e2e }; } }
    for y in 11..16 { tput(t, 7, y, 0x4a2e14); tput(t, 8, y, 0x6b4423); }
    let (ox, oy) = (v & 1, v >> 1);
    tdisc(t, 8 + ox, 6 + oy, 7, 0x14381c); tdisc(t, 8 + ox, 6 + oy, 6, 0x1f5a28);
    tdisc(t, 7 + ox, 5 + oy, 4, 0x2b7a34); tdisc(t, 6 + ox, 4 + oy, 2, 0x44a04a);
    for y in 0..16 { for x in 0..16 {
        if hash2((x + 9) as u32, (y as u32).wrapping_add(v as u32 * 5)) & 15 == 0 && t[(y * 16 + x) as usize] == 0x2b7a34 { t[(y * 16 + x) as usize] = 0x235f2a; }
    } }
}
fn make_water(t: &mut [u32; 256], f: i32) {
    for y in 0..16 { for x in 0..16 {
        let mut c = 0x2a5fa8; let w = (x + y * 3 + f * 4) & 15;
        if w == 0 || w == 1 { c = 0x3b78c8; }
        if w == 0 && ((x * 7 + y) & 3) == 0 { c = 0x7fb0e8; }
        if ((x + f * 2) & 7) == 3 && (y & 3) == 1 { c = 0x4a88d4; }
        t[(y * 16 + x) as usize] = c;
    } }
}
fn make_rock(t: &mut [u32; 256], v: i32) {
    for y in 0..16 { for x in 0..16 { t[(y * 16 + x) as usize] = if hash2(x as u32, (y + 40) as u32) & 7 == 0 { 0x4d4d56 } else { 0x5a5a64 }; } }
    let px = 7 + (v & 1); let top = 1 + (v >> 1);
    for y in top..16 {
        let half = (y - top) * 7 / 14 + 1;
        for x in px - half..=px + half {
            let mut c = if x < px { 0x9a9aa6 } else { 0x6c6c78 };
            if y < top + 4 { c = if x < px { 0xf0f0f8 } else { 0xc8c8d8 }; }
            if x == px - half || x == px + half { c = 0x38383f; }
            tput(t, x, y, c);
        }
    }
    for x in 0..16 { tput(t, x, 15, 0x3a3a42); }
}

impl Renderer {
    pub fn new() -> Box<Renderer> {
        let mut r = Box::new(Renderer { fb: vec![0; (SCR_W * SCR_H) as usize], cx0: 0, cy0: 0, cx1: SCR_W, cy1: SCR_H,
            t_grass: [[0; 256]; 4], t_tree: [[0; 256]; 4], t_water: [[0; 256]; 4], t_rock: [[0; 256]; 4], t_stump: [0; 256] });
        for v in 0..4 { make_grass(&mut r.t_grass[v], v as i32); make_tree(&mut r.t_tree[v], v as i32); make_water(&mut r.t_water[v], v as i32); make_rock(&mut r.t_rock[v], v as i32); }
        r.t_stump = r.t_grass[0];
        tdisc(&mut r.t_stump, 8, 9, 3, 0x5a3a1c); tdisc(&mut r.t_stump, 8, 8, 2, 0xa07848); tput(&mut r.t_stump, 8, 8, 0x80583a);
        r
    }

    // ---- primitives (all clipped to the current clip rectangle) ----
    pub fn clip(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) { self.cx0 = x0; self.cy0 = y0; self.cx1 = x1; self.cy1 = y1; }
    pub fn noclip(&mut self) { self.cx0 = 0; self.cy0 = 0; self.cx1 = SCR_W; self.cy1 = SCR_H; }
    pub fn pixel(&mut self, x: i32, y: i32, c: u32) { if x >= self.cx0 && y >= self.cy0 && x < self.cx1 && y < self.cy1 { self.fb[(y * SCR_W + x) as usize] = c; } }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        let (mut x, mut y, mut x1, mut y1) = (x, y, x + w, y + h);
        if x < self.cx0 { x = self.cx0; } if y < self.cy0 { y = self.cy0; } if x1 > self.cx1 { x1 = self.cx1; } if y1 > self.cy1 { y1 = self.cy1; }
        for j in y..y1 { for i in x..x1 { self.fb[(j * SCR_W + i) as usize] = c; } }
    }
    pub fn hline(&mut self, x: i32, y: i32, w: i32, c: u32) { self.rect(x, y, w, 1, c); }
    pub fn vline(&mut self, x: i32, y: i32, h: i32, c: u32) { self.rect(x, y, 1, h, c); }
    pub fn boxr(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) { self.hline(x, y, w, c); self.hline(x, y + h - 1, w, c); self.vline(x, y, h, c); self.vline(x + w - 1, y, h, c); }
    pub fn line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, c: u32) {
        let dx = (x1 - x0).abs(); let sx = if x0 < x1 { 1 } else { -1 }; let dy = -(y1 - y0).abs(); let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.pixel(x0, y0, c); if x0 == x1 && y0 == y1 { break; }
            let e2 = 2 * err;
            if e2 >= dy { err += dy; x0 += sx; }
            if e2 <= dx { err += dx; y0 += sy; }
        }
    }
    pub fn disc(&mut self, cx: i32, cy: i32, r: i32, c: u32) { for y in -r..=r { for x in -r..=r { if x * x + y * y <= r * r { self.pixel(cx + x, cy + y, c); } } } }
    /// Darken a region (amount 0..8, 8 = black).
    pub fn shade(&mut self, x: i32, y: i32, w: i32, h: i32, a: i32) {
        let (mut x, mut y, mut x1, mut y1) = (x, y, x + w, y + h);
        if x < self.cx0 { x = self.cx0; } if y < self.cy0 { y = self.cy0; } if x1 > self.cx1 { x1 = self.cx1; } if y1 > self.cy1 { y1 = self.cy1; }
        for j in y..y1 { for i in x..x1 { let p = (j * SCR_W + i) as usize; self.fb[p] = dim(self.fb[p], a); } }
    }

    // ---- text: Terminus 8x16; `y` is the top of the capitals, the glyph box starts 2 rows above ----
    fn glyph(&mut self, x: i32, y: i32, ch: u8, c: u32, sc: i32) {
        let ch = if !(32..=126).contains(&ch) { b'?' } else { ch };
        let g = &terminus::N16[(ch - 32) as usize];
        let y = y - 2 * sc;
        for col in 0..8 { for row in 0..16 { if g[row as usize] & (0x8000 >> col) != 0 {
            if sc == 1 { self.pixel(x + col, y + row, c); } else { self.rect(x + col * sc, y + row * sc, sc, sc, c); }
        } } }
    }
    pub fn text(&mut self, x: i32, y: i32, s: &str, c: u32) { let mut x = x; for b in s.bytes() { self.glyph(x, y, b, c, 1); x += 8; } }
    pub fn text_shadow(&mut self, x: i32, y: i32, s: &str, c: u32) { self.text(x + 1, y + 1, s, 0x101018); self.text(x, y, s, c); }
    pub fn text_big(&mut self, x: i32, y: i32, s: &str, c: u32, sc: i32) {
        let mut xx = x;
        for b in s.bytes() { self.glyph(xx + sc, y + sc, b, 0x101018, sc); xx += 8 * sc; }
        xx = x;
        for b in s.bytes() { self.glyph(xx, y, b, c, sc); xx += 8 * sc; }
    }
    pub fn text_center(&mut self, cx: i32, y: i32, s: &str, c: u32) { self.text_shadow(cx - text_w(s) / 2, y, s, c); }
    pub fn panel(&mut self, x: i32, y: i32, w: i32, h: i32, sunken: bool) {
        self.rect(x, y, w, h, COL_PANEL);
        let (a, b) = if sunken { (COL_PANEL_LO, COL_PANEL_HI) } else { (COL_PANEL_HI, COL_PANEL_LO) };
        self.hline(x, y, w, a); self.vline(x, y, h, a); self.hline(x, y + h - 1, w, b); self.vline(x + w - 1, y, h, b);
    }
    /// st: 0 normal, 1 hover, 2 pressed/selected, 3 disabled.
    pub fn button(&mut self, x: i32, y: i32, w: i32, h: i32, st: i32) {
        let face = match st { 1 => 0x3c4560, 2 => 0x1c2230, 3 => 0x23262e, _ => 0x2f3648 };
        self.rect(x, y, w, h, face);
        let hi = match st { 2 => COL_PANEL_LO, 3 => 0x3a3d46, _ => 0x7a86a4 }; let lo = if st == 2 { 0x7a86a4 } else { COL_PANEL_LO };
        self.hline(x, y, w, hi); self.vline(x, y, h, hi); self.hline(x, y + h - 1, w, lo); self.vline(x + w - 1, y, h, lo);
    }

    // ---- units ----
    fn pal(ch: u8, owner: i32, tint: bool) -> u32 {
        let m = owner == 1;
        let c = match ch {
            b'k' => 0x1c1410,
            b's' => if m { 0x73ad52 } else { 0xe8b88a }, b'S' => if m { 0x4f823a } else { 0xc08a60 },
            b'g' => if m { 0x6a5560 } else { 0xc4ccd8 }, b'G' => if m { 0x3e2f3a } else { 0x6c7684 },
            b'b' => if m { 0x6b4a34 } else { 0x9c6a38 }, b'B' => if m { 0x45301f } else { 0x6a4424 },
            b'a' => if m { 0x5a3a3a } else { 0x5f8a4a },
            b'w' => if m { 0x5a4a3a } else { 0xe8e4d8 },
            b'1' => r_team(owner, 0), b'2' => r_team(owner, 1), b'3' => r_team(owner, 2),
            _ => 0xff00ff,
        };
        if tint { mix(c, 0xffffff, 6) } else { c }
    }
    fn blit_body(&mut self, rows: &[&[u8; 16]; 13], x: i32, y: i32, owner: i32, up: bool, flash: bool) {
        for j in 0..13 { for i in 0..16 {
            let ch = rows[j][i]; if ch == b'.' { continue; }
            let mut c = Self::pal(ch, owner, flash);
            if up && (2..=7).contains(&j) && (ch == b's' || ch == b'S') { c = if flash { 0xffffff } else if owner != 0 { 0x2a1818 } else { 0x5a3a20 }; }   // back of the head: hair
            self.pixel(x + i as i32, y + j as i32, c);
        } }
    }
    fn sword(&mut self, hx: i32, hy: i32, tx: i32, ty: i32, col: u32) { self.line(hx, hy, tx, ty, 0x40454f); self.line(hx, hy, tx, ty, col); self.pixel(tx, ty, 0xffffff); }

    /// Catapult: a wheeled frame and a throwing arm that snaps forward after each shot.
    fn draw_catapult(&mut self, e: &Ent, x: i32, y: i32) {
        let left = e.face >= 5; let d = if left { -1 } else { 1 }; let m = e.owner == 1; let flash = e.flash > 0;
        let wood = if flash { 0xffffff } else if m { 0x4a3020 } else { 0x8a5a2a }; let dk = if m { 0x2a1a10 } else { 0x5a3a1c };
        self.shade(x + 1, y + 14, 14, 2, 3);
        self.rect(x + 1, y + 9, 14, 3, wood); self.hline(x + 1, y + 11, 14, dk);
        for k in 0..2 { let wx = x + 3 + k * 9; self.disc(wx, y + 13, 2, 0x2a1a10); self.pixel(wx, y + 13, 0x9a9aa4); }
        self.vline(x + 7, y + 5, 5, wood); self.vline(x + 8, y + 5, 5, dk);
        let t = STAT[E_CATAPULT as usize].cd - e.cooldown; let fired = e.cooldown > 0 && t < 10;
        let ax = x + 8 + if fired { d * 6 } else { -d * 6 }; let ay = if fired { y + 1 } else { y + 7 };
        self.line(x + 8, y + 9, ax, ay, wood); self.line(x + 8, y + 10, ax, ay + 1, dk);
        if !fired { self.disc(ax, ay - 1, 1, 0x7a7a84); }
        self.rect(x + if left { 11 } else { 2 }, y + 7, 3, 3, r_team(e.owner, 0));   // team banner
    }
    /// Knight: a horse (Kingdom) or a wolf (Marauders) with the rider on top.
    fn draw_mount(&mut self, e: &Ent, x: i32, y: i32, phase: i32) {
        let m = e.owner == 1; let left = e.face >= 5; let f = e.face; let side = !(f == 0 || f == 4);
        let hide = if e.flash != 0 { 0xffffff } else if m { 0x6a6a72 } else { 0x8a5a30 }; let dk = if m { 0x3a3a42 } else { 0x5a3a1c };
        self.shade(x + 1, y + 15, 14, 1, 3);
        if side {
            self.rect(x + 2, y + 9, 12, 4, hide); self.hline(x + 2, y + 12, 12, dk);
            let hx = if left { x + 1 } else { x + 12 }; self.rect(hx, y + 6, 3, 4, hide); self.pixel(if left { hx } else { hx + 2 }, y + 9, dk);   // head
            if m { self.pixel(if left { hx } else { hx + 2 }, y + 5, dk); self.pixel(if left { x + 15 } else { x }, y + 9, hide); }            // ears, tail
            else { self.vline(if left { x + 14 } else { x + 1 }, y + 9, 4, dk); }                                                               // tail
            let a = if phase != 0 { 1 } else { 0 };
            self.vline(x + 3 + a, y + 13, 3, dk); self.vline(x + 6 - a, y + 13, 3, dk); self.vline(x + 10 + a, y + 13, 3, dk); self.vline(x + 12 - a, y + 13, 3, dk);
        } else {
            self.rect(x + 5, y + 8, 6, 6, hide); self.vline(x + 5, y + 13, 3 - phase, dk); self.vline(x + 10, y + 13, 2 + phase, dk);
            if f == 4 { self.rect(x + 6, y + 11, 4, 4, hide); self.pixel(x + 6, y + 12, 0x101010); self.pixel(x + 9, y + 12, 0x101010); }
        }
    }

    pub fn draw_unit(&mut self, e: &Ent, ox: i32, oy: i32, tick: i32) {
        let (cx, cy) = e.center();
        let (x, y) = (cx - 8 - ox, cy - 11 - oy);
        if e.typ == E_CATAPULT { self.draw_catapult(e, x, y); return; }
        let owner = e.owner; let f = e.face; let mv = e.mv;
        let view = if f == 0 || f == 1 || f == 7 { 1 } else if f == 2 || f == 6 { 2 } else { 0 };   // 0 down, 1 up, 2 side
        let left = f >= 5;
        let phase = if mv { (e.prog / 40 + (f & 1)) & 1 } else { 0 };
        let bob = if mv && phase != 0 { -1 } else { 0 };
        let flash = e.flash > 0;
        for i in -5i32..=5 { let w = 5 - i.abs() / 2 - 2; if w >= 0 { self.shade(x + 8 + i, y + 14, 1, 1, 3); } }
        self.shade(x + 4, y + 15, 8, 1, 3);
        let mut leg = match e.typ { E_PEASANT => 0x5a3a1c, E_FOOTMAN => 0x454c58, E_CLERIC => 0xb8b4a8, _ => 0x3a4a2a };
        if owner == 1 { leg = dim(leg, 2); }
        let mut y = y;
        if e.typ == E_KNIGHT { self.draw_mount(e, x, y, phase); y -= 5; }
        else if view == 2 {
            let a = if mv { if phase != 0 { 5 } else { 8 } } else { 6 }; let b = if mv { if phase != 0 { 9 } else { 7 } } else { 8 };
            self.rect(x + a, y + 13, 2, 2, leg); self.rect(x + b, y + 13, 2, 2, leg); self.pixel(x + a, y + 15, 0x1c1410); self.pixel(x + b + 1, y + 15, 0x1c1410);
        } else {
            let la = if mv && phase != 0 { 2 } else { 1 }; let lb = if mv && phase == 0 { 2 } else { 1 };
            self.rect(x + 5, y + 13, 2, la + 1, leg); self.rect(x + 9, y + 13, 2, lb + 1, leg);
            self.hline(x + 5, y + 13 + la + 1, 2, 0x1c1410); self.hline(x + 9, y + 13 + lb + 1, 2, 0x1c1410);
        }
        let by = y + bob;
        let body = match e.typ { E_PEASANT => &B_PEASANT, E_FOOTMAN | E_KNIGHT => &B_FOOTMAN, E_CLERIC => &B_CLERIC, _ => &B_ARCHER };
        let st = &STAT[e.typ as usize];
        let swing = if e.cooldown > 0 && st.cd - e.cooldown < 8 { st.cd - e.cooldown } else { -1 };
        let hx = x + if view == 2 { if left { 4 } else { 11 } } else { 12 }; let hy = by + 9;
        let dir = if left { -1 } else { 1 };
        if e.typ == E_KNIGHT {                                            // lance
            let up = swing >= 0 && swing < 4; let ty = if up { hy - 8 } else { hy - 3 };
            self.line(hx, hy, hx + dir * 6, ty, if flash { 0xffffff } else { 0xc8a070 }); self.pixel(hx + dir * 6, ty, 0xffffff);
            self.rect(x + 7, by, 2, 2, r_team(owner, 2));                 // plume
        } else if e.typ == E_CLERIC {                                     // staff with a glowing tip
            let sx = if view == 2 { hx + dir } else { x + 13 };
            self.vline(sx, by + 3, 12, 0x7a5a2a);
            let mut glow = if owner != 0 { 0x80ff60 } else { 0xfff0a0 }; if e.cooldown > 8 { glow = 0xffffff; }
            self.pixel(sx, by + 2, glow); self.pixel(sx - 1, by + 3, glow); self.pixel(sx + 1, by + 3, glow);
        } else if e.typ == E_FOOTMAN {
            let sx = if view == 2 { if left { x + 10 } else { x + 3 } } else { x + 1 };
            self.rect(sx, by + 8, 4, 5, r_team(owner, 1)); self.rect(sx + 1, by + 9, 2, 3, r_team(owner, 2)); self.boxr(sx, by + 8, 4, 5, 0x1c1410);
            let (mut tx, mut ty) = (hx + dir, hy - 7);
            if swing >= 0 {
                if swing < 3 { tx = hx - dir * 3; ty = hy - 6; }
                else if swing < 6 { tx = hx + if view == 2 { dir * 7 } else { 2 }; ty = hy + if view == 2 { -1 } else if view != 0 { -7 } else { 5 }; }
                else { tx = hx + dir * 5; ty = hy + 3; }
            }
            self.sword(hx, hy, tx, ty, if flash { 0xffffff } else { 0xd8dee8 });
            self.pixel(hx, hy, 0xa07030);
        } else if e.typ == E_ARCHER {
            let bx = if view == 2 { hx + dir * 2 } else { x + 14 };
            self.line(bx, by + 4, bx + dir, by + 8, 0x7a4a20); self.line(bx + dir, by + 8, bx, by + 12, 0x7a4a20);
            let pull = swing >= 0 && swing < 5; let po = if pull { dir * 2 } else { 0 };
            self.line(bx, by + 4, bx - po, by + 8, 0xe0e0d0); self.line(bx - po, by + 8, bx, by + 12, 0xe0e0d0);
            if pull { self.line(bx - dir * 2, by + 8, bx + dir * 3, by + 8, 0xc8a060); }
            self.rect(x + if view == 1 { 6 } else { 3 }, by + 7, 2, 4, 0x5a3a1c);   // quiver
        } else {                                                        // peasant tool and load
            let work = (e.order == O_HARVEST && e.task == H_WORK) || e.order == O_BUILD || (e.order == O_REPAIR && !e.mv) || (e.cooldown > 0 && STAT[0].cd - e.cooldown < 8);
            let ph = if work { (tick / 3 + e.anim) & 3 } else { 0 };
            let tx = hx + dir * if work { if ph == 2 { 5 } else if ph == 1 { 2 } else { -2 } } else { 1 };
            let ty = hy - if work { if ph == 2 { 1 } else if ph == 3 { 3 } else { 6 } } else { 5 };
            self.line(hx, hy, tx, ty, 0x6a4424); self.rect(tx - 1, ty - 1, 3, 2, 0xb0b8c4);
            if e.carry != 0 {
                if e.carry_type == 0 { self.rect(x + 5, by + 10, 6, 4, 0x8a6a30); self.rect(x + 6, by + 11, 4, 2, 0xf0c040); }
                else { self.rect(x + 3, by + 6, 10, 3, 0x6b4423); self.rect(x + 3, by + 6, 2, 3, 0xc8a070); self.hline(x + 4, by + 7, 8, 0x4a2e14); }
            }
        }
        self.blit_body(body, x, by, owner, view == 1, flash);
        if view == 0 { self.pixel(x + 6, by + 6, 0x101010); self.pixel(x + 9, by + 6, 0x101010); }
        else if view == 2 { self.pixel(x + if left { 5 } else { 10 }, by + 6, 0x101010); }
        if owner == 1 && e.typ != E_ARCHER && e.typ != E_CLERIC { for (a, b) in [(4, 3), (3, 2), (11, 3), (12, 2)] { self.pixel(x + a, by + b, 0xe8e0c8); } }   // horns
        if owner == 1 && e.typ == E_ARCHER { self.pixel(x + 4, by + 2, 0xe8e0c8); self.pixel(x + 11, by + 2, 0xe8e0c8); }
    }

    // ---- buildings: drawn at screen x,y (top-left), size from STAT ----
    fn brick(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32, line: u32) {
        self.rect(x, y, w, h, c);
        let mut j = 0;
        while j < h {
            self.hline(x, y + j, w, line);
            let mut i = ((j / 4) & 1) * 4;
            while i < w { self.vline(x + i, y + j, 4, line); i += 8; }
            j += 4;
        }
    }
    fn roof(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32, dk: u32, lt: u32) {
        for j in 0..h {
            let ins = (h - 1 - j) * w / (h * 2);
            self.rect(x + ins, y + j, w - 2 * ins, 1, if (j & 3) == 3 { dk } else { c });
            self.pixel(x + ins, y + j, lt); self.pixel(x + w - 1 - ins, y + j, dk);
        }
    }
    /// `cons` = construction percent (100 = finished).
    pub fn building(&mut self, typ: i32, o: i32, x: i32, y: i32, cons: i32, flash: bool) {
        let (t0, t1, t2) = (r_team(o, 0), r_team(o, 1), r_team(o, 2));
        let (w, h) = (STAT[typ as usize].w * 16, STAT[typ as usize].h * 16); let m = o == 1;
        let wall = if m { 0x5a3e30 } else { 0xb4aca0 }; let wall2 = if m { 0x3e2a20 } else { 0x8a8478 }; let wood = if m { 0x3a2418 } else { 0x7a5230 };
        if cons < 100 {                                              // scaffolding while building
            self.rect(x + 2, y + h - 6, w - 4, 6, 0x6b5a3a);
            let hh = (h - 8) * cons / 100 + 6;
            self.rect(x + 3, y + h - hh, w - 6, hh - 4, mix(wall, 0x6b4423, 3));
            let mut i = 3; while i < w - 3 { self.vline(x + i, y + h - hh - 4, hh + 2, 0x8a6a3a); i += 8; }
            self.hline(x + 2, y + h - hh - 2, w - 4, 0xa07a40);
            if cons < 60 { let mut i = 0; while i < w { self.pixel(x + i + 2, y + h - 3, 0x3a2a18); i += 6; } return; }
        }
        match typ {
            E_HALL => {
                self.brick(x + 3, y + 18, w - 6, h - 18, wall, wall2); self.boxr(x + 3, y + 18, w - 6, h - 18, 0x1c1410);
                self.roof(x, y + 2, w, 18, t0, t1, t2); self.hline(x, y + 20, w, 0x1c1410);
                self.rect(x + 20, y + 30, 8, 18, 0x2a1a10); self.rect(x + 21, y + 31, 6, 17, wood); self.pixel(x + 25, y + 40, COL_GOLD);
                self.rect(x + 8, y + 26, 6, 6, 0xf0d870); self.boxr(x + 8, y + 26, 6, 6, 0x1c1410); self.rect(x + 34, y + 26, 6, 6, 0xf0d870); self.boxr(x + 34, y + 26, 6, 6, 0x1c1410);
                self.vline(x + 24, if y - 6 < 0 { y } else { y - 6 }, 10, 0x2a1a10); self.rect(x + 25, y - 6, 8, 5, t0); self.hline(x + 25, y - 6, 8, t2);
                if m { let mut i = 4; while i < w - 4 { self.pixel(x + i, y + 1, 0xe8e0c8); self.pixel(x + i, y, 0xe8e0c8); i += 8; } }
            }
            E_FARM => {
                if !m { self.rect(x + 1, y + 14, 30, 17, 0x7a5a2a); for i in 0..4 { self.hline(x + 2, y + 17 + i * 4, 28, 0xc8a838); self.hline(x + 2, y + 18 + i * 4, 28, 0x8a9a30); } }
                else { self.rect(x + 1, y + 14, 30, 17, 0x3a2a24); for i in 0..4 { self.hline(x + 2, y + 17 + i * 4, 28, 0x8a4a30); self.hline(x + 2, y + 18 + i * 4, 28, 0x5a2a20); } }
                self.rect(x + 8, y + 5, 16, 11, wall); self.boxr(x + 8, y + 5, 16, 11, 0x1c1410); self.roof(x + 5, y, 22, 8, t0, t1, t2); self.rect(x + 14, y + 9, 4, 7, 0x2a1a10);
            }
            E_BARRACKS => {
                self.brick(x + 3, y + 14, w - 6, h - 14, wall2, 0x2a2018); self.boxr(x + 3, y + 14, w - 6, h - 14, 0x1c1410);
                self.rect(x, y + 6, w, 10, t1); self.hline(x, y + 6, w, t0); self.hline(x, y + 15, w, 0x1c1410);
                let mut i = 4; while i < w - 4 { self.rect(x + i, y + 4, 4, 4, wall); self.hline(x + i, y + 4, 4, 0x1c1410); i += 8; }
                self.rect(x + 18, y + 28, 12, 20, 0x2a1a10); self.rect(x + 19, y + 29, 10, 19, wood);
                self.line(x + 8, y + 22, x + 14, y + 32, 0xd8dee8); self.line(x + 14, y + 22, x + 8, y + 32, 0xd8dee8); self.rect(x + 7, y + 21, 3, 2, COL_GOLD);
                self.line(x + 34, y + 22, x + 40, y + 32, 0xd8dee8); self.line(x + 40, y + 22, x + 34, y + 32, 0xd8dee8);
            }
            E_TOWER => {
                self.brick(x + 6, y + 8, 20, 24, wall, wall2); self.boxr(x + 6, y + 8, 20, 24, 0x1c1410);
                let mut i = 6; while i < 26 { self.rect(x + i, y + 3, 4, 6, wall); self.boxr(x + i, y + 3, 4, 6, 0x1c1410); i += 6; }
                self.rect(x + 5, y + 8, 22, 3, t1); self.hline(x + 5, y + 8, 22, t0);
                self.rect(x + 14, y + 14, 4, 7, 0x101018); self.rect(x + 13, y + 24, 6, 8, 0x2a1a10);
                self.vline(x + 16, y - 4, 7, 0x2a1a10); self.rect(x + 17, y - 4, 6, 4, t0);
                if m { self.pixel(x + 6, y + 2, 0xe8e0c8); self.pixel(x + 25, y + 2, 0xe8e0c8); }
            }
            E_MILL => {                                                   // log store with a big saw blade
                self.rect(x + 2, y + 14, w - 4, h - 16, wood);
                let mut j = y + 16; while j < y + h - 2 { self.hline(x + 2, j, w - 4, 0x4a2e14); j += 4; }
                self.boxr(x + 2, y + 14, w - 4, h - 16, 0x1c1410); self.roof(x, y + 3, w, 12, t0, t1, t2);
                self.disc(x + 9, y + 23, 5, 0xb0b8c4); self.disc(x + 9, y + 23, 2, 0x5a5a64);
                for k in 0..8i32 { self.pixel(x + 9 + (if k < 4 { k - 2 } else { 5 - k }) * 2, y + 17 + (k & 3) * 4 - (k & 1), 0xe8eef8); }
                for k in 0..3 { self.rect(x + 17, y + 18 + k * 4, 12, 3, 0x8a5a2a); self.rect(x + 27, y + 18 + k * 4, 2, 3, 0xd8b078); }
            }
            E_SMITH => {                                                  // forge: chimney with smoke, anvil, glowing hearth
                self.brick(x + 2, y + 12, w - 4, h - 14, wall2, 0x2a2018); self.boxr(x + 2, y + 12, w - 4, h - 14, 0x1c1410);
                self.rect(x + 2, y + 9, w - 4, 4, t1); self.hline(x + 2, y + 9, w - 4, t0);
                self.rect(x + 22, y + 1, 6, 10, 0x6a6a74); self.boxr(x + 22, y + 1, 6, 10, 0x1c1410);
                self.disc(x + 25, y - 1, 2, 0x9a9aa4);
                self.rect(x + 5, y + 18, 9, 9, 0x2a1a10); self.rect(x + 6, y + 22, 7, 4, 0xff8030); self.hline(x + 6, y + 21, 7, 0xffd060);
                self.rect(x + 17, y + 22, 9, 3, 0x40454f); self.rect(x + 20, y + 25, 3, 4, 0x40454f);
            }
            E_STABLE => {                                                 // long barn with a hay loft
                self.rect(x + 2, y + 18, w - 4, h - 20, wood);
                let mut i = x + 4; while i < x + w - 4 { self.vline(i, y + 18, h - 20, mix(wood, 0x000000, 2)); i += 4; }
                self.boxr(x + 2, y + 18, w - 4, h - 20, 0x1c1410); self.roof(x, y + 4, w, 15, t0, t1, t2);
                self.rect(x + 18, y + 9, 12, 8, 0x2a1a10); self.rect(x + 19, y + 12, 10, 5, 0xe0c050);
                for k in 0..3 { self.rect(x + 6 + k * 14, y + 30, 8, 14, 0x2a1a10); self.line(x + 6 + k * 14, y + 30, x + 13 + k * 14, y + 43, wood); self.line(x + 13 + k * 14, y + 30, x + 6 + k * 14, y + 43, wood); }
            }
            E_CHURCH => {                                                 // nave with a steeple (a bone spire for the Marauders)
                self.brick(x + 4, y + 20, w - 8, h - 20, wall, wall2); self.boxr(x + 4, y + 20, w - 8, h - 20, 0x1c1410);
                self.roof(x + 2, y + 12, w - 4, 10, t0, t1, t2);
                self.rect(x + 19, y + 2, 10, 20, wall); self.boxr(x + 19, y + 2, 10, 20, 0x1c1410); self.roof(x + 17, y - 4, 14, 8, t0, t1, t2);
                self.rect(x + 21, y + 30, 6, 18, 0x2a1a10); self.disc(x + 24, y + 30, 3, 0x2a1a10);
                let gl = if m { 0x80ff60 } else { 0x80c0ff };
                self.rect(x + 22, y + 8, 4, 6, gl);
                self.rect(x + 9, y + 28, 4, 7, gl); self.rect(x + 35, y + 28, 4, 7, gl);
                if m { self.pixel(x + 18, y - 2, 0xe8e0c8); self.pixel(x + 29, y - 2, 0xe8e0c8); } else { self.vline(x + 24, y - 10, 6, COL_GOLD); self.hline(x + 22, y - 8, 5, COL_GOLD); }
            }
            E_MINE => {
                for j in 0..h - 6 {
                    let ins = (h - 6 - j) * w / (h * 3);
                    self.rect(x + ins, y + 6 + j, w - 2 * ins, 1, if j < 10 { 0x8a8a94 } else { 0x6a6a74 });
                    self.pixel(x + ins, y + 6 + j, 0x38383f); self.pixel(x + w - 1 - ins, y + 6 + j, 0x38383f);
                }
                self.rect(x + 18, y + 28, 12, 16, 0x1a1410); self.hline(x + 18, y + 28, 12, 0x5a3a1c);
                for i in 0..9u32 { let hh = hash2(i, 7); self.rect(x + 6 + (hh % 36) as i32, y + 16 + ((hh >> 8) % 24) as i32, 2, 2, if i & 1 != 0 { 0xf0c040 } else { 0xfff0a0 }); }
            }
            _ => {}
        }
        if flash { self.shade(x, y, w, h, 0); }
    }

    // ---- world rendering ----
    fn vis_at(g: &Game, pov: i32, tx: i32, ty: i32) -> i32 {
        if tx < 0 || ty < 0 || tx >= MAPW || ty >= MAPH { return 2; }
        if pov < 0 { 2 } else { g.vis[pov as usize][ti(tx, ty)] as i32 }
    }

    pub fn world(&mut self, g: &Game, camx: i32, camy: i32, tick: i32, pov: i32) {
        self.clip(0, 0, VIEW_W, VIEW_H);
        let (tx0, ty0) = (camx / TILE, camy / TILE);
        let mut ty = ty0;
        while ty <= ty0 + VIEW_H / TILE + 1 && ty < MAPH {
            let mut tx = tx0;
            while tx <= tx0 + VIEW_W / TILE + 1 && tx < MAPW {
                let i = ti(tx, ty); let (sx, sy) = (tx * TILE - camx, ty * TILE - camy);
                let h = hash2(tx as u32, ty as u32);
                let tex: [u32; 256] = match g.terrain[i] {
                    T_FOREST => self.t_tree[(h & 3) as usize],
                    T_WATER => self.t_water[((tick as u32 / 8 + (h & 3)) & 3) as usize],
                    T_ROCK => self.t_rock[(h & 3) as usize],
                    T_STUMP => self.t_stump,
                    _ => self.t_grass[if (h & 7) < 5 { 0 } else { ((h & 7) - 4) as usize }],
                };
                for j in 0..16 { for k in 0..16 { self.pixel(sx + k, sy + j, tex[(j * 16 + k) as usize]); } }
                if g.terrain[i] == T_WATER {                              // foam along the shore
                    for d in 0..4 {
                        let nx = tx + (d == 1) as i32 - (d == 3) as i32; let ny = ty + (d == 2) as i32 - (d == 0) as i32;
                        if nx < 0 || ny < 0 || nx >= MAPW || ny >= MAPH || g.terrain[ti(nx, ny)] == T_WATER { continue; }
                        let mut k = 0;
                        while k < 16 {
                            let a = (k + (h & 1) as i32) & 15;
                            if d == 0 { self.pixel(sx + a, sy, 0xd8ecf8); } if d == 2 { self.pixel(sx + a, sy + 15, 0xd8ecf8); }
                            if d == 1 { self.pixel(sx + 15, sy + a, 0xd8ecf8); } if d == 3 { self.pixel(sx, sy + a, 0xd8ecf8); }
                            k += 2;
                        }
                    }
                }
                tx += 1;
            }
            ty += 1;
        }
        // buildings and mines
        for e in g.ents.iter() {
            if !e.alive || !is_building(e.typ) { continue; }
            let (sx, sy) = (e.tx * TILE - camx, e.ty * TILE - camy);
            if sx + e.w * TILE < 0 || sy + e.h * TILE < 0 || sx > VIEW_W || sy > VIEW_H { continue; }
            let mut seen = false;
            'f: for y in e.ty..e.ty + e.h { for x in e.tx..e.tx + e.w { if Self::vis_at(g, pov, x, y) != 0 { seen = true; break 'f; } } }
            if !seen { continue; }
            let pct = if e.done { 100 } else { 100 - e.cons * 100 / STAT[e.typ as usize].time };
            self.building(e.typ, e.owner, sx, sy, pct, false);
            if e.flash != 0 {
                self.shade(sx, sy, e.w * 16, e.h * 16, 0);
                for k in 0..6u32 {
                    let a = hash2(k, tick as u32) % (e.w * 16) as u32; let b = hash2(tick as u32, k) % (e.h * 16) as u32;
                    self.pixel(sx + a as i32, sy + b as i32, 0xffe080);
                }
            }
        }
        // corpses, then units sorted by y
        for f in g.fx.iter() {
            if !f.alive || f.kind != FX_CORPSE { continue; }
            let (sx, sy) = (f.x - camx, f.y - camy);
            if Self::vis_at(g, pov, f.x / TILE, f.y / TILE) != 2 { continue; }
            let c = r_team(f.owner / 16, 1); let a = if f.ttl > 30 { 0 } else { (30 - f.ttl) / 6 };
            self.rect(sx - 6, sy + 1, 12, 4, dim(0x5a4a3a, a)); self.rect(sx - 3, sy, 6, 3, dim(c, a)); self.rect(sx - 7, sy + 1, 3, 2, dim(0xc8a080, a));
        }
        let mut order: Vec<(usize, i32)> = Vec::new();
        for (i, e) in g.ents.iter().enumerate() {
            if !e.alive || e.hidden || !is_unit(e.typ) { continue; }
            let (cx, cy) = e.center();
            if cx - camx < -16 || cx - camx > VIEW_W + 16 || cy - camy < -16 || cy - camy > VIEW_H + 16 { continue; }
            if Self::vis_at(g, pov, e.tx, e.ty) != 2 && !(e.mv && Self::vis_at(g, pov, e.nx, e.ny) == 2) { continue; }
            let mut k = order.len(); order.push((i, cy));
            while k > 0 && order[k - 1].1 > cy { order[k] = order[k - 1]; k -= 1; }
            order[k] = (i, cy);
        }
        for &(i, _) in order.iter() { self.draw_unit(&g.ents[i], camx, camy, tick); }
        // projectiles
        for p in g.proj.iter() {
            if !p.alive { continue; }
            let (x, y) = (p.x / 8 - camx, p.y / 8 - camy);
            let (dx, dy) = (p.tx - p.x / 8, p.ty - p.y / 8); let mut l = dx.abs() + dy.abs(); if l == 0 { l = 1; }
            let (ex, ey) = (x - dx * 4 / l, y - dy * 4 / l);
            if p.kind == 2 { self.disc(x + 1, y + 2, 2, 0x202028); self.disc(x, y - 3, 2, 0x7a7a84); self.pixel(x - 1, y - 4, 0xc0c0c8); }
            else if p.kind == 0 { self.line(ex, ey, x, y, 0xb08850); self.pixel(x, y, 0xffffff); } else { self.line(ex, ey, x, y, 0xffd060); self.pixel(x, y, 0xffffff); }
        }
        // effects
        for f in g.fx.iter() {
            if !f.alive { continue; }
            let (sx, sy) = (f.x - camx, f.y - camy);
            if f.kind == FX_PUFF {
                let mut r = 8 - f.ttl / 3; if r < 2 { r = 2; }
                self.disc(sx, sy - (14 - f.ttl) / 2, r, if f.ttl > 8 { 0x707078 } else { 0x9a9aa4 }); self.disc(sx + 2, sy - 3, r / 2, 0xe0803a);
            } else if f.kind == FX_HEAL {
                let r = (10 - f.ttl) / 2 + 2;
                for k in 0..6 { let a = (k * 21 + f.ttl * 3) % 16 - 8; self.pixel(sx + a * r / 8, sy - (10 - f.ttl) - (k & 1) * 3, if k & 1 != 0 { 0xa0ffa0 } else { 0xffffff }); }
                self.rect(sx - 1, sy - 12 + f.ttl / 2, 3, 1, 0x60ff60); self.rect(sx, sy - 13 + f.ttl / 2, 1, 3, 0x60ff60);
            } else if f.kind == FX_BLAST {
                let mut r = 9 - f.ttl * 2 / 3; if r < 2 { r = 2; }
                self.disc(sx, sy, r, if f.ttl > 6 { 0xffc040 } else { 0x8a7a6a }); self.disc(sx, sy, r / 2, if f.ttl > 6 { 0xffffff } else { 0x6a5a4a });
            } else if f.kind == FX_SPARK {
                self.pixel(sx, sy, 0xffffff);
                for (a, b) in [(-1, 0), (1, 0), (0, -1), (0, 1)] { self.pixel(sx + a, sy + b, 0xffe080); }
            }
        }
        // fog of war, drawn per pixel with a dithered edge towards brighter neighbours
        if pov >= 0 {
            let mut ty = ty0;
            while ty <= ty0 + VIEW_H / TILE + 1 && ty < MAPH {
                let mut tx = tx0;
                while tx <= tx0 + VIEW_W / TILE + 1 && tx < MAPW {
                    let l = Self::vis_at(g, pov, tx, ty);
                    if l != 2 {
                        let (sx, sy) = (tx * TILE - camx, ty * TILE - camy);
                        let nl = [Self::vis_at(g, pov, tx, ty - 1), Self::vis_at(g, pov, tx + 1, ty), Self::vis_at(g, pov, tx, ty + 1), Self::vis_at(g, pov, tx - 1, ty)];
                        let edge = (nl[0] > l) as i32 | ((nl[1] > l) as i32) << 1 | ((nl[2] > l) as i32) << 2 | ((nl[3] > l) as i32) << 3;
                        for j in 0..16 { for k in 0..16 {
                            let (px, py) = (sx + k, sy + j);
                            if px < self.cx0 || py < self.cy0 || px >= self.cx1 || py >= self.cy1 { continue; }
                            let mut d = 9;
                            if edge & 1 != 0 && j < d { d = j; } if edge & 2 != 0 && 15 - k < d { d = 15 - k; }
                            if edge & 4 != 0 && 15 - j < d { d = 15 - j; } if edge & 8 != 0 && k < d { d = k; }
                            if d == 0 && ((j + k) & 1) != 0 { continue; }
                            if d == 1 && ((j & 1) != 0 && (k & 1) != 0) { continue; }
                            let p = (py * SCR_W + px) as usize; let c = self.fb[p];
                            self.fb[p] = if l == 0 { if d == 0 { dim(c, 4) } else if d == 1 { dim(c, 6) } else { 0 } } else { mix(dim(c, 4), 0x10182c, 1) };
                        } }
                    }
                    tx += 1;
                }
                ty += 1;
            }
        }
        self.noclip();
    }

    pub fn selection(&mut self, g: &Game, camx: i32, camy: i32, sel: &[usize], hover: Option<usize>) {
        self.clip(0, 0, VIEW_W, VIEW_H);
        for k in 0..sel.len() + 1 {
            let Some(i) = (if k < sel.len() { Some(sel[k]) } else { hover }) else { continue };
            if !g.ents[i].alive { continue; }
            let e = &g.ents[i]; if e.hidden { continue; }
            let (mut cx, mut cy) = e.center(); cx -= camx; cy -= camy;
            let selected = k < sel.len();
            let col = if e.owner == 0 { 0x40ff60 } else if e.owner == 1 { 0xff4040 } else { 0xffe040 };
            if selected {
                if is_building(e.typ) {
                    let (x, y, w, h) = (e.tx * TILE - camx - 1, e.ty * TILE - camy - 1, e.w * TILE + 2, e.h * TILE + 2);
                    for c in 0..4 {
                        let ax = if c & 1 != 0 { x + w - 1 } else { x }; let ay = if c & 2 != 0 { y + h - 1 } else { y };
                        self.hline(if c & 1 != 0 { ax - 5 } else { ax }, ay, 6, col); self.vline(ax, if c & 2 != 0 { ay - 5 } else { ay }, 6, col);
                    }
                } else {
                    let r = 7;
                    for x in -r..=r {
                        let mut yy = 0; for y in 0..=4 { if x * x * 16 + y * y * 49 <= 49 * 16 { yy = y; } }
                        self.pixel(cx + x, cy + 3 + yy, col); self.pixel(cx + x, cy + 3 - yy, col);
                    }
                }
            }
            if selected || e.hp < e.maxhp {
                let b = is_building(e.typ);
                let w = if b { e.w * TILE - 4 } else { 14 }; let x = if b { e.tx * TILE - camx + 2 } else { cx - 7 }; let y = if b { e.ty * TILE - camy - 5 } else { cy - 17 };
                if e.typ == E_MINE { continue; }
                let mut fill = e.hp * w / e.maxhp; if fill < 1 { fill = 1; }
                let pc = e.hp * 100 / e.maxhp;
                let c = if pc > 60 { 0x40d040 } else if pc > 30 { 0xe0d030 } else { 0xe03030 };
                self.rect(x - 1, y - 1, w + 2, 4, 0x101018); self.rect(x, y, w, 2, 0x401818); self.rect(x, y, fill, 2, c);
            }
        }
        self.noclip();
    }

    pub fn ghost(&mut self, g: &Game, camx: i32, camy: i32, typ: i32, tx: i32, ty: i32, ok: bool, owner: i32) {
        self.clip(0, 0, VIEW_W, VIEW_H);
        let (sx, sy, w, h) = (tx * TILE - camx, ty * TILE - camy, STAT[typ as usize].w, STAT[typ as usize].h);
        self.building(typ, owner, sx, sy, 100, false);
        let c = if ok { 0x30e040 } else { 0xe03030 };
        for y in 0..h { for x in 0..w {
            let good = tx + x < MAPW && ty + y < MAPH && g.can_place(owner, typ, tx + x, ty + y);
            let cc = if good { 0x30e040 } else { 0xe03030 };
            for j in 0..16 { for k in 0..16 { if (j + k) & 1 != 0 { self.pixel(sx + x * 16 + k, sy + y * 16 + j, cc); } } }
            self.boxr(sx + x * 16, sy + y * 16, 16, 16, cc);
        } }
        self.boxr(sx - 1, sy - 1, w * 16 + 2, h * 16 + 2, c);
        self.noclip();
    }

    pub fn marker(&mut self, x: i32, y: i32, kind: i32, ttl: i32) {
        let r = 3 + (12 - ttl) / 2; let c = if kind == FX_MARK_ATK { 0xff4040 } else { 0x40ff60 };
        for a in -r..=r {
            let mut b = 0; while (b + 1) * (b + 1) + a * a <= r * r { b += 1; }
            self.pixel(x + a, y + b / 2, c); self.pixel(x + a, y - b / 2, c);
        }
    }

    pub fn minimap(&mut self, g: &Game, x: i32, y: i32, camx: i32, camy: i32, pov: i32) {
        self.rect(x - 2, y - 2, 132, 132, 0x101018);
        for ty in 0..MAPH { for tx in 0..MAPW {
            let l = Self::vis_at(g, pov, tx, ty); let mut c = 0;
            if l != 0 { c = MINI_T[g.terrain[ti(tx, ty)] as usize]; if l == 1 { c = dim(c, 3); } }
            self.rect(x + tx * 2, y + ty * 2, 2, 2, c);
        } }
        for e in g.ents.iter() {
            if !e.alive || e.hidden { continue; }
            if e.typ == E_MINE { if Self::vis_at(g, pov, e.tx, e.ty) != 0 { self.rect(x + e.tx * 2, y + e.ty * 2, 6, 6, 0xf0c040); } continue; }
            if e.owner != pov && pov >= 0 && Self::vis_at(g, pov, e.tx, e.ty) != 2 { continue; }
            let c = if e.owner == 0 { 0x70a0ff } else { 0xff5040 };
            if is_building(e.typ) { self.rect(x + e.tx * 2, y + e.ty * 2, e.w * 2, e.h * 2, c); } else { self.rect(x + e.tx * 2, y + e.ty * 2, 2, 2, c); }
        }
        self.clip(x, y, x + 128, y + 128);
        self.boxr(x + camx / 8, y + camy / 8, VIEW_W / 8, VIEW_H / 8, 0xffffff);
        self.noclip();
        self.hline(x - 2, y - 2, 132, COL_PANEL_LO); self.vline(x - 2, y - 2, 132, COL_PANEL_LO); self.hline(x - 2, y + 129, 132, COL_PANEL_HI); self.vline(x + 129, y - 2, 132, COL_PANEL_HI);
    }

    // ---- UI art ----
    pub fn portrait(&mut self, typ: i32, owner: i32, x: i32, y: i32, sc: i32) {
        let cl = (self.cx0, self.cy0, self.cx1, self.cy1);
        let at = |fb: &Vec<u32>, n: usize, j: usize| fb[(j / n) * SCR_W as usize + j % n];
        if is_unit(typ) {
            let mut e = Ent::zero(); e.alive = true; e.typ = typ; e.owner = owner; e.face = 4;
            // draw at 1x into a scratch area of the framebuffer's corner, then scale up by pixel replication
            self.clip(0, 0, 16, 16);
            let save: Vec<u32> = (0..256).map(|j| at(&self.fb, 16, j)).collect();
            self.rect(0, 0, 16, 16, 0x3a4a30);
            self.draw_unit(&e, 0, -3, 0);
            let img: Vec<u32> = (0..256).map(|j| at(&self.fb, 16, j)).collect();
            for j in 0..256 { self.fb[(j / 16) * SCR_W as usize + j % 16] = save[j]; }
            self.clip(cl.0, cl.1, cl.2, cl.3);
            for j in 0..16 { for i in 0..16 { self.rect(x + i * sc, y + j * sc, sc, sc, img[(j * 16 + i) as usize]); } }
        } else {
            let (w, h) = (STAT[typ as usize].w * 16, STAT[typ as usize].h * 16);
            self.clip(0, 0, 48, 48);
            let save: Vec<u32> = (0..48 * 48).map(|j| at(&self.fb, 48, j)).collect();
            self.rect(0, 0, 48, 48, 0x3a4a30); self.building(typ, owner, (48 - w) / 2, (48 - h) / 2, 100, false);
            let img: Vec<u32> = (0..48 * 48).map(|j| at(&self.fb, 48, j)).collect();
            for j in 0..48 * 48 { self.fb[(j / 48) * SCR_W as usize + j % 48] = save[j]; }
            self.clip(cl.0, cl.1, cl.2, cl.3);
            let mut j = 0; while j < 48 { let mut i = 0; while i < 48 { self.rect(x + i / 2 * sc, y + j / 2 * sc, sc, sc, img[(j * 48 + i) as usize]); i += 2; } j += 2; }
        }
    }

    /// 24x24 command icon.
    pub fn icon(&mut self, ic: i32, o: i32, x: i32, y: i32) {
        let t0 = r_team(o, 0);
        match ic {
            IC_MOVE => { for (a, b, c, d) in [(4, 18, 18, 4), (5, 18, 19, 4), (18, 4, 11, 5), (18, 4, 17, 11), (19, 4, 12, 5), (19, 4, 18, 11)] { self.line(x + a, y + b, x + c, y + d, 0x40e060); } }
            IC_STOP => { self.rect(x + 5, y + 5, 14, 14, 0xd03030); self.boxr(x + 5, y + 5, 14, 14, 0xffd0d0); self.rect(x + 9, y + 9, 6, 6, 0xffffff); }
            IC_ATTACK => {
                self.line(x + 5, y + 19, x + 18, y + 5, 0xe0e8f0); self.line(x + 6, y + 19, x + 19, y + 5, 0xa0a8b8); self.line(x + 18, y + 19, x + 5, y + 5, 0xe0e8f0); self.line(x + 19, y + 19, x + 6, y + 5, 0xa0a8b8);
                self.rect(x + 3, y + 17, 5, 2, 0xa07030); self.rect(x + 16, y + 17, 5, 2, 0xa07030);
            }
            IC_BUILD => { self.line(x + 6, y + 19, x + 16, y + 9, 0x8a5a2a); self.line(x + 7, y + 19, x + 17, y + 9, 0x8a5a2a); self.rect(x + 12, y + 4, 9, 6, 0x9aa0ac); self.boxr(x + 12, y + 4, 9, 6, 0x303540); }
            IC_CANCEL => { self.line(x + 5, y + 5, x + 19, y + 19, 0xe04040); self.line(x + 6, y + 5, x + 20, y + 19, 0xe04040); self.line(x + 19, y + 5, x + 5, y + 19, 0xe04040); self.line(x + 20, y + 5, x + 6, y + 19, 0xe04040); }
            IC_PEASANT => self.portrait(E_PEASANT, o, x + 4, y + 4, 1),
            IC_KNIGHT => self.portrait(E_KNIGHT, o, x + 4, y + 4, 1),
            IC_CATAPULT => self.portrait(E_CATAPULT, o, x + 4, y + 4, 1),
            IC_CLERIC => self.portrait(E_CLERIC, o, x + 4, y + 4, 1),
            IC_MILL => self.portrait(E_MILL, o, x, y, 1),
            IC_SMITH => self.portrait(E_SMITH, o, x, y, 1),
            IC_STABLE => self.portrait(E_STABLE, o, x, y, 1),
            IC_CHURCH => self.portrait(E_CHURCH, o, x, y, 1),
            IC_REPAIR => {
                self.line(x + 5, y + 19, x + 15, y + 9, 0x8a5a2a); self.line(x + 6, y + 19, x + 16, y + 9, 0x8a5a2a); self.rect(x + 13, y + 5, 8, 4, 0x9aa0ac); self.rect(x + 16, y + 9, 2, 3, 0x9aa0ac);
                self.rect(x + 3, y + 3, 5, 5, 0x40d040); self.rect(x + 5, y + 2, 1, 7, 0xffffff); self.rect(x + 2, y + 5, 7, 1, 0xffffff);
            }
            IC_WEAPON => { self.line(x + 6, y + 19, x + 18, y + 5, 0xe0e8f0); self.line(x + 7, y + 19, x + 19, y + 5, 0xa0a8b8); self.rect(x + 4, y + 16, 7, 2, 0xa07030); self.rect(x + 15, y + 15, 6, 6, 0x40c040); self.rect(x + 17, y + 13, 2, 10, 0xffffff); self.rect(x + 13, y + 17, 10, 2, 0xffffff); }
            IC_ARMOR => { self.rect(x + 6, y + 4, 12, 10, t0); self.rect(x + 8, y + 14, 8, 3, t0); self.rect(x + 10, y + 17, 4, 2, t0); self.boxr(x + 6, y + 4, 12, 10, 0x1c1410); self.rect(x + 11, y + 6, 2, 9, 0xe0e0e8); self.rect(x + 8, y + 9, 8, 2, 0xe0e0e8); }
            IC_ARROW => { self.line(x + 4, y + 20, x + 18, y + 6, 0xc8a060); self.line(x + 18, y + 6, x + 14, y + 7, 0xe0e8f0); self.line(x + 18, y + 6, x + 17, y + 10, 0xe0e8f0); self.line(x + 4, y + 20, x + 4, y + 16, 0xe04040); self.line(x + 4, y + 20, x + 8, y + 20, 0xe04040); }
            IC_FOOTMAN => self.portrait(E_FOOTMAN, o, x + 4, y + 4, 1),
            IC_ARCHER => self.portrait(E_ARCHER, o, x + 4, y + 4, 1),
            IC_HALL => self.portrait(E_HALL, o, x, y, 1),
            IC_FARM => self.portrait(E_FARM, o, x, y, 1),
            IC_BARRACKS => self.portrait(E_BARRACKS, o, x, y, 1),
            IC_TOWER => self.portrait(E_TOWER, o, x, y, 1),
            IC_RALLY => { self.vline(x + 6, y + 4, 16, 0xc0c0c0); self.rect(x + 7, y + 4, 10, 7, t0); }
            IC_GOLD => { self.disc(x + 6, y + 6, 5, 0x8a6a10); self.disc(x + 6, y + 6, 4, COL_GOLD); self.pixel(x + 4, y + 4, 0xfff8c0); self.pixel(x + 5, y + 4, 0xfff8c0); }
            IC_WOOD => { self.rect(x + 1, y + 3, 11, 3, 0x7a4a20); self.rect(x + 1, y + 7, 11, 3, 0x8a5a2a); self.rect(x, y + 3, 2, 3, 0xd8b078); self.rect(x, y + 7, 2, 3, 0xd8b078); }
            IC_FOOD => { self.rect(x + 2, y + 4, 8, 7, 0xc8b070); self.hline(x + 1, y + 3, 10, 0xc03030); self.hline(x + 2, y + 2, 8, 0xc03030); self.rect(x + 5, y + 7, 2, 4, 0x4a2a10); }
            _ => {}
        }
    }

    pub fn cursor(&mut self, x: i32, y: i32, kind: i32) {
        for j in 0..19 { for i in 0..12 {
            let c = ARROW[j][i];
            if c == b'X' { self.pixel(x + i as i32, y + j as i32, 0x101018); } else if c == b'.' { self.pixel(x + i as i32, y + j as i32, if kind == 1 { 0xff9090 } else { 0xffffff }); }
        } }
        if kind == 1 { self.pixel(x + 12, y + 2, 0xff4040); self.pixel(x + 13, y + 3, 0xff4040); }
    }

    pub fn title_bg(&mut self, tick: i32) {
        self.noclip();
        for y in 0..SCR_H { let c = mix(0x10163a, 0xd88a50, if y * 8 / 260 > 8 { 8 } else { y * 8 / 260 }); self.rect(0, y, SCR_W, 1, c); }
        for i in 0..60u32 {
            let h = hash2(i, 3);
            if (h & 3) != 0 || ((h >> 4) % 130) as i32 > 120 { self.pixel(((h >> 8) as i32) % SCR_W, ((h >> 16) % 130) as i32, if (tick as u32 / 10 + i) & 7 == 0 { 0xffffff } else { 0xb0b8e0 }); }
        }
        for x in 0..SCR_W { let h1 = 250 + (hash2((x / 24) as u32, 1) % 40) as i32 - (if x % 24 < 12 { x % 24 } else { 24 - x % 24 }) * 2; self.rect(x, h1, 1, SCR_H - h1, 0x2a2a46); }
        for x in 0..SCR_W { let h2 = 300 + (hash2((x / 40) as u32, 9) % 30) as i32 - if x % 40 < 20 { x % 40 } else { 40 - x % 40 }; self.rect(x, h2, 1, SCR_H - h2, 0x1a3a2a); }
        for i in 0..40 { let x = i * 17 % SCR_W; let y = 340 + (hash2(i as u32, 5) % 50) as i32; self.rect(x, y, 3, 14, 0x0f2a1c); self.disc(x + 1, y - 3, 6, 0x123a22); }
    }
}
