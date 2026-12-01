//! Minesweeper as a desktop window, driven through the fake GUI service: clicks, keys, resizing, best times, pixels.
use nova_clients::run;
use nova_fs::std_fs::StdFs;
use nova_gui::fake::FakeGui;
use nova_gui::{Buffer, Event, Surface};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use winmine_core::gui::{Mines, Target, CELL};
use winmine_core::mine::*;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct Rig { gui: FakeGui, app: Mines<StdFs>, win: i32, dir: PathBuf }

fn rig() -> Rig {
    let dir = std::env::temp_dir().join(format!("mines-gui-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst)));
    fs::create_dir_all(&dir).unwrap();
    let mut gui = FakeGui::new();
    let app = Mines::open(&mut gui, StdFs::new(&dir, "/")).unwrap();
    let win = gui.first().id;
    Rig { gui, app, win, dir }
}

impl Rig {
    /// Centre of a board cell in window pixels (beginner: the board starts at x = 162, y = 96).
    fn cell(&self, x: i32, y: i32) -> (i32, i32) { (162 + x * CELL + CELL / 2, 96 + y * CELL + CELL / 2) }
    fn lclick(&mut self, x: i32, y: i32) { let (px, py) = self.cell(x, y); self.gui.click(self.win, px, py); }
    fn rclick(&mut self, x: i32, y: i32) { let (px, py) = self.cell(x, y); self.gui.rclick(self.win, px, py); }
    fn go(&mut self) { run(&mut self.gui, &mut self.app); }
    fn button(&mut self, t: Target) { let r = self.app.target_rect(t); self.gui.click(self.win, r.x + r.w / 2, r.y + r.h / 2); }
    /// A board with mines at the given cells, in play.
    fn mines_at(&mut self, cells: &[(i32, i32)]) {
        let (w, h) = (self.app.bd.w, self.app.bd.h);
        self.app.bd.init(w, h, cells.len() as i32, 1);
        for &(x, y) in cells { let i = self.app.bd.idx(x, y); self.app.bd.mine[i] = 1; }
        self.app.bd.state = GS_PLAY;
    }
    fn shot(&self) -> Buffer { let (w, h) = self.app.window_size(); let mut b = Buffer::new(w, h); self.app.paint(&mut b); b }
}

/// Three mines walling off the top right square, so a flood never wins the game by itself.
const CORNER: [(i32, i32); 3] = [(7, 0), (7, 1), (8, 1)];

fn has(b: &Buffer, c: u32) -> bool { b.data().iter().any(|&p| p == c) }

#[test]
fn the_window_fits_the_board_and_paints_it() {
    let r = rig();
    assert_eq!(r.app.window_size(), (540, 32 + 50 + 9 * 24 + 28 + 22));
    assert_eq!(r.gui.first().title, "Minesweeper");
    let b = r.shot();
    assert!(has(&b, 0x007ACC), "status bar");
    assert!(has(&b, 0x4A4A50), "hidden squares");
    assert!(has(&b, 0xFF3B30), "red counters");
    assert!(has(&b, 0xF7D038), "the face");
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn left_click_reveals_and_floods() {
    let mut r = rig();
    r.mines_at(&CORNER);
    r.lclick(0, 8);
    r.go();
    assert_eq!(r.app.bd.state, GS_PLAY, "the enclosed corner stays shut, so the game goes on");
    assert!(r.app.bd.opened > 60, "the zero region flooded: {}", r.app.bd.opened);
    assert!(r.app.status().contains("mines left"));
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn clicking_a_mine_loses_and_the_face_starts_over() {
    let mut r = rig();
    r.mines_at(&[(0, 0), (5, 5)]);
    r.lclick(0, 0);
    r.go();
    assert_eq!(r.app.bd.state, GS_LOST);
    assert!(r.app.status().contains("Boom"));
    assert!(has(&r.shot(), 0x8B1A1A), "the exploded mine is red");
    let mut r2 = rig();
    r2.mines_at(&[(0, 0)]);
    r2.lclick(0, 0);
    r2.button(Target::Face);
    r2.go();
    assert_eq!(r2.app.bd.state, GS_READY, "the face starts a new game");
    fs::remove_dir_all(&r.dir).ok();
    fs::remove_dir_all(&r2.dir).ok();
}

#[test]
fn right_click_flags_and_cycles_through_the_question_mark() {
    let mut r = rig();
    r.mines_at(&[(0, 0)]);
    r.rclick(3, 3); r.go();
    assert_eq!((r.app.bd.flags, r.app.bd.left()), (1, 0));
    let mut r2 = rig();
    r2.mines_at(&[(0, 0)]);
    r2.rclick(3, 3); r2.rclick(3, 3); r2.go();
    let i = r2.app.bd.idx(3, 3);
    assert_eq!(r2.app.bd.st[i], CS_QUESTION);
    fs::remove_dir_all(&r.dir).ok();
    fs::remove_dir_all(&r2.dir).ok();
}

#[test]
fn both_buttons_chord_around_a_satisfied_number() {
    let mut r = rig();
    r.mines_at(&[(0, 0), (7, 0), (7, 1), (8, 1)]);
    r.lclick(1, 1);                                     // a 1
    r.rclick(0, 0);                                     // flag the mine
    let (px, py) = r.cell(1, 1);
    r.gui.mv(r.win, px, py, 0);
    r.gui.push(r.win, Event::Button { x: px, y: py, buttons: 1, changed: 1 });
    r.gui.push(r.win, Event::Button { x: px, y: py, buttons: 3, changed: 2 });
    r.gui.push(r.win, Event::Button { x: px, y: py, buttons: 0, changed: 3 });
    r.go();
    let i = r.app.bd.idx(2, 2);
    assert_eq!(r.app.bd.st[i], CS_OPEN, "the neighbours opened");
    assert_eq!(r.app.bd.state, GS_PLAY);
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn keyboard_moves_reveals_and_flags() {
    let mut r = rig();
    r.mines_at(&[(0, 0)]);
    r.gui.scan(r.win, 3);                               // right
    r.gui.scan(r.win, 2);                               // down
    r.gui.key(r.win, 'f');
    r.go();
    let i = r.app.bd.idx(5, 5);
    assert_eq!(r.app.bd.st[i], CS_FLAG, "the cursor starts in the middle (4,4) and moved to (5,5)");
    let mut r2 = rig();
    r2.mines_at(&[(0, 0)]);
    r2.gui.key(r2.win, ' ');
    r2.go();
    assert!(r2.app.bd.opened > 0);
    fs::remove_dir_all(&r.dir).ok();
    fs::remove_dir_all(&r2.dir).ok();
}

#[test]
fn level_buttons_resize_the_window() {
    let mut r = rig();
    r.button(Target::Expert);
    r.go();
    assert_eq!(r.app.level(), LV_EXPERT);
    assert_eq!((r.app.bd.w, r.app.bd.h, r.app.bd.mines), (30, 16, 99));
    assert_eq!(r.app.window_size(), (30 * CELL + 28, 32 + 50 + 16 * CELL + 28 + 22));
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn winning_asks_for_a_name_and_keeps_the_best_time() {
    let mut r = rig();
    let all: Vec<(i32, i32)> = (0..9).flat_map(|y| (0..9).map(move |x| (x, y))).filter(|&p| p != (4, 4)).collect();
    r.mines_at(&all);
    r.lclick(4, 4);                                      // the only safe square
    r.gui.type_text(r.win, "\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}Ada\r");   // clear "Anonymous", type a name
    r.go();
    assert_eq!(r.app.bd.state, GS_WON);
    assert_eq!(r.app.best_times().name[0], "Ada");
    let ini = fs::read_to_string(r.dir.join("winmine.ini")).unwrap();
    assert!(ini.contains("name=Ada"), "{}", ini);
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn the_timer_runs_after_the_first_move() {
    let mut r = rig();
    r.mines_at(&CORNER);
    r.lclick(0, 8);
    r.go();                                              // the idle loop advances the fake clock by the 250 ms timeouts
    assert!(r.app.seconds() >= 2, "{}", r.app.seconds());
    fs::remove_dir_all(&r.dir).ok();
}

#[test]
fn closing_the_window_ends_the_game() {
    let mut r = rig();
    r.gui.push(r.win, Event::Close);
    r.go();
    assert!(r.gui.wins.is_empty());
    let _ = r.shot().width();
    fs::remove_dir_all(&r.dir).ok();
}
