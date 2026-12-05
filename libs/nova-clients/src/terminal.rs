//! Terminal (apps/terminal): a windowed text terminal. A 6x10-cell grid in the 5x7 font; commands go through the services
//! protocol (`Host::run_command`, output captured into the scrollback). Line editing, history and scrolling live here;
//! GUI clients and text programs with their own console window (edit, nano, logview) are launched as desktop tasks;
//! programs that need the whole screen (games, the nested prompt) are handed to `run_console`.
use crate::app::Client;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::path;
use nova_gui::api::{program_kind, ProgKind};
use nova_gui::console::HOST_WINDOW;
use nova_gui::{ic, wf, Event, Gui, Host, Key, MenuSystem, Surface, TextField, WinEvent, LAUNCH_SINGLE};
use nova_gui::ui;
const C_BLACK: u32 = 0x000000;
const C_GRAY: u32 = 0xC0C0C0;
const C_GREEN: u32 = 0x55FF55;

pub const CELL_W: i32 = 8;
pub const CELL_H: i32 = 16;
pub const MAXCOLS: i32 = 106;
const NLINES: usize = 400;
const HIST: usize = 32;
const LINEMAX: usize = 200;
/// Programs that need the whole screen (they are not clients of the desktop): run on the text console.
// ("nc" was removed in 0.7; it stays because the C-era golden terminal session types it)
const INTERACTIVE: [&str; 11] = ["edit", "nano", "nc", "ed", "command", "doom", "realms", "bin/doom", "bin/realms", "diablo", "bin/diablo"];

pub struct Terminal<H: Host> {
    pub host: H,
    win: i32,
    lines: VecDeque<String>,
    cur: String,
    cols: i32,
    rows: i32,
    /// lines the view is above the bottom
    scroll: i32,
    /// the command line being typed
    line: TextField,
    hist: Vec<String>,
    /// how many history entries were dropped from the front (absolute numbering like the C ring)
    hist_base: usize,
    hpos: usize,
    cwd: String,
    /// the right-click popup
    menus: MenuSystem,
    dirty: bool,
    quit: bool,
}

const M_PASTE: u8 = 1;
const M_COPY_ALL: u8 = 2;
const M_CLEAR: u8 = 3;

impl<H: Host> Terminal<H> {
    /// Window of 80x24 cells, resizable at (60,50), prompt icon, banner line.
    pub fn open(gui: &mut dyn Gui, mut host: H) -> Result<Terminal<H>, i32> {
        // 80x24; a 640x400 desktop has no room for that below the taskbar, so there it opens with 21 rows
        let win = gui.create_window("Terminal", 80 * CELL_W, 24 * CELL_H, wf::RESIZABLE)
            .or_else(|_| gui.create_window("Terminal", 80 * CELL_W, 21 * CELL_H, wf::RESIZABLE))?;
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
        Terminal { host, win, lines: VecDeque::new(), cur: String::new(), cols: 76, rows: 23, scroll: 0, line: TextField::new(LINEMAX),
                   hist: Vec::new(), hist_base: 0, hpos: 0, cwd, menus: MenuSystem::popup_only(), dirty: true, quit: false }
    }

    pub fn fit_grid(&mut self, w: i32, h: i32) {
        self.cols = (w / CELL_W).min(MAXCOLS).max(10);
        self.rows = (h / CELL_H).max(3);
    }
    pub fn grid(&self) -> (i32, i32) { (self.cols, self.rows) }
    pub fn cwd(&self) -> &str { &self.cwd }
    /// The right-click menu's rectangle while it is open.
    pub fn menu_rect(&self) -> Option<ui::Rect> { self.menus.popup_rect() }
    /// Run `line` as if it had been typed (a Terminal started to execute a program: `terminal hello`).
    pub fn start_command(&mut self, gui: &mut dyn Gui, line: &str) {
        self.line.set_text(line);
        self.submit(gui);
    }
    pub fn input(&self) -> (&str, usize) { (self.line.text(), self.line.cursor()) }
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
            if ch != b' ' { s.glyph(i as i32 * CELL_W, row * CELL_H + 2, ch, fg); }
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
                let full = format!("{}{}", pr, self.line.text());
                let pos = plen + self.line.cursor() as i32;
                let off = if pos >= self.cols { pos - self.cols + 1 } else { 0 };
                Self::draw_row(s, self.cols, row, &full[off as usize..], C_GRAY);
                if plen > off { Self::draw_row(s, self.cols, row, &pr[off as usize..], C_GREEN); }     // the prompt part again, in green
                if self.scroll == 0 {
                    let cx = (pos - off) * CELL_W;
                    s.rect(cx, row * CELL_H, CELL_W, CELL_H, C_GRAY);
                    let under = full.as_bytes().get(pos as usize).copied().unwrap_or(b' ');
                    if under != b' ' { s.glyph(cx, row * CELL_H + 2, under, C_BLACK); }
                }
            }
        }
        self.paint_menu(s);
    }
    fn paint_menu(&self, s: &mut dyn Surface) { self.menus.paint(s, ui::Rect::default()); }
    /// The visible grid as text, one "|line" per row (what the C host tests print).
    pub fn dump(&self) -> String {
        let pr = self.prompt();
        let nl = self.lines.len() as i32;
        let total = nl + (!self.cur.is_empty()) as i32 + 1;
        let bottom = total - self.scroll;
        let top = (bottom - self.rows).max(0);
        let mut out = String::new();
        for k in top..bottom.min(total) {
            let l = if k < nl { self.lines[k as usize].clone() } else if k == nl && !self.cur.is_empty() { self.cur.clone() } else { format!("{}{}", pr, self.line.text()) };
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
        // a plain `cd` changes this window's directory; in a longer command line it is the shell's, and lasts for that line
        if b.len() >= 2 && b[..2].eq_ignore_ascii_case(b"cd") && (b.len() == 2 || b[2] == b' ') && !s.contains([';', '|', '&', '>', '<', '$', '`']) { self.do_cd(&s[2..]); return; }
        let first: String = s.chars().take_while(|&c| c != ' ').collect();
        if let ProgKind::Window { single } = program_kind(&first) {
            // a GUI client or a text program with its own console window: start it as a desktop task and stay responsive
            let cwd = self.cwd.clone();
            self.host.shell_chdir(&cwd);
            let prog = if first.contains('/') { first.clone() } else { format!("/bin/{}", first) };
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
        let echoed = format!("{}{}", pr, self.line.text());
        self.put_str(&echoed);
        self.end_line();
        let typed = String::from(self.line.text());
        if !typed.is_empty() && self.hist.last().map(|h| *h != typed).unwrap_or(true) {
            self.hist.push(typed.clone());
            if self.hist.len() > HIST * 4 { self.hist.drain(..HIST * 2); self.hist_base += HIST * 2; }
        }
        self.hpos = self.hist_base + self.hist.len();
        let cmd = typed;
        self.line.clear();
        self.scroll = 0;
        self.run_line(gui, &cmd);
        self.dirty = true;
    }

    // ---- keyboard ----
    fn set_input(&mut self, s: &str) { self.line.set_text(s); }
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
        self.line.insert_str(&t);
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
        self.menus.open_popup(&items, x, y, (w, h));
    }
    fn menu_action(&mut self, gui: &mut dyn Gui, id: u8) {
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
    pub fn key(&mut self, gui: &mut dyn Gui, k: Key) {
        self.dirty = true;
        let maxscroll = self.lines.len() as i32 + (!self.cur.is_empty()) as i32;
        match k {
            Key::Enter => self.submit(gui),
            Key::Ctrl('v') => self.paste_clip(gui),
            Key::Up => self.history(-1),
            Key::Down => self.history(1),
            Key::PgUp => self.scroll = (self.scroll + self.rows - 1).min(maxscroll),
            Key::PgDn => self.scroll = (self.scroll - (self.rows - 1)).max(0),
            Key::Esc => self.set_input(""),                  // Esc clears the line
            Key::Char(_) | Key::Backspace => { self.line.key(&k); self.scroll = 0; }
            Key::Left | Key::Right | Key::Home | Key::End | Key::Delete => { self.line.key(&k); }
            _ => {}
        }
    }
}

impl<H: Host> Client for Terminal<H> {
    fn event(&mut self, gui: &mut dyn Gui, e: &WinEvent) {
        if let Some(out) = self.menus.event(&e.ev, ui::Rect::default(), (0, 0), &|_| Vec::new()) {
            if let ui::MenuOutcome::Chosen(id) = out { self.menu_action(gui, id); }
            self.dirty = true;
            return;
        }
        match e.ev {
            Event::Button { x, y, buttons, changed } if changed & 2 != 0 && buttons & 2 != 0 => { self.open_menu(gui, x, y); self.dirty = true; }
            Event::Close => self.quit = true,
            Event::Key { .. } => if let Some(k) = e.ev.key() { self.key(gui, k) },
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
