//! `Surface`: a pixel target (0x00RRGGBB, BGRX in memory) with the clipped 2D primitives of src/gui/gfx.c, and `Buffer`,
//! an in-memory surface for host tests. Every primitive clips to the surface exactly like the C code.
use alloc::vec;
use alloc::vec::Vec;

pub const C_BLACK: u32 = 0x000000;
pub const C_WHITE: u32 = 0xFFFFFF;
pub const C_GRAY: u32 = 0xC0C0C0;
pub const C_DGRAY: u32 = 0x808080;
pub const C_NAVY: u32 = 0x000080;
pub const C_TEAL: u32 = 0x008080;
pub const C_YELLOW: u32 = 0xFFFF00;
pub const C_RED: u32 = 0xFF0000;
pub const C_GREEN: u32 = 0x00FF00;
pub const C_BLUE: u32 = 0x0000FF;
pub const C_DRED: u32 = 0x800000;
pub const C_DGREEN: u32 = 0x008000;
pub const C_CYAN: u32 = 0x00FFFF;
pub const C_PURPLE: u32 = 0x800080;

/// Where clients draw. Implementors give the size and the pixel memory; the primitives are provided.
pub trait Surface {
    fn width(&self) -> i32;
    fn height(&self) -> i32;
    /// Pixels between the starts of two rows.
    fn stride(&self) -> usize;
    fn pixels(&mut self) -> &mut [u32];

    /// One pixel, ignored outside the surface.
    fn put(&mut self, x: i32, y: i32, c: u32) {
        if x < 0 || y < 0 || x >= self.width() || y >= self.height() { return; }
        let i = y as usize * self.stride() + x as usize;
        self.pixels()[i] = c;
    }
    fn clear(&mut self, c: u32) { let (w, h) = (self.width(), self.height()); self.rect(0, 0, w, h, c); }
    /// Filled rectangle, clipped.
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        let (mut x, mut y, mut w, mut h) = (x, y, w, h);
        if x < 0 { w += x; x = 0; }
        if y < 0 { h += y; y = 0; }
        if x + w > self.width() { w = self.width() - x; }
        if y + h > self.height() { h = self.height() - y; }
        if w <= 0 || h <= 0 { return; }
        let stride = self.stride();
        let px = self.pixels();
        for j in 0..h as usize {
            let o = (y as usize + j) * stride + x as usize;
            px[o..o + w as usize].fill(c);
        }
    }
    /// Copy a block of pixels (`src` rows `sstride` apart) to (x, y), clipped.
    fn blit(&mut self, x: i32, y: i32, src: &[u32], w: i32, h: i32, sstride: usize) {
        let (mut x, mut y, mut w, mut h, mut sx, mut sy) = (x, y, w, h, 0usize, 0usize);
        if x < 0 { sx = (-x) as usize; w += x; x = 0; }
        if y < 0 { sy = (-y) as usize; h += y; y = 0; }
        if x + w > self.width() { w = self.width() - x; }
        if y + h > self.height() { h = self.height() - y; }
        if w <= 0 || h <= 0 { return; }
        let stride = self.stride();
        let px = self.pixels();
        for j in 0..h as usize {
            let s = (sy + j) * sstride + sx;
            let d = (y as usize + j) * stride + x as usize;
            px[d..d + w as usize].copy_from_slice(&src[s..s + w as usize]);
        }
    }
    fn hline(&mut self, x: i32, y: i32, w: i32, c: u32) { self.rect(x, y, w, 1, c); }
    fn vline(&mut self, x: i32, y: i32, h: i32, c: u32) { self.rect(x, y, 1, h, c); }
    /// 1px outline.
    fn frame_box(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        self.hline(x, y, w, c); self.hline(x, y + h - 1, w, c); self.vline(x, y, h, c); self.vline(x + w - 1, y, h, c);
    }
    /// Bresenham line.
    fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: u32) {
        let (mut x0, mut y0) = (x0, y0);
        let dx = (x1 - x0).abs(); let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs(); let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.put(x0, y0, c);
            if x0 == x1 && y0 == y1 { break; }
            let e2 = 2 * err;
            if e2 >= dy { err += dy; x0 += sx; }
            if e2 <= dx { err += dx; y0 += sy; }
        }
    }
    /// Circle outline (midpoint).
    fn circle(&mut self, cx: i32, cy: i32, r: i32, c: u32) {
        let (mut x, mut y, mut err) = (r, 0, 1 - r);
        while x >= y {
            for (a, b) in [(x, y), (y, x), (-y, x), (-x, y), (-x, -y), (-y, -x), (y, -x), (x, -y)] { self.put(cx + a, cy + b, c); }
            y += 1;
            if err < 0 { err += 2 * y + 1; } else { x -= 1; err += 2 * (y - x) + 1; }
        }
    }
    /// Filled circle.
    fn disc(&mut self, cx: i32, cy: i32, r: i32, c: u32) {
        for y in -r..=r { for x in -r..=r { if x * x + y * y <= r * r { self.put(cx + x, cy + y, c); } } }
    }


    /// Blend one pixel over what is there (`a` 0..=255), ignored outside the surface.
    fn put_alpha(&mut self, x: i32, y: i32, c: u32, a: u32) {
        if a == 0 || x < 0 || y < 0 || x >= self.width() || y >= self.height() { return; }
        let i = y as usize * self.stride() + x as usize;
        let px = self.pixels();
        px[i] = crate::theme::blend(px[i], c, a);
    }
    /// Filled rounded rectangle with anti-aliased corners (4x4 supersampling). `corners`: bit0 top-left, bit1 top-right,
    /// bit2 bottom-left, bit3 bottom-right are rounded; the others stay square.
    fn rrect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32, corners: u32) {
        let r = r.min(w / 2).min(h / 2).max(0);
        if w <= 0 || h <= 0 { return; }
        if r == 0 { self.rect(x, y, w, h, c); return; }
        self.rect(x + r, y, w - 2 * r, h, c);
        self.rect(x, y + r, r, h - 2 * r, c);
        self.rect(x + w - r, y + r, r, h - 2 * r, c);
        for (bit, cx0, cy0, sx, sy) in [(1u32, x, y, 1, 1), (2, x + w - r, y, -1, 1), (4, x, y + h - r, 1, -1), (8, x + w - r, y + h - r, -1, -1)] {
            if corners & bit == 0 { self.rect(cx0, cy0, r, r, c); continue; }
            // circle centre of this corner, in 4x sub-pixels, relative to the corner square's outer corner
            for j in 0..r { for i in 0..r {
                let mut n = 0;
                for sj in 0..4 { for si in 0..4 {
                    // sub-sample position measured from the outer corner (outer corner = origin, growing inwards)
                    let (u, v) = (if sx > 0 { i * 4 + si } else { (r - 1 - i) * 4 + (3 - si) }, if sy > 0 { j * 4 + sj } else { (r - 1 - j) * 4 + (3 - sj) });
                    let (du, dv) = (8 * r - (2 * u + 1), 8 * r - (2 * v + 1));   // doubled distance to the circle centre (sample centre = +0.5)
                    if du * du + dv * dv <= 64 * r * r { n += 1; }
                } }
                if n == 16 { self.put(cx0 + i, cy0 + j, c); } else { self.put_alpha(cx0 + i, cy0 + j, c, n * 255 / 16); }
            } }
        }
    }

    /// Draw one glyph: base 5x7 font, 9-row descenders for g j p q y, '?' outside ASCII.
    fn glyph(&mut self, x: i32, y: i32, ch: u8, c: u32) {
        let g = crate::font::columns(ch);
        for (col, bits) in g.iter().enumerate() {
            for row in 0..9 { if bits & (1 << row) != 0 { self.put(x + col as i32, y + row, c); } }
        }
    }
    /// UI text: the proportional anti-aliased font (cap height 9, `y` as for `text`: the top of the 5x7 capitals, so the text sits one pixel higher). Use it for chrome and labels; fixed-cell grids (terminal, log)
    /// keep `text`.
    fn ui_text(&mut self, x: i32, y: i32, s: &str, c: u32) {
        crate::uifont::draw(self, x, y + 8, s, crate::uifont::UI_SIZE, c, false);
    }
    /// `ui_text` cut off (no ellipsis) so that it is at most `maxw` pixels wide.
    fn ui_text_clip(&mut self, x: i32, y: i32, maxw: i32, s: &str, c: u32) {
        let mut t = alloc::string::String::from(s);
        while !t.is_empty() && ui_text_w(&t) > maxw { t.pop(); }
        self.ui_text(x, y, &t, c);
    }
    fn ui_text_bold(&mut self, x: i32, y: i32, s: &str, c: u32) {
        crate::uifont::draw(self, x, y + 8, s, crate::uifont::UI_SIZE, c, true);
    }
    /// 5x7 text, 6px advance.
    fn text(&mut self, x: i32, y: i32, s: &str, c: u32) {
        let mut x = x;
        for b in s.bytes() { self.glyph(x, y, b, c); x += 6; }
    }
    fn text_bold(&mut self, x: i32, y: i32, s: &str, c: u32) { self.text(x, y, s, c); self.text(x + 1, y, s, c); }
    /// Text that stops before `maxw` pixels.
    fn text_clip(&mut self, x: i32, y: i32, maxw: i32, s: &str, c: u32) {
        let (mut x, mut maxw) = (x, maxw);
        for b in s.bytes() { if maxw < 6 { break; } self.glyph(x, y, b, c); x += 6; maxw -= 6; }
    }
}

/// Pixel width of a string in the 6px font (bytes, like the C `gfx_text_w`).
pub fn text_w(s: &str) -> i32 { s.len() as i32 * 6 }
/// Pixel width of a string drawn with `ui_text`.
pub fn ui_text_w(s: &str) -> i32 { crate::uifont::text_width(s, crate::uifont::UI_SIZE) }

/// An in-memory surface (host tests, off-screen drawing).
#[derive(Clone)]
pub struct Buffer { w: i32, h: i32, px: Vec<u32> }

impl Buffer {
    pub fn new(w: i32, h: i32) -> Buffer { Buffer { w, h, px: vec![0; (w.max(0) * h.max(0)) as usize] } }
    pub fn get(&self, x: i32, y: i32) -> u32 { self.px[(y * self.w + x) as usize] }
    pub fn data(&self) -> &[u32] { &self.px }
    pub fn data_mut(&mut self) -> &mut [u32] { &mut self.px }
    /// FNV-1a over the pixel values: the fingerprint used to compare with the C clients' output.
    pub fn hash(&self) -> u64 { hash_pixels(&self.px) }
    /// Resize, keeping nothing (a window resize gives the client a new surface).
    pub fn resize(&mut self, w: i32, h: i32) { *self = Buffer::new(w, h); }
    /// The pixels as lines of text, one char per pixel from `palette` (anything else '?'): readable region assertions.
    pub fn ascii(&self, x: i32, y: i32, w: i32, h: i32, palette: &[(u32, char)]) -> alloc::string::String {
        let mut s = alloc::string::String::new();
        for j in y..y + h {
            for i in x..x + w {
                let p = self.get(i, j);
                s.push(palette.iter().find(|(c, _)| *c == p).map(|(_, ch)| *ch).unwrap_or('?'));
            }
            s.push('\n');
        }
        s
    }
}

impl Surface for Buffer {
    fn width(&self) -> i32 { self.w }
    fn height(&self) -> i32 { self.h }
    fn stride(&self) -> usize { self.w as usize }
    fn pixels(&mut self) -> &mut [u32] { &mut self.px }
}

/// FNV-1a (64 bit) of pixel values; the same function is used by the C reference harness.
pub fn hash_pixels(px: &[u32]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &p in px { h = (h ^ p as u64).wrapping_mul(0x100000001b3); }
    h
}
