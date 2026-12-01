//! Calculator (apps/calc): mouse buttons and keyboard, memory keys, 12 digits. The arithmetic and the key codes follow the
//! C program exactly (`'a'..'d'` are MC MR MS M+, `'n'` +/-, `'q'` sqrt, `'r'` 1/x).
use crate::app::Client;
use alloc::string::String;
use nova_gui::surface::ui_text_w;
use nova_gui::ui::pal;
use nova_gui::{ic, Event, Gui, Surface, WinEvent};

pub const CW: i32 = 212;
pub const CH: i32 = 168;

const LABELS: [[&str; 6]; 4] = [["MC", "7", "8", "9", "/", "sqrt"], ["MR", "4", "5", "6", "*", "%"], ["MS", "1", "2", "3", "-", "1/x"], ["M+", "0", "+/-", ".", "+", "="]];
const KEYS: [[u8; 6]; 4] = [*b"a789/q", *b"b456*%", *b"c123-r", *b"d0n.+="];
const TOP_LABELS: [&str; 3] = ["Back", "CE", "C"];
const TOP_KEYS: [u8; 3] = *b"BEC";

fn inside(x: i32, y: i32, rx: i32, ry: i32, rw: i32, rh: i32) -> bool { x >= rx && y >= ry && x < rx + rw && y < ry + rh }

fn parse_num(s: &str) -> f64 {
    let b = s.as_bytes();
    let (mut i, mut neg, mut v, mut f) = (0, false, 0.0f64, 0.1f64);
    if b.first() == Some(&b'-') { neg = true; i = 1; }
    while i < b.len() && b[i].is_ascii_digit() { v = v * 10.0 + (b[i] - b'0') as f64; i += 1; }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() { v += (b[i] - b'0') as f64 * f; f /= 10.0; i += 1; }
    }
    if neg { -v } else { v }
}

fn sqrt(v: f64) -> f64 {
    if v <= 0.0 { return 0.0; }
    let mut x = if v > 1.0 { v } else { 1.0 };
    for _ in 0..60 { x = (x + v / x) / 2.0; }
    x
}

/// Button rectangle (id 100.. = top row, 0..23 = grid), relative to the client origin: (x, y, w, h).
fn button_rect(id: i32) -> (i32, i32, i32, i32) {
    if id >= 100 { (6 + (id - 100) * 68, 40, 64, 20) } else { (6 + (id % 6) * 34, 64 + (id / 6) * 26, 30, 22) }
}
fn hit(x: i32, y: i32) -> i32 {
    for id in (0..24).chain(100..103) { let (bx, by, bw, bh) = button_rect(id); if inside(x, y, bx, by, bw, bh) { return id; } }
    -1
}
fn code(id: i32) -> u8 { if id >= 100 { TOP_KEYS[(id - 100) as usize] } else { KEYS[(id / 6) as usize][(id % 6) as usize] } }

pub struct Calc {
    win: i32,
    disp: String,
    fresh: bool,
    have: bool,
    err: bool,
    acc: f64,
    mem: f64,
    op: u8,
    pressed: i32,
    mx: i32,
    my: i32,
    dirty: bool,
    quit: bool,
}

impl Calc {
    pub fn open(gui: &mut dyn Gui) -> Result<Calc, i32> {
        let win = gui.create_window("Calculator", CW, CH, 0)?;
        gui.move_window(win, 200, 80);
        gui.set_icon(win, ic::CALC);
        Ok(Calc::new(win))
    }
    /// A calculator without a window (what the host tests and pixel checks use).
    pub fn new(win: i32) -> Calc {
        Calc { win, disp: String::from("0"), fresh: true, have: false, err: false, acc: 0.0, mem: 0.0, op: 0, pressed: -1, mx: 0, my: 0, dirty: true, quit: false }
    }
    pub fn display(&self) -> &str { &self.disp }
    pub fn memory(&self) -> f64 { self.mem }

    /// The text of the display after `fmt_num`: up to 12 significant digits, trailing zeros trimmed; "Error" outside +-1e12.
    fn show(&mut self, v: f64) {
        if v != v || v >= 1e12 || v <= -1e12 { self.set_error(); return; }
        let (neg, v) = (v < 0.0, if v < 0.0 { -v } else { v });
        let mut digs = 1;
        let mut t = v;
        while t >= 10.0 { digs += 1; t /= 10.0; }
        let dec = (12 - digs).min(8);
        let mut sc = 1.0f64;
        for _ in 0..dec { sc *= 10.0; }
        let all = (v * sc + 0.5) as u64;
        let (ip, fp) = (all / sc as u64, all % sc as u64);
        let mut out = String::new();
        if neg && all != 0 { out.push('-'); }
        out.push_str(&alloc::format!("{}", ip));
        if dec > 0 && fp != 0 {
            let frac = alloc::format!("{:0width$}", fp, width = dec as usize);
            out.push('.');
            out.push_str(frac.trim_end_matches('0'));
        }
        self.disp = out;
    }
    fn set_error(&mut self) { self.disp = String::from("Error"); self.err = true; }
    fn clear(&mut self) { self.disp = String::from("0"); self.fresh = true; self.have = false; self.err = false; self.acc = 0.0; self.op = 0; }

    fn binop(&mut self, o: u8) {
        let v = parse_num(&self.disp);
        if self.op != 0 && self.have {
            match self.op {
                b'+' => self.acc += v,
                b'-' => self.acc -= v,
                b'*' => self.acc *= v,
                _ => { if v == 0.0 { self.set_error(); return; } self.acc /= v; }
            }
            let a = self.acc;
            self.show(a);
        } else if self.op == 0 { self.acc = v; }
        self.op = if o == b'=' { 0 } else { o };
        self.have = false;
        self.fresh = true;
    }

    /// One calculator key (digits, operators, `B` back, `E` CE, `C` clear, `a..d` memory, `n q r %`).
    pub fn key(&mut self, k: u8) {
        if self.err && k != b'C' && k != b'E' { return; }
        let v = parse_num(&self.disp);
        let mut len = self.disp.len();
        match k {
            b'0'..=b'9' => {
                if self.fresh { self.disp.clear(); len = 0; self.fresh = false; }
                if len == 1 && self.disp == "0" { len = 0; }
                self.disp.truncate(len);
                if len < 12 { self.disp.push(k as char); }
                self.have = true;
            }
            b'.' => {
                if self.fresh { self.disp = String::from("0"); len = 1; self.fresh = false; }
                if !self.disp.contains('.') && len < 12 { self.disp.push('.'); }
                self.have = true;
            }
            b'B' => {
                if !self.fresh {
                    if len > 1 { self.disp.pop(); } else { self.disp = String::from("0"); }
                    if self.disp == "-" { self.disp = String::from("0"); }
                }
            }
            b'E' => { self.disp = String::from("0"); self.fresh = true; self.err = false; self.have = false; }
            b'C' => self.clear(),
            b'+' | b'-' | b'*' | b'/' | b'=' => self.binop(k),
            b'n' => { if v != 0.0 { if self.disp.starts_with('-') { self.disp.remove(0); } else { self.disp.insert(0, '-'); } } }
            b'q' => { if v < 0.0 { self.set_error(); } else { self.show(sqrt(v)); self.fresh = true; self.have = true; } }
            b'r' => { if v == 0.0 { self.set_error(); } else { self.show(1.0 / v); self.fresh = true; self.have = true; } }
            b'%' => { let r = if self.op != 0 { self.acc * v / 100.0 } else { v / 100.0 }; self.show(r); self.fresh = true; self.have = true; }
            b'a' => self.mem = 0.0,
            b'b' => { let m = self.mem; self.show(m); self.fresh = true; self.have = true; }
            b'c' => self.mem = v,
            b'd' => self.mem += v,
            _ => {}
        }
    }

    /// Keyboard: digits and operators as typed, Esc = C, Del = CE, Backspace = Back, Enter = "=".
    pub fn key_event(&mut self, scan: u16, ch: u16) {
        let c = ch as u8 as char;
        let k = if scan == 0x17 { b'C' } else if scan == 8 { b'E' }
            else if ch == 8 { b'B' } else if ch == 13 { b'=' }
            else if ch > 127 { 0 }
            else if c.is_ascii_digit() || "+-*/=%.".contains(c) { ch as u8 }
            else if c == ',' { b'.' }
            else if c == 'c' || c == 'C' { b'C' } else if c == 'q' || c == 'Q' { b'q' }
            else if c == 'r' || c == 'R' { b'r' } else if c == 'n' || c == 'N' { b'n' } else { 0 };
        if k != 0 { self.key(k); }
    }

    /// Paint the keypad into any surface (pure with respect to the surface).
    pub fn paint(&self, s: &mut dyn Surface) {
        let cw = s.width();
        let h = s.height();
        s.rect(0, 0, cw, h, pal::BG);
        s.rrect(6, 8, cw - 12, 26, 4, pal::BG_ALT, 15);
        s.frame_box(6, 8, cw - 12, 26, pal::BORDER);
        s.ui_text_bold(cw - 14 - ui_text_w(&self.disp), 16, &self.disp, pal::TEXT);
        if self.mem != 0.0 { s.ui_text_bold(13, 16, "M", pal::ACCENT); }
        for id in 0..27 {
            let k = if id < 24 { id } else { 100 + id - 24 };
            let (bx, by, bw, bh) = button_rect(k);
            let down = self.pressed == k && inside(self.mx, self.my, bx, by, bw, bh);
            let lbl = if k >= 100 { TOP_LABELS[(k - 100) as usize] } else { LABELS[(k / 6) as usize][(k % 6) as usize] };
            let c = code(k);
            let digit = c.is_ascii_digit() || c == b'.' || c == b'n';
            let equals = c == b'=';
            let bg = if down { pal::PRESSED } else if equals { pal::ACCENT } else if digit { 0x3C3C3F } else { pal::BG_BAR };
            s.rrect(bx, by, bw, bh, 3, bg, 15);
            let col = if equals { pal::WHITE } else if digit { pal::TEXT } else { 0xF0A050 };
            let d = down as i32;
            s.ui_text_bold(bx + (bw - ui_text_w(lbl)) / 2 + d, by + (bh - 9) / 2 + d, lbl, col);
        }
    }
}

impl Client for Calc {
    fn event(&mut self, _gui: &mut dyn Gui, e: &WinEvent) {
        match e.ev {
            Event::Close => self.quit = true,
            Event::Key { scan, ch } => { self.key_event(scan, ch); self.dirty = true; }
            Event::Mouse { x, y, .. } => { self.mx = x; self.my = y; if self.pressed >= 0 { self.dirty = true; } }
            Event::Button { x, y, buttons, changed } if changed & 1 != 0 => {
                self.mx = x; self.my = y; self.dirty = true;
                if buttons & 1 != 0 { self.pressed = hit(x, y); }
                else {
                    let id = hit(x, y);
                    if self.pressed >= 0 && id == self.pressed { self.key(code(id)); }
                    self.pressed = -1;
                }
            }
            Event::Focus(_) | Event::Resize { .. } => self.dirty = true,
            _ => {}
        }
    }
    fn draw(&mut self, gui: &mut dyn Gui) {
        if let Some(s) = gui.surface(self.win) { self.paint(s); }
        gui.present_all(self.win);
        self.dirty = false;
    }
    fn dirty(&self) -> bool { self.dirty }
    fn done(&self) -> bool { self.quit }
    fn timeout(&self) -> i32 { -1 }
    fn win(&self) -> i32 { self.win }
}
