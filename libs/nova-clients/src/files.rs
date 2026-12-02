//! Files: the Nova file manager, a windowed client in the style of the Windows 2000 Explorer (details view). A folder tree on the
//! left (it starts at `/`, `+`/`-` expand a folder, a click selects it), and on the right a toolbar with
//! an Up button and the address, a header row (Name / Size / Type; click to sort), the list of the folder with small icons,
//! a scroll bar and a status bar. Folders open on double click or Enter, files go to the program that handles them
//! (`.efi` programs run, `.rs` files open in the Code editor, everything else in the text editor). Navigation only for now: no copy, move,
//! delete or rename (the text-mode `nc` still does those).
use crate::app::Client;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::{path, Fs, FsError};
use nova_gui::surface::ui_text_w;
use nova_gui::api::launch_program;
use nova_gui::ui::{self, pal, BtnState, Rect};
use nova_gui::{ic, wf, ClickTracker, Confirm, ConfirmOutcome, Event, Gui, Key, MenuSystem, Prompt, PromptOutcome, ScrollBar, Surface, WinEvent};

pub const ROW_H: i32 = 18;
const MB: i32 = ui::MENUBAR_H;
const TOOL_H: i32 = 28;
const COPY_MAX: usize = 8 * 1024 * 1024;
const HEAD_H: i32 = 18;
const STATUS_H: i32 = 20;
const SB_W: i32 = 16;
const SIZE_W: i32 = 84;
const KIND_W: i32 = 104;
const MAX_ENTRIES: usize = 4096;
/// Width of the folder tree pane; the list starts right of its separator line.
pub const TREE_W: i32 = 180;
const LX: i32 = TREE_W + 1;
const INDENT: i32 = 12;

/// One visible row of the folder tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TNode { pub path: String, pub name: String, pub depth: i32, pub open: bool }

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
    clicks: ClickTracker,
    sb: ScrollBar,
    up_down: bool,
    /// the File / Edit / View / Window bar and the right-click popup
    menus: MenuSystem,
    /// a name being typed (New File, New Folder, Rename)
    prompt: Option<(Prompt, NameKind)>,
    /// the Delete question and the name it is about
    confirm: Option<(Confirm, String)>,
    /// copied or cut file: (full path, is a folder, cut = move on paste)
    file_clip: Option<(String, bool, bool)>,
    /// folders opened in the tree (full paths); the tree shows them expanded, the ancestors of `dir` are always among them
    expanded: Vec<String>,
    tree: Vec<TNode>,
    tree_top: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NameKind { NewFile, NewFolder, Rename }

const M_OPEN: u8 = 1;
const M_COPY_PATH: u8 = 2;
const M_COPY_NAME: u8 = 3;
const M_REFRESH: u8 = 4;
const M_NEW_FILE: u8 = 10;
const M_NEW_FOLDER: u8 = 11;
const M_RENAME: u8 = 12;
const M_DELETE: u8 = 13;
const M_CLOSE: u8 = 14;
const M_CUT: u8 = 20;
const M_COPY: u8 = 21;
const M_PASTE: u8 = 22;
const M_SORT_NAME: u8 = 30;
const M_SORT_SIZE: u8 = 31;
const M_SORT_KIND: u8 = 32;
const M_UP: u8 = 33;

impl<F: Fs> Files<F> {
    /// The window (560x340 client, resizable) showing the program's current directory.
    pub fn open(gui: &mut dyn Gui, fs: F) -> Result<Files<F>, i32> {
        let win = gui.create_window("Files", 740, 400, wf::RESIZABLE)?;
        gui.set_icon(win, ic::FILES);
        let mut f = Files::new(win, fs, String::from("/"));      // always starts at the root of the tree
        if let Some(s) = gui.surface(win) { f.w = s.width(); f.h = s.height(); }
        gui.set_title(win, &f.title());
        Ok(f)
    }
    /// A file manager without a window (tests), listing `dir`.
    pub fn new(win: i32, fs: F, dir: String) -> Files<F> {
        let mut f = Files { fs, win, dir, entries: Vec::new(), sel: -1, top: 0, sort: Sort::Name, w: 740, h: 400, status: String::new(),
                            dirty: true, quit: false, clicks: ClickTracker::new(), sb: ScrollBar::new(), up_down: false,
                            menus: MenuSystem::with_bar(&["File", "Edit", "View", "Window"]), prompt: None, confirm: None, file_clip: None, expanded: Vec::new(), tree: Vec::new(), tree_top: 0 };
        f.load(None);
        f
    }

    pub fn dir(&self) -> &str { &self.dir }
    /// The right-click menu's rectangle while it is open.
    pub fn menu_rect(&self) -> Option<ui::Rect> { self.menus.popup_rect() }
    /// The menu bar's open drop-down.
    pub fn bar_menu_rect(&self) -> Option<ui::Rect> { self.menus.bar_menu_rect() }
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
        self.rebuild_tree();
        self.dirty = true;
    }

    // ---- the folder tree
    pub fn tree(&self) -> &[TNode] { &self.tree }
    fn is_expanded(&self, p: &str) -> bool { self.expanded.iter().any(|e| path::eq_ci(e, p)) }
    /// Open every ancestor of the current folder (and the folder itself), rebuild the visible rows and scroll the current one into view.
    fn rebuild_tree(&mut self) {
        let mut p = String::from("/");
        if !self.is_expanded("/") { self.expanded.push(p.clone()); }
        for part in self.dir.split('/').filter(|c| !c.is_empty()) {
            p = path::join(&p, part);
            if !self.is_expanded(&p) { self.expanded.push(p.clone()); }
        }
        let mut rows = Vec::new();
        let mut budget = 2000usize;
        self.walk("/", "/", 0, &mut rows, &mut budget);
        self.tree = rows;
        if let Some(i) = self.tree.iter().position(|n| path::eq_ci(&n.path, &self.dir)) {
            let vis = self.tree_rows();
            if (i as i32) < self.tree_top { self.tree_top = i as i32; }
            if i as i32 >= self.tree_top + vis { self.tree_top = i as i32 - vis + 1; }
        }
        self.tree_top = self.tree_top.clamp(0, (self.tree.len() as i32 - self.tree_rows()).max(0));
    }
    fn walk(&mut self, p: &str, name: &str, depth: i32, out: &mut Vec<TNode>, budget: &mut usize) {
        if *budget == 0 { return; }
        *budget -= 1;
        let open = self.is_expanded(p);
        out.push(TNode { path: String::from(p), name: String::from(name), depth, open });
        if !open { return; }
        let mut dirs: Vec<String> = match self.fs.list(p, MAX_ENTRIES) { Ok(l) => l.into_iter().filter(|e| e.is_dir).map(|e| e.name).collect(), Err(_) => Vec::new() };
        dirs.sort_by(|a, b| path::cmp_ci(a, b));
        for d in dirs { let c = path::join(p, &d); self.walk(&c, &d, depth + 1, out, budget); }
    }
    /// Collapse or expand a tree folder (the current folder and its ancestors cannot be collapsed: they are open by definition).
    pub fn toggle(&mut self, p: &str) {
        if self.is_expanded(p) {
            if path::is_inside(&self.dir, p) { return; }
            self.expanded.retain(|e| !path::eq_ci(e, p));
        } else { self.expanded.push(String::from(p)); }
        self.rebuild_tree();
        self.dirty = true;
    }
    /// Show folder `p` (a click in the tree).
    pub fn goto(&mut self, p: &str) {
        if path::eq_ci(&self.dir, p) { return; }
        self.dir = String::from(p);
        self.load(None);
    }
    fn tree_rows(&self) -> i32 { ((self.h - MB - TOOL_H - STATUS_H - 4) / ROW_H).max(1) }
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
    fn list_y(&self) -> i32 { MB + TOOL_H + HEAD_H }
    fn list_h(&self) -> i32 { (self.h - self.list_y() - STATUS_H).max(ROW_H) }
    fn list_w(&self) -> i32 { (self.w - SB_W).max(LX + 60) }
    fn rows(&self) -> i32 { (self.list_h() / ROW_H).max(1) }
    fn max_top(&self) -> i32 { (self.entries.len() as i32 - self.rows()).max(0) }
    fn ensure_visible(&mut self) {
        if self.sel < 0 { return; }
        let rows = self.rows();
        if self.sel < self.top { self.top = self.sel; }
        if self.sel >= self.top + rows { self.top = self.sel - rows + 1; }
        self.top = self.top.clamp(0, self.max_top());
    }
    fn col_x(&self) -> (i32, i32) { let lw = self.list_w(); ((lw - SIZE_W - KIND_W).max(LX + 40), lw - KIND_W) }   // start of the Size and Type columns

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
            if launch_program(gui, "/bin/code", &format!("code {}", p)) < 0 { gui.run_console(&format!("code {}", p)); }
        } else {
            if launch_program(gui, "/bin/edit", &format!("edit {}", p)) < 0 { gui.run_console(&format!("edit {}", p)); }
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
        s.rect(0, MB, w, TOOL_H, pal::BG_BAR);
        s.rect(0, MB + TOOL_H - 1, w, 1, pal::BORDER);
        let top = self.dir == "/";
        ui::flat_button(s, Rect::new(4, MB + 3, 44, 22), "", false, BtnState { hover: false, down: self.up_down, primary: false });
        let o = self.up_down as i32;
        s.ui_text(4 + (44 - ui_text_w("Up")) / 2 + o, MB + 9 + o, "Up", if top { pal::MUTED } else { pal::TEXT });
        s.ui_text(56, MB + 9, "Address", pal::MUTED);
        let ax = 56 + ui_text_w("Address") + 8;
        let aw = (w - ax - 6).max(20);
        s.rrect(ax, MB + 3, aw, 22, 3, pal::BG, 15);
        s.frame_box(ax, MB + 3, aw, 22, pal::BORDER);
        s.ui_text_clip(ax + 6, MB + 9, w - ax - 18, &self.dir, pal::TEXT);
        // header
        let (sx, kx) = self.col_x();
        let lw = self.list_w();
        s.rect(LX, MB + TOOL_H, w - LX, HEAD_H, pal::BG_ALT);
        for (x, cw, label, key) in [(LX, sx - LX, "Name", Sort::Name), (sx, kx - sx, "Size", Sort::Size), (kx, lw - kx, "Type", Sort::Kind)] {
            s.ui_text(x + 8, MB + TOOL_H + 5, label, if self.sort == key { pal::TEXT } else { pal::MUTED });
            if x > LX { s.vline(x, MB + TOOL_H + 3, HEAD_H - 6, pal::BORDER); }
            if self.sort == key { for k in 0..3 { s.hline(x + cw - 14 + k, MB + TOOL_H + 7 + k, 7 - 2 * k, pal::ACCENT); } }
        }
        s.rect(LX, MB + TOOL_H + HEAD_H - 1, w - LX, 1, pal::BORDER);
        // the list
        let (ly, lh) = (self.list_y(), self.list_h());
        let rows = self.rows();
        for r in 0..rows {
            let i = self.top + r;
            let Some(e) = self.entries.get(i as usize) else { break };
            let y = ly + 2 + r * ROW_H;
            if y + ROW_H > ly + lh { break; }
            let on = i == self.sel;
            if on { s.rect(LX + 2, y, lw - LX - 4, ROW_H, pal::SELECT); }
            let fg = if on { pal::WHITE } else { pal::TEXT };
            Self::icon(s, LX + 4, y, e);
            s.ui_text_clip(LX + 24, y + 4, sx - LX - 28, &e.name, fg);
            if !e.is_dir { let t = format_size(e.size); s.ui_text(kx - 8 - ui_text_w(&t), y + 4, &t, if on { pal::WHITE } else { pal::MUTED }); }
            s.ui_text_clip(kx + 6, y + 4, lw - kx - 10, &e.kind(), if on { pal::WHITE } else { pal::MUTED });
        }
        self.sb.paint(s, Rect::new(lw, ly, SB_W, lh), self.entries.len(), rows as usize, self.top.max(0) as usize, false);
        self.paint_tree(s);
        // status bar
        let left = if !self.status.is_empty() { self.status.clone() } else {
            match self.selected() {
                Some(e) if !e.is_dir => format!("{} object(s)    {}  {}", self.entries.len(), e.name, format_size(e.size)),
                _ => format!("{} object(s)", self.entries.len()),
            }
        };
        ui::status_bar(s, Rect::new(0, h - STATUS_H, w, STATUS_H), &left, "", false);
        if let Some((p, _)) = &self.prompt { p.paint(s, self.ask_rect()); }
        if let Some((c, _)) = &self.confirm { c.paint(s, self.ask_rect()); }
        self.menus.paint(s, Rect::new(0, 0, w, MB));
    }

    /// The folder tree: indented folders with a `+`/`-` box, the shown folder highlighted.
    fn paint_tree(&self, s: &mut dyn Surface) {
        let (ty, th) = (MB + TOOL_H, self.h - MB - TOOL_H - STATUS_H);
        s.rect(0, ty, TREE_W, th, pal::BG);
        s.vline(TREE_W, ty, th, pal::BORDER);
        for r in 0..self.tree_rows() {
            let Some(n) = self.tree.get((self.tree_top + r) as usize) else { break };
            let y = ty + 3 + r * ROW_H;
            if y + ROW_H > ty + th { break; }
            let on = path::eq_ci(&n.path, &self.dir);
            let x0 = 4 + n.depth * INDENT;
            let (bx, by) = (x0, y + 3);
            s.frame_box(bx, by, 9, 9, pal::BORDER);
            s.hline(bx + 2, by + 4, 5, pal::TEXT);
            if !n.open { s.vline(bx + 4, by + 2, 5, pal::TEXT); }
            let ix = x0 + 13;
            let tw = TREE_W - ix - 22;
            let label_w = ui_text_w(&n.name).min(tw.max(0));
            if on { s.rect(ix + 18, y, label_w + 8, ROW_H, pal::SELECT); }
            Self::icon(s, ix, y, &Entry { name: n.name.clone(), is_dir: true, size: 0 });
            s.ui_text_clip(ix + 22, y + 4, tw, &n.name, if on { pal::WHITE } else { pal::TEXT });
        }
    }

    // ---- input
    fn move_sel(&mut self, to: i32) {
        if self.entries.is_empty() { return; }
        self.sel = to.clamp(0, self.entries.len() as i32 - 1);
        self.ensure_visible(); self.dirty = true;
    }
    fn key(&mut self, gui: &mut dyn Gui, k: Key) {
        match k {
            Key::Delete => self.start_delete(),
            Key::F(2) => self.start_name(NameKind::Rename),
            Key::F(5) => self.refresh(),
            Key::Up => self.move_sel(self.sel - 1),
            Key::Down => self.move_sel(self.sel + 1),
            Key::Home => self.move_sel(0),
            Key::End => self.move_sel(i32::MAX / 2),
            Key::PgUp => self.move_sel(self.sel - self.rows()),
            Key::PgDn => self.move_sel(self.sel + self.rows()),
            Key::Enter => self.activate(gui),
            Key::Ctrl('n') => self.start_name(NameKind::NewFile),
            Key::Ctrl('c') => self.copy_selected(false),
            Key::Ctrl('x') => self.copy_selected(true),
            Key::Ctrl('v') => self.paste_files(),
            Key::Backspace => { self.up(); gui.set_title(self.win, &self.title()); }
            Key::Char(c) if c > ' ' => {                   // type a letter: jump to the next entry that starts with it
                let c = c.to_ascii_lowercase();
                let n = self.entries.len() as i32;
                for k in 1..=n {
                    let i = (self.sel + k).rem_euclid(n.max(1));
                    if self.entries.get(i as usize).is_some_and(|e| e.name.to_ascii_lowercase().starts_with(c)) { self.move_sel(i); break; }
                }
            }
            _ => {}
        }
    }
    fn press(&mut self, gui: &mut dyn Gui, x: i32, y: i32, ms: u32) {
        let (lw, ly, lh) = (self.list_w(), self.list_y(), self.list_h());
        if y < MB { return; }
        if x < TREE_W && y >= MB + TOOL_H && y < self.h - STATUS_H { self.press_tree(gui, x, y); return; }
        if y < MB + TOOL_H {
            if x >= 4 && x < 48 && y >= MB + 3 && y < MB + 25 { self.up_down = true; self.dirty = true; }
        } else if y < MB + TOOL_H + HEAD_H {
            let (sx, kx) = self.col_x();
            if x >= LX && x < lw { self.set_sort(if x < sx { Sort::Name } else if x < kx { Sort::Size } else { Sort::Kind }); }
        } else if x >= lw && y >= ly && y < ly + lh {
            let (total, vis) = (self.entries.len(), self.rows() as usize);
            if let Some(t) = self.sb.press(Rect::new(lw, ly, SB_W, lh), total, vis, self.top.max(0) as usize, x, y) { self.top = t as i32; }
            self.dirty = true;
        } else if x >= LX && x < lw && y >= ly && y < ly + lh {
            let row = self.top + (y - ly - 2) / ROW_H;
            if row >= 0 && (row as usize) < self.entries.len() {
                let double = self.clicks.click(row as i64, ms);
                self.sel = row; self.dirty = true;
                if double { self.activate(gui); }
            }
        }
    }
    /// A click in the tree: the box expands or collapses a folder, the name shows it.
    fn press_tree(&mut self, gui: &mut dyn Gui, x: i32, y: i32) {
        let r = self.tree_top + (y - (MB + TOOL_H) - 3) / ROW_H;
        let Some(n) = (if r >= 0 { self.tree.get(r as usize).cloned() } else { None }) else { return };
        let bx = 4 + n.depth * INDENT;
        if x >= bx - 2 && x < bx + 12 { self.toggle(&n.path); } else { self.goto(&n.path); gui.set_title(self.win, &self.title()); }
        self.dirty = true;
    }
    // ---- file management
    fn err_text(e: FsError) -> &'static str {
        match e {
            FsError::Exists => "that name already exists", FsError::NotFound => "not found", FsError::NotEmpty => "the folder is not empty",
            FsError::Denied => "access denied", FsError::NoSpace => "the disk is full", FsError::Invalid | FsError::TooLong => "invalid name",
            FsError::Unsupported => "not supported on this volume", FsError::IsDir => "it is a folder", FsError::NotDir => "not a folder",
            FsError::Io => "disk error",
        }
    }
    fn valid_name(n: &str) -> bool {
        !n.is_empty() && n.len() <= 200 && n != "." && n != ".." && !n.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) && n.trim() == n
    }
    /// The folder changed: tell the kernel, list it again with `select` highlighted, then show `msg`.
    fn changed(&mut self, select: Option<&str>, msg: String) {
        self.fs.rescan();
        self.load(select);
        self.status = msg;
    }
    fn fail(&mut self, what: &str, e: FsError) { self.status = format!("{}: {}", what, Self::err_text(e)); self.dirty = true; }
    pub fn new_file(&mut self, name: &str) {
        if !Self::valid_name(name) { self.status = format!("\"{}\" is not a valid name", name); return; }
        let p = self.full(name);
        if self.fs.stat(&p).is_ok() { return self.fail(name, FsError::Exists); }
        match nova_fs::write_file(&mut self.fs, &p, b"") { Ok(()) => self.changed(Some(name), format!("Created {}", name)), Err(e) => self.fail(name, e) }
    }
    pub fn new_folder(&mut self, name: &str) {
        if !Self::valid_name(name) { self.status = format!("\"{}\" is not a valid name", name); return; }
        let p = self.full(name);
        if self.fs.stat(&p).is_ok() { return self.fail(name, FsError::Exists); }
        match self.fs.create_dir(&p) { Ok(()) => self.changed(Some(name), format!("Created folder {}", name)), Err(e) => self.fail(name, e) }
    }
    pub fn rename_selected(&mut self, new: &str) {
        let Some(e) = self.selected().cloned() else { return };
        if new == e.name { return; }
        if !Self::valid_name(new) { self.status = format!("\"{}\" is not a valid name", new); return; }
        let to = self.full(new);
        if self.fs.stat(&to).is_ok() && !path::eq_ci(new, &e.name) { return self.fail(new, FsError::Exists); }
        match self.fs.rename(&self.full(&e.name), &to) { Ok(()) => self.changed(Some(new), format!("Renamed {} to {}", e.name, new)), Err(err) => self.fail(&e.name, err) }
    }
    pub fn delete_selected(&mut self) {
        let Some(e) = self.selected().cloned() else { return };
        let p = self.full(&e.name);
        let r = if e.is_dir { self.fs.remove_dir(&p) } else { self.fs.remove_file(&p) };
        let at = self.sel;
        match r {
            Ok(()) => {
                self.changed(None, format!("Deleted {}", e.name));
                if !self.entries.is_empty() { self.sel = at.min(self.entries.len() as i32 - 1); self.ensure_visible(); }
            }
            Err(err) => self.fail(&e.name, err),
        }
    }
    /// Remember the selected file for Paste (`cut` = move it there).
    pub fn copy_selected(&mut self, cut: bool) {
        let Some(e) = self.selected().cloned() else { return };
        self.file_clip = Some((self.full(&e.name), e.is_dir, cut));
        self.status = format!("{} {}: Paste puts it in {}", if cut { "Cut" } else { "Copied" }, e.name, self.dir);
        self.dirty = true;
    }
    /// A name that is free in the current folder: "a.txt", then "a copy.txt", "a copy 2.txt"...
    fn free_name(&mut self, name: &str) -> String {
        if self.fs.stat(&self.full(name)).is_err() { return name.into(); }
        let (stem, ext) = match name.rfind('.') { Some(i) if i > 0 => (&name[..i], &name[i..]), _ => (name, "") };
        for n in 1..100 {
            let cand = if n == 1 { format!("{} copy{}", stem, ext) } else { format!("{} copy {}{}", stem, n, ext) };
            if self.fs.stat(&self.full(&cand)).is_err() { return cand; }
        }
        name.into()
    }
    pub fn paste_files(&mut self) {
        let Some((src, is_dir, cut)) = self.file_clip.clone() else { self.status = "Nothing to paste".into(); self.dirty = true; return };
        let name = String::from(path::base_of(&src));
        if cut {
            if path::eq_ci(&path::parent_of(&src), &self.dir) || (path::parent_of(&src).is_empty() && self.dir == "/") { self.status = format!("{} is already in this folder", name); self.dirty = true; return; }
            let dest = self.free_name(&name);
            match self.fs.rename(&src, &self.full(&dest)) {
                Ok(()) => { self.file_clip = None; self.changed(Some(&dest), format!("Moved {} here", name)); }
                Err(e) => self.fail(&name, e),
            }
            return;
        }
        if is_dir { self.status = "Copying folders is not supported yet (cut and paste moves them)".into(); self.dirty = true; return; }
        let data = match nova_fs::read_file(&mut self.fs, &src, COPY_MAX + 1) { Ok(d) => d, Err(e) => return self.fail(&name, e) };
        if data.len() > COPY_MAX { self.status = format!("{} is too large to copy (limit {} MB)", name, COPY_MAX / 1024 / 1024); self.dirty = true; return; }
        let dest = self.free_name(&name);
        let dp = self.full(&dest);
        match nova_fs::write_file(&mut self.fs, &dp, &data) {
            Ok(()) => self.changed(Some(&dest), format!("Copied {} as {}", name, dest)),
            Err(e) => self.fail(&dest, e),
        }
    }
    fn start_name(&mut self, kind: NameKind) {
        let (label, init) = match kind {
            NameKind::NewFile => ("New file:", String::new()),
            NameKind::NewFolder => ("New folder:", String::new()),
            NameKind::Rename => {
                let Some(e) = self.selected() else { return };
                ("Rename to:", e.name.clone())
            }
        };
        self.prompt = Some((Prompt::name(label, &init), kind));
        self.dirty = true;
    }
    fn start_delete(&mut self) {
        let Some(e) = self.selected() else { return };
        let name = e.name.clone();
        let c = Confirm::new(&format!("Delete \"{}\"?", name), &[("Delete", 'y'), ("Cancel", 'n')], 0);
        self.confirm = Some((c, name));
        self.dirty = true;
    }
    /// The row below the toolbar where the name box or the Delete question appears.
    fn ask_rect(&self) -> Rect { Rect::new(LX + 8, MB + TOOL_H + HEAD_H + 4, (self.w - LX - SB_W - 16).max(100), 28) }
    fn name_entered(&mut self, kind: NameKind, name: &str) {
        match kind {
            NameKind::NewFile => self.new_file(name),
            NameKind::NewFolder => self.new_folder(name),
            NameKind::Rename => self.rename_selected(name),
        }
    }

    // ---- menus
    fn bar_items(&self, i: usize) -> Vec<ui::MenuItem> {
        use ui::MenuItem as M;
        let on = self.selected().is_some();
        match i {
            0 => alloc::vec![M::new(M_NEW_FILE, "New File", "Ctrl+N", true), M::new(M_NEW_FOLDER, "New Folder", "", true), M::SEP,
                             M::new(M_OPEN, "Open", "Enter", on), M::new(M_RENAME, "Rename", "F2", on), M::new(M_DELETE, "Delete", "Del", on), M::SEP,
                             M::new(M_CLOSE, "Close", "", true)],
            1 => alloc::vec![M::new(M_CUT, "Cut", "Ctrl+X", on), M::new(M_COPY, "Copy", "Ctrl+C", on), M::new(M_PASTE, "Paste", "Ctrl+V", self.file_clip.is_some()), M::SEP,
                             M::new(M_COPY_PATH, "Copy Path", "", on), M::new(M_COPY_NAME, "Copy Name", "", on)],
            3 => ui::window_size_items(),
            _ => alloc::vec![M::new(M_UP, "Up", "Backspace", self.dir != "/"), M::new(M_REFRESH, "Refresh", "F5", true), M::SEP,
                             M::new(M_SORT_NAME, "Sort by Name", "", true), M::new(M_SORT_SIZE, "Sort by Size", "", true), M::new(M_SORT_KIND, "Sort by Type", "", true)],
        }
    }
    /// Right click: a row in the list is selected first; the menu offers what applies to it.
    fn open_menu(&mut self, x: i32, y: i32) {
        let (lw, ly, lh) = (self.list_w(), self.list_y(), self.list_h());
        if x >= LX && x < lw && y >= ly && y < ly + lh {
            let row = self.top + (y - ly - 2) / ROW_H;
            self.sel = if row >= 0 && (row as usize) < self.entries.len() { row } else { -1 };
        }
        use ui::MenuItem as M;
        let on = self.selected().is_some();
        let items = [
            M::new(M_OPEN, "Open", "Enter", on), M::SEP,
            M::new(M_CUT, "Cut", "Ctrl+X", on), M::new(M_COPY, "Copy", "Ctrl+C", on), M::new(M_PASTE, "Paste", "Ctrl+V", self.file_clip.is_some()), M::SEP,
            M::new(M_RENAME, "Rename", "F2", on), M::new(M_DELETE, "Delete", "Del", on), M::SEP,
            M::new(M_COPY_PATH, "Copy Path", "", on), M::new(M_COPY_NAME, "Copy Name", "", on), M::SEP,
            M::new(M_NEW_FILE, "New File", "Ctrl+N", true), M::new(M_NEW_FOLDER, "New Folder", "", true),
        ];
        self.menus.open_popup(&items, x, y, (self.w, self.h));
        self.dirty = true;
    }
    fn menu_action(&mut self, gui: &mut dyn Gui, id: u8) {
        match id {
            M_OPEN => self.activate(gui),
            M_COPY_PATH | M_COPY_NAME => if let Some(e) = self.selected().cloned() {
                let t = if id == M_COPY_PATH { self.full(&e.name) } else { e.name.clone() };
                gui.clip_set(&t);
                self.status = format!("Copied {}", t);
            },
            M_REFRESH => { self.refresh(); self.status.clear(); }
            M_NEW_FILE => self.start_name(NameKind::NewFile),
            M_NEW_FOLDER => self.start_name(NameKind::NewFolder),
            M_RENAME => self.start_name(NameKind::Rename),
            M_DELETE => self.start_delete(),
            M_CUT => self.copy_selected(true),
            M_COPY => self.copy_selected(false),
            M_PASTE => self.paste_files(),
            M_CLOSE => self.quit = true,
            M_UP => { self.up(); gui.set_title(self.win, &self.title()); }
            M_SORT_NAME => self.set_sort(Sort::Name),
            M_SORT_SIZE => self.set_sort(Sort::Size),
            M_SORT_KIND => self.set_sort(Sort::Kind),
            id if ui::WINDOW_SIZE_IDS.contains(&id) => { nova_gui::api::apply_window_size(gui, self.win, id); }
            _ => {}
        }
        self.dirty = true;
    }
    fn release(&mut self, gui: &mut dyn Gui, x: i32, y: i32) {
        if self.up_down {
            self.up_down = false; self.dirty = true;
            if x >= 4 && x < 48 && y >= MB + 3 && y < MB + 25 { self.up(); gui.set_title(self.win, &self.title()); }
        }
    }
}

impl<F: Fs> Client for Files<F> {
    fn event(&mut self, gui: &mut dyn Gui, e: &WinEvent) {
        let area = self.ask_rect();
        // the Delete question and the name box are modal
        if let Some((c, name)) = self.confirm.as_mut() {
            let _ = name;
            if let Some(out) = c.event(&e.ev, area) {
                match out {
                    ConfirmOutcome::Open => {}
                    ConfirmOutcome::Picked(0) => { self.confirm = None; self.delete_selected(); }
                    _ => self.confirm = None,
                }
                self.dirty = true;
                return;
            }
        }
        if let Some((p, kind)) = self.prompt.as_mut() {
            let kind = *kind;
            if let Event::Button { x, y, buttons, .. } = e.ev { if buttons != 0 && !area.contains(x, y) { self.prompt = None; self.dirty = true; return; } }
            if let Some(out) = p.event(&e.ev) {
                match out {
                    PromptOutcome::Editing => {}
                    PromptOutcome::Cancelled => self.prompt = None,
                    PromptOutcome::Accepted(t) => { self.prompt = None; self.name_entered(kind, &t); }
                }
                self.dirty = true;
                return;
            }
        }
        let items = [self.bar_items(0), self.bar_items(1), self.bar_items(2), self.bar_items(3)];
        if let Some(out) = self.menus.event(&e.ev, Rect::new(0, 0, self.w, MB), (self.w, self.h), &|i| items[i].clone()) {
            if let ui::MenuOutcome::Chosen(id) = out { self.menu_action(gui, id); }
            self.dirty = true;
            return;
        }
        match e.ev {
            Event::Button { x, y, buttons, changed } if changed & 2 != 0 && buttons & 2 != 0 && y >= MB => self.open_menu(x, y),
            Event::Close => self.quit = true,
            Event::Key { .. } => if let Some(k) = e.ev.key() { self.key(gui, k) },
            Event::Mouse { y, .. } => {
                if self.sb.dragging() {
                    let (lw, ly, lh) = (self.list_w(), self.list_y(), self.list_h());
                    if let Some(t) = self.sb.drag(Rect::new(lw, ly, SB_W, lh), self.entries.len(), self.rows() as usize, y) { self.top = t as i32; self.dirty = true; }
                }
            }
            Event::Button { x, y, buttons, changed } if changed & 1 != 0 => {
                if buttons & 1 != 0 { self.press(gui, x, y, e.ms); } else { self.sb.release(); self.release(gui, x, y); }
            }
            Event::Wheel { x, delta, .. } if x < TREE_W => { self.tree_top = ScrollBar::wheel(self.tree_top.max(0) as usize, delta, self.tree.len(), self.tree_rows() as usize) as i32; self.dirty = true; }
            Event::Wheel { delta, .. } => { self.top = ScrollBar::wheel(self.top.max(0) as usize, delta, self.entries.len(), self.rows() as usize) as i32; self.dirty = true; }
            Event::Resize { w, h } => { self.w = w; self.h = h; self.ensure_visible(); self.rebuild_tree(); self.dirty = true; }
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
