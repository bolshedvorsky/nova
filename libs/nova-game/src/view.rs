//! Placing a fixed-size picture on the screen: integer scale (as large as fits), centred; and mapping the pointer back.

/// Where the `pic_w` x `pic_h` picture sits on a `hres` x `vres` screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement { pub scale: u32, pub org_x: u32, pub org_y: u32, pub hres: u32, pub vres: u32, pub pic_w: u32, pub pic_h: u32 }

pub fn place(hres: u32, vres: u32, pic_w: u32, pic_h: u32) -> Placement {
    let scale = (hres / pic_w).min(vres / pic_h).max(1);
    // a screen smaller than the picture cannot be centred with unsigned arithmetic: clamp the origin at 0
    let org_x = hres.saturating_sub(pic_w * scale) / 2; let org_y = vres.saturating_sub(pic_h * scale) / 2;
    Placement { scale, org_x, org_y, hres, vres, pic_w, pic_h }
}

impl Placement {
    /// The kernel tablet reports 0..32767 over the WHOLE screen: scale to pixels, subtract the picture offset, divide by
    /// the scale. The result may lie outside the picture (the caller clamps).
    pub fn from_tablet(&self, tx: u32, ty: u32) -> (i32, i32) {
        let sx = (tx as u64 * self.hres as u64 / 0x8000) as i64; let sy = (ty as u64 * self.vres as u64 / 0x8000) as i64;
        (((sx - self.org_x as i64) / self.scale as i64) as i32, ((sy - self.org_y as i64) / self.scale as i64) as i32)
    }
    /// An absolute firmware pointer reports min..=max over the screen as well; map straight into picture pixels.
    pub fn from_absolute(&self, x: u64, y: u64, minx: u64, miny: u64, maxx: u64, maxy: u64) -> Option<(i32, i32)> {
        let (rx, ry) = (maxx.wrapping_sub(minx).wrapping_add(1), maxy.wrapping_sub(miny).wrapping_add(1));
        if rx == 0 || ry == 0 { return None; }
        Some((((x.wrapping_sub(minx)) * self.pic_w as u64 / rx) as i32, ((y.wrapping_sub(miny)) * self.pic_h as u64 / ry) as i32))
    }
}

/// Scale `src` (pic_w x pic_h, 0x00RRGGBB) by `scale` into `dst` (pic_w*scale per row); `swap_rb` for RGB-ordered GOPs.
pub fn scale_into(src: &[u32], pic_w: usize, pic_h: usize, scale: usize, swap_rb: bool, dst: &mut [u32]) {
    let w2 = pic_w * scale;
    for y in 0..pic_h {
        let row = y * scale * w2;
        for x in 0..pic_w {
            let mut c = src[y * pic_w + x];
            if swap_rb { c = (c & 0xFF00FF00) | (c >> 16 & 255) | (c & 255) << 16; }
            for k in 0..scale { dst[row + x * scale + k] = c; }
        }
        for k in 1..scale { dst.copy_within(row..row + w2, row + k * w2); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placement_and_tablet() {
        let p = place(1920, 1200, 640, 400);
        assert_eq!((p.scale, p.org_x, p.org_y), (3, 0, 0));
        let p = place(1280, 800, 640, 400);
        assert_eq!((p.scale, p.org_x, p.org_y), (2, 0, 0));
        let p = place(1024, 768, 640, 400);
        assert_eq!((p.scale, p.org_x, p.org_y), (1, 192, 184));
        // the screen centre is the picture centre
        assert_eq!(p.from_tablet(0x4000, 0x4000), (320, 200));
        // left of the picture is negative (the game clamps)
        assert!(p.from_tablet(0, 0).0 < 0);
        // a tiny screen still gets scale 1 and origin 0
        assert_eq!(place(320, 200, 640, 400).org_x, 0);
    }
    #[test]
    fn scaling() {
        let src = [1u32, 2, 3, 4]; let mut dst = [0u32; 16];
        scale_into(&src, 2, 2, 2, false, &mut dst);
        assert_eq!(dst, [1, 1, 2, 2, 1, 1, 2, 2, 3, 3, 4, 4, 3, 3, 4, 4]);
        let mut d1 = [0u32; 1]; scale_into(&[0x112233], 1, 1, 1, true, &mut d1); assert_eq!(d1[0], 0x332211);
    }
    #[test]
    fn keys() {
        use crate::keys::*;
        assert_eq!(map_scan(1, 0), K_UP); assert_eq!(map_scan(0x17, 0), K_ESC); assert_eq!(map_scan(0x0B, 0), K_F1); assert_eq!(map_scan(0x14, 0), K_F10);
        assert_eq!(map_scan(0, 'A' as u16), 'a' as i32); assert_eq!(map_scan(0, 13), K_ENTER); assert_eq!(map_scan(0, 0x20AC), 0);
    }
    #[test]
    fn absolute_pointer() {
        let p = place(1280, 800, 640, 400);
        assert_eq!(p.from_absolute(0x7fff, 0x7fff, 0, 0, 0xffff, 0xffff), Some((319, 199)));
        assert_eq!(p.from_absolute(1, 1, 0, 0, u64::MAX, u64::MAX), None);
    }
}
