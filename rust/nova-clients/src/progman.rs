//! Program Manager (apps/progman): the Windows 3.1 style shell of the Nova desktop. One frameless full-screen "desktop"
//! window; the group windows, menus and dialogs are drawn inside its own surface. `@name` items start /apps/name as a GUI
//! client (one instance), everything else runs on the text console and returns to the desktop afterwards.
//!
//! Layout: data model, geometry, drawing, menus, dialogs, launching, input, client glue.
use crate::app::Client;
use crate::ini::{self, Entry};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_gui::look::{FR_ACTIVE, FR_DOWN_MAX, FR_DOWN_MIN, FR_MAX, FR_MIN, FR_RESTORE, TITLE_H};
use nova_gui::{ic, wf, Event, Gui, Host, Look, Surface, WinEvent, GH, GW, LAUNCH_SINGLE};
use nova_gui::{C_BLACK, C_DGRAY, C_GRAY, C_NAVY, C_WHITE};

const WSY: i32 = 36;
const MAXWIN: usize = 14;
const MAXITEMS: usize = 16;
const IW: i32 = 76;
const IH: i32 = 62;
const ICW: i32 = 76;
const ICH: i32 = 58;

// ---------------------------------------------------------------- case-insensitive helpers
fn lc(c: char) -> char { c.to_ascii_lowercase() }
fn seqi(a: &str, b: &str) -> bool { a.eq_ignore_ascii_case(b) }
fn starts(s: &str, p: &str) -> bool { s.len() >= p.len() && s.is_char_boundary(p.len()) && seqi(&s[..p.len()], p) }
fn ends(s: &str, p: &str) -> bool { s.len() >= p.len() && s.is_char_boundary(s.len() - p.len()) && seqi(&s[s.len() - p.len()..], p) }
fn has(s: &str, p: &str) -> bool { (0..s.len()).any(|i| s.is_char_boundary(i) && starts(&s[i..], p)) }
fn trunc(s: &str, max: usize) -> String { s.chars().take(max).collect() }
fn inside(x: i32, y: i32, rx: i32, ry: i32, rw: i32, rh: i32) -> bool { x >= rx && y >= ry && x < rx + rw && y < ry + rh }

/// The icon an item gets from its command line.
pub fn icon_for(cmd: &str) -> i32 {
    if starts(cmd, "@clock") { ic::CLOCK }
    else if starts(cmd, "@calc") { ic::CALC }
    else if starts(cmd, "@logwin") { ic::NOTEPAD }
    else if starts(cmd, "@terminal") || starts(cmd, "command") { ic::PROMPT }
    else if starts(cmd, "nc") { ic::FILES }
    else if starts(cmd, "edit") || starts(cmd, "ed ") { ic::NOTEPAD }
    else if has(cmd, "doom") { ic::DOOM }
    else if has(cmd, "winmine") { ic::MINE }
    else if starts(cmd, "apps/") || ends(cmd, ".efi") { ic::NATIVE }
    else if starts(cmd, "run ") || has(cmd, ".c") { ic::C }
    else { ic::PROGRAM }
}

/// Full-screen graphical programs (games) return to the desktop at once, without "Press any key".
pub fn is_graphical(cmd: &str) -> bool {
    let first = cmd.split(' ').next().unwrap_or("");
    let base = first.rsplit(|c| c == '/' || c == '\\').next().unwrap_or("");
    ["winmine", "realms", "doom"].iter().any(|n| {
        base.len() >= n.len() && seqi(&base[..n.len()], n) && matches!(base.as_bytes().get(n.len()), None | Some(b'.'))
    })
}

// ---------------------------------------------------------------- data model
#[derive(Clone, Default)]
pub struct Item { pub cap: String, pub cmd: String, pub icon: i32 }

#[derive(Clone, Default)]
pub struct Group {
    used: bool,
    pub title: String,
    pub x: i32, pub y: i32, pub w: i32, pub h: i32,
    pub min: bool, pub max: bool,
    rx: i32, ry: i32, rw: i32, rh: i32,
    pub items: Vec<Item>,
    pub sel: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Zone { None, Title, Sys, Min, Max, Client, Frame }

#[derive(Clone, Copy, PartialEq, Eq)]
enum Press { None, WinBtn(usize, Zone), Dlg(i32) }

#[derive(Clone, Default)]
struct MItem { label: String, key: String, id: i32, hot: char, flags: i32 }     // flags: 1 separator, 2 checked, 4 disabled

const BAR_NAME: [&str; 4] = ["File", "Options", "Window", "Help"];
const BAR_HOT: [char; 4] = ['f', 'o', 'w', 'h'];
const ID_OPEN: i32 = 1;
const ID_RUN: i32 = 2;
const ID_EXIT: i32 = 3;
const ID_AUTO: i32 = 4;
const ID_CASCADE: i32 = 5;
const ID_TILE: i32 = 6;
const ID_ABOUT: i32 = 7;
const ID_SYS_RESTORE: i32 = 8;
const ID_SYS_MIN: i32 = 9;
const ID_SYS_MAX: i32 = 10;
const ID_SYS_CLOSE: i32 = 11;
const ID_WIN: i32 = 100;
const MI_H: i32 = 14;

pub const D_NONE: i32 = 0;
pub const D_RUN: i32 = 1;
pub const D_ABOUT: i32 = 2;
pub const D_EXIT: i32 = 3;
const DLG_W: [i32; 4] = [0, 312, 296, 288];
const DLG_H: [i32; 4] = [0, 112, 142, 104];

pub struct ProgMan<H: Host> {
    pub host: H,
    win: i32,
    have_focus: bool,
    now_ms: u32,
    wins: Vec<Group>,
    zord: Vec<usize>,
    pub auto_arrange: bool,
    min_sel: i32,
    quit: bool,
    dirty: bool,
    focus: i32,
    press: Press,
    mx: i32, my: i32, mbtn: i32,
    mi: Vec<MItem>,
    pub menu_open: i32,
    pub menu_sel: i32,
    sys_win: usize,
    pub dlg: i32,
    pub dlg_text: String,
    drag: Option<(usize, i32, i32)>,
    dc_t: u32, dc_x: i32, dc_y: i32, dc_id: i32,
    last_blink: u32,
    /// `@name` -> program name (from the `[Launch]` group)
    pub aliases: BTreeMap<String, String>,
    /// commands chosen during an event, run at its end (they need the GUI service)
    pending: Vec<String>,
}

impl<H: Host> ProgMan<H> {
    /// Create the desktop window and build the default groups plus /progman.ini.
    pub fn open(gui: &mut dyn Gui, host: H) -> Result<ProgMan<H>, i32> {
        let win = gui.create_window("Program Manager", GW, GH, wf::NOFRAME | wf::DESKTOP | wf::NOMIN)?;
        Ok(ProgMan::new(win, host))
    }
    /// A Program Manager without a window (tests).
    pub fn new(win: i32, host: H) -> ProgMan<H> {
        let mut p = ProgMan {
            host, win, have_focus: true, now_ms: 0, wins: alloc::vec![Group::default(); MAXWIN], zord: Vec::new(), auto_arrange: true,
            min_sel: -1, quit: false, dirty: true, focus: -1, press: Press::None, mx: GW / 2, my: GH / 2, mbtn: 0, mi: Vec::new(),
            menu_open: -1, menu_sel: 0, sys_win: 0, dlg: D_NONE, dlg_text: String::new(), drag: None, dc_t: 0, dc_x: 0, dc_y: 0, dc_id: -1,
            last_blink: 0, aliases: BTreeMap::new(), pending: Vec::new(),
        };
        p.desktop_reset();
        p
    }

    // ---- groups ----
    fn new_win(&mut self, title: &str) -> Option<usize> {
        let i = self.wins.iter().position(|w| !w.used)?;
        self.wins[i] = Group { used: true, title: trunc(title, 23), w: 100, h: 100, ..Group::default() };
        self.zord.push(i);
        Some(i)
    }
    fn find_group(&self, title: &str) -> Option<usize> { self.wins.iter().position(|w| w.used && seqi(&w.title, title)) }
    fn add_group(&mut self, title: &str) -> Option<usize> { self.find_group(title).or_else(|| self.new_win(title)) }
    fn add_item(&mut self, g: Option<usize>, cap: &str, cmd: &str) {
        let Some(g) = g else { return };
        if self.wins[g].items.len() >= MAXITEMS { return; }
        let cmd = trunc(cmd, 79);
        let icon = icon_for(&cmd);
        self.wins[g].items.push(Item { cap: trunc(cap, 27), cmd, icon });
    }
    /// Apply ini text: groups and items are added to what exists (a group of the same name is reused); `[Launch]` fills the
    /// alias table.
    pub fn load_ini(&mut self, text: &str) {
        let mut g: Option<usize> = None;
        let mut launch = false;
        for e in ini::parse(text) {
            match e {
                Entry::Group(n) => { launch = seqi(&n, "launch"); g = if launch { None } else { self.add_group(&n) }; }
                Entry::Item { caption, command } => {
                    if launch { self.aliases.insert(caption.to_ascii_lowercase(), command); } else { self.add_item(g, &caption, &command); }
                }
            }
        }
    }

    // ---- z-order ----
    fn unlink_z(&mut self, i: usize) { self.zord.retain(|&j| j != i); }
    fn raise_win(&mut self, i: usize) { self.unlink_z(i); self.zord.push(i); self.focus = i as i32; self.dirty = true; }
    /// The active group window: the focused one, else the front-most that is not minimised.
    pub fn active_win(&self) -> Option<usize> {
        if self.focus >= 0 && self.wins[self.focus as usize].used && !self.wins[self.focus as usize].min { return Some(self.focus as usize); }
        self.zord.iter().rev().copied().find(|&i| !self.wins[i].min)
    }

    // ---- arrangement ----
    fn any_min(&self) -> bool { self.wins.iter().any(|w| w.used && w.min) }
    fn tile(&mut self) {
        let mut vis: Vec<usize> = self.zord.iter().copied().filter(|&i| !self.wins[i].min).collect();
        if vis.is_empty() { return; }
        vis.sort();
        let n = vis.len() as i32;
        let mut cols = 1;
        while cols * cols < n { cols += 1; }
        let rows = (n + cols - 1) / cols;
        let avail = GH - WSY - if self.any_min() { ICH + 2 } else { 0 };
        for (k, &wi) in vis.iter().enumerate() {
            let k = k as i32;
            let (c, r) = (k % cols, k / cols);
            let w = &mut self.wins[wi];
            w.max = false;
            w.x = c * (GW / cols);
            w.y = WSY + r * (avail / rows);
            w.w = if c == cols - 1 { GW - w.x } else { GW / cols };
            w.h = if r == rows - 1 { WSY + avail - w.y } else { avail / rows };
        }
        self.dirty = true;
    }
    fn cascade(&mut self) {
        let mut k = 0;
        for j in 0..self.zord.len() {
            let w = &mut self.wins[self.zord[j]];
            if w.min { continue; }
            w.max = false;
            w.x = 4 + k * 22; w.y = WSY + 4 + k * 22; w.w = 400; w.h = 220;
            if w.y + w.h > GH { w.y = WSY + 4; }
            k += 1;
        }
        self.dirty = true;
    }
    fn maximise(&mut self, i: usize, on: bool) {
        let w = &mut self.wins[i];
        if on && !w.max { w.rx = w.x; w.ry = w.y; w.rw = w.w; w.rh = w.h; w.x = 0; w.y = WSY; w.w = GW; w.h = GH - WSY; w.max = true; }
        else if !on && w.max { w.x = w.rx; w.y = w.ry; w.w = w.rw; w.h = w.rh; w.max = false; }
        self.dirty = true;
    }

    // ---- geometry ----
    fn client_rect(w: &Group) -> (i32, i32, i32, i32) { (w.x + 4, w.y + 22, w.w - 8, w.h - 26) }
    fn group_cols(w: &Group) -> i32 { ((w.w - 8) / IW).max(1) }
    /// Position of a minimised window's icon: packed left to right along the bottom (or by window slot).
    fn min_pos(&self, wi: usize) -> (i32, i32) {
        let rank = if self.auto_arrange { (0..wi).filter(|&i| self.wins[i].used && self.wins[i].min).count() as i32 } else { wi as i32 };
        let per = GW / ICW;
        ((rank % per) * ICW, GH - (rank / per + 1) * ICH - 2)
    }
    fn hit_min(&self, x: i32, y: i32) -> i32 {
        for i in (0..MAXWIN).rev() {
            if self.wins[i].used && self.wins[i].min {
                let (ix, iy) = self.min_pos(i);
                if inside(x, y, ix, iy, ICW, ICH) { return i as i32; }
            }
        }
        -1
    }
    fn win_zone(w: &Group, x: i32, y: i32) -> Zone {
        if !inside(x, y, w.x, w.y, w.w, w.h) { return Zone::None; }
        let (tx, ty, tw) = (w.x + 4, w.y + 4, w.w - 8);
        if inside(x, y, tx, ty, 18, TITLE_H + 1) { return Zone::Sys; }
        if inside(x, y, tx + tw - 18, ty, 18, TITLE_H + 1) { return Zone::Max; }
        if inside(x, y, tx + tw - 36, ty, 18, TITLE_H + 1) { return Zone::Min; }
        if inside(x, y, tx, ty, tw, TITLE_H + 1) { return Zone::Title; }
        let (cx, cy, cw, ch) = Self::client_rect(w);
        if inside(x, y, cx, cy, cw, ch) { Zone::Client } else { Zone::Frame }
    }
    fn hit_window(&self, x: i32, y: i32) -> Option<(usize, Zone)> {
        for &i in self.zord.iter().rev() {
            let w = &self.wins[i];
            if w.min { continue; }
            let z = Self::win_zone(w, x, y);
            if z != Zone::None { return Some((i, z)); }
        }
        None
    }

    // ---------------------------------------------------------------- drawing: windows
    fn btn_down(&self, wi: usize, zone: Zone) -> bool {
        self.press == Press::WinBtn(wi, zone) && Self::win_zone(&self.wins[wi], self.mx, self.my) == zone
    }
    fn draw_chrome(&self, s: &mut dyn Surface, wi: usize, active: bool) {
        let w = &self.wins[wi];
        let fl = if active { FR_ACTIVE } else { 0 } | FR_MIN | FR_MAX | if w.max { FR_RESTORE } else { 0 }
            | if self.btn_down(wi, Zone::Min) { FR_DOWN_MIN } else { 0 } | if self.btn_down(wi, Zone::Max) { FR_DOWN_MAX } else { 0 };
        s.frame(w.x, w.y, w.w, w.h, &w.title, fl);
    }
    /// Word-wrap a caption into at most two centred lines of `maxc` characters.
    fn wrap2(text: &str, maxc: usize) -> Vec<String> {
        let mut out = [String::new(), String::new()];
        let (mut n, mut len) = (0usize, 0usize);
        let mut s = text;
        while !s.is_empty() {
            let wl = s.find(' ').unwrap_or(s.len());
            let need = if len > 0 { len + 1 + wl } else { wl };
            if need > maxc && len > 0 && n == 0 { n = 1; len = 0; continue; }
            if len > 0 { out[n].push(' '); len += 1; }
            for ch in s[..wl].chars() { if len >= 30 { break; } out[n].push(ch); len += 1; }
            s = s[wl..].trim_start_matches(' ');
        }
        out[..n + 1].to_vec()
    }
    fn caption(s: &mut dyn Surface, cx: i32, y: i32, cellw: i32, text: &str, sel: bool, selbg: u32) {
        let lines = Self::wrap2(text, ((cellw - 8) / 6) as usize);
        for (i, l) in lines.iter().enumerate() {
            let tw = l.len() as i32 * 6;
            let (tx, ty) = (cx + (cellw - tw) / 2, y + i as i32 * 10);
            if sel { s.rect(tx - 2, ty - 1, tw + 3, 9, selbg); }
            s.text_clip(tx, ty, cellw, l, if sel { C_WHITE } else { C_BLACK });
        }
    }
    fn draw_group(&self, s: &mut dyn Surface, wi: usize, active: bool) {
        let w = &self.wins[wi];
        let (cx, cy, cw, ch) = Self::client_rect(w);
        s.rect(cx, cy, cw, ch, C_WHITE);
        let cols = Self::group_cols(w);
        for (i, it) in w.items.iter().enumerate() {
            let i = i as i32;
            let (ix, iy) = (cx + (i % cols) * IW, cy + (i / cols) * IH + 2);
            if iy + IH > cy + ch + 2 || ix + IW > cx + cw { continue; }
            s.icon(it.icon, ix + (IW - 32) / 2, iy + 3);
            Self::caption(s, ix, iy + 38, IW, &it.cap, active && i == w.sel, C_NAVY);
        }
    }
    fn draw_min_icons(&self, s: &mut dyn Surface) {
        for i in 0..MAXWIN {
            if self.wins[i].used && self.wins[i].min {
                let (x, y) = self.min_pos(i);
                s.icon(ic::GROUP, x + (ICW - 32) / 2, y + 2);
                Self::caption(s, x, y + 37, ICW, &self.wins[i].title, i as i32 == self.min_sel, C_NAVY);
            }
        }
    }

    // ---------------------------------------------------------------- menus
    fn bar_x(m: usize) -> i32 { (0..m).map(|i| BAR_NAME[i].len() as i32 * 6 + 16).sum() }
    fn bar_hit(x: i32, y: i32) -> i32 {
        if !(18..35).contains(&y) { return -1; }
        for m in 0..4 { if x >= Self::bar_x(m) && x < Self::bar_x(m) + BAR_NAME[m].len() as i32 * 6 + 16 { return m as i32; } }
        -1
    }
    fn mi_add(&mut self, label: &str, key: &str, id: i32, hot: char, flags: i32) {
        self.mi.push(MItem { label: trunc(label, 27), key: trunc(key, 9), id, hot, flags });
    }
    fn open_target_ok(&self) -> bool { self.active_win().map(|a| !self.wins[a].items.is_empty()).unwrap_or(false) }
    fn menu_build(&mut self, m: i32) {
        self.mi.clear();
        match m {
            0 => {
                let f = if self.open_target_ok() { 0 } else { 4 };
                self.mi_add("Open", "Enter", ID_OPEN, 'o', f);
                self.mi_add("Run...", "", ID_RUN, 'r', 0);
                self.mi_add("", "", 0, '\0', 1);
                self.mi_add("Exit Nova...", "", ID_EXIT, 'x', 0);
            }
            1 => { let f = if self.auto_arrange { 2 } else { 0 }; self.mi_add("Auto Arrange", "", ID_AUTO, 'a', f); }
            2 => {
                self.mi_add("Cascade", "", ID_CASCADE, 'c', 0);
                self.mi_add("Tile", "", ID_TILE, 't', 0);
                self.mi_add("", "", 0, '\0', 1);
                let a = self.active_win();
                let mut k = 0u8;
                for i in 0..MAXWIN {
                    if self.wins[i].used && k < 9 {
                        let l = format!("{} {}", (b'1' + k) as char, trunc(&self.wins[i].title, 24));
                        let f = if Some(i) == a { 2 } else { 0 };
                        self.mi_add(&l, "", ID_WIN + i as i32, (b'1' + k) as char, f);
                        k += 1;
                    }
                }
            }
            3 => self.mi_add("About Program Manager...", "", ID_ABOUT, 'a', 0),
            _ => {
                let (min, max) = (self.wins[self.sys_win].min, self.wins[self.sys_win].max);
                self.mi_add("Restore", "", ID_SYS_RESTORE, 'r', if min || max { 0 } else { 4 });
                self.mi_add("Minimize", "", ID_SYS_MIN, 'n', 0);
                self.mi_add("Maximize", "", ID_SYS_MAX, 'x', if !max { 0 } else { 4 });
                self.mi_add("", "", 0, '\0', 1);
                self.mi_add("Close", "", ID_SYS_CLOSE, 'c', 0);
            }
        }
    }
    fn mi_h(&self, i: usize) -> i32 { if self.mi[i].flags & 1 != 0 { 8 } else { MI_H } }
    fn popup_rect(&self) -> (i32, i32, i32, i32) {
        let (mut lw, mut kw) = (0, 0);
        for m in &self.mi { lw = lw.max(m.label.len() as i32 * 6); kw = kw.max(m.key.len() as i32 * 6); }
        let w = 22 + lw + if kw > 0 { kw + 18 } else { 8 };
        let h = 4 + (0..self.mi.len()).map(|i| self.mi_h(i)).sum::<i32>();
        let (mut x, y) = if self.menu_open == 9 { (self.wins[self.sys_win].x + 4, self.wins[self.sys_win].y + 22) } else { (Self::bar_x(self.menu_open as usize), 35) };
        if x + w > GW { x = GW - w; }
        (x, y, w, h)
    }
    /// Item index under the point, -1 on a separator / disabled item, -2 outside the popup.
    fn popup_hit(&self, x: i32, y: i32) -> i32 {
        let (px, py, pw, ph) = self.popup_rect();
        if !inside(x, y, px, py, pw, ph) { return -2; }
        let mut yy = py + 2;
        for i in 0..self.mi.len() {
            if y >= yy && y < yy + self.mi_h(i) { return if self.mi[i].flags & 5 != 0 { -1 } else { i as i32 }; }
            yy += self.mi_h(i);
        }
        -1
    }
    fn menu_start(&mut self, m: i32) {
        self.menu_open = m;
        self.menu_build(m);
        self.menu_sel = self.mi.iter().position(|i| i.flags & 5 == 0).map(|i| i as i32).unwrap_or(-1);
        self.dirty = true;
    }
    fn menu_close(&mut self) { self.menu_open = -1; self.dirty = true; }
    fn menu_move(&mut self, dir: i32) {
        if self.menu_sel < 0 { return; }
        let n = self.mi.len() as i32;
        for k in 1..=n {
            let j = (((self.menu_sel + dir * k) % n) + n) % n;
            if self.mi[j as usize].flags & 5 == 0 { self.menu_sel = j; break; }
        }
        self.dirty = true;
    }
    fn draw_menubar(&self, s: &mut dyn Surface, active: bool) {
        s.rect(0, 0, GW, TITLE_H, if active { C_NAVY } else { C_WHITE });
        s.hline(0, TITLE_H, GW, C_BLACK);
        s.sys_button(0, 0);
        s.text_bold((GW - 14 * 6) / 2, 5, "Program Manager", if active { C_WHITE } else { C_BLACK });
        s.arrow_button(GW - 18, 0, 0, false);
        s.arrow_button(GW - 36, 0, 2, false);
        s.rect(0, 18, GW, 17, C_WHITE);
        s.hline(0, 35, GW, C_BLACK);
        for m in 0..4 {
            let (x, w, on) = (Self::bar_x(m), BAR_NAME[m].len() as i32 * 6 + 16, self.menu_open == m as i32);
            if on { s.rect(x, 18, w, 17, C_NAVY); }
            s.text(x + 8, 23, BAR_NAME[m], if on { C_WHITE } else { C_BLACK });
            s.hline(x + 8, 31, 5, if on { C_WHITE } else { C_BLACK });                // underline the hot letter (always the first)
        }
    }
    fn draw_popup(&self, s: &mut dyn Surface) {
        let (px, py, pw, ph) = self.popup_rect();
        s.rect(px, py, pw, ph, C_WHITE);
        s.frame_box(px, py, pw, ph, C_BLACK);
        let mut y = py + 2;
        for (i, m) in self.mi.iter().enumerate() {
            if m.flags & 1 != 0 { s.hline(px + 1, y + 3, pw - 2, C_BLACK); y += 8; continue; }
            let (sel, dis) = (i as i32 == self.menu_sel, m.flags & 4 != 0);
            let fg = if sel { C_WHITE } else if dis { C_DGRAY } else { C_BLACK };
            if sel { s.rect(px + 1, y, pw - 2, MI_H, C_NAVY); }
            if m.flags & 2 != 0 {
                s.line(px + 6, y + 7, px + 8, y + 9, fg); s.line(px + 8, y + 9, px + 12, y + 4, fg);
                s.line(px + 6, y + 6, px + 8, y + 8, fg); s.line(px + 8, y + 8, px + 12, y + 3, fg);
            }
            s.text(px + 18, y + 4, &m.label, fg);
            if m.hot != '\0' {
                if let Some(k) = m.label.chars().position(|c| lc(c) == m.hot) { s.hline(px + 18 + k as i32 * 6, y + 12, 5, fg); }   // underline the accelerator
            }
            s.text(px + pw - 8 - m.key.len() as i32 * 6, y + 4, &m.key, fg);
            y += MI_H;
        }
    }

    // ---------------------------------------------------------------- dialogs
    fn dlg_rect(&self) -> (i32, i32, i32, i32) {
        let (w, h) = (DLG_W[self.dlg as usize], DLG_H[self.dlg as usize]);
        ((GW - w) / 2, (GH - h) / 2 - 20, w, h)
    }
    fn dlg_nbtn(&self) -> i32 { if self.dlg == D_ABOUT { 1 } else { 2 } }
    fn dlg_btn(&self, i: i32) -> (i32, i32, i32, i32) {
        let (dx, dy, dw, dh) = self.dlg_rect();
        (if self.dlg_nbtn() == 1 { dx + (dw - 68) / 2 } else { dx + dw / 2 - 74 + i * 80 }, dy + dh - 34, 68, 22)
    }
    fn dlg_hit(&self, x: i32, y: i32) -> i32 {
        for i in 0..self.dlg_nbtn() { let (bx, by, bw, bh) = self.dlg_btn(i); if inside(x, y, bx, by, bw, bh) { return i; } }
        -1
    }
    fn open_dialog(&mut self, d: i32) {
        self.dlg = d;
        if d == D_RUN { self.dlg_text.clear(); }
        self.menu_open = -1;
        self.press = Press::None;
        self.dirty = true;
    }
    fn draw_dialog(&self, s: &mut dyn Surface) {
        let (x, y, w, h) = self.dlg_rect();
        s.rect(x, y, w, h, C_GRAY);
        s.frame_box(x, y, w, h, C_BLACK);
        s.hline(x + 1, y + 1, w - 2, C_WHITE); s.vline(x + 1, y + 1, h - 2, C_WHITE);
        s.hline(x + 1, y + h - 2, w - 2, C_DGRAY); s.vline(x + w - 2, y + 1, h - 2, C_DGRAY);
        s.frame_box(x + 3, y + 3, w - 6, h - 6, C_BLACK);
        s.rect(x + 4, y + 4, w - 8, TITLE_H, C_NAVY);
        s.hline(x + 4, y + 4 + TITLE_H, w - 8, C_BLACK);
        s.sys_button(x + 4, y + 4);
        let title = match self.dlg { D_RUN => "Run", D_ABOUT => "About Program Manager", _ => "Exit Nova" };
        s.text_bold(x + 22 + (w - 26 - title.len() as i32 * 6) / 2, y + 9, title, C_WHITE);
        let ty = y + 30;
        if self.dlg == D_RUN {
            s.text(x + 14, ty, "Command Line:", C_BLACK);
            s.sunken(x + 14, ty + 12, w - 28, 18, C_WHITE);
            let len = self.dlg_text.len() as i32;
            let maxc = (w - 28 - 8) / 6;
            let off = if len > maxc { len - maxc } else { 0 };
            s.text_clip(x + 18, ty + 17, w - 36, &self.dlg_text[off as usize..], C_BLACK);
            if (self.now_ms / 500) & 1 != 0 { s.vline(x + 18 + (len - off) * 6, ty + 15, 10, C_BLACK); }
        } else if self.dlg == D_ABOUT {
            s.icon(ic::GROUP, x + 18, ty + 4);
            s.text_bold(x + 66, ty + 2, "Program Manager", C_BLACK);
            s.text(x + 66, ty + 18, "Nova Desktop for ARM64", C_BLACK);
            s.text(x + 66, ty + 30, "Version 0.5", C_BLACK);
            s.text(x + 66, ty + 42, "Windows 3.11 style", C_DGRAY);
            s.hline(x + 14, ty + 58, w - 28, C_DGRAY); s.hline(x + 14, ty + 59, w - 28, C_WHITE);
        } else {
            s.icon(ic::HELP, x + 18, ty + 4);
            s.text(x + 64, ty + 8, "This will end your Nova desktop", C_BLACK);
            s.text(x + 64, ty + 20, "session and return to the prompt.", C_BLACK);
        }
        for i in 0..self.dlg_nbtn() {
            let (bx, by, bw, bh) = self.dlg_btn(i);
            let down = self.press == Press::Dlg(i) && self.dlg_hit(self.mx, self.my) == i;
            let l = if i == 0 { "OK" } else { "Cancel" };
            if i == 0 { s.frame_box(bx - 1, by - 1, bw + 2, bh + 2, C_BLACK); }                 // default button
            s.button(bx, by, bw, bh, down);
            let d = down as i32;
            s.text_bold(bx + (bw - l.len() as i32 * 6) / 2 + d, by + 8 + d, l, C_BLACK);
        }
    }

    /// Paint the whole desktop (640x400) into any surface.
    pub fn paint(&self, s: &mut dyn Surface) {
        let a = if self.have_focus { self.active_win() } else { None };
        s.clear(C_WHITE);
        self.draw_menubar(s, self.have_focus);
        self.draw_min_icons(s);
        for &i in &self.zord {
            if self.wins[i].min { continue; }
            self.draw_chrome(s, i, Some(i) == a);
            self.draw_group(s, i, Some(i) == a);
        }
        if self.menu_open >= 0 { self.draw_popup(s); }
        if self.dlg != D_NONE { self.draw_dialog(s); }
        s.cursor(self.mx, self.my);
    }

    // ---------------------------------------------------------------- launching
    fn reset_input(&mut self) { self.press = Press::None; self.mbtn = 0; self.menu_open = -1; self.dirty = true; }

    /// "@name" starts /apps/name as a client window (one instance), anything else runs on the text console.
    fn run_command(&mut self, gui: &mut dyn Gui, cmd: &str) {
        let cmd = cmd.trim_start_matches(' ');
        if cmd.is_empty() { return; }
        if seqi(cmd, "@run") { self.open_dialog(D_RUN); return; }
        let rest = if let Some(r) = cmd.strip_prefix('@') { r }
            else if ["clock", "calc", "calculator", "terminal"].iter().any(|n| seqi(cmd, n)) { cmd }
            else {
                let line = if is_graphical(cmd) { format!("!{}", cmd) } else { String::from(cmd) };
                gui.run_console(&line);
                self.reset_input();
                return;
            };
        let mut name: String = rest.chars().take_while(|&c| c != ' ').take(30).collect();
        if seqi(&name, "calculator") { name = String::from("calc"); }
        if let Some(p) = self.aliases.get(&name.to_ascii_lowercase()) { name = trunc(p, 30); }
        let path = format!("/apps/{}", name);
        if gui.launch(&path, &name, LAUNCH_SINGLE) < 0 { gui.run_console(&path); }
        self.dirty = true;
    }
    fn close_win(&mut self, i: usize) { self.wins[i].min = true; if self.min_sel == i as i32 { self.min_sel = -1; } self.dirty = true; }
    fn restore_win(&mut self, i: usize) { self.wins[i].min = false; self.raise_win(i); if self.min_sel == i as i32 { self.min_sel = -1; } }
    fn launch_selected(&mut self) {
        let Some(a) = self.active_win() else { return };
        let w = &self.wins[a];
        if w.sel >= 0 { if let Some(it) = w.items.get(w.sel as usize) { self.pending.push(it.cmd.clone()); } }
    }
    fn menu_do(&mut self, id: i32) {
        self.menu_close();
        if id >= ID_WIN { self.restore_win((id - ID_WIN) as usize); return; }
        let sw = self.sys_win;
        match id {
            ID_OPEN => self.launch_selected(),
            ID_RUN => self.open_dialog(D_RUN),
            ID_EXIT => self.open_dialog(D_EXIT),
            ID_AUTO => { self.auto_arrange = !self.auto_arrange; self.dirty = true; }
            ID_CASCADE => self.cascade(),
            ID_TILE => self.tile(),
            ID_ABOUT => self.open_dialog(D_ABOUT),
            ID_SYS_RESTORE => { if self.wins[sw].min { self.restore_win(sw); } else { self.maximise(sw, false); } }
            ID_SYS_MIN => { self.wins[sw].min = true; self.dirty = true; }
            ID_SYS_MAX => self.maximise(sw, true),
            ID_SYS_CLOSE => self.close_win(sw),
            _ => {}
        }
    }
    fn dialog_ok(&mut self) {
        let d = self.dlg;
        self.dlg = D_NONE;
        self.dirty = true;
        if d == D_EXIT { self.quit = true; }
        else if d == D_RUN { let t = self.dlg_text.clone(); self.pending.push(t); }
    }
    fn dialog_cancel(&mut self) { self.dlg = D_NONE; self.dirty = true; }

    // ---------------------------------------------------------------- input
    /// A second click on the same thing, close in time and place.
    fn is_double(&mut self, id: i32, x: i32, y: i32) -> bool {
        let now = self.now_ms;
        let (dx, dy) = ((x - self.dc_x).abs(), (y - self.dc_y).abs());
        let dbl = id == self.dc_id && now.wrapping_sub(self.dc_t) < 400 && dx < 4 && dy < 4;
        self.dc_id = if dbl { -1 } else { id };
        self.dc_t = now; self.dc_x = x; self.dc_y = y;
        dbl
    }
    fn click_group(&mut self, wi: usize, x: i32, y: i32) {
        let (cx, cy, _cw, _ch) = Self::client_rect(&self.wins[wi]);
        let cols = Self::group_cols(&self.wins[wi]);
        let (col, row) = ((x - cx) / IW, (y - cy - 2) / IH);
        let i = row * cols + col;
        if y - cy < 2 || col >= cols || i < 0 || i as usize >= self.wins[wi].items.len() { return; }
        self.wins[wi].sel = i;
        self.dirty = true;
        if self.is_double(1000 + wi as i32 * 32 + i, x, y) { let c = self.wins[wi].items[i as usize].cmd.clone(); self.pending.push(c); }
    }
    fn on_press(&mut self, x: i32, y: i32) {
        if self.dlg != D_NONE {
            let b = self.dlg_hit(x, y);
            if b >= 0 { self.press = Press::Dlg(b); self.dirty = true; }
            return;
        }
        if self.menu_open >= 0 {
            let it = self.popup_hit(x, y);
            if it >= 0 { let id = self.mi[it as usize].id; self.menu_do(id); }
            else if it == -1 { }
            else { let m = Self::bar_hit(x, y); if m >= 0 && m != self.menu_open && self.menu_open < 9 { self.menu_start(m); } else { self.menu_close(); } }
            return;
        }
        let m = Self::bar_hit(x, y);
        if m >= 0 { self.menu_start(m); return; }
        if y < WSY { return; }
        if let Some((wi, zone)) = self.hit_window(x, y) {
            self.raise_win(wi);
            self.min_sel = -1;
            match zone {
                Zone::Title => {
                    if self.is_double(2000 + wi as i32, x, y) { let on = !self.wins[wi].max; self.maximise(wi, on); }
                    else if !self.wins[wi].max { self.drag = Some((wi, x - self.wins[wi].x, y - self.wins[wi].y)); }
                }
                Zone::Sys => { if self.is_double(3000 + wi as i32, x, y) { self.close_win(wi); } else { self.sys_win = wi; self.menu_start(9); } }
                Zone::Min | Zone::Max => self.press = Press::WinBtn(wi, zone),
                Zone::Client => self.click_group(wi, x, y),
                _ => {}
            }
            self.dirty = true;
            return;
        }
        let mi = self.hit_min(x, y);
        if mi >= 0 { self.min_sel = mi; self.dirty = true; if self.is_double(4000 + mi, x, y) { self.restore_win(mi as usize); } }
        else if self.min_sel >= 0 { self.min_sel = -1; self.dirty = true; }
    }
    fn on_release(&mut self, x: i32, y: i32) {
        self.drag = None;
        let p = self.press;
        self.press = Press::None;
        self.dirty = true;
        match p {
            Press::WinBtn(wi, zone) => {
                if Self::win_zone(&self.wins[wi], x, y) == zone {
                    if zone == Zone::Min { self.wins[wi].min = true; } else { let on = !self.wins[wi].max; self.maximise(wi, on); }
                }
            }
            Press::Dlg(id) => { if self.dlg_hit(x, y) == id { if id == 0 { self.dialog_ok(); } else { self.dialog_cancel(); } } }
            Press::None => {}
        }
    }
    fn on_move(&mut self, x: i32, y: i32) {
        if let Some((wi, dx, dy)) = self.drag {
            let w = &mut self.wins[wi];
            let (mut nx, mut ny) = (x - dx, y - dy);
            if nx > GW - w.w { nx = GW - w.w; }
            if ny > GH - w.h { ny = GH - w.h; }
            if nx < 0 { nx = 0; }
            if ny < WSY { ny = WSY; }
            w.x = nx; w.y = ny;
        }
        if self.menu_open >= 0 {
            let it = self.popup_hit(x, y);
            if it >= 0 { self.menu_sel = it; }
            else if self.menu_open < 9 { let m = Self::bar_hit(x, y); if m >= 0 && m != self.menu_open { self.menu_start(m); } }
        }
    }
    fn on_pointer(&mut self, x: i32, y: i32, b: i32) {
        let old = self.mbtn;
        self.mx = x; self.my = y; self.mbtn = b; self.dirty = true;
        self.on_move(x, y);
        if b & 1 != 0 && old & 1 == 0 { self.on_press(x, y); }
        else if b & 1 == 0 && old & 1 != 0 { self.on_release(x, y); }
    }
    /// Tab: next group window (restoring it if minimised).
    fn cycle(&mut self, dir: i32) {
        let cur = self.active_win().map(|a| a as i32).unwrap_or(if dir > 0 { MAXWIN as i32 - 1 } else { 0 });
        for k in 1..=MAXWIN as i32 {
            let i = (((cur + dir * k) % MAXWIN as i32) + MAXWIN as i32) % MAXWIN as i32;
            if self.wins[i as usize].used { self.restore_win(i as usize); return; }
        }
    }
    fn move_sel(&mut self, a: usize, d: i32) {
        let w = &mut self.wins[a];
        let s = w.sel + d;
        if s < 0 || s >= w.items.len() as i32 { return; }
        w.sel = s;
        self.dirty = true;
    }
    fn key_menu(&mut self, sc: u16, c: u16) {
        let ch = if c < 128 { lc(c as u8 as char) } else { '\0' };
        if sc == 0x17 || sc == 20 { self.menu_close(); return; }
        if sc == 2 { self.menu_move(1); }
        else if sc == 1 { self.menu_move(-1); }
        else if (sc == 3 || sc == 4) && self.menu_open < 9 { self.menu_start((self.menu_open + if sc == 3 { 1 } else { 3 }) % 4); }
        else if c == 13 || c == 10 { if self.menu_sel >= 0 { let id = self.mi[self.menu_sel as usize].id; self.menu_do(id); } else { self.menu_close(); } }
        else if c >= 32 {
            if let Some(i) = self.mi.iter().position(|m| m.flags & 5 == 0 && m.hot != '\0' && m.hot == ch) { let id = self.mi[i].id; self.menu_do(id); return; }
            if self.menu_open < 9 { if let Some(m) = BAR_HOT.iter().position(|&h| h == ch) { self.menu_start(m as i32); return; } }
        }
        self.dirty = true;
    }
    fn key_dialog(&mut self, sc: u16, c: u16) {
        if sc == 0x17 { self.dialog_cancel(); return; }
        if c == 13 || c == 10 { self.dialog_ok(); return; }
        if self.dlg == D_RUN {
            if c == 8 { self.dlg_text.pop(); }
            else if (32..127).contains(&c) && self.dlg_text.len() < 71 { self.dlg_text.push(c as u8 as char); }
        }
        self.dirty = true;
    }
    fn on_key(&mut self, sc: u16, c: u16) {
        if self.dlg != D_NONE { self.key_dialog(sc, c); return; }
        if self.menu_open >= 0 { self.key_menu(sc, c); return; }
        if sc == 20 { self.menu_start(0); return; }                                   // F10
        let a = self.active_win();
        if sc == 19 { if let Some(a) = a { self.sys_win = a; self.menu_start(9); return; } }        // F9: system menu of the active window
        if c == 9 || sc == 10 { self.cycle(1); return; }                              // Tab / PgDn
        if sc == 9 { self.cycle(-1); return; }                                        // PgUp (Shift-Tab cannot be told from Tab in UEFI)
        let Some(a) = a else { return };
        if c == 13 { self.launch_selected(); return; }
        let cols = Self::group_cols(&self.wins[a]);
        let n = self.wins[a].items.len() as i32;
        match sc {
            3 => self.move_sel(a, 1),
            4 => self.move_sel(a, -1),
            2 => self.move_sel(a, cols),
            1 => self.move_sel(a, -cols),
            5 => { self.wins[a].sel = 0; self.dirty = true; }
            6 if n > 0 => { self.wins[a].sel = n - 1; self.dirty = true; }
            _ => {}
        }
    }

    // ---------------------------------------------------------------- state
    fn desktop_reset(&mut self) {
        for w in self.wins.iter_mut() { w.used = false; }
        self.zord.clear();
        self.menu_open = -1; self.dlg = D_NONE; self.min_sel = -1; self.quit = false; self.press = Press::None; self.drag = None; self.dc_id = -1; self.mbtn = 0;
        self.load_ini(ini::DEFAULT_INI);
        if let Some(b) = self.host.read_file("/progman.ini", 8191) { let t = String::from_utf8_lossy(&b).into_owned(); self.load_ini(&t); }
        self.tile();
        if !self.zord.is_empty() { self.raise_win(0); }                                // Main in front, as in a fresh Windows 3.1
        self.dirty = true;
    }
    /// "active=Main menu=-1 sel=0 dlg=0" (the C host tests' state line).
    pub fn state_line(&self) -> String {
        let a = self.active_win();
        format!("active={} menu={} sel={} dlg={}", match a { Some(a) if self.have_focus => self.wins[a].title.as_str(), _ => "-" },
                self.menu_open, self.menu_sel, self.dlg)
    }
    /// One line per group window, back to front: "Main         group at 0,36 size 320x182 sel=0".
    pub fn group_lines(&self) -> Vec<String> {
        self.zord.iter().map(|&i| {
            let w = &self.wins[i];
            format!("{:<12} group at {},{} size {}x{}{}{} sel={}", w.title, w.x, w.y, w.w, w.h, if w.min { " min" } else { "" }, if w.max { " max" } else { "" }, w.sel)
        }).collect()
    }
    pub fn groups(&self) -> impl Iterator<Item = &Group> { self.zord.iter().map(move |&i| &self.wins[i]) }
    pub fn group(&self, title: &str) -> Option<&Group> { self.find_group(title).map(|i| &self.wins[i]) }
    /// Mouse position the pointer was last seen at (drawn as the arrow).
    pub fn pointer(&self) -> (i32, i32) { (self.mx, self.my) }
}

impl<H: Host> Client for ProgMan<H> {
    fn event(&mut self, gui: &mut dyn Gui, e: &WinEvent) {
        self.now_ms = e.ms;
        match e.ev {
            Event::Key { scan, ch } => self.on_key(scan, ch),
            Event::Mouse { x, y, buttons } => self.on_pointer(x, y, buttons),
            Event::Button { x, y, buttons, .. } => self.on_pointer(x, y, buttons),
            Event::Focus(f) => { self.have_focus = f; self.dirty = true; }
            _ => {}
        }
        let cmds = core::mem::take(&mut self.pending);
        for c in cmds { self.run_command(gui, &c); }
    }
    /// The cursor blink in the Run dialog needs a redraw when the half-second phase flips.
    fn tick(&mut self, gui: &mut dyn Gui) {
        let now = gui.ms();
        if self.dlg == D_RUN && ((now / 500) & 1) != ((self.last_blink / 500) & 1) { self.dirty = true; }
        self.last_blink = now;
        self.now_ms = now.max(self.now_ms);
    }
    fn draw(&mut self, gui: &mut dyn Gui) {
        self.dirty = false;
        if let Some(s) = gui.surface(self.win) { self.paint(s); }
        gui.present_all(self.win);
    }
    fn dirty(&self) -> bool { self.dirty }
    fn done(&self) -> bool { self.quit }
    fn timeout(&self) -> i32 { 100 }
    fn win(&self) -> i32 { self.win }
}
