//! Extra UI flow checks beyond the C tests: every way out of the game, pause, the alert key, title mouse handling.
use realms_core::app::*;

fn frame(a: &mut App, now: &mut u32, keys: &[i32], mx: i32, my: i32, b: i32) -> bool {
    *now += 50; a.frame(&Input { mx, my, buttons: b, keys: keys.to_vec() }, *now)
}

#[test]
fn quit_paths() {
    let mut now = 0;
    // Esc on the title screen
    let mut a = App::new(); assert!(frame(&mut a, &mut now, &[K_ESC], 0, 0, 0));
    // title: Down, Down -> "Quit" (selection 3), Enter
    let mut a = App::new(); assert!(!frame(&mut a, &mut now, &[K_DOWN], 0, 0, 0)); assert!(frame(&mut a, &mut now, &[K_ENTER], 0, 0, 0));
    // title: click the Quit button
    let mut a = App::new(); frame(&mut a, &mut now, &[], 250, 260, 0); assert!(frame(&mut a, &mut now, &[], 250, 260, 1));
    // in game: Esc opens the menu, Down Down Enter = "Quit to Nova"
    let mut a = App::new(); frame(&mut a, &mut now, &[K_ENTER], 320, 200, 0);
    assert_eq!(a.scene, Scene::Play);
    assert!(!frame(&mut a, &mut now, &[K_ESC], 320, 200, 0)); assert!(a.menu);
    assert!(!frame(&mut a, &mut now, &[K_DOWN, K_DOWN], 320, 200, 0)); assert!(frame(&mut a, &mut now, &[K_ENTER], 320, 200, 0));
    // F10 toggles the menu, Esc closes it, Resume continues
    let mut a = App::new(); frame(&mut a, &mut now, &[K_ENTER], 320, 200, 0);
    frame(&mut a, &mut now, &[K_F10], 320, 200, 0); assert!(a.menu);
    frame(&mut a, &mut now, &[K_ESC], 320, 200, 0); assert!(!a.menu);
    frame(&mut a, &mut now, &[K_F10, K_ENTER], 320, 200, 0); assert!(!a.menu && !a.quit);
    // in game menu: Restart (Up from Resume wraps to Quit; Down once = Restart)
    frame(&mut a, &mut now, &[K_F10, K_DOWN, K_ENTER], 320, 200, 0); assert_eq!(a.scene, Scene::Play); assert!(a.g.tick >= 4 && a.g.tick < 20);
}

#[test]
fn pause_and_keys() {
    let mut now = 0; let mut a = App::new(); frame(&mut a, &mut now, &[K_ENTER], 320, 200, 0);
    for _ in 0..5 { frame(&mut a, &mut now, &[], 320, 200, 0); }
    let t = a.g.tick; frame(&mut a, &mut now, &[b'P' as i32], 320, 200, 0); assert!(a.paused);
    for _ in 0..10 { frame(&mut a, &mut now, &[], 320, 200, 0); } assert_eq!(a.g.tick, t, "paused: the world stands still");
    frame(&mut a, &mut now, &[b'p' as i32], 320, 200, 0); assert!(!a.paused);
    let cx = a.camx; frame(&mut a, &mut now, &[K_RIGHT], 320, 200, 0); assert!(a.camx >= cx);   // clamped at the map edge or moved
    // 'b' without a selection does nothing; selecting nothing keeps the build menu closed
    frame(&mut a, &mut now, &[b'b' as i32], 320, 200, 0); assert_eq!(a.place, -1);
}

#[test]
fn title_selection_by_mouse_and_keys() {
    let mut now = 0; let mut a = App::new();
    frame(&mut a, &mut now, &[], 160, 160, 0); frame(&mut a, &mut now, &[], 160, 160, 1); assert_eq!(a.map, 1, "second map button");
    frame(&mut a, &mut now, &[], 160, 160, 0); frame(&mut a, &mut now, &[b'3' as i32], 0, 0, 0); assert_eq!(a.map, 2);
    frame(&mut a, &mut now, &[], 100, 210, 0); frame(&mut a, &mut now, &[], 100, 210, 1); assert_eq!(a.diff, 0, "easy");
    frame(&mut a, &mut now, &[], 100, 210, 0); frame(&mut a, &mut now, &[], 100, 260, 0); frame(&mut a, &mut now, &[], 100, 260, 1); assert_eq!(a.scene, Scene::Play, "Start Game button");
}
