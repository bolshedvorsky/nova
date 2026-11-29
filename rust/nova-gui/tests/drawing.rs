//! The 2D layer on an in-memory surface: clipping, text, the Win 3.1 look, the fake service.
use nova_gui::fake::FakeGui;
use nova_gui::look::{FR_ACTIVE, FR_MAX, FR_MIN};
use nova_gui::surface::text_w;
use nova_gui::*;

const PAL: [(u32, char); 4] = [(C_BLACK, '#'), (C_WHITE, '.'), (C_GRAY, ' '), (C_DGRAY, '+')];

#[test]
fn rect_and_blit_clip_to_the_surface() {
    let mut b = Buffer::new(8, 6);
    b.rect(-3, -3, 6, 6, C_RED);
    b.rect(6, 4, 10, 10, C_BLUE);
    b.rect(2, 2, -4, 5, C_GREEN);                        // negative size draws nothing
    assert_eq!(b.get(0, 0), C_RED);
    assert_eq!(b.get(4, 4), C_BLACK);
    assert_eq!(b.get(7, 5), C_BLUE);
    assert_eq!(b.get(5, 3), C_BLACK);
    let src = [1u32, 2, 3, 4, 5, 6];
    b.blit(-1, -1, &src, 3, 2, 3);                       // only the lower-right 2x1 block shows: pixels 5, 6
    assert_eq!((b.get(0, 0), b.get(1, 0)), (5, 6));
    b.put(100, 100, 7);                                  // outside: ignored
}

#[test]
fn text_uses_the_5x7_font_with_9_row_descenders() {
    let mut b = Buffer::new(40, 14);
    b.clear(C_WHITE);
    b.text(1, 1, "Hg", C_BLACK);
    // 'H': left and right columns full for 7 rows, bar in the middle (row 3)
    assert_eq!(b.get(1, 1), C_BLACK); assert_eq!(b.get(1, 7), C_BLACK); assert_eq!(b.get(5, 4), C_BLACK);
    assert_eq!(b.get(3, 4), C_BLACK); assert_eq!(b.get(3, 2), C_WHITE);
    // 'g' hangs below the baseline (rows 7 and 8 of its cell)
    assert!((7..12).any(|x| b.get(x, 1 + 8) == C_BLACK));
    assert_eq!(text_w("abc"), 18);
    let mut c = Buffer::new(30, 10);
    c.clear(C_WHITE);
    c.text_clip(0, 0, 13, "abcdef", C_BLACK);          // room for two glyphs only
    assert!((0..12).any(|x| (0..9).any(|y| c.get(x, y) == C_BLACK)));
    assert!((12..30).all(|x| (0..9).all(|y| c.get(x, y) == C_WHITE)));
    // non-ASCII bytes are drawn as '?'
    let (mut q1, mut q2) = (Buffer::new(8, 10), Buffer::new(8, 10));
    q1.text(0, 0, "?", C_BLACK); q2.glyph(0, 0, 0xE9, C_BLACK);
    assert_eq!(q1.hash(), q2.hash());
}

#[test]
fn button_and_sunken_field_look() {
    let mut b = Buffer::new(12, 8);
    b.clear(C_BLUE);
    b.button(0, 0, 12, 8, false);
    let art = b.ascii(0, 0, 12, 8, &PAL);
    let lines: Vec<&str> = art.lines().collect();
    assert_eq!(lines[0], "############");                  // black outline
    assert_eq!(lines[1], "#......... #");                  // white highlight, black outer edge on the right
    assert!(lines[7].chars().all(|c| c == '#'));
    let mut p = Buffer::new(12, 8);
    p.button(0, 0, 12, 8, true);
    assert_ne!(p.hash(), b.hash(), "pressed looks different");
    let mut s = Buffer::new(6, 4);
    s.sunken(0, 0, 6, 4, C_WHITE);
    assert_eq!((s.get(0, 0), s.get(5, 3), s.get(2, 2)), (C_DGRAY, C_WHITE, C_WHITE));
}

#[test]
fn frame_has_title_bar_and_gadgets() {
    let mut b = Buffer::new(100, 60);
    b.frame(0, 0, 100, 60, "Hi", FR_ACTIVE | FR_MIN | FR_MAX);
    assert_eq!(b.get(50, 8), C_NAVY, "active title bar is navy");
    assert_eq!(b.get(0, 0), C_BLACK);
    let mut i = Buffer::new(100, 60);
    i.frame(0, 0, 100, 60, "Hi", FR_MIN | FR_MAX);
    assert_eq!(i.get(50, 8), C_WHITE, "inactive title bar is white");
    // the client area (x+4, y+22) stays gray
    assert_eq!(b.get(10, 30), C_GRAY);
}

#[test]
fn icons_cursor_and_hash() {
    let mut b = Buffer::new(32, 32);
    let mut seen = std::collections::BTreeSet::new();
    for k in 0..12 { b.clear(C_WHITE); b.icon(k, 0, 0); seen.insert(b.hash()); }
    assert_eq!(seen.len(), 12, "the twelve icons differ (number 6 is the generic program icon)");
    let mut c = Buffer::new(14, 20);
    c.cursor(0, 0);
    assert_eq!((c.get(0, 0), c.get(1, 2)), (C_BLACK, C_WHITE));
    assert_eq!(nova_gui::surface::hash_pixels(&[0]), 0xaf63bd4c8601b7df, "FNV-1a of one zero word");
}

#[test]
fn fake_service_queues_events_and_gives_up_when_idle() {
    let mut g = FakeGui::new();
    assert!(g.wait_event(0).is_err(), "no windows");
    let w = g.create_window("T", 20, 10, 0).unwrap();
    g.click(w, 3, 4);
    let evs = next_events(&mut g, 100).unwrap();
    assert_eq!(evs.len(), 3);
    assert_eq!(evs[1].ev, Event::Button { x: 3, y: 4, buttons: 1, changed: 1 });
    assert!(next_events(&mut g, 100).unwrap().is_empty(), "timeout");
    assert_eq!(g.now, 100);
    assert!(g.wait_event(-1).is_err(), "would block forever");
    g.surface(w).unwrap().rect(0, 0, 5, 5, C_RED);
    assert_eq!(g.win(w).unwrap().buf.get(1, 1), C_RED);
    g.destroy_window(w);
    assert!(g.wins.is_empty());
}
