//! Minesweeper as a desktop window: a client of the GUI service drawn with `nova_gui::ui` (toolbar, counters, a face button,
//! flat cells, a status bar), played with the mouse (left reveals, right flags, both buttons chord) or the keyboard (arrows,
//! Space reveal, F flag, C chord). The board logic and the best-times file are `mine.rs`.
use crate::mine::*;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use nova_clients::Client;
use nova_fs::Fs;
use nova_gui::surface::ui_text_w;
use nova_gui::ui::{self, pal, BtnState, Rect};
use nova_gui::{ic, Event, Gui, Surface, WinEvent};
use nova_tui::keys::{Key, RawKey};

pub const CELL: i32 = 24;
const TOOL_H: i32 = 32;
const HEAD_H: i32 = 50;
const STATUS_H: i32 = 22;
const MARGIN: i32 = 14;
const MIN_W: i32 = 540;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target { New, Beginner, Intermediate, Expert, Marks, Best, Face, BestClose, BestReset }

const TOOLBAR: [(Target, &str); 5] = [(Target::New, "New"), (Target::Beginner, "Beginner"), (Target::Intermediate, "Intermediate"), (Target::Expert, "Expert"), (Target::Best, "Best Times")];

enum Mode { Play, Best, Name(String) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit { Nothing, Cell(i32, i32), Button(Target) }

pub struct Mines<F: Fs> {
    fs: F,
    win: i32,
    ini: String,
    pub bd: Board,
    level: i32,
    marks: bool,
    best: Best,
    mode: Mode,
    running: bool,
    secs: i32,
    t_start: u32,
    won_handled: bool,
    buttons: i32,
    /// the left button went down on the board and has not been released: the face is surprised
    down: bool,
    /// a chord happened during this press: the release must not reveal
    chorded: bool,
    hover: Hit,
    pressed: Option<Target>,
    /// keyboard cursor
    cx: i32,
    cy: i32,
    kb: bool,
    msg: String,
    win_w: i32,
    win_h: i32,
    dirty: bool,
    quit: bool,
    rng: u32,
}

impl<F: Fs> Mines<F> {
    pub fn open(gui: &mut dyn Gui, fs: F) -> Result<Mines<F>, i32> {
        let seed = gui.ms().wrapping_mul(2654435761) ^ gui.wallclock().map_or(7, |c| (c.sec + 60 * c.min + 3600 * c.hour) as u32).wrapping_mul(40503);
        let mut m = Mines::new(0, fs, seed, "winmine.ini");
        let win = gui.create_window("Minesweeper", m.win_w, m.win_h, 0)?;
        gui.move_window(win, 120, 60);
        gui.set_icon(win, ic::MINE);
        m.win = win;
        Ok(m)
    }

    /// A game without a window (host tests start here). `ini` is the best-times file.
    pub fn new(win: i32, mut fs: F, seed: u32, ini: &str) -> Mines<F> {
        let mut m = Mines {
            fs: { let _ = &mut fs; fs }, win, ini: ini.to_string(), bd: Board::empty(), level: LV_BEGINNER, marks: true, best: Best::new(), mode: Mode::Play,
            running: false, secs: 0, t_start: 0, won_handled: false, buttons: 0, down: false, chorded: false, hover: Hit::Nothing, pressed: None,
            cx: 0, cy: 0, kb: false, msg: String::new(), win_w: MIN_W, win_h: 0, dirty: true, quit: false, rng: if seed == 0 { 1 } else { seed },
        };
        m.load_best();
        m.new_game();
        m
    }

    pub fn level(&self) -> i32 { self.level }
    pub fn seconds(&self) -> i32 { self.secs }
    pub fn best_times(&self) -> &Best { &self.best }
    pub fn window_size(&self) -> (i32, i32) { (self.win_w, self.win_h) }
    pub fn status(&self) -> &str { &self.msg }

    // ---------------------------------------------------------------- game control
    fn load_best(&mut self) {
        self.best = Best::new();
        if let Ok(data) = nova_fs::read_file(&mut self.fs, &self.ini, 1023) { self.best.parse(&String::from_utf8_lossy(&data)); }
    }
    fn save_best(&mut self) {
        let text = self.best.serialize(1024);
        if nova_fs::write_file(&mut self.fs, &self.ini, text.as_bytes()).is_ok() { self.fs.rescan(); }
    }

    fn new_game(&mut self) {
        let (w, h, m) = level_size(self.level);
        self.bd.init(w, h, m, self.rng);
        self.rng = self.bd.rng;
        self.running = false; self.secs = 0; self.won_handled = false; self.down = false; self.chorded = false;
        self.cx = w / 2; self.cy = h / 2;
        self.mode = Mode::Play;
        self.msg = "Click a square to start".to_string();
        self.win_w = (w * CELL + 2 * MARGIN).max(MIN_W);
        self.win_h = TOOL_H + HEAD_H + h * CELL + 2 * MARGIN + STATUS_H;
        self.dirty = true;
    }

    fn set_level(&mut self, gui: Option<&mut dyn Gui>, level: i32) {
        self.level = level;
        self.new_game();
        if let Some(g) = gui { g.resize_window(self.win, self.win_w, self.win_h); }
    }

    fn after_move(&mut self, now: u32) {
        if self.bd.state == GS_PLAY && !self.running { self.running = true; self.t_start = now; self.secs = 1; }
        if self.bd.state >= GS_WON && self.running {
            self.secs = (1 + (now.wrapping_sub(self.t_start) / 1000) as i32).min(999);
            self.running = false;
        }
        match self.bd.state {
            GS_WON => {
                self.msg = format!("You win!  {} seconds", self.secs);
                if !self.won_handled {
                    self.won_handled = true;
                    if self.best.qualifies(self.level, self.secs) { self.mode = Mode::Name(self.best.name[self.level as usize].clone()); }
                }
            }
            GS_LOST => self.msg = "Boom! Press the face or New to try again".to_string(),
            _ => self.msg = format!("{} mines left", self.bd.left()),
        }
        self.dirty = true;
    }

    fn reveal(&mut self, x: i32, y: i32, now: u32) { if self.bd.reveal(x, y) { self.after_move(now); } }
    fn flag(&mut self, x: i32, y: i32, now: u32) { if self.bd.mark(x, y, self.marks) { self.after_move(now); } }
    fn chord(&mut self, x: i32, y: i32, now: u32) { if self.bd.chord(x, y) { self.after_move(now); } }

    fn activate(&mut self, gui: &mut dyn Gui, t: Target) {
        match t {
            Target::New | Target::Face => self.new_game(),
            Target::Beginner => self.set_level(Some(gui), LV_BEGINNER),
            Target::Intermediate => self.set_level(Some(gui), LV_INTERMEDIATE),
            Target::Expert => self.set_level(Some(gui), LV_EXPERT),
            Target::Marks => {
                self.marks = !self.marks;
                if !self.marks { for i in 0..(self.bd.w * self.bd.h) as usize { if self.bd.st[i] == CS_QUESTION { self.bd.st[i] = CS_HIDDEN; } } }
            }
            Target::Best => self.mode = Mode::Best,
            Target::BestClose => self.mode = Mode::Play,
            Target::BestReset => { self.best = Best::new(); self.save_best(); }
        }
        self.dirty = true;
    }

    // ---------------------------------------------------------------- geometry
    fn board_rect(&self) -> Rect {
        let (bw, bh) = (self.bd.w * CELL, self.bd.h * CELL);
        Rect::new((self.win_w - bw) / 2, TOOL_H + HEAD_H + MARGIN, bw, bh)
    }

    fn face_rect(&self) -> Rect { Rect::new(self.win_w / 2 - 15, TOOL_H + 10, 30, 30) }

    fn best_rect(&self) -> Rect { Rect::new(self.win_w / 2 - 150, TOOL_H + HEAD_H + 10, 300, 168) }

    pub fn target_rect(&self, t: Target) -> Rect {
        if t == Target::Face { return self.face_rect(); }
        let mut x = 8;
        for (tt, label) in TOOLBAR {
            let bw = ui::button_width(label, false);
            if tt == t { return Rect::new(x, 4, bw, TOOL_H - 8); }
            x += bw + 4 + if tt == Target::Expert { 8 } else { 0 };
        }
        if t == Target::Marks { return Rect::new(self.win_w - 8 - ui::button_width("Marks ?: on", false), 4, ui::button_width("Marks ?: on", false), TOOL_H - 8); }
        let br = self.best_rect();
        match t {
            Target::BestReset => Rect::new(br.x + 12, br.bottom() - 34, 70, 24),
            Target::BestClose => Rect::new(br.right() - 82, br.bottom() - 34, 70, 24),
            _ => Rect::default(),
        }
    }

    fn cell_at(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let r = self.board_rect();
        if !r.contains(x, y) { return None; }
        Some(((x - r.x) / CELL, (y - r.y) / CELL))
    }

    fn hit(&self, x: i32, y: i32) -> Hit {
        let mut ts: Vec<Target> = match self.mode {
            Mode::Best => alloc::vec![Target::BestReset, Target::BestClose],
            Mode::Name(_) => Vec::new(),
            Mode::Play => { let mut v: Vec<Target> = TOOLBAR.iter().map(|(t, _)| *t).collect(); v.push(Target::Marks); v.push(Target::Face); v }
        };
        if matches!(self.mode, Mode::Best) { ts.retain(|_| true); }
        for t in ts { if self.target_rect(t).contains(x, y) { return Hit::Button(t); } }
        if matches!(self.mode, Mode::Play) { if let Some((cx, cy)) = self.cell_at(x, y) { return Hit::Cell(cx, cy); } }
        Hit::Nothing
    }

    // ---------------------------------------------------------------- input
    fn mouse_button(&mut self, gui: &mut dyn Gui, x: i32, y: i32, buttons: i32, changed: i32) {
        let now = gui.ms();
        let was = self.buttons;
        self.buttons = buttons;
        let h = self.hit(x, y);
        if let Hit::Cell(cx, cy) = h { self.cx = cx; self.cy = cy; self.kb = false; }
        let (lp, rp) = (changed & 1 != 0 && buttons & 1 != 0, changed & 2 != 0 && buttons & 2 != 0);
        let (lr, rr) = (changed & 1 != 0 && buttons & 1 == 0, changed & 2 != 0 && buttons & 2 == 0);
        let _ = was;
        if lp || rp {
            match h {
                Hit::Button(t) => { if lp { self.pressed = Some(t); } }
                Hit::Cell(cx, cy) => {
                    if buttons & 3 == 3 || buttons & 4 != 0 { self.chorded = true; self.down = false; self.chord(cx, cy, now); }
                    else if rp { self.flag(cx, cy, now); }
                    else if lp { self.down = true; }
                }
                Hit::Nothing => {}
            }
        }
        if lr {
            if let Some(t) = self.pressed.take() { if h == Hit::Button(t) { self.activate(gui, t); } }
            if self.down && !self.chorded { if let Hit::Cell(cx, cy) = h { self.reveal(cx, cy, now); } }
            self.down = false;
        }
        if rr && self.buttons & 1 == 0 && self.chorded { self.down = false; }
        if buttons & 3 == 0 { self.chorded = false; }
        self.dirty = true;
    }

    fn key(&mut self, gui: &mut dyn Gui, k: Key) {
        let now = gui.ms();
        match &mut self.mode {
            Mode::Name(buf) => {
                match k {
                    Key::Enter => {
                        let name = core::mem::take(buf);
                        self.best.set(self.level, self.secs, &name);
                        self.save_best();
                        self.mode = Mode::Best;
                    }
                    Key::Esc => { self.best.set(self.level, self.secs, ""); self.save_best(); self.mode = Mode::Best; }
                    Key::Backspace => { buf.pop(); }
                    Key::Char(c) if (' '..'\u{7f}').contains(&c) && buf.len() < 23 => buf.push(c),
                    _ => {}
                }
                self.dirty = true;
                return;
            }
            Mode::Best => { if matches!(k, Key::Esc | Key::Enter | Key::Char(' ')) { self.mode = Mode::Play; } self.dirty = true; return; }
            Mode::Play => {}
        }
        let (w, h) = (self.bd.w, self.bd.h);
        match k {
            Key::F(2) => self.new_game(),
            Key::Left => { self.cx = (self.cx - 1).max(0); self.kb = true; }
            Key::Right => { self.cx = (self.cx + 1).min(w - 1); self.kb = true; }
            Key::Up => { self.cy = (self.cy - 1).max(0); self.kb = true; }
            Key::Down => { self.cy = (self.cy + 1).min(h - 1); self.kb = true; }
            Key::Char(' ') | Key::Enter => { self.kb = true; let (x, y) = (self.cx, self.cy); self.reveal(x, y, now); }
            Key::Char('f' | 'F') => { self.kb = true; let (x, y) = (self.cx, self.cy); self.flag(x, y, now); }
            Key::Char('c' | 'C') => { self.kb = true; let (x, y) = (self.cx, self.cy); self.chord(x, y, now); }
            Key::Char('m' | 'M') => self.activate(gui, Target::Marks),
            Key::Char('b' | 'B') => self.activate(gui, Target::Best),
            Key::Char('1') => self.set_level(Some(gui), LV_BEGINNER),
            Key::Char('2') => self.set_level(Some(gui), LV_INTERMEDIATE),
            Key::Char('3') => self.set_level(Some(gui), LV_EXPERT),
            Key::Ctrl('q') => self.quit = true,
            _ => return,
        }
        self.dirty = true;
    }

    // ---------------------------------------------------------------- painting
    fn number_color(n: i32) -> u32 {
        [0, 0x1F4FD8, 0x0B7A0B, 0xD32020, 0x14148C, 0x8C1414, 0x0B7A7A, 0x101010, 0x6B6B6B][n.clamp(0, 8) as usize]
    }

    fn paint_cell(&self, s: &mut dyn Surface, x: i32, y: i32, px: i32, py: i32) {
        let i = self.bd.idx(x, y);
        let st = self.bd.st[i];
        let lost = self.bd.state == GS_LOST;
        let rect = Rect::new(px, py, CELL, CELL);
        let mine = self.bd.mine[i] != 0;
        let hot = self.down && self.hover == Hit::Cell(x, y) && st == CS_HIDDEN;
        if st == CS_OPEN {
            s.rect(px, py, CELL, CELL, if mine { 0xFF8A80 } else { 0xF4F5F7 });
            s.frame_box(px, py, CELL, CELL, 0xC4C8CE);
            if mine { Self::draw_mine(s, px, py); }
            else {
                let n = self.bd.adj(x, y);
                if n > 0 { let t = format!("{}", n); s.ui_text_bold(px + (CELL - ui_text_w(&t)) / 2, py + 7, &t, Self::number_color(n)); }
            }
        } else if lost && mine && st != CS_FLAG {
            s.rect(px, py, CELL, CELL, 0xF4F5F7);
            s.frame_box(px, py, CELL, CELL, 0xC4C8CE);
            Self::draw_mine(s, px, py);
        } else {
            let face = if hot { 0xBEC2C8 } else { 0xD5D8DD };
            s.rect(px, py, CELL, CELL, face);
            if !hot { s.hline(px, py, CELL, 0xFFFFFF); s.vline(px, py, CELL, 0xFFFFFF); s.hline(px, py + CELL - 1, CELL, 0x8C9099); s.vline(px + CELL - 1, py, CELL, 0x8C9099); }
            else { s.frame_box(px, py, CELL, CELL, 0x8C9099); }
            if st == CS_FLAG {
                Self::draw_flag(s, px, py);
                if lost && !mine { s.line(px + 4, py + 4, px + CELL - 5, py + CELL - 5, 0xFF4040); s.line(px + CELL - 5, py + 4, px + 4, py + CELL - 5, 0xFF4040); }
            } else if st == CS_QUESTION { s.ui_text_bold(px + (CELL - 6) / 2, py + 7, "?", 0x8A6D00); }
        }
        if self.kb && self.cx == x && self.cy == y && matches!(self.mode, Mode::Play) { s.frame_box(rect.x + 1, rect.y + 1, CELL - 2, CELL - 2, pal::ACCENT); s.frame_box(rect.x + 2, rect.y + 2, CELL - 4, CELL - 4, pal::ACCENT); }
    }

    fn draw_flag(s: &mut dyn Surface, px: i32, py: i32) {
        s.rect(px + 12, py + 4, 2, 15, 0x303030);               // pole
        s.rect(px + 7, py + 18, 11, 2, 0x303030);               // base
        for r in 0..9i32 { let w = 8 - (r - 4).abs() * 2; s.rect(px + 12 - w, py + 5 + r, w.max(1), 1, 0xE5483C); }   // pennant, tip to the left
    }

    fn draw_mine(s: &mut dyn Surface, px: i32, py: i32) {
        let (cx, cy) = (px + CELL / 2, py + CELL / 2);
        s.line(cx - 8, cy, cx + 8, cy, 0x303030); s.line(cx, cy - 8, cx, cy + 8, 0x303030);
        s.line(cx - 6, cy - 6, cx + 6, cy + 6, 0x303030); s.line(cx - 6, cy + 6, cx + 6, cy - 6, 0x303030);
        s.disc(cx, cy, 5, 0x101010);
        s.rect(cx - 2, cy - 3, 2, 2, 0xFFFFFF);
    }

    fn draw_face(&self, s: &mut dyn Surface, r: Rect, hover: bool, pressed: bool) {
        s.rrect(r.x, r.y, r.w, r.h, 5, if pressed { pal::PRESSED } else if hover { pal::HOVER } else { pal::BG_ALT }, 15);
        let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2);
        s.disc(cx, cy, 11, 0xF7D038);
        s.circle(cx, cy, 11, 0x9A7B10);
        let dead = self.bd.state == GS_LOST;
        let cool = self.bd.state == GS_WON;
        if cool {
            s.rect(cx - 8, cy - 5, 7, 4, 0x101010); s.rect(cx + 1, cy - 5, 7, 4, 0x101010); s.rect(cx - 1, cy - 5, 2, 1, 0x101010);
        } else if dead {
            for dx in [-4, 4] { s.line(cx + dx - 2, cy - 5, cx + dx + 2, cy - 1, 0x101010); s.line(cx + dx + 2, cy - 5, cx + dx - 2, cy - 1, 0x101010); }
        } else { s.rect(cx - 5, cy - 4, 2, 3, 0x101010); s.rect(cx + 3, cy - 4, 2, 3, 0x101010); }
        if dead { s.line(cx - 4, cy + 6, cx + 4, cy + 6, 0x101010); s.line(cx - 4, cy + 6, cx - 5, cy + 7, 0x101010); s.line(cx + 4, cy + 6, cx + 5, cy + 7, 0x101010); }
        else if self.down && !cool { s.disc(cx, cy + 5, 2, 0x101010); }
        else { s.line(cx - 4, cy + 4, cx - 2, cy + 6, 0x101010); s.line(cx - 2, cy + 6, cx + 2, cy + 6, 0x101010); s.line(cx + 2, cy + 6, cx + 4, cy + 4, 0x101010); }
    }

    fn counter(s: &mut dyn Surface, x: i32, y: i32, v: i32) {
        s.rrect(x, y, 62, 32, 4, 0x0A0A0A, 15);
        s.frame_box(x, y, 62, 32, pal::BORDER);
        let t = if v < 0 { format!("-{:02}", (-v).min(99)) } else { format!("{:03}", v.min(999)) };
        s.ui_text_bold(x + (62 - ui_text_w(&t)) / 2, y + 11, &t, 0xFF3B30);
    }

    /// Paint the whole window.
    pub fn paint(&self, s: &mut dyn Surface) {
        s.clear(pal::BG);
        // toolbar
        s.rect(0, 0, self.win_w.max(s.width()), TOOL_H, pal::BG_BAR);
        s.rect(0, TOOL_H - 1, s.width(), 1, pal::BORDER);
        let play = matches!(self.mode, Mode::Play);
        for (t, label) in TOOLBAR.iter().chain([(Target::Marks, if self.marks { "Marks ?: on" } else { "Marks ?: off" })].iter()) {
            let r = self.target_rect(*t);
            let selected = matches!((*t, self.level), (Target::Beginner, LV_BEGINNER) | (Target::Intermediate, LV_INTERMEDIATE) | (Target::Expert, LV_EXPERT));
            let st = BtnState { hover: play && self.hover == Hit::Button(*t), down: selected || self.pressed == Some(*t), primary: false };
            ui::flat_button(s, r, label, false, st);
            if *t == Target::Expert { ui::separator(s, r.right() + 5, 7, TOOL_H - 14); }
        }
        // header: counters and the face
        s.rect(0, TOOL_H, s.width(), HEAD_H, pal::BG_ALT);
        Self::counter(s, MARGIN + (self.win_w - self.bd.w * CELL) / 2, TOOL_H + 9, self.bd.left());
        Self::counter(s, self.win_w - MARGIN - (self.win_w - self.bd.w * CELL) / 2 - 62, TOOL_H + 9, self.secs);
        let fr = self.face_rect();
        self.draw_face(s, fr, play && self.hover == Hit::Button(Target::Face), self.pressed == Some(Target::Face));
        // board
        let br = self.board_rect();
        s.rect(br.x - 3, br.y - 3, br.w + 6, br.h + 6, 0x9AA0A8);
        for y in 0..self.bd.h { for x in 0..self.bd.w { self.paint_cell(s, x, y, br.x + x * CELL, br.y + y * CELL); } }
        // status bar
        ui::status_bar(s, Rect::new(0, self.win_h - STATUS_H, self.win_w, STATUS_H), &self.msg, &format!("{}   best {} s", LEVEL_NAMES[self.level as usize], self.best.time[self.level as usize]), false);
        match &self.mode {
            Mode::Play => {}
            Mode::Name(buf) => {
                let r = Rect::new(self.win_w / 2 - 190, TOOL_H + HEAD_H + 12, 380, 30);
                ui::input_box(s, r, "New record! Your name:", buf);
            }
            Mode::Best => self.paint_best(s),
        }
    }

    fn paint_best(&self, s: &mut dyn Surface) {
        let r = self.best_rect();
        s.rect(r.x, r.y, r.w, r.h, pal::BG_ALT);
        s.frame_box(r.x, r.y, r.w, r.h, pal::ACCENT);
        s.ui_text_bold(r.x + 12, r.y + 10, "Fastest Mine Sweepers", pal::TEXT);
        for i in 0..LV_COUNT {
            let y = r.y + 40 + i as i32 * 24;
            s.ui_text(r.x + 12, y, LEVEL_NAMES[i], pal::MUTED);
            s.ui_text(r.x + 124, y, &format!("{} s", self.best.time[i]), pal::TEXT);
            s.ui_text(r.x + 180, y, &self.best.name[i], pal::TEXT);
        }
        for (t, label) in [(Target::BestReset, "Reset"), (Target::BestClose, "OK")] {
            let br = self.target_rect(t);
            let st = BtnState { hover: self.hover == Hit::Button(t), down: self.pressed == Some(t), primary: t == Target::BestClose };
            ui::flat_button(s, br, "", false, st);
            s.ui_text(br.x + (br.w - ui_text_w(label)) / 2, br.y + 8, label, if t == Target::BestClose { pal::WHITE } else { pal::TEXT });
        }
    }
}

impl<F: Fs> Client for Mines<F> {
    fn event(&mut self, gui: &mut dyn Gui, e: &WinEvent) {
        match e.ev {
            Event::Close => { self.quit = true; }
            Event::Key { scan, ch } => { let k = Key::from_raw(RawKey { scan, unicode: ch }); self.key(gui, k); }
            Event::Mouse { x, y, .. } => {
                let h = self.hit(x, y);
                if h != self.hover { self.hover = h; self.dirty = true; }
                return;
            }
            Event::Button { x, y, buttons, changed } => { self.hover = self.hit(x, y); self.mouse_button(gui, x, y, buttons, changed); }
            Event::Resize { .. } | Event::Focus(_) => {}
            _ => return,
        }
        self.dirty = true;
    }

    fn tick(&mut self, gui: &mut dyn Gui) {
        if self.running {
            let s = (1 + (gui.ms().wrapping_sub(self.t_start) / 1000) as i32).min(999);
            if s != self.secs { self.secs = s; self.dirty = true; }
        }
    }

    fn draw(&mut self, gui: &mut dyn Gui) {
        if let Some(s) = gui.surface(self.win) { self.paint(s); }
        gui.present_all(self.win);
        self.dirty = false;
    }
    fn dirty(&self) -> bool { self.dirty }
    fn done(&self) -> bool { self.quit }
    fn timeout(&self) -> i32 { if self.running { 250 } else { -1 } }
    fn win(&self) -> i32 { self.win }
}
