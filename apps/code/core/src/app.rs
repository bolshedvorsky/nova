//! The code editor window: model (buffer, cursor, build output), key and mouse handling, and the pixel painting.
use crate::syntax::{self, State};
use crate::{error_line, exe_name, Runner, TEMPLATE};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use edit_core::doc::{Doc, FILESZ};
use edit_core::files::{clip, parent_ok, slurp, store, visible, ReadError};
use nova_clients::Client;
use nova_fs::Fs;
use nova_gui::surface::ui_text_w;
use nova_gui::ui::{self, pal, BtnState, Rect};
use nova_gui::{ic, wf, Event, Gui, Surface, WinEvent};
use nova_tui::keys::{Key, RawKey};

/// Initial client size (the desktop is 960x600 logical pixels).
pub const CW: i32 = 720;
pub const CH: i32 = 460;

const MENU_H: i32 = ui::MENUBAR_H;
const TOOL_H: i32 = 32;
const TAB_H: i32 = 26;
const STATUS_H: i32 = 22;
const SB_W: i32 = 12;
const PANEL_HEAD: i32 = 24;
/// Pixels per character cell of the code font (the 5x7 bitmap font: 6 px advance) and per text line.
const CELL_W: i32 = 6;
const LINE_H: i32 = 13;
const PAD: i32 = 5;

/// Things on the window that react to the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target { Run, Build, Save, Find, Output, PanelClose, CfSave, CfDiscard, CfCancel }

const TOOLBAR: [(Target, &str); 5] = [(Target::Run, "Run"), (Target::Build, "Build"), (Target::Save, "Save"), (Target::Find, "Find"), (Target::Output, "Output")];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel { Hidden, Small, Large }

#[derive(Clone, Copy, PartialEq, Eq)]
enum After { Nothing, Build, Run, Quit, New, Open }

#[derive(Clone, PartialEq, Eq)]
enum AskKind { Find, Goto, SaveAs(After), Open }

enum Mode {
    Edit,
    /// the inline input box: label, what was typed
    Ask { label: &'static str, buf: String, kind: AskKind },
    /// "Save changes?" with three buttons
    Confirm,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit { Nothing, Button(Target), Text, Thumb, Track, PanelLine(usize) }

pub struct CodeApp<F: Fs, R: Runner> {
    fs: F,
    runner: R,
    win: i32,
    w: i32,
    h: i32,
    fname: String,
    doc: Doc,
    cur: usize,
    top: usize,
    hs: usize,
    /// the other end of the selection (the cursor is one end); none = nothing selected
    anchor: Option<usize>,
    /// the left button is down in the text: moving extends the selection
    drag: bool,
    /// time and position of the last click in the text, for double clicks
    last_click: (u32, usize),
    /// lines the output panel is scrolled back from its end
    out_up: usize,
    clip_line: bool,
    mode: Mode,
    msg: String,
    busy: bool,
    find_str: String,
    clip: Vec<u8>,
    /// the right-click menu while it is open
    menu: Option<ui::PopupMenu>,
    /// the File / Edit / Run menu bar
    bar: ui::MenuBar,
    /// what to do once the "Save changes?" question is answered
    then: After,
    panel: Panel,
    out_title: String,
    out: Vec<(String, bool)>,
    err_line: Option<usize>,
    hover: Hit,
    pressed: Option<Target>,
    /// dragging the scroll thumb: pixels between the pointer and the thumb's top
    grab: Option<i32>,
    title: String,
    dirty: bool,
    quit: bool,
}

/// Window geometry derived from the size and the panel.
#[derive(Clone, Copy)]
struct Lay { w: i32, menu: Rect, tool: Rect, tab: Rect, edit: Rect, sb: Rect, panel: Rect, status: Rect, gut: i32 }

const MENU_CUT: u8 = 1;
const MENU_COPY: u8 = 2;
const MENU_PASTE: u8 = 3;
const MENU_ALL: u8 = 4;
const MENU_LINE: u8 = 5;
const MENU_UNDO: u8 = 6;
const MENU_COMMENT: u8 = 7;
const MENU_NEW: u8 = 10;
const MENU_OPEN: u8 = 11;
const MENU_SAVE: u8 = 12;
const MENU_SAVE_AS: u8 = 13;
const MENU_CLOSE: u8 = 14;
const MENU_REDO: u8 = 21;
const MENU_FIND: u8 = 22;
const MENU_GOTO: u8 = 23;
const MENU_RUN: u8 = 30;
const MENU_BUILD: u8 = 31;
const MENU_OUTPUT: u8 = 32;

/// The items of the menu bar's menu `i` (File, Edit, Run, Window).
fn bar_items(i: usize) -> Vec<ui::MenuItem> {
    use ui::MenuItem as M;
    match i {
        0 => alloc::vec![M::new(MENU_NEW, "New", "", true), M::new(MENU_OPEN, "Open...", "Ctrl+O", true), M::SEP,
                         M::new(MENU_SAVE, "Save", "Ctrl+S", true), M::new(MENU_SAVE_AS, "Save As...", "", true), M::SEP,
                         M::new(MENU_CLOSE, "Close", "Ctrl+Q", true)],
        1 => alloc::vec![M::new(MENU_UNDO, "Undo", "Ctrl+Z", true), M::new(MENU_REDO, "Redo", "Ctrl+Y", true), M::SEP,
                         M::new(MENU_CUT, "Cut", "Ctrl+X", true), M::new(MENU_COPY, "Copy", "Ctrl+C", true), M::new(MENU_PASTE, "Paste", "Ctrl+V", true), M::SEP,
                         M::new(MENU_ALL, "Select All", "Ctrl+A", true), M::new(MENU_FIND, "Find...", "Ctrl+F", true), M::new(MENU_GOTO, "Go to Line...", "Ctrl+G", true)],
        3 => ui::window_size_items(),
        _ => alloc::vec![M::new(MENU_RUN, "Run", "F5", true), M::new(MENU_BUILD, "Build", "F6", true), M::SEP, M::new(MENU_OUTPUT, "Output Panel", "F7", true)],
    }
}

impl<F: Fs, R: Runner> CodeApp<F, R> {
    /// Open the window on `name` ("" = an untitled buffer with a small program in it). Err = what to tell the user.
    pub fn open(gui: &mut dyn Gui, mut fs: F, runner: R, name: &str) -> Result<CodeApp<F, R>, String> {
        let mut text = Vec::new();
        if name.is_empty() { text = TEMPLATE.as_bytes().to_vec(); }
        else if fs.stat(name).map(|s| s.is_dir).unwrap_or(false) { return Err("that is a directory".to_string()); }
        else if fs.stat(name).is_ok() {
            text = match slurp(&mut fs, name) {
                Ok(t) => t,
                Err(ReadError::IsDir) => return Err("that is a directory".to_string()),
                Err(ReadError::TooBig) => return Err("that file is too large to edit".to_string()),
                Err(_) => return Err("cannot read that file".to_string()),
            };
        } else if !parent_ok(&mut fs, name) { return Err("cannot create file (bad name or missing directory)".to_string()); }
        let win = gui.create_window("Code", CW, CH, wf::RESIZABLE).map_err(|_| "no desktop session (start it with `gui`)".to_string())?;
        gui.move_window(win, 60, 40);
        gui.set_icon(win, ic::NOTEPAD);
        Ok(CodeApp::new(win, fs, runner, name, text))
    }

    /// An editor without a window (what the host tests start from).
    pub fn new(win: i32, fs: F, runner: R, name: &str, text: Vec<u8>) -> CodeApp<F, R> {
        CodeApp {
            fs, runner, win, w: CW, h: CH, fname: clip(name, 259), doc: Doc::new(text), cur: 0, top: 0, hs: 0, anchor: None, drag: false, last_click: (0, usize::MAX), out_up: 0, clip_line: false, mode: Mode::Edit,
            msg: String::new(), busy: false, find_str: String::new(), clip: Vec::new(), menu: None, bar: ui::MenuBar::new(&["File", "Edit", "Run", "Window"]), then: After::Quit, panel: Panel::Hidden, out_title: String::new(),
            out: Vec::new(), err_line: None, hover: Hit::Nothing, pressed: None, grab: None, title: String::new(), dirty: true, quit: false,
        }
    }

    pub fn text(&self) -> &[u8] { &self.doc.b }
    pub fn file_name(&self) -> &str { &self.fname }
    pub fn cursor_line_col(&self) -> (usize, usize) { let (ls, _) = self.line_bounds(self.cur); (self.line_of(self.cur) + 1, self.cur - ls + 1) }
    /// The first line shown (0-based).
    pub fn top_line(&self) -> usize { self.top }
    /// The right-click menu's rectangle while it is open (tests click its rows).
    pub fn menu_rect(&self) -> Option<ui::Rect> { self.menu.as_ref().map(|m| m.rect()) }
    /// The menu bar's open drop-down (tests).
    pub fn bar_menu_rect(&self) -> Option<ui::Rect> { self.bar.menu_rect() }
    /// The client size the editor lays out for (follows `Resize` events).
    pub fn window_size(&self) -> (i32, i32) { (self.w, self.h) }
    pub fn selection(&self) -> Option<(usize, usize)> { self.sel_range() }
    pub fn output_lines(&self) -> Vec<&str> { self.out.iter().map(|(l, _)| l.as_str()).collect() }

    // ---------------------------------------------------------------- geometry
    fn panel_height(&self, total_h: i32) -> i32 {
        let free = total_h - MENU_H - TOOL_H - TAB_H - STATUS_H;
        match self.panel { Panel::Hidden => 0, Panel::Small => 132.min(free / 2), Panel::Large => (free * 3 / 5).max(80).min(free - 60) }
    }

    fn lay(&self) -> Lay {
        let (w, h) = (self.w, self.h);
        let ph = self.panel_height(h);
        let edit_h = h - MENU_H - TOOL_H - TAB_H - STATUS_H - ph;
        let total = 1 + self.doc.b.iter().filter(|&&c| c == b'\n').count();
        let gut = (total.to_string().len().max(3) as i32) * CELL_W + 22;
        let edit = Rect::new(0, MENU_H + TOOL_H + TAB_H, w - SB_W, edit_h);
        Lay { w, menu: Rect::new(0, 0, w, MENU_H), tool: Rect::new(0, MENU_H, w, TOOL_H), tab: Rect::new(0, MENU_H + TOOL_H, w, TAB_H), edit, sb: Rect::new(w - SB_W, edit.y, SB_W, edit_h),
              panel: Rect::new(0, edit.bottom(), w, ph), status: Rect::new(0, h - STATUS_H, w, STATUS_H), gut }
    }

    fn rows(&self, l: &Lay) -> usize { ((l.edit.h - PAD).max(LINE_H) / LINE_H) as usize }
    fn cols(&self, l: &Lay) -> usize { ((l.edit.w - l.gut - PAD - 4) / CELL_W).max(1) as usize }

    /// Rectangle of a button for the current window size.
    pub fn target_rect(&self, t: Target) -> Rect {
        let l = self.lay();
        let mut x = 8;
        for (tt, label) in TOOLBAR {
            let bw = ui::button_width(label, tt == Target::Run);
            if tt == t { return Rect::new(x, MENU_H + 4, bw, TOOL_H - 8); }
            x += bw + 4 + if tt == Target::Save { 8 } else { 0 };
        }
        let ov = self.overlay(&l);
        match t {
            Target::PanelClose => Rect::new(l.panel.right() - 24, l.panel.y + 3, 18, 18),
            Target::CfCancel => Rect::new(ov.right() - 66, ov.y + 4, 60, ov.h - 8),
            Target::CfDiscard => Rect::new(ov.right() - 66 - 98, ov.y + 4, 92, ov.h - 8),
            Target::CfSave => Rect::new(ov.right() - 66 - 98 - 64, ov.y + 4, 58, ov.h - 8),
            _ => Rect::default(),
        }
    }

    /// The find / name / confirm box at the top right of the text area.
    fn overlay(&self, l: &Lay) -> Rect {
        let w = (l.edit.w - 24).min(if matches!(self.mode, Mode::Confirm) { 440 } else { 360 });
        Rect::new(l.edit.right() - w - 8, l.edit.y + 6, w, 30)
    }

    fn visible_buttons(&self) -> Vec<Target> {
        match self.mode {
            Mode::Confirm => alloc::vec![Target::CfSave, Target::CfDiscard, Target::CfCancel],
            _ => { let mut v: Vec<Target> = TOOLBAR.iter().map(|(t, _)| *t).collect(); if self.panel != Panel::Hidden { v.push(Target::PanelClose); } v }
        }
    }

    fn hit(&self, x: i32, y: i32) -> Hit {
        let l = self.lay();
        for t in self.visible_buttons() { if self.target_rect(t).contains(x, y) { return Hit::Button(t); } }
        if l.sb.contains(x, y) {
            let (ty, th) = ui::vscroll_thumb(l.sb, self.line_count(), self.rows(&l), self.top);
            return if y >= ty && y < ty + th { Hit::Thumb } else { Hit::Track };
        }
        if l.edit.contains(x, y) { return Hit::Text; }
        if l.panel.h > 0 && y >= l.panel.y + PANEL_HEAD && l.panel.contains(x, y) {
            let i = ((y - l.panel.y - PANEL_HEAD - 4) / LINE_H).max(0) as usize;
            return Hit::PanelLine(i);
        }
        Hit::Nothing
    }

    // ---------------------------------------------------------------- text helpers
    fn b(&self) -> &[u8] { &self.doc.b }
    fn len(&self) -> usize { self.doc.len() }
    fn line_count(&self) -> usize { 1 + self.doc.b.iter().filter(|&&c| c == b'\n').count() }

    fn line_bounds(&self, pos: usize) -> (usize, usize) {
        let b = self.b();
        let ls = b[..pos].iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
        let le = b[pos..].iter().position(|&c| c == b'\n').map_or(b.len(), |i| pos + i);
        (ls, le)
    }
    fn line_of(&self, pos: usize) -> usize { self.b()[..pos].iter().filter(|&&c| c == b'\n').count() }

    /// The selected range, None when nothing (or an empty range) is selected.
    fn sel_range(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        let (lo, hi) = (a.min(self.cur), a.max(self.cur));
        if lo == hi { None } else { Some((lo.min(self.len()), hi.min(self.len()))) }
    }

    /// Delete the selection (the cursor goes to its start). True when there was one.
    fn delete_selection(&mut self) -> bool {
        let Some((lo, hi)) = self.sel_range() else { self.anchor = None; return false };
        self.doc.del(lo, hi - lo, self.cur, lo, false);
        self.cur = lo;
        self.anchor = None;
        true
    }

    fn selected_text(&self) -> Vec<u8> { self.sel_range().map(|(lo, hi)| self.b()[lo..hi].to_vec()).unwrap_or_default() }

    /// The offset of the character nearest to window pixel (x, y), clamped into the text.
    fn pos_at(&self, x: i32, y: i32) -> usize {
        let l = self.lay();
        let line = (self.top as i32 + (y - l.edit.y - PAD).div_euclid(LINE_H)).clamp(0, self.line_count() as i32 - 1) as usize;
        let col = (((x - l.gut - 4 + CELL_W / 2).div_euclid(CELL_W)).max(0)) as usize + self.hs;
        let mut p = 0;
        for _ in 0..line { p += self.b()[p..].iter().position(|&c| c == b'\n').map_or(0, |i| i + 1); }
        let (ls, le) = self.line_bounds(p.min(self.len()));
        (ls + col).min(le)
    }

    fn select_word(&mut self, pos: usize) {
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let b = self.b();
        let pos = pos.min(b.len());
        let (mut lo, mut hi) = (pos, pos);
        while lo > 0 && word(b[lo - 1]) { lo -= 1; }
        while hi < b.len() && word(b[hi]) { hi += 1; }
        if lo == hi { return; }
        self.anchor = Some(lo);
        self.cur = hi;
    }

    fn goto(&mut self, line: usize) {
        let (mut pos, mut l) = (0, 1);
        while l < line.max(1) && pos < self.len() { if self.b()[pos] == b'\n' { l += 1; } pos += 1; }
        self.cur = pos;
    }

    /// Scroll so the cursor shows.
    fn ensure_visible(&mut self) {
        let l = self.lay();
        let (rows, cols) = (self.rows(&l), self.cols(&l));
        let ln = self.line_of(self.cur);
        if ln < self.top { self.top = ln; }
        if ln >= self.top + rows { self.top = ln + 1 - rows; }
        let (ls, _) = self.line_bounds(self.cur);
        let col = self.cur - ls;
        if col < self.hs { self.hs = col; }
        if col >= self.hs + cols { self.hs = col + 1 - cols; }
        self.top = self.top.min(self.line_count().saturating_sub(1));
    }

    // ---------------------------------------------------------------- files, build, run
    /// Save under the current name. False when it needs a name first (the name box opens) or the write failed.
    fn save(&mut self, after: After) -> bool {
        if self.fname.is_empty() {
            self.mode = Mode::Ask { label: "Save as:", buf: String::new(), kind: AskKind::SaveAs(after) };
            return false;
        }
        if !store(&mut self.fs, &self.fname, &self.doc.b) { self.msg = "DISK WRITE FAILED".to_string(); return false; }
        self.doc.mark_saved();
        true
    }

    fn show(&mut self, title: &str, bytes: &[u8], status: Option<i32>) {
        self.out_title = title.to_string();
        self.out_up = 0;
        self.out.clear();
        let text: String = bytes.iter().map(|&c| if c == b'\n' || c == b'\r' { c as char } else { visible(c) }).collect();
        for l in text.replace('\r', "").split('\n') {
            let bad = l.contains("error") || l.contains("panic") || l.contains("FAILED");
            self.out.push((l.to_string(), bad));
        }
        while self.out.last().is_some_and(|(l, _)| l.is_empty()) { self.out.pop(); }
        if let Some(s) = status { self.out.push((format!("[exit status {}]", s), s != 0)); }
        if self.panel == Panel::Hidden { self.panel = Panel::Small; }
    }

    /// Show a status message and put the frame on screen before a long blocking step.
    fn busy(&mut self, gui: &mut dyn Gui, m: &str) {
        self.msg = m.to_string();
        self.busy = true;
        self.ensure_visible();
        self.draw(gui);
    }

    fn build(&mut self, gui: &mut dyn Gui, after: After) -> Option<String> {
        if !self.save(after) { return None; }
        if self.fname.contains(' ') { self.msg = "Names with spaces cannot be built".to_string(); return None; }
        let exe = exe_name(&self.fname);
        self.busy(gui, &format!("Building {} ...", clip(&self.fname, 40)));
        let (st, out) = self.runner.exec(&format!("nrc {} -o {}", self.fname, exe));
        self.busy = false;
        let text = String::from_utf8_lossy(&out).into_owned();
        self.err_line = if st != 0 { error_line(&text, &self.fname, self.line_count()) } else { None };
        if st != 0 {
            self.show(&format!("BUILD FAILED (nrc exit {})", st), &out, None);
            match self.err_line {
                Some(l) => { self.goto(l); self.msg = format!("Build failed: line {}", l); }
                None => self.msg = "Build failed".to_string(),
            }
            return None;
        }
        self.show("BUILD OK", &out, None);
        self.msg = format!("Built {}", exe);
        Some(exe)
    }

    fn build_and_run(&mut self, gui: &mut dyn Gui) {
        let Some(exe) = self.build(gui, After::Run) else { return };
        self.busy(gui, &format!("Running {} ...", clip(&exe, 40)));
        let (st, out) = self.runner.exec(&exe);
        self.busy = false;
        self.show(&format!("RUN {}", exe), &out, Some(st));
        self.msg = format!("{} exited with {}", clip(&exe, 40), st);
    }

    fn help(&mut self) {
        let text = "Run (F5 / Ctrl-R): save, build with nrc, run; the output shows here.   Build (F6 / Ctrl-B): build only.\n\
Save F2 / Ctrl-S   Find F4 / Ctrl-F   Next F3 / Ctrl-N   Go to line Ctrl-G   Output panel F7   Last error F8\n\
Cut line Ctrl-K   Paste Ctrl-U   Duplicate line Ctrl-D   Toggle // comment Ctrl-T   Undo Ctrl-Z   Redo Ctrl-Y   Quit Ctrl-Q\n\
Mouse: click places the cursor, drag selects, double-click selects a word, the wheel scrolls. Ctrl-A select all, Ctrl-L select line, Ctrl-C / Ctrl-X / Ctrl-V copy, cut, paste.\n\
Click an error line in this panel to jump to it. Enter keeps the indentation; Tab indents by 4; Esc clears the selection or closes the panel.\n\
Programs run to the end inside the editor and cannot read the keyboard: run interactive ones from the Terminal.";
        self.show("HELP", text.as_bytes(), None);
    }

    fn activate(&mut self, gui: &mut dyn Gui, t: Target) {
        match t {
            Target::Run => self.build_and_run(gui),
            Target::Build => { self.build(gui, After::Build); }
            Target::Save => { if self.save(After::Nothing) { self.msg = "saved".to_string(); } }
            Target::Find => self.start_find(),
            Target::Output => self.cycle_panel(),
            Target::PanelClose => self.panel = Panel::Hidden,
            Target::CfSave => { self.mode = Mode::Edit; let a = self.then; if self.save(a) { self.finish(a); } }
            Target::CfDiscard => { self.mode = Mode::Edit; let a = self.then; self.finish(a); }
            Target::CfCancel => self.mode = Mode::Edit,
        }
    }

    fn cycle_panel(&mut self) { self.panel = match self.panel { Panel::Hidden => Panel::Small, Panel::Small => Panel::Large, Panel::Large => Panel::Hidden }; }

    /// Leave, or start over, once unsaved changes are dealt with.
    fn request(&mut self, then: After) {
        if self.doc.modified() { self.then = then; self.mode = Mode::Confirm; } else { self.finish(then); }
    }
    fn request_quit(&mut self) { self.request(After::Quit); }

    fn finish(&mut self, then: After) {
        match then {
            After::Quit => self.quit = true,
            After::New => self.new_doc(),
            After::Open => self.mode = Mode::Ask { label: "Open file:", buf: String::new(), kind: AskKind::Open },
            _ => {}
        }
    }

    /// Replace the buffer (cursor and view to the start); the name is empty until the first Save.
    fn load(&mut self, name: &str, text: Vec<u8>) {
        self.doc = Doc::new(text);
        self.fname = clip(name, 259);
        self.cur = 0; self.top = 0; self.hs = 0; self.anchor = None; self.drag = false; self.err_line = None;
    }
    fn new_doc(&mut self) { self.load("", Vec::new()); self.msg = "New file: Save asks for a name".to_string(); }

    fn open_file(&mut self, name: &str) {
        match slurp(&mut self.fs, name) {
            Ok(t) => { self.load(name, t); self.msg = format!("Opened {}", clip(name, 40)); }
            Err(ReadError::Missing) => self.msg = format!("{}: no such file (File > New, then Save As)", clip(name, 30)),
            Err(ReadError::IsDir) => self.msg = "That is a directory".to_string(),
            Err(ReadError::TooBig) => self.msg = "That file is too large to edit".to_string(),
            Err(ReadError::Other) => self.msg = "Cannot read that file".to_string(),
        }
    }

    // ---------------------------------------------------------------- keys
    fn key(&mut self, gui: &mut dyn Gui, key: Key) {
        match &mut self.mode {
            Mode::Confirm => {
                match key {
                    Key::Char('y' | 'Y') | Key::Enter => self.activate(gui, Target::CfSave),
                    Key::Char('n' | 'N') => self.activate(gui, Target::CfDiscard),
                    Key::Esc | Key::Ctrl('c') => self.mode = Mode::Edit,
                    _ => {}
                }
                return;
            }
            Mode::Ask { buf, .. } => {
                match key {
                    Key::Esc | Key::Ctrl('c') => { self.mode = Mode::Edit; self.msg = "Cancelled".to_string(); }
                    Key::Enter => self.accept_ask(gui),
                    Key::Backspace => { buf.pop(); }
                    Key::Char(c) if (' '..'\u{7f}').contains(&c) && buf.len() < 200 => buf.push(c),
                    _ => {}
                }
                return;
            }
            Mode::Edit => {}
        }
        self.edit_key(gui, key);
        self.ensure_visible();
    }

    fn accept_ask(&mut self, gui: &mut dyn Gui) {
        let Mode::Ask { buf, kind, .. } = core::mem::replace(&mut self.mode, Mode::Edit) else { return };
        match kind {
            AskKind::Find => { if !buf.is_empty() { self.find_str = buf; } self.find_next(); }
            AskKind::Goto => {
                let want = buf.chars().take_while(|c| c.is_ascii_digit()).fold(0usize, |a, c| a.saturating_mul(10).saturating_add(c as usize - '0' as usize));
                self.goto(want);
            }
            AskKind::Open => { if !buf.is_empty() { self.open_file(&buf); } }
            AskKind::SaveAs(after) => {
                if buf.is_empty() { return; }
                if buf.contains(' ') { self.msg = "Names with spaces cannot be built".to_string(); return; }
                if self.fs.stat(&buf).map(|s| s.is_dir).unwrap_or(false) { self.msg = "That is a directory".to_string(); return; }
                if !parent_ok(&mut self.fs, &buf) { self.msg = "Cannot create that file".to_string(); return; }
                if !edit_core::files::same_name(&buf, &self.fname) && self.fs.stat(&buf).is_ok() { self.msg = "That file already exists: pick another name".to_string(); return; }
                self.fname = buf;
                if !self.save(after) { return; }
                match after {
                    After::Run => self.build_and_run(gui),
                    After::Build => { self.build(gui, After::Build); }
                    After::Quit | After::New | After::Open => self.finish(after),
                    After::Nothing => self.msg = format!("saved as {}", clip(&self.fname, 40)),
                }
            }
        }
    }

    fn edit_key(&mut self, gui: &mut dyn Gui, key: Key) {
        let (ls, le) = self.line_bounds(self.cur);
        let page = (self.rows(&self.lay()).saturating_sub(1)).max(1);
        // moving the cursor drops the selection; editing keys replace it
        if matches!(key, Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End | Key::PgUp | Key::PgDn | Key::Ctrl('g') | Key::Ctrl('f') | Key::F(3) | Key::F(4) | Key::Ctrl('n')) {
            if let (Some((lo, hi)), Key::Left | Key::Right) = (self.sel_range(), key) { self.cur = if key == Key::Left { lo } else { hi }; self.anchor = None; self.dirty = true; return; }
            self.anchor = None;
        }
        match key {
            Key::Ctrl('a') => { self.anchor = Some(0); self.cur = self.len(); return; }
            Key::Ctrl('l') => { self.anchor = Some(ls); self.cur = if le < self.len() { le + 1 } else { le }; return; }
            Key::Ctrl('c') => { self.copy(gui, ls, le); return; }
            Key::Ctrl('x') => { self.cut_selection(gui, ls, le); return; }
            Key::Ctrl('v') | Key::Ctrl('u') => { self.paste(gui, ls); return; }
            Key::Esc => { if self.sel_range().is_some() { self.anchor = None; } else if self.panel != Panel::Hidden { self.panel = Panel::Hidden; } return; }
            Key::Backspace | Key::Delete if self.delete_selection() => return,
            Key::Enter | Key::Tab => { self.delete_selection(); }
            Key::Char(c) if (' '..'\u{7f}').contains(&c) => { self.delete_selection(); }
            _ => {}
        }
        let (ls, le) = self.line_bounds(self.cur);
        match key {
            Key::F(1) => self.help(),
            Key::F(2) | Key::Ctrl('s') => self.activate(gui, Target::Save),
            Key::F(3) | Key::Ctrl('n') => { if self.find_str.is_empty() { self.start_find(); } else { self.find_next(); } }
            Key::F(4) | Key::Ctrl('f') => self.start_find(),
            Key::F(5) | Key::Ctrl('r') => self.build_and_run(gui),
            Key::F(6) | Key::Ctrl('b') => { self.build(gui, After::Build); }
            Key::F(7) => self.cycle_panel(),
            Key::F(8) => match self.err_line { Some(l) => self.goto(l), None => self.msg = "No build error".to_string() },
            Key::F(9) | Key::Ctrl('z') => match self.doc.undo() { Some(c) => { self.cur = c; self.msg = "Undid edit".to_string(); } None => self.msg = "Nothing to undo".to_string() },
            Key::F(12) | Key::Ctrl('y') => match self.doc.redo() { Some(c) => { self.cur = c; self.msg = "Redid edit".to_string(); } None => self.msg = "Nothing to redo".to_string() },
            Key::F(10) | Key::Ctrl('q') => self.request_quit(),
            Key::Ctrl('o') => self.request(After::Open),
            Key::Ctrl('g') => self.mode = Mode::Ask { label: "Go to line:", buf: String::new(), kind: AskKind::Goto },
            Key::Ctrl('k') => self.cut(gui, ls, le),
            Key::Ctrl('d') => self.duplicate(ls, le),
            Key::Ctrl('t') => self.toggle_comment(ls, le),
            Key::Left => self.cur = self.cur.saturating_sub(1),
            Key::Right => { if self.cur < self.len() { self.cur += 1; } }
            Key::Home => self.cur = ls,
            Key::End | Key::Ctrl('e') => self.cur = le,
            Key::Up | Key::PgUp => for _ in 0..(if key == Key::PgUp { page } else { 1 }) { if !self.line_up() { break; } },
            Key::Down | Key::PgDn => for _ in 0..(if key == Key::PgDn { page } else { 1 }) { if !self.line_down() { break; } },
            Key::Delete => { if self.cur < self.len() { self.doc.del(self.cur, 1, self.cur, self.cur, true); } }
            _ => self.typed(key, ls),
        }
        self.cur = self.cur.min(self.len());
    }

    /// Copy the selection, or the whole current line when nothing is selected.
    fn copy(&mut self, gui: &mut dyn Gui, ls: usize, le: usize) {
        if self.sel_range().is_some() { self.clip = self.selected_text(); self.clip_line = false; }
        else {
            let e = if le < self.len() { le + 1 } else { le };
            self.clip = self.b()[ls..e].to_vec();
            if self.clip.last() != Some(&b'\n') { self.clip.push(b'\n'); }
            self.clip_line = true;
        }
        gui.clip_set(&String::from_utf8_lossy(&self.clip));
        self.msg = "Copied".to_string();
    }

    /// Ctrl-X and the menu's Cut: the selection, or the whole line when nothing is selected.
    fn cut_selection(&mut self, gui: &mut dyn Gui, ls: usize, le: usize) {
        if self.sel_range().is_some() { self.copy(gui, ls, le); self.delete_selection(); }
        else { self.cut(gui, ls, le); }
    }

    /// Paste: a copied line goes in front of the current line, anything else at the cursor (over a selection).
    fn paste(&mut self, gui: &mut dyn Gui, ls: usize) {
        // text another program put on the system clipboard is plain text, not a copied line
        let sys = gui.clip_get();
        if !sys.is_empty() && sys.as_bytes() != self.clip.as_slice() { self.clip = sys.into_bytes(); self.clip_line = false; }
        if self.clip.is_empty() { return; }
        let c = self.clip.clone();
        if self.clip_line && self.sel_range().is_none() {
            if self.insert(ls, &c, self.cur, false) { self.cur = ls + c.len(); }
        } else {
            self.delete_selection();
            if self.insert(self.cur, &c, self.cur, false) { self.cur += c.len(); }
        }
    }

    /// Open the right-click menu at (x, y); a right click outside the selection first moves the cursor there.
    fn open_menu(&mut self, x: i32, y: i32) {
        let pos = self.pos_at(x, y);
        match self.sel_range() { Some((lo, hi)) if pos >= lo && pos <= hi => {} _ => { self.cur = pos; self.anchor = None; } }
        let items = [
            ui::MenuItem::new(MENU_CUT, "Cut", "Ctrl+X", true),
            ui::MenuItem::new(MENU_COPY, "Copy", "Ctrl+C", true),
            ui::MenuItem::new(MENU_PASTE, "Paste", "Ctrl+V", true),
            ui::MenuItem::SEP,
            ui::MenuItem::new(MENU_ALL, "Select All", "Ctrl+A", self.len() > 0),
            ui::MenuItem::new(MENU_LINE, "Select Line", "Ctrl+L", true),
            ui::MenuItem::SEP,
            ui::MenuItem::new(MENU_UNDO, "Undo", "Ctrl+Z", true),
            ui::MenuItem::new(MENU_COMMENT, "Toggle Comment", "Ctrl+T", true),
        ];
        self.menu = Some(ui::PopupMenu::open(&items, x, y, self.w, self.h));
    }

    /// Route an event to the open menu; true when it consumed it.
    fn menu_event(&mut self, gui: &mut dyn Gui, e: &WinEvent) -> bool {
        let Some(out) = self.menu.as_mut().and_then(|m| m.event(&e.ev)) else { return false };
        match out { ui::MenuOutcome::Open => {} ui::MenuOutcome::Closed => self.menu = None, ui::MenuOutcome::Chosen(id) => self.menu_action(gui, id) }
        true
    }

    fn menu_action(&mut self, gui: &mut dyn Gui, id: u8) {
        self.menu = None;
        let (ls, le) = self.line_bounds(self.cur);
        match id {
            MENU_CUT => self.cut_selection(gui, ls, le),
            MENU_COPY => self.copy(gui, ls, le),
            MENU_PASTE => self.paste(gui, ls),
            MENU_ALL => { self.anchor = Some(0); self.cur = self.len(); }
            MENU_LINE => { self.anchor = Some(ls); self.cur = if le < self.len() { le + 1 } else { le }; }
            MENU_UNDO => self.edit_key(gui, Key::Ctrl('z')),
            MENU_REDO => self.edit_key(gui, Key::Ctrl('y')),
            MENU_NEW => self.request(After::New),
            MENU_OPEN => self.request(After::Open),
            MENU_SAVE => self.activate(gui, Target::Save),
            MENU_SAVE_AS => self.mode = Mode::Ask { label: "Save as:", buf: self.fname.clone(), kind: AskKind::SaveAs(After::Nothing) },
            MENU_CLOSE => self.request_quit(),
            MENU_FIND => self.start_find(),
            MENU_GOTO => self.mode = Mode::Ask { label: "Go to line:", buf: String::new(), kind: AskKind::Goto },
            MENU_RUN => self.activate(gui, Target::Run),
            MENU_BUILD => self.activate(gui, Target::Build),
            MENU_OUTPUT => self.cycle_panel(),
            id if ui::WINDOW_SIZE_IDS.contains(&id) => { nova_gui::api::apply_window_size(gui, self.win, id); }
            MENU_COMMENT => self.toggle_comment(ls, le),
            _ => {}
        }
        self.ensure_visible();
    }

    fn start_find(&mut self) {
        let t = clip(&self.find_str, 63);
        self.mode = Mode::Ask { label: "Find:", buf: t, kind: AskKind::Find };
    }

    fn insert(&mut self, pos: usize, t: &[u8], cb: usize, merge: bool) -> bool {
        let ok = self.doc.ins(pos, t, cb, merge);
        if !ok { self.msg = format!("File is too big (limit {} KB)", FILESZ / 1024); }
        ok
    }

    fn typed(&mut self, key: Key, ls: usize) {
        match key {
            Key::Backspace => { if self.cur > 0 { self.doc.del(self.cur - 1, 1, self.cur, self.cur - 1, true); self.cur -= 1; } }
            Key::Enter => self.enter(ls),
            Key::Tab => {
                let n = 4 - (self.cur - ls) % 4;
                let sp = alloc::vec![b' '; n];
                if self.insert(self.cur, &sp, self.cur, false) { self.cur += n; }
            }
            Key::Char('}') => {                       // a closing brace alone on its line steps back one level
                let before = &self.b()[ls..self.cur];
                if before.len() >= 4 && before.iter().all(|&c| c == b' ') {
                    self.doc.del(self.cur - 4, 4, self.cur, self.cur - 4, false);
                    self.cur -= 4;
                }
                if self.insert(self.cur, b"}", self.cur, false) { self.cur += 1; }
            }
            Key::Char(c) if (' '..'\u{7f}').contains(&c) => { if self.insert(self.cur, &[c as u8], self.cur, true) { self.cur += 1; } }
            _ => {}
        }
    }

    /// Enter: keep the indentation, one level deeper after an opening bracket; between `{` and `}` open a block.
    fn enter(&mut self, ls: usize) {
        let ind = self.b()[ls..self.cur].iter().take_while(|&&c| c == b' ').count();
        let prev = self.b()[ls..self.cur].iter().rev().find(|&&c| c != b' ').copied();
        let next = self.b().get(self.cur).copied();
        let opens = matches!(prev, Some(b'{') | Some(b'(') | Some(b'['));
        let mut t = alloc::vec![b'\n'];
        t.extend(core::iter::repeat(b' ').take(ind + if opens { 4 } else { 0 }));
        let at = t.len();
        let split = opens && matches!((prev, next), (Some(b'{'), Some(b'}')) | (Some(b'('), Some(b')')) | (Some(b'['), Some(b']')));
        if split { t.push(b'\n'); t.extend(core::iter::repeat(b' ').take(ind)); }
        if self.insert(self.cur, &t, self.cur, false) { self.cur += at; }
    }

    fn find_next(&mut self) {
        if self.find_str.is_empty() { return; }
        let pat = self.find_str.clone();
        let (mut hit, mut wrapped) = (self.find_pos(&pat, self.cur + 1, self.len()), false);
        if hit.is_none() { hit = self.find_pos(&pat, 0, self.cur + 1); wrapped = true; }
        match hit {
            Some(h) => { self.cur = h; self.msg = (if wrapped { "Search wrapped" } else { "found" }).to_string(); }
            None => self.msg = format!("\"{}\" not found", clip(&pat, 39)),
        }
    }

    fn find_pos(&self, pat: &str, from: usize, to: usize) -> Option<usize> {
        let p = pat.as_bytes();
        let b = self.b();
        if p.is_empty() { return None; }
        (from..b.len()).take_while(|&i| i + p.len() <= b.len() && i < to)
            .find(|&i| b[i..i + p.len()].iter().zip(p).all(|(x, y)| x.eq_ignore_ascii_case(y)))
    }

    fn cut(&mut self, gui: &mut dyn Gui, ls: usize, le: usize) {
        let e = if le < self.len() { le + 1 } else { le };
        if e <= ls { return; }
        self.clip = self.doc.b[ls..e].to_vec();
        if *self.clip.last().unwrap_or(&b'\n') != b'\n' { self.clip.push(b'\n'); }
        self.clip_line = true;
        gui.clip_set(&String::from_utf8_lossy(&self.clip));
        self.doc.del(ls, e - ls, self.cur, ls, false);
        self.cur = ls.min(self.len());
    }

    fn duplicate(&mut self, ls: usize, le: usize) {
        let mut t = alloc::vec![b'\n'];
        t.extend_from_slice(&self.b()[ls..le]);
        let col = self.cur - ls;
        if self.insert(le, &t, self.cur, false) { self.cur = le + 1 + col; }
    }

    /// Add or remove `// ` at the indentation of the line.
    fn toggle_comment(&mut self, ls: usize, le: usize) {
        let ind = self.b()[ls..le].iter().take_while(|&&c| c == b' ').count();
        let at = ls + ind;
        if self.b()[at..le].starts_with(b"//") {
            let n = if self.b()[at..le].starts_with(b"// ") { 3 } else { 2 };
            self.doc.del(at, n, self.cur, self.cur.saturating_sub(n).max(ls), false);
            self.cur = self.cur.saturating_sub(n).max(ls);
        } else if self.insert(at, b"// ", self.cur, false) { self.cur += 3; }
    }

    fn line_up(&mut self) -> bool {
        let (s, _) = self.line_bounds(self.cur);
        if s == 0 { return false; }
        let cc = self.cur - s;
        let (ps, _) = self.line_bounds(s - 1);
        self.cur = ps + cc.min(s - 1 - ps);
        true
    }

    fn line_down(&mut self) -> bool {
        let (s, e) = self.line_bounds(self.cur);
        if e >= self.len() { return false; }
        let cc = self.cur - s;
        let (ns, ne) = (e + 1, self.line_bounds(e + 1).1);
        self.cur = ns + cc.min(ne - ns);
        true
    }

    // ---------------------------------------------------------------- mouse
    fn drag_thumb(&mut self, y: i32) {
        let l = self.lay();
        if let Some(g) = self.grab { self.top = ui::vscroll_top(l.sb, self.line_count(), self.rows(&l), g, y); }
    }

    fn mouse_press(&mut self, x: i32, y: i32, ms: u32) {
        let hit = self.hit(x, y);
        match hit {
            Hit::Button(t) => self.pressed = Some(t),
            Hit::Text if matches!(self.mode, Mode::Edit) => {
                let pos = self.pos_at(x, y);
                if self.last_click.1 == pos && ms.wrapping_sub(self.last_click.0) < 400 { self.select_word(pos); self.last_click = (0, usize::MAX); }
                else { self.cur = pos; self.anchor = Some(pos); self.drag = true; self.last_click = (ms, pos); }
            }
            Hit::Thumb => {
                let l = self.lay();
                let (ty, _) = ui::vscroll_thumb(l.sb, self.line_count(), self.rows(&l), self.top);
                self.grab = Some(y - ty);
            }
            Hit::Track => {
                let l = self.lay();
                let (ty, _) = ui::vscroll_thumb(l.sb, self.line_count(), self.rows(&l), self.top);
                let rows = self.rows(&l);
                if y < ty { self.top = self.top.saturating_sub(rows); } else { self.top = (self.top + rows).min(self.line_count().saturating_sub(1)); }
            }
            Hit::PanelLine(i) => {
                let l = self.lay();
                let vis = ((l.panel.h - PANEL_HEAD - 4) / LINE_H).max(1) as usize;
                let skip = self.out.len().saturating_sub(vis + self.out_up);
                if let Some((text, _)) = self.out.get(skip + i) {
                    if let Some(n) = error_line(text, &self.fname, self.line_count()) { self.goto(n); self.err_line = Some(n); self.ensure_visible(); }
                }
            }
            _ => {}
        }
    }

    // ---------------------------------------------------------------- painting
    fn class_color(class: u8) -> u32 {
        match class {
            syntax::KEYWORD => 0xAF00DB, syntax::TYPE => 0x267F99, syntax::STRING => 0xA31515, syntax::NUMBER => 0x098658,
            syntax::COMMENT => 0x008000, syntax::FUNC => 0x795E26, syntax::MACRO => 0x0451A5, syntax::ATTR => 0x001080,
            _ => pal::TEXT,
        }
    }

    /// Paint everything into the window surface.
    pub fn paint(&self, s: &mut dyn Surface) {
        let l = self.lay();
        s.clear(pal::BG);
        self.paint_toolbar(s, &l);
        ui::tab_strip(s, l.tab, if self.fname.is_empty() { "untitled" } else { &self.fname }, self.doc.modified());
        self.paint_text(s, &l);
        ui::vscroll(s, l.sb, self.line_count(), self.rows(&l), self.top, matches!(self.hover, Hit::Thumb) || self.grab.is_some());
        if l.panel.h > 0 { self.paint_panel(s, &l); }
        let (ln, col) = self.cursor_line_col();
        let left = if self.msg.is_empty() { "Ready" } else { self.msg.as_str() };
        ui::status_bar(s, l.status, left, &format!("Ln {}, Col {}     Spaces: 4     Rust", ln, col), self.busy);
        self.paint_overlay(s, &l);
        if let Some(m) = &self.menu { m.paint(s); }
        self.bar.paint(s, l.menu);
    }

    fn paint_toolbar(&self, s: &mut dyn Surface, l: &Lay) {
        s.rect(l.tool.x, l.tool.y, l.tool.w, l.tool.h, pal::BG_BAR);
        s.rect(0, l.tool.bottom() - 1, l.w, 1, pal::BORDER);
        let overlay = !matches!(self.mode, Mode::Edit);
        for (t, label) in TOOLBAR {
            let r = self.target_rect(t);
            let st = BtnState { hover: !overlay && self.hover == Hit::Button(t), down: self.pressed == Some(t), primary: t == Target::Run };
            let tx = ui::flat_button(s, r, label, t == Target::Run, st);
            if t == Target::Run { ui::play_icon(s, tx - 14, r.y + (r.h - 11) / 2, 11, pal::WHITE); }
            if t == Target::Save { ui::separator(s, r.right() + 5, 7, TOOL_H - 14); }
        }
        let name = format!("nrc  >  {}", if self.fname.is_empty() { String::from("untitled") } else { exe_name(&self.fname) });
        let nw = ui_text_w(&name);
        if l.w - nw - 12 > self.target_rect(Target::Output).right() + 20 { s.ui_text(l.w - nw - 12, 12, &name, pal::MUTED); }
    }

    fn paint_text(&self, s: &mut dyn Surface, l: &Lay) {
        let b = &self.doc.b;
        let (rows, cols) = (self.rows(l), self.cols(l));
        let cur_line = self.line_of(self.cur);
        // the colour state at the top line, then the visible lines
        let mut st = State::Normal;
        let mut scratch: Vec<u8> = Vec::new();
        let mut p = 0usize;
        for _ in 0..self.top {
            if p > b.len() { break; }
            let n = b[p..].iter().position(|&c| c == b'\n').unwrap_or(b.len() - p);
            scratch.clear(); scratch.resize(n, 0);
            syntax::scan(&b[p..p + n], &mut st, &mut scratch);
            p += n + 1;
        }
        let tx = l.gut + 4;
        for r in 0..rows {
            let y = l.edit.y + PAD + r as i32 * LINE_H;
            if p > b.len() { break; }
            let n = b[p..].iter().position(|&c| c == b'\n').unwrap_or(b.len() - p);
            let num = self.top + r;
            if num == cur_line && self.sel_range().is_none() { s.rect(0, y - 2, l.edit.w, LINE_H, pal::BG_LINE); }
            if let Some((lo, hi)) = self.sel_range() {
                let (a, z) = (lo.max(p), hi.min(p + n + 1));
                if a < z {
                    let c0 = a - p;
                    let c1 = (z - p).min(n + 1);
                    let (x0, x1) = (c0.max(self.hs), c1.min(self.hs + cols + 1));
                    if x1 > x0 { s.rect(tx + (x0 - self.hs) as i32 * CELL_W, y - 2, (x1 - x0) as i32 * CELL_W, LINE_H, pal::TEXT_SEL); }
                }
            }
            let numtxt = format!("{}", num + 1);
            s.text(l.gut - 12 - numtxt.len() as i32 * CELL_W, y, &numtxt, if num == cur_line { pal::TEXT } else { pal::MUTED });
            let mut cls = alloc::vec![0u8; n];
            syntax::scan(&b[p..p + n], &mut st, &mut cls);
            let mut i = self.hs;
            while i < n && i < self.hs + cols {
                let k = cls[i];
                let mut e = i;
                while e < n && e < self.hs + cols && cls[e] == k { e += 1; }
                let run: String = b[p + i..p + e].iter().map(|&c| visible(c)).collect();
                s.text(tx + (i - self.hs) as i32 * CELL_W, y, &run, Self::class_color(k));
                i = e;
            }
            if num == cur_line && matches!(self.mode, Mode::Edit) {
                let col = self.cur - p;
                if col >= self.hs && col <= self.hs + cols { s.rect(tx + (col - self.hs) as i32 * CELL_W - 1, y - 2, 2, LINE_H, pal::TEXT); }
            }
            p += n + 1;
        }
        s.rect(l.gut - 4, l.edit.y, 1, l.edit.h, pal::BORDER);
    }

    fn paint_panel(&self, s: &mut dyn Surface, l: &Lay) {
        let r = l.panel;
        s.rect(r.x, r.y, r.w, r.h, pal::BG);
        s.rect(r.x, r.y, r.w, 1, pal::BORDER);
        s.rect(r.x, r.y + 1, r.w, PANEL_HEAD - 1, pal::BG_ALT);
        s.ui_text(r.x + 12, r.y + 8, "OUTPUT", pal::TEXT);
        s.rect(r.x + 12, r.y + PANEL_HEAD - 2, ui_text_w("OUTPUT"), 1, pal::ACCENT);
        s.ui_text_clip(r.x + 12 + ui_text_w("OUTPUT") + 16, r.y + 8, r.w - 120, &self.out_title, pal::MUTED);
        let cb = self.target_rect(Target::PanelClose);
        if self.hover == Hit::Button(Target::PanelClose) { s.rrect(cb.x, cb.y, cb.w, cb.h, 3, pal::HOVER, 15); }
        s.line(cb.x + 5, cb.y + 5, cb.x + 12, cb.y + 12, pal::TEXT);
        s.line(cb.x + 12, cb.y + 5, cb.x + 5, cb.y + 12, pal::TEXT);
        let vis = ((r.h - PANEL_HEAD - 4) / LINE_H).max(1) as usize;
        let skip = self.out.len().saturating_sub(vis + self.out_up);
        let maxc = ((r.w - 24) / CELL_W).max(1) as usize;
        for (i, (line, bad)) in self.out.iter().skip(skip).take(vis).enumerate() {
            let y = r.y + PANEL_HEAD + 4 + i as i32 * LINE_H;
            let col = if *bad { pal::ERROR } else if line.starts_with("[exit status 0]") { pal::OK } else { pal::TEXT };
            let t: String = line.chars().take(maxc).collect();
            s.text(r.x + 12, y, &t, col);
        }
    }

    fn paint_overlay(&self, s: &mut dyn Surface, l: &Lay) {
        let ov = self.overlay(l);
        match &self.mode {
            Mode::Edit => {}
            Mode::Ask { label, buf, .. } => ui::input_box(s, ov, label, buf),
            Mode::Confirm => {
                s.rect(ov.x, ov.y, ov.w, ov.h, pal::BG_ALT);
                s.frame_box(ov.x, ov.y, ov.w, ov.h, pal::ACCENT);
                s.ui_text(ov.x + 10, ov.y + 11, "Save changes?", pal::TEXT);
                for (t, label) in [(Target::CfSave, "Save"), (Target::CfDiscard, "Don't Save"), (Target::CfCancel, "Cancel")] {
                    let r = self.target_rect(t);
                    let st = BtnState { hover: self.hover == Hit::Button(t), down: self.pressed == Some(t), primary: t == Target::CfSave };
                    let tx = r.x + (r.w - ui_text_w(label)) / 2;
                    ui::flat_button(s, r, "", false, st);
                    s.ui_text(tx, r.y + 7, label, if t == Target::CfSave { pal::WHITE } else { pal::TEXT });
                }
            }
        }
    }
}

impl<F: Fs, R: Runner> Client for CodeApp<F, R> {
    fn event(&mut self, gui: &mut dyn Gui, e: &WinEvent) {
        if self.menu.is_some() && self.menu_event(gui, e) { self.dirty = true; return; }
        let (bar, bounds) = (self.lay().menu, (self.w, self.h));
        if let Some(out) = self.bar.event(&e.ev, bar, bounds, &bar_items) {
            if self.bar.is_open() { self.menu = None; }
            if let ui::MenuOutcome::Chosen(id) = out { self.menu_action(gui, id); }
            self.dirty = true;
            return;
        }
        match e.ev {
            Event::Close => self.request_quit(),
            Event::Key { scan, ch } => { let k = Key::from_raw(RawKey { scan, unicode: ch }); self.key(gui, k); }
            Event::Mouse { x, y, .. } => {
                let h = self.hit(x, y);
                if h != self.hover { self.hover = h; self.dirty = true; }
                if self.grab.is_some() { self.drag_thumb(y); self.dirty = true; }
                if self.drag { self.cur = self.pos_at(x, y); self.ensure_visible(); self.dirty = true; }
                return;
            }
            Event::Wheel { y, delta, .. } => {
                let l = self.lay();
                if l.panel.h > 0 && y >= l.panel.y {
                    let vis = ((l.panel.h - PANEL_HEAD - 4) / LINE_H).max(1) as usize;
                    let max = self.out.len().saturating_sub(vis);
                    self.out_up = (self.out_up as i32 - delta * 3).clamp(0, max as i32) as usize;
                } else {
                    self.top = (self.top as i32 + delta * 3).clamp(0, self.line_count() as i32 - 1) as usize;
                }
            }
            Event::Button { x, y, buttons, changed } if changed & 2 != 0 && buttons & 2 != 0 => {
                if matches!(self.hit(x, y), Hit::Text) && matches!(self.mode, Mode::Edit) { self.open_menu(x, y); }
            }
            Event::Button { x, y, buttons, changed } if changed & 1 != 0 => {
                if buttons & 1 != 0 { self.mouse_press(x, y, e.ms); }
                else {
                    self.grab = None;
                    if self.drag { self.drag = false; if self.sel_range().is_none() { self.anchor = None; } }
                    if let Some(t) = self.pressed.take() { if self.hit(x, y) == Hit::Button(t) { self.activate(gui, t); } }
                }
            }
            Event::Resize { w, h } => { self.w = w; self.h = h; self.ensure_visible(); }
            Event::Focus(_) => {}
            _ => return,
        }
        self.dirty = true;
    }

    fn draw(&mut self, gui: &mut dyn Gui) {
        if let Some(s) = gui.surface(self.win) {
            self.w = s.width(); self.h = s.height();
        }
        let title = format!("{}{} - Code", if self.fname.is_empty() { "untitled" } else { self.fname.as_str() }, if self.doc.modified() { " *" } else { "" });
        if title != self.title { gui.set_title(self.win, &title); self.title = title; }
        if let Some(s) = gui.surface(self.win) { self.paint(s); }
        gui.present_all(self.win);
        self.dirty = false;
    }
    fn dirty(&self) -> bool { self.dirty }
    fn done(&self) -> bool { self.quit }
    fn timeout(&self) -> i32 { -1 }
    fn win(&self) -> i32 { self.win }
}
