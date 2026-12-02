//! Tests of the software console on the in-memory platform.
use nova_tui::testing::MemPlatform;
use nova_tui::{bg_color, choose_scale, fg_color, font, Console, Key, Platform, RawKey, PALETTE};

fn console(w: u32, h: u32) -> Console<MemPlatform> { Console::new(MemPlatform::new(w, h)) }

#[test]
fn grid_sizes_for_common_resolutions() {
    // (width, height, glyph scale, columns, rows)
    for (w, h, s, c, r) in [(1920, 1200, 2, 120, 37), (1280, 800, 2, 80, 25), (800, 600, 1, 100, 37),
                            (3840, 2160, 3, 160, 45), (640, 400, 1, 80, 25), (1024, 768, 2, 64, 24), (5120, 2880, 4, 160, 45)] {
        let con = console(w, h);
        assert_eq!(con.scale(), s as usize, "scale at {w}x{h}");
        assert_eq!(con.size(), (c, r), "grid at {w}x{h}");
        assert_eq!(choose_scale(w, h), s);
    }
}

#[test]
fn grid_always_has_a_usable_size() {
    for (w, h) in [(800, 600), (640, 480), (1000, 1800), (320, 200), (100, 100)] {
        let con = console(w, h);
        let (c, r) = con.size();
        assert!(c >= 1 && r >= 1);
        if w >= 640 && h >= 400 { assert!(c >= 64 && r >= 24, "{w}x{h} gives {c}x{r}"); }
    }
}

#[test]
fn start_blanks_the_whole_framebuffer() {
    let mut p = MemPlatform::new(200, 100);
    p.fb.iter_mut().for_each(|x| *x = 0xdeadbe);
    let con = Console::with_scale(p, 1);
    assert!(con.platform().fb.iter().all(|&x| x == 0));
}

#[test]
fn drawing_clipping_and_text() {
    let mut con = Console::with_scale(MemPlatform::new(80, 64), 1); // 10 x 4 cells
    assert_eq!(con.size(), (10, 4));
    con.goto(7, 1);
    con.draw("abcdef");                       // clipped at column 10
    con.put(0, 3, 0x1F, "xyz");
    con.put(9, 9, 0x07, "off screen");         // outside the grid: ignored
    con.put(12, 0, 0x07, "off");
    let t = con.text();
    assert_eq!(t[1], "       abc");
    assert_eq!(t[3], "xyz");
    assert_eq!(con.attr_at(1, 3), 0x1F);
    assert_eq!(con.pos(), (10, 1));
    assert_eq!(con.char_at(99, 99), ' ');
}

#[test]
fn print_wraps_and_scrolls() {
    let mut con = Console::with_scale(MemPlatform::new(48, 48), 1); // 6 x 3 cells
    con.print("abcdefgh\nij\nkl\nmn");
    assert_eq!(con.text(), vec!["ij", "kl", "mn"]);
    con.print("\r123456789");
    assert_eq!(con.text(), vec!["kl", "123456", "789"]);
    con.scroll_up(2);
    assert_eq!(con.text(), vec!["789", "", ""]);
}

#[test]
fn colours_use_the_firmware_palette() {
    assert_eq!(PALETTE.len(), 16);
    assert_eq!(fg_color(0x1F), 0xFFFFFF);
    assert_eq!(bg_color(0x1F), 0x000098);               // blue background
    assert_eq!(bg_color(0x70), 0x989898);               // light gray background (bits 4..6 only)
    assert_eq!(fg_color(0x0E), 0xFFFF00);
    let mut con = Console::with_scale(MemPlatform::new(80, 32), 1);
    con.put(0, 0, 0x1F, "A");
    con.flush();
    let p = con.platform();
    let cols: std::collections::HashSet<u32> = (0..8).flat_map(|x| (0..16).map(move |y| (x, y))).map(|(x, y)| p.pixel(x, y)).collect();
    assert_eq!(cols, [0xFFFFFF, 0x000098].into_iter().collect());
}

#[test]
fn glyph_pixels_follow_the_font() {
    // each scale draws its face's bitmap: 1x the 8x16 one, 2x the 16x32 one (its own pixels, not doubled)
    for scale in [1usize, 2, 3, 4] {
        let (w, h) = font::cell_px(scale);
        assert_eq!((w, h), (8 * scale, 16 * scale));
        let mut con = Console::with_scale(MemPlatform::new(10 * w as u32, 2 * h as u32), scale as u32);
        con.put(0, 0, 0x0F, "I");
        con.flush();
        let (rows, k): (&[u16], usize) = if scale % 2 == 0 { (&nova_tui::terminus::N32['I' as usize - 32], scale / 2) }
                                         else { (&nova_tui::terminus::N16['I' as usize - 32], scale) };
        for y in 0..h { for x in 0..w {
            let on = rows[y / k] & (0x8000 >> (x / k)) != 0;
            assert_eq!(con.platform().pixel(x as u32, y as u32), if on { 0xFFFFFF } else { 0 }, "pixel {x},{y} at scale {scale}");
        } }
        assert!(rows.iter().any(|&r| r != 0));
    }
}

#[test]
fn every_printable_ascii_char_has_a_glyph_and_box_chars_too() {
    for c in ' '..='~' { assert!(font::has_glyph(c), "{c:?}"); }
    for c in "\u{2550}\u{2551}\u{2554}\u{2557}\u{255A}\u{255D}\u{2560}\u{2563}\u{2566}\u{2569}\u{256C}\u{2500}\u{2502}\u{250C}\u{2510}\u{2514}\u{2518}\u{251C}\u{2524}\u{252C}\u{2534}\u{253C}\u{2588}\u{2580}\u{2584}\u{258C}\u{2590}\u{2591}\u{2592}\u{2593}\u{25B2}\u{25BC}\u{25C4}\u{25BA}".chars() {
        assert!(font::has_glyph(c), "{:x}", c as u32);
    }
    assert!(!font::has_glyph('\u{4e2d}'));
}

fn render(c: char, scale: usize) -> Vec<u32> {
    let (w, h) = font::cell_px(scale);
    let mut buf = vec![0u32; w * h];
    font::draw_cell(&mut buf, w, scale, c, 1, 0);
    buf
}

#[test]
fn box_characters_join_across_cells_at_every_scale() {
    for scale in 1..=4 {
        let (w, h) = font::cell_px(scale);
        let horiz = render('\u{2550}', scale);          // double horizontal: both strokes reach both edges
        let vert = render('\u{2551}', scale);
        let single_h = render('\u{2500}', scale);
        let single_v = render('\u{2502}', scale);
        for (name, cell, edge_rows, edge_cols) in [("═", &horiz, true, false), ("─", &single_h, true, false), ("║", &vert, false, true), ("│", &single_v, false, true)] {
            if edge_rows {
                let l: Vec<u32> = (0..h).map(|y| cell[y * w]).collect();
                let r: Vec<u32> = (0..h).map(|y| cell[y * w + w - 1]).collect();
                assert_eq!(l, r, "{name} left and right edges match at scale {scale}");
                assert!(l.iter().any(|&p| p == 1));
            }
            if edge_cols {
                let t: Vec<u32> = (0..w).map(|x| cell[x]).collect();
                let b: Vec<u32> = (0..w).map(|x| cell[(h - 1) * w + x]).collect();
                assert_eq!(t, b, "{name} top and bottom edges match at scale {scale}");
                assert!(t.iter().any(|&p| p == 1));
            }
        }
        // the double line really has two strokes with a gap between them
        let mid = h / 2;
        let strokes = (0..h).filter(|&y| horiz[y * w] == 1).count();
        assert_eq!(strokes, 2 * scale);
        assert_eq!(horiz[mid * w], 0);
        let strokes_v = (0..w).filter(|&x| vert[x] == 1).count();
        assert_eq!(strokes_v, 2 * scale);
    }
}

#[test]
fn box_corner_has_ink_only_toward_its_arms() {
    let c = render('\u{2554}', 2);  // top-left corner: arms go down and right
    let (w, h) = font::cell_px(2);
    assert_eq!(c[0], 0, "nothing at the top-left pixel");
    assert_eq!(c[(h / 2 - 4) * w + w - 1], 1, "the outer horizontal stroke reaches the right edge");
    assert_eq!(c[h / 2 * w + w - 1], 0, "the gap between the two strokes");
    assert!((0..w).all(|x| c[x] == 0 || x >= 2), "no ink above the corner");
    assert_eq!(c[(h - 1) * w + w / 2 - 4], 1, "left stroke reaches the bottom edge");
    assert_eq!(c[(h - 1) * w + 0], 0);
}

#[test]
fn blocks_fill_the_expected_area() {
    let full = render('\u{2588}', 2);
    assert!(full.iter().all(|&p| p == 1));
    let top = render('\u{2580}', 2);
    assert_eq!(top.iter().filter(|&&p| p == 1).count(), full.len() / 2);
    assert!(top[..16 * 16].iter().all(|&p| p == 1) && top[16 * 16..].iter().all(|&p| p == 0));
    let shade = render('\u{2592}', 1).iter().filter(|&&p| p == 1).count();
    assert_eq!(shade, 64);
}

#[test]
fn shadow_grid_only_sends_changed_cells() {
    let mut con = Console::with_scale(MemPlatform::new(160, 128), 1);   // 20 x 8
    con.put(0, 0, 0x07, "hello world");
    let first = con.flush();
    assert_eq!(first, 160, "first flush draws every cell once (the screen was unknown)");
    // runs are merged: one blit per row
    assert_eq!(con.platform().blits.len(), 8);
    con.platform_mut().blits.clear();
    assert_eq!(con.flush(), 0);
    assert!(con.platform().blits.is_empty(), "nothing changed, nothing sent");
    con.put(3, 2, 0x07, "X");
    assert_eq!(con.flush(), 1);
    assert_eq!(con.platform().blits, vec![(24, 32, 8, 16)]);
    con.platform_mut().blits.clear();
    con.put(3, 2, 0x07, "X");                                           // same content again: no new blit
    assert_eq!(con.flush(), 0);
    con.put(5, 4, 0x07, "abc");
    con.put(9, 4, 0x07, "z");
    con.flush();
    assert_eq!(con.platform().blits, vec![(40, 64, 24, 16), (72, 64, 8, 16)], "two runs in one row = two blits");
    con.platform_mut().blits.clear();
    con.put(5, 4, 0x1F, "a");                                           // only the colour changes
    assert_eq!(con.flush(), 1);
}

#[test]
fn text_matches_pixels_after_flush() {
    // after a flush the framebuffer shows exactly what a fresh full render of the grid would show
    let mut con = Console::with_scale(MemPlatform::new(160, 128), 1);
    con.put(0, 0, 0x1F, "Nova");
    con.put(2, 3, 0x4E, "\u{2554}\u{2550}\u{2557}");
    con.flush();
    con.put(1, 0, 0x2F, "X");
    con.flush();
    let mut fresh = Console::with_scale(MemPlatform::new(160, 128), 1);
    fresh.put(0, 0, 0x1F, "N");
    fresh.put(1, 0, 0x2F, "X");
    fresh.put(2, 0, 0x1F, "va");
    fresh.put(2, 3, 0x4E, "\u{2554}\u{2550}\u{2557}");
    fresh.flush();
    assert!(con.platform().fb == fresh.platform().fb);
}

#[test]
fn cursor_is_drawn_inverse_and_moves() {
    let mut con = Console::with_scale(MemPlatform::new(80, 64), 1);
    con.put(2, 1, 0x0F, "Q");
    con.flush();
    let before: Vec<u32> = (0..128).map(|i| con.platform().pixel(16 + i % 8, 16 + i / 8)).collect();
    con.goto(2, 1);
    con.show_cursor(true);
    con.flush();
    let after: Vec<u32> = (0..128).map(|i| con.platform().pixel(16 + i % 8, 16 + i / 8)).collect();
    assert_ne!(before, after);
    assert!(before.iter().zip(&after).all(|(a, b)| a != b), "inverse video: every pixel flips");
    con.platform_mut().blits.clear();
    con.goto(4, 1);
    con.flush();
    assert_eq!(con.platform().blits.len(), 2, "old and new cursor cells are redrawn");
    con.show_cursor(false);
    con.flush();
    let again: Vec<u32> = (0..128).map(|i| con.platform().pixel(16 + i % 8, 16 + i / 8)).collect();
    assert_eq!(before, again);
}

#[test]
fn clear_blanks_with_the_current_background() {
    let mut con = Console::with_scale(MemPlatform::new(80, 32), 1);
    con.put(0, 0, 0x07, "text");
    con.set_color(0x1F);
    con.clear();
    con.flush();
    assert_eq!(con.pos(), (0, 0));
    assert_eq!(con.platform().pixel(40, 8), 0x000098);
    assert!(con.text().iter().all(|l| l.is_empty()));
    con.reset_color();
    assert_eq!(con.color(), 0x07);
}

#[test]
fn key_mapping() {
    let k = |scan, unicode| Key::from_raw(RawKey { scan, unicode });
    assert_eq!(k(1, 0), Key::Up); assert_eq!(k(2, 0), Key::Down); assert_eq!(k(3, 0), Key::Right); assert_eq!(k(4, 0), Key::Left);
    assert_eq!(k(5, 0), Key::Home); assert_eq!(k(6, 0), Key::End); assert_eq!(k(7, 0), Key::Insert); assert_eq!(k(8, 0), Key::Delete);
    assert_eq!(k(9, 0), Key::PgUp); assert_eq!(k(10, 0), Key::PgDn);
    assert_eq!(k(11, 0), Key::F(1)); assert_eq!(k(20, 0), Key::F(10)); assert_eq!(k(21, 0), Key::F(11)); assert_eq!(k(22, 0), Key::F(12));
    assert_eq!(k(0x17, 0), Key::Esc); assert_eq!(k(0, 27), Key::Esc);
    assert_eq!(k(0, 13), Key::Enter); assert_eq!(k(0, 9), Key::Tab); assert_eq!(k(0, 8), Key::Backspace);
    assert_eq!(k(0, 3), Key::Ctrl('c')); assert_eq!(k(0, 19), Key::Ctrl('s')); assert_eq!(k(0, 24), Key::Ctrl('x'));
    assert_eq!(k(0, b'a' as u16), Key::Char('a')); assert_eq!(k(0, 32), Key::Char(' ')); assert_eq!(k(0, 0x2551), Key::Char('\u{2551}'));
    assert_eq!(k(0x30, 0), Key::Other(0x30));
    for key in [Key::Up, Key::F(5), Key::F(12), Key::Ctrl('s'), Key::Enter, Key::Char('z'), Key::Esc, Key::Insert, Key::Delete] {
        assert_eq!(Key::from_raw(key.to_raw()), key);
    }
}

#[test]
fn typed_ahead_keys_survive_interrupted() {
    let mut con = Console::with_scale(MemPlatform::new(80, 32).with_script("ab<esc>c<f3>"), 1);
    assert!(con.interrupted(), "Esc is found");
    assert!(!con.interrupted(), "and consumed");
    assert_eq!(con.read_key(), Key::Char('a'));
    assert_eq!(con.poll_key(), Some(Key::Char('b')));
    assert_eq!(con.poll_key(), Some(Key::Char('c')));
    assert_eq!(con.read_key(), Key::F(3));
    assert_eq!(con.poll_key(), None);
}

#[test]
fn ctrl_c_interrupts() {
    let mut con = Console::with_scale(MemPlatform::new(80, 32).with_script("x<^c>"), 1);
    assert!(con.interrupted());
    assert_eq!(con.read_key(), Key::Char('x'));
}

#[test]
fn read_key_flushes_first() {
    let mut con = Console::with_scale(MemPlatform::new(80, 32).with_script("q"), 1);
    con.put(0, 0, 0x07, "A");
    assert!(con.platform().blits.is_empty());
    assert_eq!(con.read_key(), Key::Char('q'));
    assert!(!con.platform().blits.is_empty());
}

#[test]
fn close_restores_the_firmware_console_once() {
    let mut con = Console::with_scale(MemPlatform::new(80, 32), 1);
    con.put(0, 0, 0x07, "x");
    con.flush();
    con.close();
    con.close();
    assert_eq!(con.platform().restored, 1);
    assert!(con.platform().fb.iter().all(|&p| p == 0), "framebuffer blanked on exit");
}

#[test]
fn suspend_and_resume_redraw_everything() {
    let mut con = Console::with_scale(MemPlatform::new(80, 32), 1);
    con.put(0, 0, 0x07, "x");
    con.flush();
    con.suspend();
    con.firmware_print("child output\n");
    assert_eq!(con.platform().restored, 1);
    assert!(con.platform().out.contains("child output"));
    con.platform_mut().blits.clear();
    con.resume();
    let n = con.flush();
    assert_eq!(n, 10 * 2, "all cells are redrawn after resume");
    assert_eq!(con.platform().reclaimed, 2);
}

#[test]
fn text_mode_fallback_without_gop() {
    let mut con = Console::new(MemPlatform::text_only(80, 25));
    assert!(con.is_text_mode());
    assert_eq!(con.size(), (80, 25));
    con.put(2, 1, 0x1F, "hi");
    con.put(4, 1, 0x07, "!");
    con.goto(1, 1);
    con.show_cursor(true);
    con.flush();
    let p = con.platform();
    assert_eq!(p.text_screen[1][2], ('h', 0x1F));
    assert_eq!(p.text_screen[1][3], ('i', 0x1F));
    assert_eq!(p.text_screen[1][4], ('!', 0x07));
    assert_eq!(p.text_cursor_state, (1, 1, true));
    assert!(p.blits.is_empty());
}

#[test]
fn dump_hook_formats_like_the_c_harness() {
    let mut con = Console::with_scale(MemPlatform::new(80, 32).with_script("<dump>x"), 1);
    con.put(0, 0, 0x07, "\u{2554}\u{2550}\u{2557}");
    assert_eq!(con.read_key(), Key::Char('x'));
    assert_eq!(con.platform().out, " 0 +=+\n 1 \n-----\n");
}

#[test]
fn rows_of_text_do_not_touch_each_other() {
    // line leading: the last pixel row of a cell is background for text glyphs, so two rows of 'g' never join
    let mut con = Console::with_scale(MemPlatform::new(16, 64), 1);   // 2 x 4 cells of 8x16
    con.put(0, 0, 0x0F, "gg");
    con.put(0, 1, 0x0F, "gg");
    con.flush();
    let p = con.platform();
    for x in 0..16 { assert_eq!(p.pixel(x, 15), 0, "leading row under the first text row at x={x}"); }
}

#[test]
fn box_lines_cross_the_leading_rows() {
    let mut con = Console::with_scale(MemPlatform::new(8, 32), 1);    // 1 x 2 cells
    con.put(0, 0, 0x0F, "\u{2551}");
    con.put(0, 1, 0x0F, "\u{2551}");
    con.flush();
    let p = con.platform();
    for y in 0..32 { assert_eq!(p.pixel(2, y), 0xFFFFFF, "double line is continuous at y={y}"); }
}

#[test]
fn grid_is_centred_and_the_last_row_is_inside_the_screen() {
    // 1920x1200 at scale 2: 120x37 cells of 16x32 = 1920x1184, 8 pixels free above and below
    let mut con = console(1920, 1200);
    assert_eq!(con.size(), (120, 37));
    con.put(0, 0, 0x1F, "T");
    con.put(0, 36, 0x1F, "B");
    con.put(119, 36, 0x1F, "\u{2588}");
    con.flush();
    let blits = con.platform().blits.clone();
    assert!(blits.iter().all(|&(x, y, w, h)| x + w <= 1920 && y + h <= 1200), "every blit is inside the framebuffer");
    assert_eq!(blits.iter().map(|b| b.1).min(), Some(8), "first row starts after the top margin");
    assert_eq!(blits.iter().map(|b| b.1 + b.3).max(), Some(1192), "last row ends before the bottom edge");
    let p = con.platform();
    assert!((0..1920).all(|x| p.pixel(x, 0) == 0 && p.pixel(x, 1199) == 0), "margins stay blank");
    assert_eq!(p.pixel(1919, 1191), 0xFFFFFF, "the full block of the last cell is drawn at the bottom right");
}

#[test]
fn horizontal_remainder_is_split_too() {
    let con = console(1100, 800);                                     // 68 columns of 16 = 1088: 6 pixels each side
    assert_eq!(con.size().0, 68);
}

#[test]
fn platform_trait_is_object_free_and_generic() {
    fn takes<P: Platform>(_: &Console<P>) {}
    takes(&console(640, 400));
}

#[test]
fn scrolling_by_moving_pixels_looks_like_redrawing() {
    let run = |can_move: bool| {
        let mut p = MemPlatform::new(640, 400);
        p.can_move = can_move;
        let mut con = Console::with_scale(p, 1);                         // 80x25
        con.show_cursor(true);
        let mut cells = 0;
        for i in 0..60 { con.set_color((i % 7 + 1) as u8); con.print(&format!("line {i} {}\n", "#".repeat(i % 50))); cells = con.flush(); }
        (con.platform().fb.clone(), con.platform().moves, cells)
    };
    let (drawn, none, all_cells) = run(false);
    let (moved, moves, few_cells) = run(true);
    assert!(none == 0 && moves > 30);
    assert!(drawn == moved, "the two screens differ");
    assert!(few_cells < all_cells / 2, "{few_cells} vs {all_cells}");
}
