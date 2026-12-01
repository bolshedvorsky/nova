//! The colours of the Windows 2000 look, and the mapping of the 14 Windows 3.1 palette values the clients draw with
//! (`C_GRAY`, `C_NAVY`...) onto it: the window manager recolours the whole composed desktop (`recolor`), so the clients
//! need no changes. The face grey becomes the 2000 grey and the navy and blue of the old palette become the system's primary
//! colour, **indigo**; everything else is identical.
//! Full-screen windows (games, Doom) are shown untouched.
use crate::surface::*;

pub const W_FACE: u32 = 0xD4D0C8;
pub const W_SHADOW: u32 = 0x808080;
pub const W_DARK: u32 = 0x404040;
pub const W_HILIGHT: u32 = 0xFFFFFF;
pub const W_TITLE_L: u32 = 0x2E2A83;
pub const W_TITLE_R: u32 = 0xA8A4EA;
pub const W_TITLE_OFF_L: u32 = 0x808080;
pub const W_TITLE_OFF_R: u32 = 0xC0C0C0;
/// The primary colour of the system: indigo (title bars, selection, the desktop and the Nova menu derive from it).
pub const W_INDIGO: u32 = 0x3A38A8;
pub const W_DESKTOP: u32 = 0x4A48A0;

/// The Windows 2000 colour for a classic palette value (anything else is returned unchanged).
pub fn map(c: u32) -> u32 { match c { C_GRAY => W_FACE, C_NAVY => W_TITLE_L, C_BLUE => W_INDIGO, _ => c } }

/// Recolour a composed frame in place.
pub fn recolor(px: &mut [u32]) { for p in px { *p = map(*p); } }

/// `src` over `dst` with alpha 0..=255.
pub fn blend(dst: u32, src: u32, a: u32) -> u32 {
    let mix = |s: u32, d: u32| (d * (255 - a) + s * a + 127) / 255;
    (mix((src >> 16) & 255, (dst >> 16) & 255) << 16) | (mix((src >> 8) & 255, (dst >> 8) & 255) << 8) | mix(src & 255, dst & 255)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn map_covers_the_palette_and_ignores_other_colours() {
        assert_eq!(map(C_GRAY), W_FACE);
        assert_eq!(map(C_NAVY), W_TITLE_L);
        assert_eq!(map(C_BLUE), W_INDIGO);
        assert_eq!(map(C_WHITE), C_WHITE);
        assert_eq!(map(0x123456), 0x123456);
        let mut v = [C_GRAY, C_BLACK, 0x010203];
        recolor(&mut v);
        assert_eq!(v, [W_FACE, C_BLACK, 0x010203]);
    }
    #[test]
    fn blend_endpoints_and_middle() {
        assert_eq!(blend(0x102030, 0xFFFFFF, 0), 0x102030);
        assert_eq!(blend(0x102030, 0xFFFFFF, 255), 0xFFFFFF);
        assert_eq!(blend(0x000000, 0xFFFFFF, 128), 0x808080);
    }
}
