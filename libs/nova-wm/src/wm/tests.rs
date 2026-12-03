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
fn the_wheel_goes_to_the_client_area_under_the_pointer() {
    let mut w = wm();
    let a = w.api_create(0, "A", 300, 200, 0);
    drain(&mut w);
    let (ox, oy) = { let i = w.api_get_info(a).unwrap(); (i.x, i.y) };
    w.on_pointer(ox + 30, oy + 40, 0);
    drain(&mut w);
    w.on_wheel(-3);
    let ev = drain(&mut w);
    assert_eq!(ev.len(), 1);
    assert_eq!((ev[0].kind, ev[0].a, ev[0].b, ev[0].c), (ev::WHEEL, 30, 40, -3), "client coordinates and the notches");
    w.on_pointer(2, 2, 0);                                     // the desktop: nobody gets it
    drain(&mut w);
    w.on_wheel(1);
    assert!(drain(&mut w).is_empty());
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
    assert_eq!((w.win(a).unwrap().x, w.win(a).unwrap().y), (0, TB_H), "clamped at the left edge and below the taskbar");
}

#[test]
fn maximise_restore_and_minimise() {
    let mut w = wm();
    let a = w.api_create(0, "Win", 200, 100, wf::RESIZABLE);
    w.api_move(a, 50, 60);
    drain(&mut w);
    w.api_set_state(a, MAXIMIZED);
    let info = w.api_get_info(a).unwrap();
    assert_eq!((info.x, info.y, info.width, info.height, info.state), (4, TB_H + 22, GW - 8, GH - TB_H - 26, MAXIMIZED));
    assert!(drain(&mut w).iter().any(|e| e.kind == ev::RESIZE && e.a == GW - 8));
    w.api_set_state(a, NORMAL);
    let info = w.api_get_info(a).unwrap();
    assert_eq!((info.x, info.width, info.height), (54, 200, 100));
    w.api_set_state(a, MINIMIZED);
    assert_eq!(w.api_get_info(a).unwrap().focused, 0);
    // a minimised window lives on the taskbar: its button restores it
    let btn = w.taskbar_buttons().iter().find(|b| b.0 == a as usize - 1).copied().unwrap();
    click(&mut w, btn.1 + 4, 8);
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
    w.api_move(a, 20, 40);                                          // below the 32 px taskbar
    drain(&mut w);
    // client origin = 24,62
    w.on_pointer(34, 72, 0); w.on_pointer(34, 72, 2); w.on_pointer(34, 72, 0);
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
    assert_eq!(w.frame.get(300, 380), nova_gui::theme::desktop_at(380, w.gh), "desktop background is back");
}

#[test]
fn frame_pixels_show_active_and_inactive_titles() {
    let mut w = wm();
    let a = w.api_create(0, "A", 200, 100, 0);
    w.api_move(a, 10, 40);
    let b = w.api_create(0, "B", 200, 100, 0);
    w.api_move(b, 300, 40);
    w.compose();
    let (inactive, active) = (w.frame.get(10 + 4 + 40, 40 + 4 + 15), w.frame.get(300 + 4 + 40, 40 + 4 + 15));
    let (ir, ig, ib) = ((inactive >> 16) & 255, (inactive >> 8) & 255, inactive & 255);
    assert!(ir > 0xD0 && ig > 0xD0 && ib > 0xD0, "inactive title bar is light: {:06x}", inactive);
    assert_eq!(active, nova_gui::theme::W_TITLE_L, "active title bar is the accent colour");
    assert_eq!(w.frame.get(10 + 1, 40 + 1), nova_gui::theme::W_FACE, "face margin inside the 1 px border");
}

#[test]
fn desktop_layer_stays_at_the_bottom() {
    let mut w = wm();
    let d = w.api_create(0, "Desk", 640, 400 - TB_H, wf::DESKTOP | wf::NOFRAME);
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

// ---- the Windows 2000 frame
#[test]
fn win2k_frame_has_a_close_button_and_keeps_min_max_zones_shifted_left() {
    let mut w = wm();
    let a = w.api_create(0, "A", 200, 100, wf::RESIZABLE);
    drain(&mut w);
    let (fx, fy) = { let m = w.win(a).unwrap(); (m.x, m.y) };
    let (right, ty) = (fx + 4 + 200, fy + 4);
    assert_eq!(w.win(a).unwrap().zone(right - 9, ty + 9), Zone::Close);
    assert_eq!(w.win(a).unwrap().zone(right - 27, ty + 9), Zone::Max);
    assert_eq!(w.win(a).unwrap().zone(right - 45, ty + 9), Zone::Min);
    assert_eq!(w.win(a).unwrap().zone(right - 70, ty + 9), Zone::Title);
    assert_eq!(w.win(a).unwrap().zone(fx + 8, ty + 9), Zone::Sys);
    click(&mut w, right - 9, ty + 9);
    assert_eq!(kinds(&drain(&mut w)), [ev::CLOSE]);
    click(&mut w, right - 27, ty + 9);
    assert_eq!(w.api_get_info(a).unwrap().state, MAXIMIZED);
}

#[test]
fn win2k_compose_recolours_the_desktop_and_draws_a_gradient_title_bar() {
    let mut w = wm();
    let a = w.api_create(0, "Win2k", 200, 100, wf::RESIZABLE);
    let (p, cw, ch, stride) = w.api_surface(a).unwrap();
    // SAFETY: the surface of a live window, cw x ch pixels with `stride` pixels per row.
    unsafe { for y in 0..ch as usize { for x in 0..cw as usize { *p.add(y * stride as usize + x) = C_GRAY; } } }
    w.compose();
    let f = &w.frame;
    let (fx, fy) = { let m = w.win(a).unwrap(); (m.x, m.y) };
    assert_eq!(f.get(5, 100), nova_gui::theme::desktop_at(100, w.gh), "desktop gradient");
    assert_eq!(f.get(fx + 20, fy + 40), nova_gui::theme::W_FACE, "client area: classic gray recoloured to the 2000 face");
    let (left, right) = (f.get(fx + 4 + 22, fy + 4 + 15), f.get(fx + 4 + 200 - 60, fy + 4 + 15));
    assert_eq!((left, right), (nova_gui::theme::W_TITLE_L, nova_gui::theme::W_TITLE_L), "the active title bar is a solid accent");
    assert_eq!(f.get(fx + 4 + 200 - 18 + 3, fy + 4 + 4), nova_gui::theme::W_TITLE_L, "flat close button");
    if let Ok(path) = std::env::var("NOVA_DUMP_PPM") {
        let mut v = std::format!("P6\n{} {}\n255\n", f.width(), f.height()).into_bytes();
        for p in f.data() { v.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]); }
        std::fs::write(path, v).unwrap();
    }
}

#[test]
fn a_larger_desktop_allows_bigger_windows_and_maximises_to_it() {
    let mut w = Wm::new();
    w.set_desktop(960, 600);
    w.session = true;
    assert_eq!((w.gw, w.gh, w.frame.width(), w.frame.height()), (960, 600, 960, 600));
    assert_eq!(w.api_create(0, "big", 900, 560, wf::RESIZABLE), 1);
    assert_eq!(w.api_create(0, "too big", 961, 100, 0), -E_INVAL);
    let (_, cw, ch, stride) = w.api_surface(1).unwrap();
    assert_eq!((cw, ch, stride), (900, 560, 960));
    w.set_state(0, MAXIMIZED);
    assert_eq!((w.win(1).unwrap().cw, w.win(1).unwrap().ch), (960 - 8, 600 - TB_H - 26));
    w.compose();
    assert_eq!(w.frame.data().len(), 960 * 600);
    // never smaller than the classic size
    let mut s = Wm::new();
    s.set_desktop(100, 100);
    assert_eq!((s.gw, s.gh), (GW, GH));
}

// ---- taskbar at the top and the Nova menu
fn tb_wm() -> Wm { wm() }

#[test]
fn windows_stay_below_the_taskbar_and_maximise_to_the_work_area() {
    let mut w = tb_wm();
    assert_eq!(w.work_h(), 400 - TB_H);
    assert_eq!(w.api_create(0, "tall", 100, 400 - TB_H + 1, 0), -E_INVAL, "taller than the work area");
    let a = w.api_create(0, "A", 200, 100, wf::RESIZABLE);
    w.win(a).map(|m| assert!(m.y >= TB_H));
    // drag the title bar far up: the frame stops at the taskbar
    let (fx, fy) = { let m = w.win(a).unwrap(); (m.x, m.y) };
    w.on_pointer(fx + 40, fy + 9, 0); w.on_pointer(fx + 40, fy + 9, 1); w.on_pointer(fx + 40, TB_H + 2, 1); w.on_pointer(fx + 40, TB_H + 2, 0);
    assert_eq!(w.win(a).unwrap().y, TB_H);
    w.set_state(a as usize - 1, MAXIMIZED);
    let m = w.win(a).unwrap();
    assert_eq!((m.x, m.y, m.cw, m.ch), (0, TB_H, 640 - 8, 400 - TB_H - 26));
}

#[test]
fn taskbar_buttons_raise_minimise_and_restore_windows() {
    let mut w = tb_wm();
    let a = w.api_create(0, "A", 200, 100, 0);
    let b = w.api_create(0, "B", 200, 100, 0);
    drain(&mut w);
    let btns = w.taskbar_buttons();
    assert_eq!(btns.len(), 2);
    let (ax, bx) = (btns[0].1 + 4, btns[1].1 + 4);
    click(&mut w, ax, 8);                                      // A is not active: raise it
    assert_eq!(w.api_get_info(a).unwrap().focused, 1);
    click(&mut w, ax, 8);                                      // active: minimise
    assert_eq!(w.api_get_info(a).unwrap().state, MINIMIZED);
    click(&mut w, bx, 8);                                      // B (now active by fallback or not): toggles
    click(&mut w, ax, 8);                                      // restore A
    assert_eq!(w.api_get_info(a).unwrap().state, NORMAL);
    let _ = b;
}

#[test]
fn nova_menu_opens_picks_a_command_and_closes_on_outside_clicks() {
    let mut w = tb_wm();
    let (bx, by) = (NOVA_BTN.0 + 5, NOVA_BTN.1 + 5);
    click(&mut w, bx, by);
    assert!(w.nova_open);
    let (mx, my, _, _) = w.nova_menu_rect();
    w.on_pointer(mx + 40, my + 3 + 22 * 4 + 6, 0);            // hover: Calculator is the 5th item
    assert_eq!(w.nova_sel.map(|k| NOVA_ITEMS[k].0), Some("Calculator"));
    click(&mut w, mx + 40, my + 3 + 22 * 4 + 6);
    assert!(!w.nova_open);
    assert_eq!(w.take_nova_command(), Some("@calc"));
    assert_eq!(w.take_nova_command(), None);
    click(&mut w, bx, by); assert!(w.nova_open);
    click(&mut w, 300, 200);                                  // elsewhere: just closes
    assert!(!w.nova_open && w.take_nova_command().is_none());
    click(&mut w, bx, by);
    let (mx, my, mw, _) = w.nova_menu_rect();
    click(&mut w, mx + mw / 2, my + 3 + 22 * 8 + 3);          // the separator does nothing but close
    assert!(w.take_nova_command().is_none());
}

#[test]
fn taskbar_and_menu_are_drawn_on_top_of_windows() {
    let mut w = tb_wm();
    w.api_create(0, "Shown", 200, 100, 0);
    w.compose();
    assert_eq!(w.frame.get(300, 4), nova_gui::theme::W_FACE, "taskbar face");
    click(&mut w, NOVA_BTN.0 + 5, NOVA_BTN.1 + 5);
    w.compose();
    let (mx, my, _, _) = w.nova_menu_rect();
    assert_eq!(w.frame.get(mx + 100, my + 1), nova_gui::theme::W_FACE, "menu face inside the border");
    assert_eq!(w.frame.get(mx + 4, my + 5).max(1) > 1, true, "banner drawn");
}

#[test]
fn the_files_icon_on_the_desktop_selects_on_click_and_runs_on_double_click() {
    let mut w = wm();
    let (x, y) = (DI_X + DI_W / 2, DI_Y + 16);
    w.now = 1000; click(&mut w, x, y);
    assert_eq!(w.desk_sel, Some(0));
    assert_eq!(w.take_nova_command(), None, "one click only selects");
    w.compose();
    assert_ne!(w.frame.get(x, y), nova_gui::theme::W_DESKTOP, "the icon is drawn on the desktop");
    w.now = 1200; click(&mut w, x, y);
    assert_eq!(w.take_nova_command(), Some("@files"));
    assert_eq!(w.desk_sel, None);
    w.now = 3000; click(&mut w, x, y);
    click(&mut w, 400, 300);                           // empty desktop: the selection goes away
    assert_eq!(w.desk_sel, None);
    // a window over the icon takes the click
    let a = w.api_create(0, "Cover", 200, 120, 0);
    w.api_move(a, 4, TB_H + 4);
    click(&mut w, x, y);
    assert_eq!(w.desk_sel, None);
}


#[test]
fn alt_f4_closes_and_alt_space_opens_the_system_menu() {
    let mut w = wm();
    let a = w.api_create(0, "A", 200, 100, wf::RESIZABLE);
    drain(&mut w);
    w.on_key(ALT | 0x0E, 0);
    let ev = drain(&mut w);
    assert_eq!(kinds(&ev), [ev::CLOSE]);
    w.on_key(ALT, 32);
    assert!(w.has_sysmenu());
    w.on_key(2, 0); w.on_key(2, 0); w.on_key(0, 13);                // Down, Down, Enter = Maximize
    assert_eq!(w.api_get_info(a).unwrap().state, MAXIMIZED);
    drain(&mut w);
    w.on_key(0x0E, 0); w.on_key(ALT, 120);                          // plain F4 and other Alt keys reach the client
    let keys: alloc::vec::Vec<_> = drain(&mut w).iter().map(|e| (e.a, e.b)).collect();
    assert_eq!(keys, [(0x0E, 0), (0, 120)]);
}
