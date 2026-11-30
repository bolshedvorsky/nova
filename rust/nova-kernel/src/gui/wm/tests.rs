//! Unit tests of the window manager alone (no tasks, no platform): geometry, focus, events, the system menu.
use super::*;

fn wm() -> Wm { let mut w = Wm::new(); w.session = true; w }
/// Drain every event of owner 0.
fn drain(w: &mut Wm) -> alloc::vec::Vec<GuiEvent> { let mut v = alloc::vec::Vec::new(); while let Some(e) = w.pop_for(0) { v.push(e); } v }
fn kinds(v: &[GuiEvent]) -> alloc::vec::Vec<i32> { v.iter().map(|e| e.kind).collect() }
fn click(w: &mut Wm, x: i32, y: i32) { w.on_pointer(x, y, 0); w.on_pointer(x, y, 1); w.on_pointer(x, y, 0); }

#[test]
fn create_needs_a_session_and_validates_the_size() {
    let mut w = Wm::new();
    assert_eq!(w.api_create(0, "a", 100, 100, 0), -E_NODEV);
    w.session = true;
    assert_eq!(w.api_create(0, "a", 0, 10, 0), -E_INVAL);
    assert_eq!(w.api_create(0, "a", 641, 10, 0), -E_INVAL);
    assert_eq!(w.api_create(0, "a", 100, 80, 0), 1);
    assert_eq!(w.api_create(0, "b", 100, 80, 0), 2);
    // cascade placement 40,40 then +22
    assert_eq!((w.win(1).unwrap().x, w.win(2).unwrap().x), (40, 62));
    assert_eq!(w.api_destroy(9), -E_INVAL);
    for i in 0..22 { assert!(w.api_create(0, "x", 10, 10, 0) > 0, "{}", i); }
    assert_eq!(w.api_create(0, "full", 10, 10, 0), -E_NOMEM, "24 windows at most");
}

#[test]
fn focus_follows_creation_click_and_destroy() {
    let mut w = wm();
    let a = w.api_create(0, "A", 200, 100, 0);
    let b = w.api_create(0, "B", 200, 100, 0);
    assert_eq!(kinds(&drain(&mut w)), [ev::FOCUS, ev::FOCUS, ev::FOCUS]);   // A gained, A lost, B gained
    assert!(w.api_get_info(b).unwrap().focused == 1 && w.api_get_info(a).unwrap().focused == 0);
    // B sits at 62,62; A at 40,40: click A's visible title bar strip
    click(&mut w, 45, 50);
    assert_eq!(w.api_get_info(a).unwrap().focused, 1);
    w.api_destroy(a);
    assert_eq!(w.api_get_info(b).unwrap().focused, 1, "focus falls back to the top window");
}

#[test]
fn pointer_moves_are_coalesced_and_the_queue_drops_the_oldest() {
    let mut w = wm();
    let a = w.api_create(0, "A", 300, 200, 0);
    drain(&mut w);
    let (ox, oy) = { let i = w.api_get_info(a).unwrap(); (i.x, i.y) };
    w.on_pointer(ox + 5, oy + 5, 0); w.on_pointer(ox + 6, oy + 6, 0); w.on_pointer(ox + 7, oy + 8, 0);
    let ev = drain(&mut w);
    assert_eq!(ev.len(), 1);
    assert_eq!((ev[0].kind, ev[0].a, ev[0].b), (ev::MOUSE, 7, 8));
    for i in 0..(EVQ as i32 + 10) { w.on_key(0, 65 + (i % 20) as u16); }
    let ev = drain(&mut w);
    assert_eq!(ev.len(), EVQ);
    assert_eq!(ev[EVQ - 1].b, 65 + ((EVQ as i32 + 9) % 20));
}

#[test]
fn title_drag_moves_and_clamps_to_the_screen() {
    let mut w = wm();
    let a = w.api_create(0, "A", 200, 100, 0);
    w.api_move(a, 100, 100);
    w.on_pointer(150, 108, 0); w.on_pointer(150, 108, 1);          // in the title bar
    w.on_pointer(190, 140, 1); w.on_pointer(190, 140, 0);
    assert_eq!((w.win(a).unwrap().x, w.win(a).unwrap().y), (140, 132));
    w.on_pointer(190, 140 - 132 + 108, 0);
    w.on_pointer(200, 150, 1); w.on_pointer(-300, -300, 1); w.on_pointer(-300, -300, 0);
    assert_eq!((w.win(a).unwrap().x, w.win(a).unwrap().y), (0, 0));
}

#[test]
fn maximise_restore_minimise_and_icons() {
    let mut w = wm();
    let a = w.api_create(0, "Win", 200, 100, wf::RESIZABLE);
    w.api_move(a, 50, 60);
    drain(&mut w);
    w.api_set_state(a, MAXIMIZED);
    let info = w.api_get_info(a).unwrap();
    assert_eq!((info.x, info.y, info.width, info.height, info.state), (4, 22, GW - 8, GH - 26, MAXIMIZED));
    assert!(drain(&mut w).iter().any(|e| e.kind == ev::RESIZE && e.a == GW - 8));
    w.api_set_state(a, NORMAL);
    let info = w.api_get_info(a).unwrap();
    assert_eq!((info.x, info.width, info.height), (54, 200, 100));
    w.api_set_state(a, MINIMIZED);
    assert_eq!(w.api_get_info(a).unwrap().focused, 0);
    // the icon sits bottom right; a double click restores it
    let (ix, iy) = (GW - ICW + 10, GH - ICH + 5);
    w.now = 1000; click(&mut w, ix, iy);
    assert_eq!(w.selected_min(), (a - 1));
    w.now = 1100; click(&mut w, ix, iy);
    assert_eq!(w.api_get_info(a).unwrap().state, NORMAL);
    // NOMIN windows refuse to minimise
    let b = w.api_create(0, "Fixed", 50, 50, wf::NOMIN);
    w.api_set_state(b, MINIMIZED);
    assert_eq!(w.api_get_info(b).unwrap().state, NORMAL);
}

#[test]
fn border_resize_respects_the_minimum_and_posts_resize() {
    let mut w = wm();
    let a = w.api_create(0, "R", 200, 100, wf::RESIZABLE);
    w.api_move(a, 100, 100);
    drain(&mut w);
    let (fw, fh) = (208, 126);
    let (cx, cy) = (100 + fw - 2, 100 + fh - 2);                    // bottom-right corner of the frame
    w.on_pointer(cx, cy, 0); w.on_pointer(cx, cy, 1);
    w.on_pointer(cx + 40, cy + 30, 1);
    assert_eq!((w.win(a).unwrap().cw, w.win(a).unwrap().ch), (240, 130));
    w.on_pointer(cx - 400, cy - 400, 1); w.on_pointer(cx - 400, cy - 400, 0);
    assert_eq!((w.win(a).unwrap().cw, w.win(a).unwrap().ch), (MINCW, MINCH));
    assert!(drain(&mut w).iter().filter(|e| e.kind == ev::RESIZE).count() >= 2);
}

#[test]
fn right_button_and_client_clicks_carry_client_coordinates() {
    let mut w = wm();
    let a = w.api_create(0, "A", 200, 100, 0);
    w.api_move(a, 20, 30);
    drain(&mut w);
    // client origin = 24,52
    w.on_pointer(34, 62, 0); w.on_pointer(34, 62, 2); w.on_pointer(34, 62, 0);
    let ev = drain(&mut w);
    let b: alloc::vec::Vec<_> = ev.iter().filter(|e| e.kind == ev::BUTTON).map(|e| (e.a, e.b, e.c, e.d)).collect();
    assert_eq!(b, [(10, 10, 2, 2), (10, 10, 0, 2)]);
}

#[test]
fn system_menu_double_click_closes_and_menu_items_work() {
    let mut w = wm();
    let a = w.api_create(0, "S", 200, 100, wf::RESIZABLE);
    w.api_move(a, 100, 100);
    drain(&mut w);
    w.now = 10; click(&mut w, 110, 110);
    assert!(w.has_sysmenu());
    w.now = 50; click(&mut w, 110, 110);                           // double click on the gadget
    assert!(!w.has_sysmenu());
    assert!(kinds(&drain(&mut w)).contains(&ev::CLOSE));
    // keyboard: open by click, Down, Down, Enter = Maximize
    w.now = 2000; click(&mut w, 110, 110);
    w.on_key(2, 0); w.on_key(2, 0); w.on_key(0, 13);
    assert_eq!(w.api_get_info(a).unwrap().state, MAXIMIZED);
}

#[test]
fn full_screen_window_is_exclusive() {
    let mut w = wm();
    let a = w.api_create(0, "A", 200, 100, 0);
    let g = w.api_create(0, "Game", 640, 400, wf::FULLSCREEN);
    drain(&mut w);
    w.on_key(0, 120);
    w.on_pointer(10, 20, 0); w.on_pointer(10, 20, 1);
    let ev = drain(&mut w);
    assert!(ev.iter().all(|e| e.win == g), "everything goes to the full-screen window");
    assert!(ev.iter().any(|e| e.kind == ev::BUTTON && (e.a, e.b) == (10, 20)), "screen coordinates");
    w.compose();
    assert_eq!(w.frame.get(5, 5), C_GRAY, "only the game is composed");
    w.api_destroy(g);
    assert_eq!(w.api_get_info(a).unwrap().focused, 1);
    w.compose();
    assert_eq!(w.frame.get(300, 380), C_WHITE, "desktop background is back");
}

#[test]
fn frame_pixels_show_active_and_inactive_titles() {
    let mut w = wm();
    let a = w.api_create(0, "A", 200, 100, 0);
    w.api_move(a, 10, 10);
    let b = w.api_create(0, "B", 200, 100, 0);
    w.api_move(b, 300, 10);
    w.compose();
    assert_eq!(w.frame.get(100, 15), C_WHITE, "inactive title bar is white");
    assert_eq!(w.frame.get(400, 15), C_NAVY, "active title bar is navy");
    assert_eq!(w.frame.get(10, 10), C_BLACK, "black outer border");
}

#[test]
fn desktop_layer_stays_at_the_bottom() {
    let mut w = wm();
    let d = w.api_create(0, "Desk", 640, 400, wf::DESKTOP | wf::NOFRAME);
    let a = w.api_create(0, "A", 100, 100, 0);
    w.api_raise(d);
    assert_eq!(w.debug_window(0).unwrap().title, "Desk");
    assert_eq!(w.debug_window(1).unwrap().title, "A");
    let _ = a;
}

#[test]
fn titles_are_cut_at_39_bytes() {
    let mut w = wm();
    let a = w.api_create(0, &"é".repeat(30), 100, 100, 0);
    assert!(w.win(a).unwrap().title.len() <= 39);
}
