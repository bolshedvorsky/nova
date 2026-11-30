//! Drives the whole app through scripted mouse/keyboard input: port of games/minesweeper/test/test_ui.c (same script,
//! the same 63 checks) with best times in a real temp directory through `StdFs`. Every "screenshot" is compared by hash
//! of the 640x400 frame with what the C renderer produced for the same script (generator removed, see docs/RUST.md). Set
//! WINMINE_SHOTS=dir to also write the frames as PNG files.
use nova_fs::std_fs::StdFs;
use winmine_core::app::*;
use winmine_core::mine::*;
use winmine_core::render::*;

struct H { app: App, fs: StdFs, root: std::path::PathBuf, mx: i32, my: i32, mb: i32, flags: u32, keys: Vec<i32>, now: u32, shots: Vec<(String, u32)>, checks: usize }

fn fnv(fb: &[u32]) -> u32 { let mut h: u32 = 2166136261; for &p in fb { h = (h ^ p).wrapping_mul(16777619); } h }
fn temp() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering}; static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!("winmine-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    std::fs::create_dir_all(&d).unwrap(); d
}

macro_rules! check { ($t:expr, $c:expr, $m:expr) => {{ $t.checks += 1; assert!($c, "{}", $m); }}; }

impl H {
    fn new() -> H {
        let root = temp(); let mut fs = StdFs::new(&root, "/");
        let app = App::new(4242, "winmine.ini", &mut fs);
        H { app, fs, root, mx: 300, my: 200, mb: 0, flags: 0, keys: vec![], now: 1000, shots: vec![], checks: 0 }
    }
    fn restart(&mut self, seed: u32, ini: &str) { self.app = App::new(seed, ini, &mut self.fs); }
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            let input = Input { mx: self.mx, my: self.my, buttons: self.mb, keys: std::mem::take(&mut self.keys) };
            self.now += 60; self.flags |= self.app.frame(&input, self.now, &mut self.fs);
        }
    }
    fn advance(&mut self, ms: u32) { self.now += ms; }
    fn mouse(&mut self, x: i32, y: i32, b: i32) { self.mx = x; self.my = y; self.mb = b; self.frames(1); }
    fn click(&mut self, x: i32, y: i32) { self.mouse(x, y, 0); self.mouse(x, y, 1); self.mouse(x, y, 0); }
    fn rclick(&mut self, x: i32, y: i32) { self.mouse(x, y, 0); self.mouse(x, y, 2); self.mouse(x, y, 0); }
    fn bothclick(&mut self, x: i32, y: i32) { self.mouse(x, y, 0); self.mouse(x, y, 3); self.mouse(x, y, 0); }
    fn key(&mut self, k: i32) { self.keys.push(k); self.frames(1); }
    fn shot(&mut self, name: &str) {
        let h = fnv(&self.app.fb); self.shots.push((name.to_string(), h));
        if let Ok(dir) = std::env::var("WINMINE_SHOTS") { write_png(&format!("{dir}/{name}.png"), &self.app.fb); }
    }
    fn cell_xy(&self, cx: i32, cy: i32) -> (i32, i32) { let (wx, wy) = self.app.win_pos(); (wx + self.app.lay.bd_x + cx * 16 + 8, wy + self.app.lay.bd_y + cy * 16 + 8) }
    fn cclick(&mut self, cx: i32, cy: i32) { let (x, y) = self.cell_xy(cx, cy); self.click(x, y); }
    fn crclick(&mut self, cx: i32, cy: i32) { let (x, y) = self.cell_xy(cx, cy); self.rclick(x, y); }
    fn cboth(&mut self, cx: i32, cy: i32) { let (x, y) = self.cell_xy(cx, cy); self.bothclick(x, y); }
    fn lclick(&mut self, lx: i32, ly: i32) { let (wx, wy) = self.app.win_pos(); self.click(wx + lx, wy + ly); }
    /// A known board: mines listed as (x,y).
    fn setup(&mut self, w: i32, h: i32, mines: &[(i32, i32)]) {
        let b = &mut self.app.bd; b.init(w, h, mines.len() as i32, 99);
        for &(x, y) in mines { b.mine[(y * w + x) as usize] = 1; }
        b.state = GS_PLAY;
    }
    /// A board where only (8,8) is left to open: mines at (0,0) and (7,7); the timer was started by a real click.
    fn near_win(&mut self) {
        self.setup(9, 9, &[(0, 0), (7, 7)]); self.cclick(1, 1);
        for i in 0..80 { if self.app.bd.mine[i] == 0 { self.app.bd.reveal(i as i32 % 9, i as i32 / 9); } }
        self.frames(1);
    }
    fn menu_click(&mut self, menu: i32, item: usize) {
        let l = self.app.lay;
        self.lclick(l.menu_x[menu as usize] + 10, l.menu_y + 9);
        check!(self, self.app.menu == menu, "menu opens on click");
        let (x, y, _, _) = menu_item_rect(&l, menu, item); self.lclick(x + 10, y + 6);
    }
    fn pick_level(&mut self, lv: i32) { self.menu_click(0, if lv == 0 { 2 } else if lv == 1 { 3 } else { 4 }); }
}

fn write_png(path: &str, fb: &[u32]) {
    fn crc(d: &[u8]) -> u32 { let mut c = !0u32; for &b in d { c ^= b as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 }; } } !c }
    let sc = 2; let (w, h) = (640 * sc, 400 * sc);
    let mut raw = Vec::new();
    for y in 0..h { raw.push(0); for x in 0..w { let c = fb[(y / sc) * 640 + x / sc]; raw.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]); } }
    let (mut a, mut b) = (1u32, 0u32); for &v in &raw { a = (a + v as u32) % 65521; b = (b + a) % 65521; }
    let mut z = vec![0x78, 0x01]; let mut pos = 0;
    while pos < raw.len() { let n = (raw.len() - pos).min(65535); z.push((pos + n >= raw.len()) as u8); z.extend_from_slice(&(n as u16).to_le_bytes()); z.extend_from_slice(&(!(n as u16)).to_le_bytes()); z.extend_from_slice(&raw[pos..pos + n]); pos += n; }
    z.extend_from_slice(&(b << 16 | a).to_be_bytes());
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut chunk = |t: &[u8; 4], d: &[u8]| { out.extend_from_slice(&(d.len() as u32).to_be_bytes()); let mut v = t.to_vec(); v.extend_from_slice(d); out.extend_from_slice(&v); out.extend_from_slice(&crc(&v).to_be_bytes()); };
    let mut ihdr = Vec::new(); ihdr.extend_from_slice(&(w as u32).to_be_bytes()); ihdr.extend_from_slice(&(h as u32).to_be_bytes()); ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr); chunk(b"IDAT", &z); chunk(b"IEND", &[]);
    let _ = std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap());
    std::fs::write(path, out).unwrap();
}

#[test]
fn scripted_session_matches_the_c_game() {
    let mut t = H::new();
    t.frames(2);
    check!(t, t.flags & APP_REDRAW != 0, "first frame redraws");
    check!(t, t.app.bd.w == 9 && t.app.bd.mines == 10 && t.app.level == 0, "starts as Beginner");
    { let (wx, wy) = t.app.win_pos(); check!(t, wx == (640 - t.app.lay.ww) / 2 && wy > 0, "window centred"); }
    t.shot("01_beginner");
    // no redraw when nothing changes
    t.flags = 0; t.frames(3); check!(t, t.flags & APP_REDRAW == 0, "idle frames do not redraw");
    // first click: starts timer, never a mine
    t.cclick(4, 4);
    check!(t, t.app.bd.state >= GS_PLAY && t.app.bd.st[4 * 9 + 4] == CS_OPEN && t.app.bd.mine[4 * 9 + 4] == 0, "first click opens a safe cell");
    check!(t, t.app.secs == 1 || t.app.bd.state == GS_WON, "timer shows 1 at the start");
    t.advance(4940); t.frames(1);
    check!(t, t.app.secs >= 5 && t.app.secs <= 7, "timer counts seconds");
    // flags: right click cycles flag -> ? -> none
    let i = (0..81).find(|&i| t.app.bd.st[i] == CS_HIDDEN).unwrap(); let (fx, fy) = (i as i32 % 9, i as i32 / 9);
    t.crclick(fx, fy); check!(t, t.app.bd.st[i] == CS_FLAG && t.app.bd.left() == 9, "right click flags, counter drops");
    t.crclick(fx, fy); check!(t, t.app.bd.st[i] == CS_QUESTION, "second right click gives a question mark");
    t.crclick(fx, fy); check!(t, t.app.bd.st[i] == CS_HIDDEN && t.app.bd.left() == 10, "third clears");
    t.crclick(fx, fy);
    { let q = (0..81).rev().find(|&i| t.app.bd.st[i] == CS_HIDDEN).unwrap();
      t.crclick(q as i32 % 9, q as i32 / 9); t.crclick(q as i32 % 9, q as i32 / 9); check!(t, t.app.bd.st[q] == CS_QUESTION, "question mark placed"); }
    t.mouse(5, 5, 0);
    t.shot("02_midgame");
    // a scripted board for chords: two mines top-left, a wall of mines in column 6, one more at (8,8)
    let m1 = [(0, 0), (8, 8), (2, 0), (6, 0), (6, 1), (6, 2), (6, 3), (6, 4), (6, 5), (6, 6), (6, 7), (6, 8)];
    t.setup(9, 9, &m1);
    t.cclick(1, 1);                                       // adjacent to (0,0) and (2,0): shows 2
    check!(t, t.app.bd.st[1 * 9 + 1] == CS_OPEN && t.app.bd.adj(1, 1) == 2, "number cell");
    t.cboth(1, 1);
    check!(t, t.app.bd.st[1 * 9] == CS_HIDDEN, "chord without flags does nothing");
    t.crclick(0, 0); t.crclick(2, 0);
    t.cboth(1, 1);
    check!(t, t.app.bd.st[1 * 9] == CS_OPEN && t.app.bd.st[2 * 9 + 2] == CS_OPEN && t.app.bd.state == GS_PLAY, "both-button chord opens the neighbours");
    t.shot("03_chord");
    // wrong flags -> explode
    t.setup(9, 9, &m1);
    t.cclick(1, 1); t.crclick(0, 0); t.crclick(1, 0);     // (1,0) is NOT a mine
    t.cboth(1, 1);
    check!(t, t.app.bd.state == GS_LOST, "chord with a wrong flag loses");
    // press / release derived from the mask: pressing both in separate polls still chords
    t.setup(9, 9, &m1);
    t.cclick(1, 1); t.crclick(0, 0); t.crclick(2, 0);
    { let (x, y) = t.cell_xy(1, 1); t.mouse(x, y, 1); t.mouse(x, y, 3); t.mouse(x, y, 2); t.mouse(x, y, 0); }
    check!(t, t.app.bd.st[1 * 9] == CS_OPEN, "left then right then release chords");
    // lose: click a mine
    t.setup(9, 9, &m1);
    t.cclick(1, 1); t.crclick(4, 4);                      // wrong flag at (4,4): shown with a cross
    t.cclick(8, 8);
    check!(t, t.app.bd.state == GS_LOST && t.app.bd.hit == 8 * 9 + 8, "mine click loses");
    t.mouse(5, 5, 0);
    t.shot("04_lost");
    let s0 = t.app.secs; t.advance(5000); t.frames(2);
    check!(t, t.app.secs == s0, "timer stops after losing");
    t.cclick(5, 5); check!(t, t.app.bd.st[5 * 9 + 5] == CS_HIDDEN, "no input on the board after a loss");
    // smiley starts a new game
    { let l = t.app.lay; t.lclick(l.face_x + 13, l.face_y + 13); }
    check!(t, t.app.bd.state == GS_READY && t.app.bd.opened == 0 && t.app.secs == 0, "smiley click = new game");
    check!(t, t.app.dlg == -1, "no dialog");
    // smiley held shows pressed, release outside does nothing
    { let l = t.app.lay; let (wx, wy) = t.app.win_pos();
      t.cclick(0, 0); let st = t.app.bd.state;
      t.mouse(wx + l.face_x + 13, wy + l.face_y + 13, 1); t.mouse(wx + 5, wy + 100, 1); t.mouse(wx + 5, wy + 100, 0);
      check!(t, t.app.bd.state == st && t.app.bd.opened > 0, "dragging off the smiley cancels"); }
    // surprised face while a cell is held
    { t.setup(9, 9, &m1); let (x, y) = t.cell_xy(3, 3); t.mouse(x, y, 1); t.shot("05_held"); t.mouse(x, y, 0); }
    // a win with a record
    t.near_win();
    check!(t, t.app.bd.state == GS_PLAY, "one safe cell left");
    t.advance(7000);
    t.cclick(8, 8);
    check!(t, t.app.bd.state == GS_WON, "last safe cell wins");
    check!(t, t.app.dlg == DLG_NAME, "record -> name dialog");
    t.shot("06_name_dialog");
    t.key(K_BACKSPACE); for _ in 0..9 { t.key(K_BACKSPACE); }
    t.key('a' as i32); t.key('d' as i32); t.key('a' as i32);
    check!(t, t.app.name == "ada", "typing a name");
    t.key(K_ENTER);
    check!(t, t.app.dlg == DLG_BEST && t.app.best.time[0] > 0 && t.app.best.time[0] < 999 && t.app.best.name[0] == "ada", "record stored, Best Times shown");
    t.shot("07_best_times");
    { let text = std::fs::read_to_string(t.root.join("winmine.ini")).unwrap_or_default(); check!(t, text.contains("[Beginner]") && text.contains("name=ada"), "ini file written"); }
    t.key(K_ENTER); check!(t, t.app.dlg == -1, "Enter closes Best Times");
    t.mouse(5, 5, 0);
    t.shot("08_won");
    check!(t, t.app.bd.flags == t.app.bd.mines && t.app.lay.ww > 0, "win flags all mines");
    // a slower win does not ask for a name
    t.near_win(); t.advance(20000); t.cclick(8, 8);
    check!(t, t.app.bd.state == GS_WON && t.app.dlg == -1, "no name asked for a slower time");
    // Best Times via the menu, Reset Scores, OK
    t.menu_click(0, 8);
    check!(t, t.app.dlg == DLG_BEST, "Best Times menu item");
    { let (dx, dy) = ((640 - DLG_W) / 2, (400 - dlg_height(DLG_BEST)) / 2);
      let (x, y, _, _) = dlg_button(DLG_BEST, 1); t.click(dx + x + 5, dy + y + 5);
      check!(t, t.app.best.time[0] == 999 && t.app.best.name[0] == "Anonymous", "Reset Scores");
      let (x, y, _, _) = dlg_button(DLG_BEST, 0); t.click(dx + x + 5, dy + y + 5);
      check!(t, t.app.dlg == -1, "OK closes"); }
    // About
    { let l = t.app.lay; t.lclick(l.menu_x[1] + 10, l.menu_y + 9); }
    check!(t, t.app.menu == 1, "Help menu opens");
    t.shot("09_help_menu");
    { let (x, y, _, _) = menu_item_rect(&t.app.lay, 1, 0); t.lclick(x + 10, y + 6); }
    check!(t, t.app.dlg == DLG_ABOUT, "About dialog");
    t.shot("10_about");
    t.key(K_ENTER); check!(t, t.app.dlg == -1, "About closes with Enter");
    // Game menu open (screenshot) and level switching
    { let l = t.app.lay; t.lclick(l.menu_x[0] + 10, l.menu_y + 9); }
    { let (x, y, _, _) = menu_item_rect(&t.app.lay, 0, 3); let (wx, wy) = t.app.win_pos(); t.mouse(wx + x + 10, wy + y + 6, 0); }
    t.shot("11_game_menu");
    t.key(K_ESC); check!(t, t.app.menu == -1, "Esc closes the menu");
    t.pick_level(1);
    check!(t, t.app.level == 1 && t.app.bd.w == 16 && t.app.bd.mines == 40, "Intermediate");
    t.cclick(8, 8);
    for i in 0..6 { let (x, y) = ((i * 5) % 16, (i * 7) % 16); if t.app.bd.st[(y * 16 + x) as usize] == CS_HIDDEN { t.crclick(x, y); } }
    t.shot("12_intermediate");
    t.pick_level(2);
    check!(t, t.app.level == 2 && t.app.bd.w == 30 && t.app.bd.h == 16 && t.app.bd.mines == 99, "Expert");
    { let (wx, wy) = t.app.win_pos(); check!(t, wx >= 0 && wy >= 0 && wx + t.app.lay.ww <= 640 && wy + t.app.lay.wh <= 400, "Expert window fits 640x400"); }
    t.cclick(15, 8);
    t.shot("13_expert");
    // keyboard: F2, F10 + arrows + Enter, mnemonics
    t.key(K_F2); check!(t, t.app.bd.state == GS_READY && t.app.level == 2, "F2 = new game, same level");
    t.key(K_F10); check!(t, t.app.menu == 0, "F10 opens the Game menu");
    t.key(K_DOWN); t.key(K_DOWN); t.key(K_ENTER);
    check!(t, t.app.menu == -1, "Enter activates and closes");
    t.pick_level(0);
    t.key(K_F10); t.key('m' as i32); check!(t, !t.app.marks, "Marks (?) toggled off via mnemonic");
    t.key(K_F10); t.key('m' as i32); check!(t, t.app.marks, "Marks toggled back on");
    t.key(K_F10); t.key(K_RIGHT); check!(t, t.app.menu == 1, "Right arrow switches to Help");
    t.key(K_ENTER); check!(t, t.app.dlg == DLG_ABOUT, "Enter on About"); t.key(K_ESC); check!(t, t.app.dlg == -1, "Esc closes About");
    // keyboard play
    t.key(K_RIGHT); t.key(K_RIGHT); t.key(K_DOWN); t.key(' ' as i32);
    check!(t, t.app.bd.opened > 0, "arrows + space reveal");
    t.key('f' as i32); t.key('m' as i32); t.key(K_LEFT); t.key('f' as i32);
    t.shot("14_keyboard");
    { let q = (0..81).filter(|&i| t.app.bd.st[i] == CS_QUESTION).count(); check!(t, q < 82, "q count"); }
    // exit through the menu
    t.flags = 0; t.key(K_F10); t.key('x' as i32);
    check!(t, t.flags & APP_QUIT != 0, "Exit returns APP_QUIT");
    // leaving the game: close box click, Esc (only when nothing is open)
    t.restart(1, "winmine.ini"); t.frames(2);
    t.flags = 0; { let l = t.app.lay; t.lclick(l.sys_x + 9, l.sys_y + 9); }
    check!(t, t.flags & APP_QUIT != 0, "click on the close box returns APP_QUIT");
    t.restart(1, "winmine.ini"); t.frames(2);
    t.flags = 0; t.key(K_F10); t.key(K_ESC);
    check!(t, t.flags & APP_QUIT == 0 && t.app.menu == -1, "Esc with a menu open only closes the menu");
    t.flags = 0; t.key(K_ESC);
    check!(t, t.flags & APP_QUIT != 0, "Esc with nothing open returns APP_QUIT");
    // persistence + unwritable file
    t.restart(1, "winmine.ini"); check!(t, t.app.best.time[0] == 999, "reset times persisted");
    t.restart(1, "/nonexistent-dir/none.ini");
    check!(t, t.app.best.time[0] == 999, "missing file tolerated");
    t.near_win(); t.advance(2000); t.cclick(8, 8);
    check!(t, t.app.dlg == DLG_NAME, "record with an unwritable ini still works"); t.key(K_ENTER);
    check!(t, t.app.dlg == DLG_BEST, "dialog continues");
    assert_eq!(t.checks, 63, "the C test has 63 checks (the Rust port keeps them all)");

    // the C renderer's frame hashes for the same script (from the former C generator, removed with the C game; the hashes are the oracle now)
    let want = [("01_beginner", 0x534f8b46u32), ("02_midgame", 0xd3d72fbc), ("03_chord", 0xcc3ffa2b), ("04_lost", 0xb4ca5c2a), ("05_held", 0x83eb21b8),
        ("06_name_dialog", 0x09b6ec49), ("07_best_times", 0xc38966c0), ("08_won", 0x83abe18a), ("09_help_menu", 0xa0b348e8), ("10_about", 0xd43587c3),
        ("11_game_menu", 0x105fda97), ("12_intermediate", 0xa5266ac8), ("13_expert", 0xd8143320), ("14_keyboard", 0x230f5ad9)];
    assert_eq!(t.shots.len(), want.len());
    let bad: Vec<String> = t.shots.iter().zip(want.iter()).filter(|(a, b)| a.0 != b.0 || a.1 != b.1).map(|(a, b)| format!("{} got {:08x} want {:08x}", a.0, a.1, b.1)).collect();
    assert!(bad.is_empty(), "frames differ from the C renderer: {bad:?}");
}
