//! The GUI's text font: the 5x7 table nova-tui converted from gfx.c (shared, not copied), plus the 9-row descender
//! glyphs of gfx.c for g j p q y (bit n = row n; rows 7 and 8 hang below the baseline).

/// The 9-row versions of g j p q y.
fn descender(ch: u8) -> Option<[u16; 5]> {
    match ch {
        b'g' => Some([0x0B8, 0x144, 0x144, 0x148, 0x0FC]),
        b'j' => Some([0x000, 0x080, 0x100, 0x0FD, 0x000]),
        b'p' => Some([0x1FC, 0x048, 0x044, 0x044, 0x038]),
        b'q' => Some([0x038, 0x044, 0x044, 0x048, 0x1FC]),
        b'y' => Some([0x11C, 0x0A0, 0x040, 0x020, 0x01C]),
        _ => None,
    }
}

/// The 5 columns of a byte (ASCII 32..126, anything else is drawn as '?').
pub fn columns(ch: u8) -> [u16; 5] {
    let ch = if (32..=126).contains(&ch) { ch } else { b'?' };
    if let Some(d) = descender(ch) { return d; }
    let base = nova_tui::font::bitmap(ch as char).unwrap_or([0; 5]);
    [base[0] as u16, base[1] as u16, base[2] as u16, base[3] as u16, base[4] as u16]
}
