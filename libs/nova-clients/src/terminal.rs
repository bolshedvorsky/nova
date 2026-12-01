//! Terminal (apps/terminal): a windowed text terminal. A 6x10-cell grid in the 5x7 font; commands go through the services
//! protocol (`Host::run_command`, output captured into the scrollback). Line editing, history and scrolling live here;
//! GUI clients and text programs with their own console window (edit, nano, nc, logview) are launched as desktop tasks;
//! programs that need the whole screen (games, the nested prompt) are handed to `run_console`.
use crate::app::Client;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::path;
use nova_gui::api::{program_kind, ProgKind};
use nova_gui::console::HOST_WINDOW;
use nova_gui::{ic, wf, Event, Gui, Host, Surface, WinEvent, LAUNCH_SINGLE};
use nova_gui::ui::{self, pal};
const C_BLACK: u32 = pal::BG;
const C_GRAY: u32 = pal::TEXT;
const C_GREEN: u32 = pal::OK;

pub const CELL_W: i32 = 6;
pub const CELL_H: i32 = 10;
pub const MAXCOLS: i32 = 106;
const NLINES: usize = 400;
const HIST: usize = 32;
const LINEMAX: usize = 200;
/// Programs that need the whole screen (they are not clients of the desktop): run on the text console.
const INTERACTIVE: [&str; 9] = ["edit", "nano", "nc", "ed", "command", "doom", "realms", "apps/doom", "apps/realms"];

pub struct Terminal<H: Host> {
    pub host: H,
    win: i32,
    lines: VecDeque<String>,
    cur: String,
    cols: i32,
    rows: i32,
    /// lines the view is above the bottom
    scroll: i32,
    inp: String,
    incur: usize,
    hist: Vec<String>,
    /// how many history entries were dropped from the front (absolute numbering like the C ring)
    hist_base: usize,
    hpos: usize,
    cwd: String,
    /// the right-click menu while it is open
    menu: Option<ui::PopupMenu>,
    dirty: bool,
    quit: bool,
}

const M_PASTE: u8 = 1;
const M_COPY_ALL: u8 = 2;
const M_CLEAR: u8 = 3;

impl<H: Host> Terminal<H> {
    /// Window 456x230 resizable at (60,50), prompt icon, banner line.
    pub fn open(gui: &mut dyn Gui, mut host: H) -> Result<Terminal<H>, i32> {
        let win = gui.create_window("Terminal", 456, 230, wf::RESIZABLE)?;
        gui.move_window(win, 60, 50);
        gui.set_icon(win, ic::PROMPT);
        let cwd = host.cwd();
        let mut t = Terminal::new(win, host, cwd);
        if let Some(s) = gui.surface(win) { t.fit_grid(s.width(), s.height()); }
        t.put_str("Nova Terminal - type a command; `exit` closes the window.\n");
        Ok(t)
    }
    /// A terminal without a window (tests).
    pub fn new(win: i32, host: H, cwd: String) -> Terminal<H> {
        Terminal { host, win, lines: VecDeque::new(), cur: String::new(), cols: 76, rows: 23, scroll: 0, inp: String::new(), incur: 0,
                   hist: Vec::new(), hist_base: 0, hpos: 0, cwd, menu: None, dirty: true, quit: false }
    }

    pub fn fit_grid(&mut self, w: i32, h: i32) {
        self.cols = (w / CELL_W).min(MAXCOLS).max(10);
        self.rows = (h / CELL_H).max(3);
    }
    pub fn grid(&self) -> (i32, i32) { (self.cols, self.rows) }
    pub fn cwd(&self) -> &str { &self.cwd }
    /// The right-click menu's rectangle while it is open.
    pub fn menu_rect(&self) -> Option<ui::Rect> { self.menu.as_ref().map(|m| m.rect()) }
    /// Run `line` as if it had been typed (a Terminal started to execute a program: `terminal hello`).
    pub fn start_command(&mut self, gui: &mut dyn Gui, line: &str) {
        self.inp = line.chars().take(LINEMAX).collect();
        self.incur = self.inp.len();
        self.submit(gui);
    }
    pub fn input(&self) -> (&str, usize) { (&self.inp, self.incur) }
    pub fn scroll(&self) -> i32 { self.scroll }

    // ---- scrollback ----
    fn push_line(&mut self) {
        if self.lines.len() == NLINES { self.lines.pop_front(); }
        let l = core::mem::take(&mut self.cur);
        self.lines.push_back(l);
        self.dirty = true;
    }
    fn put_char(&mut self, c: u8) {
        match c {
            b'\r' => {}
            b'\n' => self.push_line(),
            b'\t' => loop { self.put_char(b' '); if self.cur.len() % 8 == 0 { break; } },
            _ => {
                let c = if (32..=126).contains(&c) { c } else { b'?' };
                if self.cur.len() as i32 >= self.cols { self.push_line(); }       // wrap at the width the window has now
                self.cur.push(c as char);
            }
        }
    }
    pub fn put_str(&mut self, s: &str) { for b in s.bytes() { self.put_char(b); } }
    fn put_bytes(&mut self, s: &[u8]) { for &b in s { self.put_char(b); } }
    fn end_line(&mut self) { if !self.cur.is_empty() { self.push_line(); } }
    fn clear_screen(&mut self) { self.lines.clear(); self.cur.clear(); self.scroll = 0; self.dirty = true; }

    fn prompt(&self) -> String { format!("nova:{}> ", self.cwd) }

    // ---- drawing ----
    fn draw_row(s: &mut dyn Surface, cols: i32, row: i32, text: &str, fg: u32) {
        for (i, ch) in text.bytes().enumerate() {
            if i as i32 >= cols { break; }
            if ch != b' ' { s.glyph(i as i32 * CELL_W, row * CELL_H + 1, ch, fg); }
        }
    }
    /// Paint the visible part of the scrollback and the input line.
    pub fn paint(&self, s: &mut dyn Surface) {
        let (w, h) = (s.width(), s.height());
        s.rect(0, 0, w, h, C_BLACK);
        let pr = self.prompt();
        let plen = pr.len() as i32;
        // the visible lines are the finished lines, the partial output line (if any), then the input line
        let nl = self.lines.len() as i32;
        let total = nl + (!self.cur.is_empty()) as i32 + 1;
        let bottom = total - self.scroll;
        let top = (bottom - self.rows).max(0);
        for k in top..bottom.min(total) {
            let row = k - top;
            if k < nl { Self::draw_row(s, self.cols, row, &self.lines[k as usize], C_GRAY); }
            else if k == nl && !self.cur.is_empty() { Self::draw_row(s, self.cols, row, &self.cur, C_GRAY); }
            else {
                // the input line: prompt + text, the tail stays visible
                let full = format!("{}{}", pr, self.inp);
                let pos = plen + self.incur as i32;
                let off = if pos >= self.cols { pos - self.cols + 1 } else { 0 };
                Self::draw_row(s, self.cols, row, &full[off as usize..], C_GRAY);
                if plen > off { Self::draw_row(s, self.cols, row, &pr[off as usize..], C_GREEN); }     // the prompt part again, in green
                if self.scroll == 0 {
                    let cx = (pos - off) * CELL_W;
                    s.rect(cx, row * CELL_H, CELL_W, CELL_H, C_GRAY);
                    let under = full.as_bytes().get(pos as usize).copied().unwrap_or(b' ');
                    if under != b' ' { s.glyph(cx, row * CELL_H + 1, under, C_BLACK); }
                }
            }
        }
        self.paint_menu(s);
    }
    fn paint_menu(&self, s: &mut dyn Surface) { if let Some(m) = &self.menu { m.paint(s); } }
    /// The visible grid as text, one "|line" per row (what the C host tests print).
    pub fn dump(&self) -> String {
        let pr = self.prompt();
        let nl = self.lines.len() as i32;
        let total = nl + (!self.cur.is_empty()) as i32 + 1;
        let bottom = total - self.scroll;
        let top = (bottom - self.rows).max(0);
        let mut out = String::new();
        for k in top..bottom.min(total) {
            let l = if k < nl { self.lines[k as usize].clone() } else if k == nl && !self.cur.is_empty() { self.cur.clone() } else { format!("{}{}", pr, self.inp) };
            out.push('|'); out.push_str(&l); out.push('\n');
        }
        out
    }

    // ---- running commands ----
    fn needs_console(line: &str) -> bool {
        let w: String = line.trim_start_matches(' ').chars().take_while(|&c| c != ' ').take(39).map(|c| c.to_ascii_lowercase()).collect();
        INTERACTIVE.contains(&w.as_str())
    }
    /// cd inside the terminal: only this program's directory changes (the shell's is untouched).
    fn do_cd(&mut self, arg: &str) {
        let arg = arg.trim_start_matches(' ');
        if arg.is_empty() { let c = self.cwd.clone(); self.put_str(&c); self.put_char(b'\n'); return; }
        match path::normalize(&self.cwd, arg, 256) {
            Some(p) if self.host.is_dir(&p) => self.cwd = p,
            _ => self.put_str("The system cannot find the path specified.\n"),
        }
    }
    fn run_line(&mut self, gui: &mut dyn Gui, raw: &str) {
        let line: String = raw.chars().take(LINEMAX).collect();
        let s = line.trim_matches(' ');
        if s.is_empty() { return; }
        if s == "exit" { self.quit = true; return; }
        if s == "cls" || s == "clear" { self.clear_screen(); return; }
        let b = s.as_bytes();
        if (b[0] | 32) == b'c' && b.len() >= 2 && (b[1] | 32) == b'd' && (b.len() == 2 || b[2] == b' ') { self.do_cd(&s[2..]); return; }
        let first: String = s.chars().take_while(|&c| c != ' ').collect();
        if let ProgKind::Window { single } = program_kind(&first) {
            // a GUI client or a text program with its own console window: start it as a desktop task and stay responsive
            let cwd = self.cwd.clone();
            self.host.shell_chdir(&cwd);
            let prog = if first.contains('/') { first.clone() } else { format!("/apps/{}", first) };
            if !single {
                // typed at the prompt: a text program runs inside this window (it draws into it, see nova_gui::console)
                self.host.set_env(HOST_WINDOW, Some(&format!("{}", self.win)));
                let r = self.host.run_command(s, &cwd);
                self.host.set_env(HOST_WINDOW, None);
                if let Some((_, out)) = r { self.put_bytes(&out); self.end_line(); return; }
            } else if gui.launch(&prog, s, LAUNCH_SINGLE) >= 0 { return; }
        }
        if Self::needs_console(s) {
            let cwd = self.cwd.clone();
            self.host.shell_chdir(&cwd);
            gui.run_console(s);
            return;
        }
        let cwd = self.cwd.clone();
        match self.host.run_command(s, &cwd) {
            Some((_status, out)) => { self.put_bytes(&out); self.end_line(); }
            None => self.put_str("terminal: no services protocol\n"),
        }
    }
    fn submit(&mut self, gui: &mut dyn Gui) {
        let pr = self.prompt();
        let echoed = format!("{}{}", pr, self.inp);
        self.put_str(&echoed);
        self.end_line();
        if !self.inp.is_empty() && self.hist.last().map(|h| *h != self.inp).unwrap_or(true) {
            self.hist.push(self.inp.clone());
            if self.hist.len() > HIST * 4 { self.hist.drain(..HIST * 2); self.hist_base += HIST * 2; }
        }
        self.hpos = self.hist_base + self.hist.len();
        let cmd = core::mem::take(&mut self.inp);
        self.incur = 0;
        self.scroll = 0;
        self.run_line(gui, &cmd);
        self.dirty = true;
    }

    // ---- keyboard ----
    fn set_input(&mut self, s: &str) { self.inp = s.chars().take(LINEMAX).collect(); self.incur = self.inp.len(); }
    fn history(&mut self, dir: i32) {
        let n = self.hist_base + self.hist.len();
        let lo = n.saturating_sub(HIST).max(self.hist_base) as i64;
        let np = self.hpos as i64 + dir as i64;
        if np < lo || np > n as i64 { return; }
        self.hpos = np as usize;
        if self.hpos == n { self.set_input(""); } else { let h = self.hist[self.hpos - self.hist_base].clone(); self.set_input(&h); }
    }
    /// Insert the system clipboard at the cursor: line breaks become spaces, unprintable characters are dropped.
    fn paste_clip(&mut self, gui: &mut dyn Gui) {
        let t = gui.clip_get();
        for c in t.chars() {
            let c = if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c };
            if (' '..='~').contains(&c) && self.inp.len() < LINEMAX { self.inp.insert(self.incur, c); self.incur += 1; }
        }
        self.scroll = 0;
    }
    fn open_menu(&mut self, gui: &mut dyn Gui, x: i32, y: i32) {
        let have = !gui.clip_get().is_empty();
        let items = [
            ui::MenuItem::new(M_PASTE, "Paste", "Ctrl+V", have),
            ui::MenuItem::new(M_COPY_ALL, "Copy All", "", !self.lines.is_empty()),
            ui::MenuItem::SEP,
            ui::MenuItem::new(M_CLEAR, "Clear", "", true),
        ];
        let (w, h) = gui.surface(self.win).map_or((self.cols * CELL_W, self.rows * CELL_H), |s| (s.width(), s.height()));
        self.menu = Some(ui::PopupMenu::open(&items, x, y, w, h));
    }
    fn menu_action(&mut self, gui: &mut dyn Gui, id: u8) {
        self.menu = None;
        match id {
            M_PASTE => self.paste_clip(gui),
            M_COPY_ALL => {
                let mut t = String::new();
                for l in &self.lines { t.push_str(l); t.push('\n'); }
                gui.clip_set(&t);
            }
            M_CLEAR => self.clear_screen(),
            _ => {}
        }
    }
    /// Route an event to the open menu; true when it consumed it.
    fn menu_event(&mut self, gui: &mut dyn Gui, e: &WinEvent) -> bool {
        let Some(out) = self.menu.as_mut().and_then(|m| m.event(&e.ev)) else { return false };
        match out { ui::MenuOutcome::Open => {} ui::MenuOutcome::Closed => self.menu = None, ui::MenuOutcome::Chosen(id) => self.menu_action(gui, id) }
        true
    }
    pub fn key(&mut self, gui: &mut dyn Gui, scan: u16, ch: u16) {
        self.dirty = true;
        if scan == 0 {
            match ch {
                13 | 10 => self.submit(gui),
                22 => self.paste_clip(gui),                    // Ctrl-V
                8 => { if self.incur > 0 { self.inp.remove(self.incur - 1); self.incur -= 1; } self.scroll = 0; }
                32..=126 if self.inp.len() < LINEMAX => { self.inp.insert(self.incur, ch as u8 as char); self.incur += 1; self.scroll = 0; }
                _ => {}
            }
            return;
        }
        let maxscroll = self.lines.len() as i32 + (!self.cur.is_empty()) as i32;
        match scan {
            1 => self.history(-1),
            2 => self.history(1),
            3 => { if self.incur < self.inp.len() { self.incur += 1; } }
            4 => { if self.incur > 0 { self.incur -= 1; } }
            5 => self.incur = 0,
            6 => self.incur = self.inp.len(),
            8 => { if self.incur < self.inp.len() { self.inp.remove(self.incur); } }
            9 => self.scroll = (self.scroll + self.rows - 1).min(maxscroll),
            10 => self.scroll = (self.scroll - (self.rows - 1)).max(0),
            0x17 => self.set_input(""),                      // Esc clears the line
            _ => {}
        }
    }
}

impl<H: Host> Client for Terminal<H> {
    fn event(&mut self, gui: &mut dyn Gui, e: &WinEvent) {
        if self.menu.is_some() && self.menu_event(gui, e) { self.dirty = true; return; }
        match e.ev {
            Event::Button { x, y, buttons, changed } if changed & 2 != 0 && buttons & 2 != 0 => { self.open_menu(gui, x, y); self.dirty = true; }
            Event::Close => self.quit = true,
            Event::Key { scan, ch } => self.key(gui, scan, ch),
            Event::Resize { .. } => {
                if let Some(s) = gui.surface(self.win) { let (w, h) = (s.width(), s.height()); self.fit_grid(w, h); }
                self.dirty = true;
            }
            Event::Wheel { delta, .. } => {
                let maxscroll = self.lines.len() as i32 + (!self.cur.is_empty()) as i32;
                self.scroll = (self.scroll - delta * 3).clamp(0, maxscroll);
                self.dirty = true;
            }
            Event::Focus(_) => self.dirty = true,
            _ => {}
        }
    }
    fn draw(&mut self, gui: &mut dyn Gui) {
        self.dirty = false;
        if let Some(s) = gui.surface(self.win) { self.paint(s); }
        gui.present_all(self.win);
    }
    fn dirty(&self) -> bool { self.dirty }
    fn done(&self) -> bool { self.quit }
    fn timeout(&self) -> i32 { -1 }
    fn win(&self) -> i32 { self.win }
}
