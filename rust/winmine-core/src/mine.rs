//! Minesweeper game logic (port of games/minesweeper/mine.c): board, mine placement, flood fill, chord, win/lose,
//! best times. No platform dependency.
use alloc::string::String;
use alloc::vec::Vec;

pub const MB_MAXW: i32 = 30;
pub const MB_MAXH: i32 = 16;
pub const MB_MAXCELLS: usize = (MB_MAXW * MB_MAXH) as usize;

pub const LV_BEGINNER: i32 = 0;
pub const LV_INTERMEDIATE: i32 = 1;
pub const LV_EXPERT: i32 = 2;
pub const LV_COUNT: usize = 3;
/// What the player sees of a cell.
pub const CS_HIDDEN: u8 = 0;
pub const CS_FLAG: u8 = 1;
pub const CS_QUESTION: u8 = 2;
pub const CS_OPEN: u8 = 3;
/// READY: no cell revealed yet (mines not placed).
pub const GS_READY: i32 = 0;
pub const GS_PLAY: i32 = 1;
pub const GS_WON: i32 = 2;
pub const GS_LOST: i32 = 3;

pub const LEVEL_NAMES: [&str; LV_COUNT] = ["Beginner", "Intermediate", "Expert"];

pub fn level_size(level: i32) -> (i32, i32, i32) {
    const D: [(i32, i32, i32); 3] = [(9, 9, 10), (16, 16, 40), (30, 16, 99)];
    D[if !(0..=2).contains(&level) { 0 } else { level as usize }]
}

#[derive(Clone)]
pub struct Board {
    pub w: i32, pub h: i32, pub mines: i32,
    pub mine: [u8; MB_MAXCELLS],       // 1 = mine
    pub st: [u8; MB_MAXCELLS],         // CS_*
    pub state: i32,
    pub opened: i32,                   // revealed safe cells
    pub flags: i32,                    // flagged cells
    pub hit: i32,                      // index of the mine that exploded, -1 if none
    pub rng: u32,
}

impl Board {
    pub fn empty() -> Board { Board { w: 0, h: 0, mines: 0, mine: [0; MB_MAXCELLS], st: [0; MB_MAXCELLS], state: 0, opened: 0, flags: 0, hit: 0, rng: 0 } }

    fn rnd(&mut self) -> u32 { let mut x = self.rng; x ^= x << 13; x ^= x >> 17; x ^= x << 5; self.rng = x; x }

    /// Clears the board; seed 0 keeps the running RNG state (or a default).
    pub fn init(&mut self, w: i32, h: i32, mines: i32, seed: u32) {
        let keep = if seed != 0 { seed } else if self.rng != 0 { self.rng } else { 0x9E3779B9 };
        *self = Board::empty();
        let w = w.clamp(1, MB_MAXW); let h = h.clamp(1, MB_MAXH);
        let mines = mines.min(w * h - 1).max(0);
        self.w = w; self.h = h; self.mines = mines; self.hit = -1; self.rng = keep; self.state = GS_READY;
        for _ in 0..8 { self.rnd(); }                       // warm up weak seeds
    }
    fn inb(&self, x: i32, y: i32) -> bool { x >= 0 && y >= 0 && x < self.w && y < self.h }
    pub fn idx(&self, x: i32, y: i32) -> usize { (y * self.w + x) as usize }

    /// Mines around a cell.
    pub fn adj(&self, x: i32, y: i32) -> i32 {
        let mut n = 0;
        for dy in -1..=1 { for dx in -1..=1 { if (dx != 0 || dy != 0) && self.inb(x + dx, y + dy) && self.mine[self.idx(x + dx, y + dy)] != 0 { n += 1; } } }
        n
    }
    pub fn flagcount_around(&self, x: i32, y: i32) -> i32 {
        let mut n = 0;
        for dy in -1..=1 { for dx in -1..=1 { if (dx != 0 || dy != 0) && self.inb(x + dx, y + dy) && self.st[self.idx(x + dx, y + dy)] == CS_FLAG { n += 1; } } }
        n
    }
    fn place(&mut self, safe: usize) {
        let n = (self.w * self.h) as u32; let mut placed = 0;
        while placed < self.mines {
            let i = (self.rnd() % n) as usize;
            if i == safe || self.mine[i] != 0 { continue; }
            self.mine[i] = 1; placed += 1;
        }
    }
    fn lose(&mut self, idx: usize) { self.state = GS_LOST; self.hit = idx as i32; }
    fn check_win(&mut self) {
        if self.state == GS_PLAY && self.opened == self.w * self.h - self.mines {
            self.state = GS_WON;
            for i in 0..(self.w * self.h) as usize { if self.mine[i] != 0 { self.st[i] = CS_FLAG; } }
            self.flags = self.mines;
        }
    }
    /// Open one cell and flood through zero regions (iterative, bounded by the board size).
    fn open_from(&mut self, x: i32, y: i32) {
        let mut stack: Vec<usize> = Vec::new();
        let i0 = self.idx(x, y);
        if self.st[i0] == CS_OPEN { return; }
        if self.st[i0] == CS_FLAG { self.flags -= 1; }
        self.st[i0] = CS_OPEN; self.opened += 1; stack.push(i0);
        while let Some(i) = stack.pop() {
            let (cx, cy) = (i as i32 % self.w, i as i32 / self.w);
            if self.adj(cx, cy) != 0 { continue; }
            for dy in -1..=1 { for dx in -1..=1 {
                let (nx, ny) = (cx + dx, cy + dy);
                if !self.inb(nx, ny) { continue; }
                let j = self.idx(nx, ny);
                if self.st[j] == CS_OPEN || self.st[j] == CS_FLAG { continue; }   // flags stay shut, as in WINMINE
                self.st[j] = CS_OPEN; self.opened += 1; stack.push(j);
            } }
        }
    }
    /// Each of reveal/mark/chord returns true when something changed. Reveal places the mines on the first call
    /// (never under the clicked cell).
    pub fn reveal(&mut self, x: i32, y: i32) -> bool {
        if !self.inb(x, y) || self.state == GS_WON || self.state == GS_LOST { return false; }
        let i = self.idx(x, y);
        if self.st[i] == CS_OPEN || self.st[i] == CS_FLAG { return false; }
        if self.state == GS_READY { self.place(i); self.state = GS_PLAY; }
        if self.mine[i] != 0 { self.st[i] = CS_OPEN; self.lose(i); return true; }
        self.open_from(x, y);
        self.check_win();
        true
    }
    /// none -> flag -> (question) -> none
    pub fn mark(&mut self, x: i32, y: i32, marks: bool) -> bool {
        if !self.inb(x, y) || self.state == GS_WON || self.state == GS_LOST { return false; }
        let i = self.idx(x, y);
        match self.st[i] {
            CS_HIDDEN => { self.st[i] = CS_FLAG; self.flags += 1; true }
            CS_FLAG => { self.flags -= 1; self.st[i] = if marks { CS_QUESTION } else { CS_HIDDEN }; true }
            CS_QUESTION => { self.st[i] = CS_HIDDEN; true }
            _ => false,
        }
    }
    pub fn chord(&mut self, x: i32, y: i32) -> bool {
        if !self.inb(x, y) || self.state != GS_PLAY { return false; }
        if self.st[self.idx(x, y)] != CS_OPEN { return false; }
        let n = self.adj(x, y);
        if n == 0 || self.flagcount_around(x, y) != n { return false; }
        let mut changed = false;
        for dy in -1..=1 { for dx in -1..=1 {
            let (nx, ny) = (x + dx, y + dy);
            if !self.inb(nx, ny) { continue; }
            let j = self.idx(nx, ny);
            if self.st[j] == CS_HIDDEN || self.st[j] == CS_QUESTION {
                if self.mine[j] != 0 { self.st[j] = CS_OPEN; if self.state != GS_LOST { self.lose(j); } changed = true; }
                else if self.state == GS_PLAY { self.open_from(nx, ny); changed = true; }
            }
        } }
        self.check_win();
        changed
    }
    /// Mines minus flags, may be negative.
    pub fn left(&self) -> i32 { self.mines - self.flags }
}

// ---------------------------------------------------------------- best times
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Best { pub time: [i32; LV_COUNT], pub name: [String; LV_COUNT] }

impl Best {
    pub fn new() -> Best { Best { time: [999; LV_COUNT], name: [String::from("Anonymous"), String::from("Anonymous"), String::from("Anonymous")] } }
    /// The ini text, truncated like the C function to `cap - 1` bytes.
    pub fn serialize(&self, cap: usize) -> String {
        let mut s = String::new();
        for i in 0..LV_COUNT {
            s.push('['); s.push_str(LEVEL_NAMES[i]); s.push_str("]\n");
            s.push_str("time="); s.push_str(&alloc::format!("{}", self.time[i].max(0))); s.push('\n');
            s.push_str("name="); s.push_str(&self.name[i]); s.push('\n');
        }
        if cap == 0 { return String::new(); }
        s.truncate(cap - 1);
        s
    }
    /// Tolerant: unknown/garbled lines are skipped.
    pub fn parse(&mut self, text: &str) {
        let mut cur: Option<usize> = None;
        for raw in text.split('\n') {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            let b = line.as_bytes();
            if b.len() > 2 && b[0] == b'[' {
                cur = None;
                for i in 0..LV_COUNT { if line.len() == LEVEL_NAMES[i].len() + 2 && &b[1..1 + LEVEL_NAMES[i].len()] == LEVEL_NAMES[i].as_bytes() && b[b.len() - 1] == b']' { cur = Some(i); } }
            } else if let (Some(c), true) = (cur, b.len() >= 5 && line.starts_with("time=")) {
                let (mut v, mut ok) = (0i64, b.len() > 5);
                for &ch in &b[5..] {
                    if !ch.is_ascii_digit() || v > 100000 { ok = false; break; }
                    v = v * 10 + (ch - b'0') as i64;
                }
                if ok { self.time[c] = v.min(999) as i32; }
            } else if let (Some(c), true) = (cur, b.len() >= 5 && line.starts_with("name=")) {
                let n: String = b[5..].iter().filter(|&&ch| (32..127).contains(&ch)).take(23).map(|&ch| ch as char).collect();
                self.name[c] = if n.is_empty() { String::from("Anonymous") } else { n };
            }
        }
    }
    pub fn qualifies(&self, level: i32, secs: i32) -> bool { (0..LV_COUNT as i32).contains(&level) && secs < self.time[level as usize] }
    pub fn set(&mut self, level: i32, secs: i32, name: &str) {
        if !(0..LV_COUNT as i32).contains(&level) { return; }
        self.time[level as usize] = secs.min(999);
        let n: String = name.chars().take(23).collect();
        self.name[level as usize] = if n.is_empty() { String::from("Anonymous") } else { n };
    }
}
impl Default for Best { fn default() -> Self { Best::new() } }
