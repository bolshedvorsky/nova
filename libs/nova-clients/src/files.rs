//! Files: the Nova file manager, a windowed client in the style of the Windows 2000 Explorer (details view). A toolbar with
//! an Up button and the address, a header row (Name / Size / Type; click to sort), the list of the folder with small icons,
//! a scroll bar and a status bar. Folders open on double click or Enter, files go to the program that handles them
//! (`.efi` programs run, `.rs` files open in the Code editor, everything else in the text editor). Navigation only for now: no copy, move,
//! delete or rename (the text-mode `nc` still does those).
use crate::app::Client;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::{path, Fs};
use nova_gui::surface::ui_text_w;
use nova_gui::api::launch_program;
use nova_gui::ui::{self, pal, BtnState, Rect};
use nova_gui::{ic, wf, Event, Gui, Surface, WinEvent};

pub const ROW_H: i32 = 16;
const TOOL_H: i32 = 28;
const HEAD_H: i32 = 18;
const STATUS_H: i32 = 20;
const SB_W: i32 = 16;
const SIZE_W: i32 = 84;
const KIND_W: i32 = 104;
const DOUBLE_MS: u32 = 400;
const MAX_ENTRIES: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort { Name, Size, Kind }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry { pub name: String, pub is_dir: bool, pub size: u64 }

impl Entry {
    fn ext(&self) -> String {
        if self.is_dir { return String::new(); }
        match self.name.rfind('.') { Some(i) if i > 0 => self.name[i + 1..].to_ascii_lowercase(), _ => String::new() }
    }
    /// The "Type" column.
    pub fn kind(&self) -> String {
        if self.is_dir { return String::from("Folder"); }
        let e = self.ext();
        if e.is_empty() { String::from("File") } else { format!("{} File", e.to_ascii_uppercase()) }
    }
}

/// "12 KB" style size.
pub fn format_size(n: u64) -> String {
    if n < 1024 { format!("{} B", n) } else if n < 1024 * 1024 { format!("{} KB", (n + 1023) / 1024) } else { format!("{} MB", (n + 1024 * 1024 - 1) / (1024 * 1024)) }
}

pub struct Files<F: Fs> {
    fs: F,
    win: i32,
    dir: String,
    entries: Vec<Entry>,
    sel: i32,
    top: i32,
    sort: Sort,
    w: i32,
    h: i32,
    status: String,
    dirty: bool,
    quit: bool,
    last_click: (i32, u32),
    up_down: bool,
    /// the right-click menu while it is open
    menu: Option<ui::PopupMenu>,
}

const M_OPEN: u8 = 1;
const M_COPY_PATH: u8 = 2;
const M_COPY_NAME: u8 = 3;
const M_REFRESH: u8 = 4;

impl<F: Fs> Files<F> {
    /// The window (560x340 client, resizable) showing the program's current directory.
    pub fn open(gui: &mut dyn Gui, fs: F) -> Result<Files<F>, i32> {
        let win = gui.create_window("Files", 560, 340, wf::RESIZABLE)?;
        gui.set_icon(win, ic::FILES);
        let dir = fs.cwd();
        let mut f = Files::new(win, fs, if dir.is_empty() { String::from("/") } else { dir });
        if let Some(s) = gui.surface(win) { f.w = s.width(); f.h = s.height(); }
        gui.set_title(win, &f.title());
        Ok(f)
    }
    /// A file manager without a window (tests), listing `dir`.
    pub fn new(win: i32, fs: F, dir: String) -> Files<F> {
        let mut f = Files { fs, win, dir, entries: Vec::new(), sel: -1, top: 0, sort: Sort::Name, w: 560, h: 340, status: String::new(),
                            dirty: true, quit: false, last_click: (-1, 0), up_down: false, menu: None };
        f.load(None);
        f
    }

    pub fn dir(&self) -> &str { &self.dir }
    /// The right-click menu's rectangle while it is open.
    pub fn menu_rect(&self) -> Option<ui::Rect> { self.menu.as_ref().map(|m| m.rect()) }
    pub fn entries(&self) -> &[Entry] { &self.entries }
    pub fn selected(&self) -> Option<&Entry> { if self.sel >= 0 { self.entries.get(self.sel as usize) } else { None } }
    pub fn sort(&self) -> Sort { self.sort }
    pub fn status(&self) -> &str { &self.status }
    pub fn title(&self) -> String { format!("Files - {}", self.dir) }

    // ---- the folder
    fn sorted(&mut self) {
        let sort = self.sort;
        self.entries.sort_by(|a, b| {
            b.is_dir.cmp(&a.is_dir).then_with(|| match sort {
                Sort::Name => path::cmp_ci(&a.name, &b.name),
                Sort::Size => a.size.cmp(&b.size).then_with(|| path::cmp_ci(&a.name, &b.name)),
                Sort::Kind => a.ext().cmp(&b.ext()).then_with(|| path::cmp_ci(&a.name, &b.name)),
            })
        });
    }
    /// Read `self.dir` again; `select` names the entry to highlight afterwards (the folder we just left, for Up).
    fn load(&mut self, select: Option<&str>) {
        self.entries.clear();
        match self.fs.list(&self.dir, MAX_ENTRIES) {
            Ok(list) => {
                self.entries = list.into_iter().map(|e| Entry { name: e.name, is_dir: e.is_dir, size: e.size }).collect();
                self.status = String::new();
            }
            Err(_) => self.status = String::from("This folder cannot be read"),
        }
        self.sorted();
        self.sel = match select.and_then(|n| self.entries.iter().position(|e| path::eq_ci(&e.name, n))) { Some(i) => i as i32, None => if self.entries.is_empty() { -1 } else { 0 } };
        self.top = 0;
        self.ensure_visible();
        self.dirty = true;
    }
    pub fn refresh(&mut self) { let keep = self.selected().map(|e| e.name.clone()); self.load(keep.as_deref()); }
    /// Go to the parent folder, selecting the one we came from.
    pub fn up(&mut self) {
        if self.dir == "/" || self.dir.is_empty() { return; }
        let from = String::from(path::base_of(&self.dir));
        self.dir = path::parent_of(&self.dir);
        if self.dir.is_empty() { self.dir = String::from("/"); }
        self.load(Some(&from));
    }
    pub fn enter(&mut self, name: &str) {
        self.dir = path::join(&self.dir, name);
        self.load(None);
    }
    pub fn set_sort(&mut self, s: Sort) {
        let keep = self.selected().map(|e| e.name.clone());
        self.sort = s;
        self.sorted();
        self.sel = keep.and_then(|n| self.entries.iter().position(|e| e.name == n)).map_or(if self.entries.is_empty() { -1 } else { 0 }, |i| i as i32);
        self.ensure_visible();
        self.dirty = true;
    }

    // ---- geometry
    fn list_y(&self) -> i32 { TOOL_H + HEAD_H }
    fn list_h(&self) -> i32 { (self.h - self.list_y() - STATUS_H).max(ROW_H) }
    fn list_w(&self) -> i32 { (self.w - SB_W).max(60) }
    fn rows(&self) -> i32 { (self.list_h() / ROW_H).max(1) }
    fn max_top(&self) -> i32 { (self.entries.len() as i32 - self.rows()).max(0) }
    fn ensure_visible(&mut self) {
        if self.sel < 0 { return; }
        let rows = self.rows();
        if self.sel < self.top { self.top = self.sel; }
        if self.sel >= self.top + rows { self.top = self.sel - rows + 1; }
        self.top = self.top.clamp(0, self.max_top());
    }
    fn col_x(&self) -> (i32, i32) { let lw = self.list_w(); (lw - SIZE_W - KIND_W, lw - KIND_W) }   // start of the Size and Type columns

    // ---- opening things
    fn full(&self, name: &str) -> String { path::join(&self.dir, name) }
    fn activate(&mut self, gui: &mut dyn Gui) {
        let Some(e) = self.selected().cloned() else { return };
        if e.is_dir {
            self.enter(&e.name);
            gui.set_title(self.win, &self.title());
            return;
        }
        let p = self.full(&e.name);
        let ext = e.ext();
        if ext == "efi" {
            if launch_program(gui, &p, &e.name) < 0 { gui.run_console(&format!("!{}", p)); }
        } else if ext == "wad" || ext == "vdi" {
            self.status = format!("{}: no program is associated with this file", e.name);
            self.dirty = true;
            return;
        } else if ext == "rs" {
            // Rust sources open in the code editor (a window of its own: edit, build and run)
            if launch_program(gui, "/apps/code", &format!("code {}", p)) < 0 { gui.run_console(&format!("code {}", p)); }
        } else {
            if launch_program(gui, "/apps/edit", &format!("edit {}", p)) < 0 { gui.run_console(&format!("edit {}", p)); }
        }
        self.refresh();
    }

    // ---- painting
    fn icon(s: &mut dyn Surface, x: i32, y: i32, e: &Entry) {
        if e.is_dir {
            s.rect(x, y + 3, 14, 10, 0xF2C14E); s.frame_box(x, y + 3, 14, 10, 0xA67C00);
            s.rect(x, y + 1, 6, 3, 0xF2C14E); s.frame_box(x, y + 1, 6, 3, 0xA67C00);
            s.hline(x + 1, y + 5, 12, 0xFFF1C2);
        } else {
            let exe = e.ext() == "efi";
            s.rect(x + 2, y + 1, 10, 13, if exe { 0x6B7280 } else { 0xFAFAFA }); s.frame_box(x + 2, y + 1, 10, 13, 0x707070);
            if exe { s.rect(x + 4, y + 3, 6, 3, pal::ACCENT); }
            else { for i in 0..3 { s.hline(x + 4, y + 4 + i * 3, 6, 0x9A9A9A); } }
        }
    }
    pub fn paint(&self, s: &mut dyn Surface) {
        let (w, h) = (s.width(), s.height());
        s.rect(0, 0, w, h, pal::BG);
        // toolbar: Up and the address
        s.rect(0, 0, w, TOOL_H, pal::BG_BAR);
        s.rect(0, TOOL_H - 1, w, 1, pal::BORDER);
        let top = self.dir == "/";
        ui::flat_button(s, Rect::new(4, 3, 44, 22), "", false, BtnState { hover: false, down: self.up_down, primary: false });
        let o = self.up_down as i32;
        s.ui_text(4 + (44 - ui_text_w("Up")) / 2 + o, 9 + o, "Up", if top { pal::MUTED } else { pal::TEXT });
        s.ui_text(56, 9, "Address", pal::MUTED);
        let ax = 56 + ui_text_w("Address") + 8;
        let aw = (w - ax - 6).max(20);
        s.rrect(ax, 3, aw, 22, 3, pal::BG, 15);
        s.frame_box(ax, 3, aw, 22, pal::BORDER);
        s.ui_text_clip(ax + 6, 9, w - ax - 18, &self.dir, pal::TEXT);
        // header
        let (sx, kx) = self.col_x();
        let lw = self.list_w();
        s.rect(0, TOOL_H, w, HEAD_H, pal::BG_ALT);
        for (x, cw, label, key) in [(0, sx, "Name", Sort::Name), (sx, kx - sx, "Size", Sort::Size), (kx, lw - kx, "Type", Sort::Kind)] {
            s.ui_text(x + 8, TOOL_H + 5, label, if self.sort == key { pal::TEXT } else { pal::MUTED });
            if x > 0 { s.vline(x, TOOL_H + 3, HEAD_H - 6, pal::BORDER); }
            if self.sort == key { for k in 0..3 { s.hline(x + cw - 14 + k, TOOL_H + 7 + k, 7 - 2 * k, pal::ACCENT); } }
        }
        s.rect(0, TOOL_H + HEAD_H - 1, w, 1, pal::BORDER);
        // the list
        let (ly, lh) = (self.list_y(), self.list_h());
        let rows = self.rows();
        for r in 0..rows {
            let i = self.top + r;
            let Some(e) = self.entries.get(i as usize) else { break };
            let y = ly + 2 + r * ROW_H;
            if y + ROW_H > ly + lh { break; }
            let on = i == self.sel;
            if on { s.rect(2, y, lw - 4, ROW_H, pal::SELECT); }
            let fg = if on { pal::WHITE } else { pal::TEXT };
            Self::icon(s, 4, y, e);
            s.ui_text_clip(24, y + 4, sx - 28, &e.name, fg);
            if !e.is_dir { let t = format_size(e.size); s.ui_text(kx - 8 - ui_text_w(&t), y + 4, &t, if on { pal::WHITE } else { pal::MUTED }); }
            s.ui_text_clip(kx + 6, y + 4, lw - kx - 10, &e.kind(), if on { pal::WHITE } else { pal::MUTED });
        }
        // scroll bar: flat, with the two arrow ends the mouse code still uses
        let sbx = lw;
        s.rect(sbx, ly, SB_W, lh, pal::BG_ALT);
        for k in 0..3 { s.hline(sbx + 5 + k, ly + 8 - k, 6 - 2 * k, pal::MUTED); s.hline(sbx + 5 + k, ly + lh - 9 + k, 6 - 2 * k, pal::MUTED); }
        let (ty, th) = (ly + SB_W, lh - 2 * SB_W);
        if self.max_top() > 0 && th > 8 {
            let n = self.entries.len() as i32;
            let thumb = (th * rows / n).clamp(10, th);
            let pos = ty + (th - thumb) * self.top / self.max_top();
            s.rrect(sbx + 2, pos, SB_W - 4, thumb, 2, pal::SB_THUMB, 15);
        }
        // status bar
        let left = if !self.status.is_empty() { self.status.clone() } else {
            match self.selected() {
                Some(e) if !e.is_dir => format!("{} object(s)    {}  {}", self.entries.len(), e.name, format_size(e.size)),
                _ => format!("{} object(s)", self.entries.len()),
            }
        };
        ui::status_bar(s, Rect::new(0, h - STATUS_H, w, STATUS_H), &left, "", false);
        if let Some(m) = &self.menu { m.paint(s); }
    }

    // ---- input
    fn move_sel(&mut self, to: i32) {
        if self.entries.is_empty() { return; }
        self.sel = to.clamp(0, self.entries.len() as i32 - 1);
        self.ensure_visible(); self.dirty = true;
    }
    fn key(&mut self, gui: &mut dyn Gui, scan: u16, ch: u16) {
        match scan {
            1 => self.move_sel(self.sel - 1),
            2 => self.move_sel(self.sel + 1),
            5 => self.move_sel(0),
            6 => self.move_sel(i32::MAX / 2),
            9 => self.move_sel(self.sel - self.rows()),
            10 => self.move_sel(self.sel + self.rows()),
            15 => self.refresh(),                          // F5
            _ => match ch {
                13 | 10 => self.activate(gui),
                8 => { self.up(); gui.set_title(self.win, &self.title()); }
                c if c > 32 && c < 127 => {                // type a letter: jump to the next entry that starts with it
                    let c = (c as u8 as char).to_ascii_lowercase();
                    let n = self.entries.len() as i32;
                    for k in 1..=n {
                        let i = (self.sel + k).rem_euclid(n.max(1));
                        if self.entries.get(i as usize).is_some_and(|e| e.name.to_ascii_lowercase().starts_with(c)) { self.move_sel(i); break; }
                    }
                }
                _ => {}
            },
        }
    }
    fn press(&mut self, gui: &mut dyn Gui, x: i32, y: i32, ms: u32) {
        let (lw, ly, lh) = (self.list_w(), self.list_y(), self.list_h());
        if y < TOOL_H {
            if x >= 4 && x < 48 && y >= 3 && y < 25 { self.up_down = true; self.dirty = true; }
        } else if y < TOOL_H + HEAD_H {
            let (sx, kx) = self.col_x();
            if x < lw { self.set_sort(if x < sx { Sort::Name } else if x < kx { Sort::Size } else { Sort::Kind }); }
        } else if x >= lw && y >= ly && y < ly + lh {
            let (ty, th) = (ly + SB_W, lh - 2 * SB_W);
            if y < ly + SB_W { self.top = (self.top - 1).max(0); }
            else if y >= ly + lh - SB_W { self.top = (self.top + 1).min(self.max_top()); }
            else {
                let n = self.entries.len().max(1) as i32;
                let thumb = (th * self.rows() / n).clamp(10, th.max(10));
                let pos = ty + (th - thumb).max(0) * self.top / self.max_top().max(1);
                if y < pos { self.top = (self.top - self.rows()).max(0); } else if y >= pos + thumb { self.top = (self.top + self.rows()).min(self.max_top()); }
            }
            self.dirty = true;
        } else if x < lw && y >= ly && y < ly + lh {
            let row = self.top + (y - ly - 2) / ROW_H;
            if row >= 0 && (row as usize) < self.entries.len() {
                let double = self.last_click.0 == row && ms.wrapping_sub(self.last_click.1) < DOUBLE_MS;
                self.sel = row; self.dirty = true;
                self.last_click = if double { (-1, 0) } else { (row, ms) };
                if double { self.activate(gui); }
            }
        }
    }
    /// Right click: a row in the list is selected first; the menu offers what applies to it.
    fn open_menu(&mut self, x: i32, y: i32) {
        let (lw, ly, lh) = (self.list_w(), self.list_y(), self.list_h());
        if x < lw && y >= ly && y < ly + lh {
            let row = self.top + (y - ly - 2) / ROW_H;
            self.sel = if row >= 0 && (row as usize) < self.entries.len() { row } else { -1 };
        }
        let on = self.selected().is_some();
        let items = [
            ui::MenuItem::new(M_OPEN, "Open", "Enter", on),
            ui::MenuItem::SEP,
            ui::MenuItem::new(M_COPY_PATH, "Copy Path", "", on),
            ui::MenuItem::new(M_COPY_NAME, "Copy Name", "", on),
            ui::MenuItem::SEP,
            ui::MenuItem::new(M_REFRESH, "Refresh", "F5", true),
        ];
        self.menu = Some(ui::PopupMenu::open(&items, x, y, self.w, self.h));
        self.dirty = true;
    }
    fn menu_action(&mut self, gui: &mut dyn Gui, id: u8) {
        self.menu = None;
        match id {
            M_OPEN => self.activate(gui),
            M_COPY_PATH | M_COPY_NAME => if let Some(e) = self.selected().cloned() {
                let t = if id == M_COPY_PATH { self.full(&e.name) } else { e.name.clone() };
                gui.clip_set(&t);
                self.status = format!("Copied {}", t);
            },
            M_REFRESH => { self.refresh(); self.status.clear(); }
            _ => {}
        }
        self.dirty = true;
    }
    fn release(&mut self, gui: &mut dyn Gui, x: i32, y: i32) {
        if self.up_down {
            self.up_down = false; self.dirty = true;
            if x >= 4 && x < 48 && y >= 3 && y < 25 { self.up(); gui.set_title(self.win, &self.title()); }
        }
    }
}

impl<F: Fs> Client for Files<F> {
    fn event(&mut self, gui: &mut dyn Gui, e: &WinEvent) {
        if let Some(out) = self.menu.as_mut().and_then(|m| m.event(&e.ev)) {
            match out { ui::MenuOutcome::Open => {} ui::MenuOutcome::Closed => self.menu = None, ui::MenuOutcome::Chosen(id) => self.menu_action(gui, id) }
            self.dirty = true;
            return;
        }
        match e.ev {
            Event::Button { x, y, buttons, changed } if changed & 2 != 0 && buttons & 2 != 0 => self.open_menu(x, y),
            Event::Close => self.quit = true,
            Event::Key { scan, ch } => self.key(gui, scan, ch),
            Event::Button { x, y, buttons, changed } if changed & 1 != 0 => { if buttons & 1 != 0 { self.press(gui, x, y, e.ms); } else { self.release(gui, x, y); } }
            Event::Wheel { delta, .. } => { self.top = (self.top + delta * 3).clamp(0, self.max_top()); self.dirty = true; }
            Event::Resize { w, h } => { self.w = w; self.h = h; self.ensure_visible(); self.dirty = true; }
            Event::Focus(_) => self.dirty = true,
            _ => {}
        }
    }
    fn draw(&mut self, gui: &mut dyn Gui) {
        if let Some(s) = gui.surface(self.win) { self.w = s.width(); self.h = s.height(); self.paint(s); }
        gui.present_all(self.win);
        self.dirty = false;
    }
    fn dirty(&self) -> bool { self.dirty }
    fn done(&self) -> bool { self.quit }
    fn timeout(&self) -> i32 { -1 }
    fn win(&self) -> i32 { self.win }
}
