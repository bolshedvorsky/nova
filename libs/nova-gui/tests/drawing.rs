//! The 2D layer on an in-memory surface: clipping, text, the Windows 2000 look, the fake service.
use nova_gui::fake::FakeGui;
use nova_gui::look::{FR_ACTIVE, FR_MAX, FR_MIN};
use nova_gui::surface::text_w;
use nova_gui::theme::{W_DARK, W_FACE, W_HILIGHT, W_SHADOW, W_TITLE_L};
use nova_gui::*;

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
    // raised, two layers: face and dark outside, white and shadow inside
    assert_eq!((b.get(0, 0), b.get(11, 7), b.get(1, 1), b.get(10, 6), b.get(5, 4)), (W_FACE, W_DARK, W_HILIGHT, W_SHADOW, W_FACE));
    let mut p = Buffer::new(12, 8);
    p.button(0, 0, 12, 8, true);
    assert_ne!(p.hash(), b.hash(), "pressed looks different");
    assert_eq!((p.get(0, 0), p.get(11, 7), p.get(1, 1)), (W_SHADOW, W_HILIGHT, W_DARK), "pressed is sunken");
    let mut s = Buffer::new(8, 6);
    s.sunken(0, 0, 8, 6, C_WHITE);
    assert_eq!((s.get(0, 0), s.get(7, 5), s.get(1, 1), s.get(3, 3)), (W_SHADOW, W_HILIGHT, W_DARK, C_WHITE));
}

#[test]
fn frame_has_gradient_title_bar_and_title_buttons() {
    let mut b = Buffer::new(100, 60);
    b.frame(0, 0, 100, 60, "Hi", FR_ACTIVE | FR_MIN | FR_MAX);
    let (l, r) = (b.get(46, 19), b.get(70, 19));       // title row below the glyphs: navy fading to light blue
    assert!(((r >> 16) & 255) > ((l >> 16) & 255), "{:06x} -> {:06x}", l, r);
    assert_eq!(b.get(0, 0), W_FACE);
    assert_eq!(b.get(1, 1), W_HILIGHT);
    assert_eq!(b.get(99, 59), W_DARK);
    assert_eq!(b.get(4, 4), W_TITLE_L, "the gradient starts navy at the left of the bar");
    let mut i = Buffer::new(100, 60);
    i.frame(0, 0, 100, 60, "Hi", FR_MIN | FR_MAX);
    let g = i.get(46, 19);
    assert!(g & 255 == (g >> 8) & 255 && g & 255 == (g >> 16) & 255, "inactive title bar is grey: {:06x}", g);
    assert_eq!(b.get(10, 30), W_FACE, "the client area (x+4, y+22) is the 3D face colour");
    let (a, c) = (b.get(100 - 4 - 18 + 4, 4 + 5), b.get(100 - 4 - 18 + 8, 4 + 8));
    assert_eq!(a, W_FACE, "the close button face");
    assert_eq!(c, C_BLACK, "the close glyph");
}

#[test]
fn cursor_and_hash() {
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

// ---------------------------------------------------------------- console windows and program kinds
mod console_window {
    use nova_gui::api::{launch_program, program_kind, ProgKind};
    use nova_gui::console::WindowPlatform;
    use nova_gui::fake::FakeGui;
    use nova_gui::{Event, Gui};
    use nova_tui::keys::Key;
    use nova_tui::platform::Platform;
    use nova_tui::Console;

    #[test]
    fn programs_are_classified_by_name() {
        assert_eq!(program_kind("/apps/edit.efi"), ProgKind::Window { single: false });
        assert_eq!(program_kind("NC"), ProgKind::Window { single: false });
        assert_eq!(program_kind("/apps/clock"), ProgKind::Window { single: true });
        assert_eq!(program_kind("apps/doom"), ProgKind::Game);
        assert_eq!(program_kind("/apps/hello.efi"), ProgKind::Console);
        assert_eq!(program_kind("a-very-long-program-name"), ProgKind::Console);
    }

    #[test]
    fn plain_console_programs_run_inside_a_terminal_window() {
        let mut g = FakeGui::new();
        assert!(launch_program(&mut g, "/apps/hello.efi", "hello a b") >= 0);
        assert!(launch_program(&mut g, "/apps/edit", "edit x") >= 0);
        launch_program(&mut g, "/apps/doom", "doom");
        assert_eq!(g.launched, [("/apps/terminal".to_string(), "terminal hello a b".to_string(), 0), ("/apps/edit".to_string(), "edit x".to_string(), 0)]);
        assert_eq!(g.console, ["!doom"]);
    }

    #[test]
    fn a_console_draws_into_the_window_and_gets_its_keys_and_the_close_request() {
        let mut p = WindowPlatform::open(FakeGui::new(), "Test", Key::F(10).to_raw()).unwrap();
        let (w, h) = p.pixel_size().unwrap();
        assert_eq!((w, h), (624, 340));
        let win = p.window();
        p.gui().key(win, 'x');
        p.gui().push(win, Event::Close);
        let mut con = Console::new(p);
        assert_eq!(con.size(), (104, 37), "6x9 cells at scale 1");
        con.put(0, 0, 0x1F, "Hi");
        con.flush();
        let lit = { let p = con.platform_mut(); let s = p.gui().surface(win).unwrap(); s.pixels().iter().filter(|&&c| c != 0xC0C0C0).count() };
        assert!(lit > 0, "glyph pixels reached the window surface");
        assert_eq!(con.read_key(), Key::Char('x'));
        assert_eq!(con.read_key(), Key::F(10), "closing the window asks the program to quit");
        drop(con);
    }

    #[test]
    fn without_a_desktop_the_window_is_refused() {
        let mut g = FakeGui::new();
        g.no_desktop = true;
        assert!(WindowPlatform::open(g, "Test", Key::Esc.to_raw()).is_err());
    }
}

mod hosted_console {
    use nova_gui::console::WindowPlatform;
    use nova_gui::fake::FakeGui;
    use nova_gui::Gui;
    use nova_tui::keys::Key;
    use nova_tui::platform::Platform;

    #[test]
    fn a_program_can_draw_in_its_hosts_window_and_leaves_it_open() {
        let mut g = FakeGui::new();
        let host = g.create_window("Terminal", 456, 230, 0).unwrap();
        let p = WindowPlatform::attach(g, host, Key::F(10).to_raw()).unwrap();
        assert_eq!(p.pixel_size(), Some((456, 230)));
        assert_eq!(p.window(), host);
        drop(p);
    }
}
