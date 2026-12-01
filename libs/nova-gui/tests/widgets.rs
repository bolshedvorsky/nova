//! The behaviour widgets of the GUI layer, driven with plain events.
use nova_gui::ui::{MenuItem, MenuOutcome, Rect};
use nova_gui::{Buffer, ClickTracker, Confirm, ConfirmOutcome, Event, MenuSystem, Prompt, PromptOutcome, ScrollBar};

fn key(ch: char) -> Event { Event::Key { scan: 0, ch: ch as u16 } }
fn press(x: i32, y: i32, b: i32) -> Event { Event::Button { x, y, buttons: b, changed: b } }
fn release(x: i32, y: i32, b: i32) -> Event { Event::Button { x, y, buttons: 0, changed: b } }

#[test]
fn double_clicks_need_the_same_target_and_time() {
    let mut c = ClickTracker::new();
    assert!(!c.click(5, 1000));
    assert!(c.click(5, 1200), "same target, 200 ms later");
    assert!(!c.click(5, 1300), "a double click starts over");
    assert!(!c.click(6, 1400) && !c.click(5, 1500), "another target never doubles");
    assert!(!c.click(5, 2500), "too slow");
}

#[test]
fn scroll_bar_pages_drags_and_wheels() {
    let track = Rect::new(100, 0, 12, 200);
    let mut sb = ScrollBar::new();
    assert_eq!(sb.press(track, 100, 20, 0, 50, 5), None, "outside the track");
    assert_eq!(sb.press(track, 100, 20, 0, 105, 190), Some(19), "below the thumb: one page (a view minus a line) down");
    assert!(!sb.dragging());
    assert_eq!(sb.press(track, 100, 20, 19, 105, 190), Some(38));
    assert_eq!(sb.press(track, 100, 20, 0, 105, 5), Some(0), "on the thumb: a drag starts, top stays");
    assert!(sb.dragging());
    let t = sb.drag(track, 100, 20, 160).unwrap();
    assert!(t > 40 && t <= 80, "dragged far down: {}", t);
    sb.release();
    assert!(sb.drag(track, 100, 20, 160).is_none());
    assert_eq!(ScrollBar::wheel(0, 2, 100, 20), 6);
    assert_eq!(ScrollBar::wheel(78, 2, 100, 20), 80, "stops at the end");
    assert_eq!(ScrollBar::wheel(1, -1, 100, 20), 0);
}

#[test]
fn menu_system_gives_the_popup_priority_and_closes_it_when_a_bar_menu_opens() {
    let bar = Rect::new(0, 0, 300, 24);
    let items = |_i: usize| vec![MenuItem::new(1, "One", "", true), MenuItem::new(2, "Two", "", true)];
    let mut m = MenuSystem::with_bar(&["File", "Edit"]);
    assert_eq!(m.event(&press(100, 100, 1), bar, (300, 200), &items), None, "nothing open: not a menu event");
    m.open_popup(&[MenuItem::new(9, "Copy", "", true)], 100, 100, (300, 200));
    assert!(m.popup_rect().is_some() && m.is_open());
    // a press on the bar title while the popup is open: the popup does not own that point, so it closes, then the bar opens
    assert_eq!(m.event(&press(10, 10, 1), bar, (300, 200), &items), Some(MenuOutcome::Closed));
    assert!(m.popup_rect().is_none());
    assert_eq!(m.event(&press(10, 10, 1), bar, (300, 200), &items), Some(MenuOutcome::Open));
    assert!(m.bar_menu_rect().is_some());
    let r = m.bar_menu_rect().unwrap();
    assert_eq!(m.event(&press(r.x + 20, r.y + 15, 1), bar, (300, 200), &items), Some(MenuOutcome::Chosen(1)));
    assert!(!m.is_open());
    // popup chosen with Enter after Down
    m.open_popup(&[MenuItem::new(9, "Copy", "", true)], 100, 100, (300, 200));
    assert_eq!(m.event(&Event::Key { scan: 2, ch: 0 }, bar, (300, 200), &items), Some(MenuOutcome::Open));
    assert_eq!(m.event(&key('\r'), bar, (300, 200), &items), Some(MenuOutcome::Chosen(9)));
    let mut b = Buffer::new(300, 200);
    m.paint(&mut b, bar);
}

#[test]
fn prompt_edits_accepts_and_cancels() {
    let mut p = Prompt::name("Name:", "ab");
    for c in "c/d:e".chars() { p.event(&key(c)); }
    assert_eq!(p.field.text(), "abcde", "separators are not typeable in a name");
    assert_eq!(p.event(&Event::Key { scan: 0x17, ch: 0 }), Some(PromptOutcome::Cancelled));
    assert_eq!(p.event(&key('\r')), Some(PromptOutcome::Accepted("abcde".into())));
    assert_eq!(p.event(&Event::Focus(true)), None);
}

#[test]
fn confirm_buttons_keys_and_mouse() {
    let area = Rect::new(0, 0, 400, 28);
    let mut c = Confirm::new("Save changes?", &[("Save", 'y'), ("Don't Save", 'n'), ("Cancel", '\0')], 0);
    assert_eq!(c.event(&key('n'), area), Some(ConfirmOutcome::Picked(1)));
    assert_eq!(c.event(&key('\r'), area), Some(ConfirmOutcome::Picked(0)));
    assert_eq!(c.event(&Event::Key { scan: 0x17, ch: 0 }, area), Some(ConfirmOutcome::Cancelled));
    let rects = c.button_rects(area);
    assert_eq!(rects.len(), 3);
    assert!(rects[0].right() < rects[1].x && rects[2].right() <= area.right());
    let r = rects[1];
    assert_eq!(c.event(&press(r.x + 3, r.y + 3, 1), area), Some(ConfirmOutcome::Open));
    assert_eq!(c.event(&release(r.x + 3, r.y + 3, 1), area), Some(ConfirmOutcome::Picked(1)));
    c.event(&press(r.x + 3, r.y + 3, 1), area);
    assert_eq!(c.event(&release(1, 1, 1), area), Some(ConfirmOutcome::Open), "released elsewhere: nothing picked");
    let mut b = Buffer::new(400, 28);
    c.paint(&mut b, area);
}
