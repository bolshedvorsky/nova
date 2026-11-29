//! Minesweeper application logic above the platform layer (port of games/minesweeper/app.c): pointer/keyboard state
//! machines (press, release and chord are derived from button-bitmask changes), menus, dialogs, timer, best-times file,
//! and composition of the desktop. The game window is rendered into its own surface (window-local coordinates), so only
//! the final blit onto the desktop buffer knows where it sits on the screen.
use crate::mine::*;
use crate::render::*;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::Fs;

pub const K_ENTER: i32 = 13; pub const K_ESC: i32 = 27; pub const K_BACKSPACE: i32 = 8; pub const K_TAB: i32 = 9;
pub const K_UP: i32 = 0x101; pub const K_DOWN: i32 = 0x102; pub const K_RIGHT: i32 = 0x103; pub const K_LEFT: i32 = 0x104;
pub const K_F1: i32 = 0x110; pub const K_F2: i32 = 0x111; pub const K_F10: i32 = 0x119;

pub const APP_QUIT: u32 = 1;
pub const APP_REDRAW: u32 = 2;

/// What one poll of the machine delivers.
#[derive(Clone, Default)]
pub struct Input {
    pub mx: i32, pub my: i32,
    /// bit0 = left, bit1 = right, bit2 = middle (current state, not events)
    pub buttons: i32,
    /// key presses since the last poll (UEFI has no release events)
    pub keys: Vec<i32>,
}

fn in_rect(x: i32, y: i32, rx: i32, ry: i32, rw: i32, rh: i32) -> bool { x >= rx && y >= ry && x < rx + rw && y < ry + rh }

pub struct App {
    pub bd: Board,
    pub level: i32, pub marks: bool,
    pub best: Best,
    pub lay: Layout,
    win_x: i32, win_y: i32,
    win: Surf, dlg_surf: Surf,
    pub fb: Vec<u32>,
    ini: String,
    pub dlg: i32, dlg_hot: i32, dlg_down: i32,
    pub name: String,
    pub menu: i32, menu_sel: i32, menu_press: bool, bar_focus: i32,
    running: bool, pub secs: i32, won_handled: bool, t_start: u32,
    pbuttons: i32, pmx: i32, pmy: i32,
    hold: bool, chord: bool, locked: bool, face_hold: bool, face_in: bool,
    press_x: i32, press_y: i32,
    cur_x: i32, cur_y: i32,
    quit: bool, dirty: bool, last_now: u32, blink: u32,
}

impl App {
    /// `seed` seeds the mine placement; `ini` is the best-times file (relative to the current directory).
    pub fn new(seed: u32, ini: &str, fs: &mut dyn Fs) -> App {
        let mut a = App {
            bd: Board::empty(), level: LV_BEGINNER, marks: true, best: Best::new(), lay: Layout::default(), win_x: 0, win_y: 0,
            win: Surf::new(520, 380), dlg_surf: Surf::new(DLG_W, 160), fb: alloc::vec![0; (SCR_W * SCR_H) as usize], ini: String::from(ini),
            dlg: -1, dlg_hot: -1, dlg_down: -1, name: String::new(), menu: -1, menu_sel: -1, menu_press: false, bar_focus: -1,
            running: false, secs: 0, won_handled: false, t_start: 0, pbuttons: 0, pmx: -1, pmy: -1,
            hold: false, chord: false, locked: false, face_hold: false, face_in: false, press_x: -1, press_y: -1, cur_x: -1, cur_y: -1,
            quit: false, dirty: true, last_now: 0, blink: 0,
        };
        a.load_best(fs);
        a.bd.rng = if seed != 0 { seed } else { 1 };
        a.new_game();
        let (w, h, m, r) = (a.bd.w, a.bd.h, a.bd.mines, a.bd.rng);
        a.bd.init(w, h, m, r);
        a.dirty = true;
        a
    }
    pub fn board(&self) -> &Board { &self.bd }
    pub fn layout(&self) -> &Layout { &self.lay }
    pub fn win_pos(&self) -> (i32, i32) { (self.win_x, self.win_y) }

    // ---- best times file ----
    fn load_best(&mut self, fs: &mut dyn Fs) {
        self.best = Best::new();
        if let Ok(data) = nova_fs::read_file(fs, &self.ini, 1023) { self.best.parse(&String::from_utf8_lossy(&data)); }
    }
    fn save_best(&mut self, fs: &mut dyn Fs) {
        let text = self.best.serialize(1024);
        // a read-only disk: carry on, the times just are not kept
        if nova_fs::write_file(fs, &self.ini, text.as_bytes()).is_ok() { fs.rescan(); }
    }

    // ---- game control ----
    fn new_game(&mut self) {
        let (w, h, m) = level_size(self.level);
        self.bd.init(w, h, m, 0);
        self.lay = layout(w, h);
        self.win_x = (SCR_W - self.lay.ww) / 2; self.win_y = (SCR_H - self.lay.wh) / 2;
        self.running = false; self.secs = 0; self.won_handled = false;
        self.hold = false; self.chord = false; self.face_hold = false; self.press_x = -1; self.press_y = -1;
        if self.cur_x >= w || self.cur_y >= h { self.cur_x = -1; self.cur_y = -1; }
        self.dirty = true;
    }
    fn open_dialog(&mut self, d: i32) {
        self.dlg = d; self.dlg_hot = -1; self.dlg_down = -1; self.menu = -1; self.hold = false; self.chord = false; self.face_hold = false; self.press_x = -1; self.dirty = true;
    }
    /// Called after every board change.
    fn after_move(&mut self, now: u32) {
        if self.bd.state == GS_PLAY && !self.running { self.running = true; self.t_start = now; self.secs = 1; }
        if self.bd.state >= GS_WON && self.running {
            let s = 1 + (now.wrapping_sub(self.t_start) / 1000) as i32; self.secs = s.min(999); self.running = false;
        }
        if self.bd.state == GS_WON && !self.won_handled {
            self.won_handled = true;
            if self.best.qualifies(self.level, self.secs) { self.name = self.best.name[self.level as usize].clone(); self.open_dialog(DLG_NAME); }
        }
        self.dirty = true;
    }
    fn marks_toggle(&mut self) {
        self.marks = !self.marks;
        if !self.marks { for i in 0..(self.bd.w * self.bd.h) as usize { if self.bd.st[i] == CS_QUESTION { self.bd.st[i] = CS_HIDDEN; } } }
        self.dirty = true;
    }
    fn activate(&mut self, id: i32) {
        self.menu = -1; self.menu_sel = -1; self.bar_focus = -1; self.dirty = true;
        match id {
            MI_NEW => self.new_game(),
            MI_BEGINNER => { self.level = LV_BEGINNER; self.new_game(); }
            MI_INTERMEDIATE => { self.level = LV_INTERMEDIATE; self.new_game(); }
            MI_EXPERT => { self.level = LV_EXPERT; self.new_game(); }
            MI_MARKS => self.marks_toggle(),
            MI_BEST => self.open_dialog(DLG_BEST),
            MI_EXIT => self.quit = true,
            MI_ABOUT => self.open_dialog(DLG_ABOUT),
            _ => {}
        }
    }
    fn cell_at(&self, lx: i32, ly: i32) -> Option<(i32, i32)> {
        let (x, y) = (lx - self.lay.bd_x, ly - self.lay.bd_y);
        if x < 0 || y < 0 || x >= self.bd.w * 16 || y >= self.bd.h * 16 { None } else { Some((x / 16, y / 16)) }
    }
    fn on_face(&self, lx: i32, ly: i32) -> bool { in_rect(lx, ly, self.lay.face_x, self.lay.face_y, 26, 26) }

    // ---- dialogs ----
    fn dlg_x() -> i32 { (SCR_W - DLG_W) / 2 }
    fn dlg_y(&self) -> i32 { (SCR_H - dlg_height(self.dlg)) / 2 }
    fn dlg_button_at(&self, mx: i32, my: i32) -> i32 {
        let (lx, ly) = (mx - Self::dlg_x(), my - self.dlg_y());
        for b in 0..2 {
            if b == 1 && self.dlg != DLG_BEST { continue; }
            let (x, y, w, h) = dlg_button(self.dlg, b);
            if in_rect(lx, ly, x, y, w, h) { return b; }
        }
        -1
    }
    /// A dialog button was clicked.
    fn dlg_press(&mut self, which: i32, fs: &mut dyn Fs) {
        if self.dlg == DLG_NAME {
            let n = if self.name.is_empty() { "Anonymous".into() } else { self.name.clone() };
            self.best.set(self.level, self.secs, &n); self.save_best(fs);
            self.dlg = -1; self.open_dialog(DLG_BEST);
        } else if self.dlg == DLG_BEST && which == 1 {
            self.best = Best::new(); self.save_best(fs); self.dirty = true;
        } else { self.dlg = -1; self.dirty = true; }
    }
    fn dialog_mouse(&mut self, input: &Input, fs: &mut dyn Fs) {
        let b = self.dlg_button_at(input.mx, input.my); let (l, pl) = (input.buttons & 1, self.pbuttons & 1);
        if l != 0 && pl == 0 { self.dlg_down = b; }
        if l == 0 && pl != 0 { let d = self.dlg_down; self.dlg_down = -1; if d >= 0 && d == b { self.dlg_press(d, fs); } self.dirty = true; }
        let hot = if l != 0 { if b == self.dlg_down { b } else { -1 } } else { -1 };
        if hot != self.dlg_hot { self.dlg_hot = hot; self.dirty = true; }
    }
    fn dialog_key(&mut self, k: i32, fs: &mut dyn Fs) {
        if self.dlg == DLG_NAME {
            if k == K_ENTER || k == K_ESC { self.dlg_press(0, fs); }
            else if k == K_BACKSPACE { self.name.pop(); self.dirty = true; }
            else if (32..127).contains(&k) && self.name.len() < 15 { self.name.push(k as u8 as char); self.dirty = true; }
            return;
        }
        if k == K_ENTER || k == K_ESC || k == b' ' as i32 { self.dlg = -1; self.dirty = true; }
    }

    // ---- menus ----
    fn next_item(m: i32, i: i32, dir: i32) -> i32 {
        let n = menu_count(m) as i32; let mut i = i;
        for _ in 0..n { i = (i + dir + n) % n; if menu_item(m, i as usize).id != 0 { return i; } }
        -1
    }
    fn menu_key(&mut self, k: i32) {
        if self.menu < 0 { return; }
        if k == K_ESC || k == K_F10 { self.menu = -1; self.menu_sel = -1; self.dirty = true; }
        else if k == K_LEFT || k == K_RIGHT { self.menu = if self.menu != 0 { 0 } else { 1 }; self.menu_sel = Self::next_item(self.menu, -1, 1); self.dirty = true; }
        else if k == K_DOWN { self.menu_sel = Self::next_item(self.menu, if self.menu_sel < 0 { -1 } else { self.menu_sel }, 1); self.dirty = true; }
        else if k == K_UP { self.menu_sel = Self::next_item(self.menu, if self.menu_sel < 0 { 0 } else { self.menu_sel }, -1); self.dirty = true; }
        else if k == K_ENTER || k == b' ' as i32 { if self.menu_sel >= 0 { let id = menu_item(self.menu, self.menu_sel as usize).id; self.activate(id); } }
        else if (b'a' as i32..=b'z' as i32).contains(&k) {
            for i in 0..menu_count(self.menu) {
                let it = menu_item(self.menu, i);
                if it.id != 0 {
                    let mut c = it.label.as_bytes()[it.mnem]; if c.is_ascii_uppercase() { c += 32; }
                    if c as i32 == k { self.activate(it.id); break; }
                }
            }
        }
    }
    fn menu_mouse(&mut self, input: &Input) {
        let (lx, ly) = (input.mx - self.win_x, input.my - self.win_y);
        let (l, pl) = (input.buttons & 1 != 0, self.pbuttons & 1 != 0);
        let bar = menubar_hit(&self.lay, lx, ly);
        let mut it = if self.menu >= 0 { menu_hit(&self.lay, self.menu, lx, ly) } else { -1 };
        if it >= 0 && menu_item(self.menu, it as usize).id == 0 { it = -1; }
        if self.menu >= 0 && it != self.menu_sel && (input.mx != self.pmx || input.my != self.pmy || (l && !pl)) { self.menu_sel = it; self.dirty = true; }
        if self.menu >= 0 && bar >= 0 && bar != self.menu && (l || self.menu_press) { self.menu = bar; self.menu_sel = -1; self.dirty = true; }
        if l && !pl {
            if bar >= 0 {
                if self.menu == bar { self.menu = -1; self.menu_sel = -1; self.locked = true; self.menu_press = false; }
                else { self.menu = bar; self.menu_sel = -1; self.menu_press = true; }
                self.dirty = true;
            } else if it >= 0 { self.menu_sel = it; self.dirty = true; }
            else if self.menu >= 0 { self.menu = -1; self.menu_sel = -1; self.locked = true; self.dirty = true; }
        }
        if !l && pl {
            if self.menu >= 0 && it >= 0 { let id = menu_item(self.menu, it as usize).id; self.activate(id); }
            else if self.menu >= 0 && bar < 0 { self.menu = -1; self.menu_sel = -1; self.dirty = true; }
            self.menu_press = false;
        }
    }

    // ---- the board with the mouse ----
    fn set_press(&mut self, x: i32, y: i32) { if x != self.press_x || y != self.press_y { self.press_x = x; self.press_y = y; self.dirty = true; } }
    fn board_mouse(&mut self, input: &Input, now: u32) {
        let (lx, ly) = (input.mx - self.win_x, input.my - self.win_y);
        let (b, pb) = (input.buttons, self.pbuttons);
        let (l, r, m) = (b & 1 != 0, (b >> 1) & 1 != 0, (b >> 2) & 1 != 0);
        let (pl, pr, pm) = (pb & 1 != 0, (pb >> 1) & 1 != 0, (pb >> 2) & 1 != 0);
        let cell = self.cell_at(lx, ly); let over = cell.is_some(); let (cx, cy) = cell.unwrap_or((-1, -1));
        let live = self.bd.state <= GS_PLAY;
        if b == 0 { self.locked = false; }
        if self.locked { return; }

        if pb == 0 && b != 0 {                                         // first button goes down
            let bar = menubar_hit(&self.lay, lx, ly);
            if l && !r && self.on_face(lx, ly) { self.face_hold = true; self.face_in = true; self.dirty = true; }
            else if l && bar >= 0 { self.menu = bar; self.menu_sel = -1; self.menu_press = true; self.dirty = true; }
            else if live && over {
                if m || (l && r) { self.chord = true; self.hold = false; self.set_press(cx, cy); }
                else if l { self.hold = true; self.set_press(cx, cy); }
                else if r && self.bd.mark(cx, cy, self.marks) { self.dirty = true; }
            }
        } else if pb != 0 && b != 0 {                                  // still down: another button joined or the pointer moves
            let join = (r && !pr && l) || (l && !pl && r) || (m && !pm);
            if join && (self.hold || self.chord) { self.chord = true; }
            else if join && !self.face_hold && live && over { self.chord = true; self.hold = false; }
            else if !self.hold && !self.chord && !self.face_hold && r && !pr && live && over { if self.bd.mark(cx, cy, self.marks) { self.dirty = true; } }
            if self.hold || self.chord { if over { self.set_press(cx, cy); } else { self.set_press(-1, -1); } }
        }
        if self.face_hold { let f = self.on_face(lx, ly); if f != self.face_in { self.face_in = f; self.dirty = true; } }

        let released = (pl && !l) || (pr && !r) || (pm && !m);
        if released {
            if self.chord {
                if over && live && self.bd.chord(cx, cy) { self.after_move(now); }
                self.chord = false; self.hold = false; self.set_press(-1, -1);
                if b != 0 { self.locked = true; }
            } else if self.hold && pl && !l {
                if over && live && self.bd.reveal(cx, cy) { self.after_move(now); }
                self.hold = false; self.set_press(-1, -1);
            }
            if self.face_hold && pl && !l {
                if self.on_face(lx, ly) { self.new_game(); }
                self.face_hold = false; self.dirty = true;
            }
        }
        if b == 0 { self.hold = false; self.chord = false; self.face_hold = false; if self.press_x >= 0 { self.set_press(-1, -1); } }
    }

    // ---- keyboard on the board ----
    fn board_key(&mut self, k: i32, now: u32) {
        if self.cur_x < 0 { self.cur_x = self.bd.w / 2; self.cur_y = self.bd.h / 2; self.dirty = true; if (K_UP..=K_LEFT).contains(&k) { return; } }
        let (cx, cy) = (self.cur_x, self.cur_y);
        match k {
            K_LEFT => { if self.cur_x > 0 { self.cur_x -= 1; } self.dirty = true; }
            K_RIGHT => { if self.cur_x < self.bd.w - 1 { self.cur_x += 1; } self.dirty = true; }
            K_UP => { if self.cur_y > 0 { self.cur_y -= 1; } self.dirty = true; }
            K_DOWN => { if self.cur_y < self.bd.h - 1 { self.cur_y += 1; } self.dirty = true; }
            32 | K_ENTER => {
                if self.bd.st[self.bd.idx(cx, cy)] == CS_OPEN { if self.bd.chord(cx, cy) { self.after_move(now); } }
                else if self.bd.reveal(cx, cy) { self.after_move(now); }
            }
            99 => { if self.bd.chord(cx, cy) { self.after_move(now); } }                                  // 'c'
            102 => { if self.bd.mark(cx, cy, self.marks) { self.dirty = true; } }                          // 'f'
            109 => {                                                                                       // 'm'
                if self.marks && self.bd.state <= GS_PLAY {
                    let i = self.bd.idx(cx, cy);
                    match self.bd.st[i] {
                        CS_QUESTION => self.bd.st[i] = CS_HIDDEN,
                        CS_HIDDEN => self.bd.st[i] = CS_QUESTION,
                        CS_FLAG => { self.bd.st[i] = CS_QUESTION; self.bd.flags -= 1; }
                        _ => {}
                    }
                    self.dirty = true;
                }
            }
            _ => {}
        }
    }

    // ---- frame ----
    fn compose(&mut self) {
        let mut scr = Surf { px: core::mem::take(&mut self.fb), w: SCR_W, h: SCR_H };
        scr.fill(0x808080);
        self.win.resize(self.lay.ww, self.lay.wh);
        let v = View { b: &self.bd, level: self.level, marks: self.marks, time: self.secs, face_down: self.face_hold && self.face_in, menu: self.menu,
            menu_sel: if self.menu < 0 && self.bar_focus >= 0 { -2 - self.bar_focus } else { self.menu_sel },
            press_x: self.press_x, press_y: self.press_y, press_chord: self.chord, cur_x: self.cur_x, cur_y: self.cur_y, active: self.dlg < 0 };
        draw_window(&mut self.win, &self.lay, &v);
        scr.blit(&self.win, self.win_x, self.win_y);
        if self.dlg >= 0 {
            self.dlg_surf.resize(DLG_W, dlg_height(self.dlg));
            if self.dlg == DLG_ABOUT { draw_about(&mut self.dlg_surf, self.dlg_hot == 0); }
            else if self.dlg == DLG_BEST { draw_best(&mut self.dlg_surf, &self.best, self.dlg_hot == 0, self.dlg_hot == 1); }
            else { draw_name(&mut self.dlg_surf, self.level, &self.name, (self.last_now / 500) % 2 == 0, self.dlg_hot == 0); }
            scr.blit(&self.dlg_surf, Self::dlg_x(), self.dlg_y());
        }
        self.fb = scr.px;
    }

    /// One frame: input -> state -> (when something changed) render into `fb`. Returns APP_* bits.
    pub fn frame(&mut self, input: &Input, now: u32, fs: &mut dyn Fs) -> u32 {
        self.last_now = now;
        let moved = input.mx != self.pmx || input.my != self.pmy;
        if self.dlg >= 0 {
            for &k in &input.keys { if self.dlg >= 0 { self.dialog_key(k, fs); } }
            if self.dlg >= 0 { self.dialog_mouse(input, fs); }
        } else {
            for &k in &input.keys {
                if k == K_F2 { self.new_game(); self.menu = -1; continue; }
                if k == K_F10 {
                    if self.menu >= 0 { self.menu = -1; self.menu_sel = -1; } else { self.menu = 0; self.menu_sel = Self::next_item(0, -1, 1); }
                    self.cur_x = -1; self.dirty = true; continue;
                }
                if k == K_ESC && self.menu < 0 { self.quit = true; continue; }       // nothing open: Esc leaves the game
                if self.menu >= 0 { self.menu_key(k); } else if self.dlg < 0 { self.board_key(k, now); }
                if self.dlg >= 0 { break; }
            }
            if self.dlg < 0 {
                // the window's close box (control-menu box, top left): a click leaves the game
                if input.buttons & 1 != 0 && self.pbuttons & 1 == 0 && self.menu < 0 && in_rect(input.mx - self.win_x, input.my - self.win_y, self.lay.sys_x, self.lay.sys_y, 18, 18) {
                    self.quit = true;
                } else if input.buttons != self.pbuttons || moved {
                    if (moved || input.buttons != 0) && self.cur_x >= 0 && self.pmx >= 0 { self.cur_x = -1; self.cur_y = -1; self.dirty = true; }
                    if self.menu >= 0 || (input.buttons & 1 != 0 && self.pbuttons & 1 == 0 && menubar_hit(&self.lay, input.mx - self.win_x, input.my - self.win_y) >= 0 && !self.locked) { self.menu_mouse(input); }
                    else { self.board_mouse(input, now); }
                }
            }
        }
        if self.dlg < 0 && self.running && self.bd.state == GS_PLAY {
            let s = (1 + (now.wrapping_sub(self.t_start) / 1000) as i32).min(999);
            if s != self.secs { self.secs = s; self.dirty = true; }
        }
        if moved { self.dirty = true; }
        if self.dlg == DLG_NAME && now / 500 != self.blink { self.blink = now / 500; self.dirty = true; }
        self.pmx = input.mx; self.pmy = input.my; self.pbuttons = input.buttons;
        let mut flags = if self.quit { APP_QUIT } else { 0 };
        if self.dirty {
            self.compose();
            let mut scr = Surf { px: core::mem::take(&mut self.fb), w: SCR_W, h: SCR_H };
            draw_cursor(&mut scr, input.mx, input.my);
            self.fb = scr.px;
            self.dirty = false; flags |= APP_REDRAW;
        }
        flags
    }
}
