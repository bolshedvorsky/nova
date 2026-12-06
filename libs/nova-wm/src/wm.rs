//! The window manager and compositor of the GUI service (port of the window half of src/gui/wm.c): windows with
//! client-owned surfaces, z-order and focus, geometry (move, raise, minimise, maximise, border resize), the per-window
//! event queues, the Win 3.1 frames drawn with `nova_gui::Look`, the system menu and the pointer/keyboard router.
//!
//! This file is pure: no firmware, no tasks, no time source of its own (`Wm::now` is set by the service before every
//! call). The service loop, the client tasks and the `NovaGui` table are in `service.rs`. Everything is drawn into a
//! 640x400 logical frame which the kernel scales onto the display.
use alloc::string::String;
use alloc::vec::Vec;
use nova_gui::{ic, Buffer, Look, Surface, C_BLACK, C_DGRAY, C_GRAY, C_NAVY, C_WHITE};
use nova_gui::look::{FR_ACTIVE, FR_DOWN_CLOSE, FR_DOWN_MAX, FR_DOWN_MIN, FR_MAX, FR_MIN, FR_RESTORE, TITLE_H};
use nova_sys::gui::{ev, wf, GuiEvent, GuiInfo, MAXIMIZED, MINIMIZED, NORMAL};

/// Height of the taskbar along the top edge.
pub const TB_H: i32 = 32;
/// The Nova menu: (label, command in Program Manager's convention: `@name` = client window, else console; `-` = separator).
pub const NOVA_ITEMS: [(&str, &str); 16] = [
    ("Files", "@files"), ("Command Prompt", "@terminal"), ("Text Editor", "@edit"), ("Code Editor", "@code"), ("Calculator", "@calc"), ("Clock", "@clock"),
    ("Log Console", "@logwin"), ("Activity Monitor", "@activity"), ("Manual", "@man"), ("-", ""), ("Minesweeper", "@winmine"), ("Realms", "realms"), ("Doom", "doom"), ("Diablo", "diablo"),
    ("-", ""),
    ("Exit Nova", "@exit"),
];
/// Icons on the desktop background: (label, command in the Nova menu's convention). Double click runs the command.
pub const DESKTOP_ICONS: [(&str, &str); 1] = [("Files", "@files")];
const DI_X: i32 = 10;                               // left edge of the icon column
const DI_Y: i32 = TB_H + 10;                        // top of the first icon cell
const DI_W: i32 = 64;
const DI_H: i32 = 58;
const NOVA_BTN: (i32, i32, i32) = (4, 4, 76);          // x, y, w of the Nova button on the taskbar
const NM_W: i32 = 176;
const NM_BANNER: i32 = 22;
const NM_ITEM: i32 = 22;
const NM_SEP: i32 = 6;
pub const GW: i32 = 640;
/// Set in the scan code of a key typed with Alt held (the kernel's `key_poll` hook).
pub use nova_sys::desktop::KEY_ALT as ALT;
const SCAN_F4: u16 = 0x0E;
pub const GH: i32 = 400;
/// Window slots (handles are slot + 1).
pub const MAXW: usize = 24;
/// Events queued per window; a full queue drops the oldest.
pub const EVQ: usize = 64;
/// Smallest client area of a user-resized window.
const MINCW: i32 = 96;
const MINCH: i32 = 48;

pub const E_NOENT: i32 = 2;
pub const E_NOMEM: i32 = 12;
pub const E_NODEV: i32 = 19;
pub const E_INVAL: i32 = 22;

/// One window: frame position (outer), client size, surface, state and event queue.
pub struct Win {
    pub used: bool,
    /// Task index of the creator, -1 = none.
    pub owner: i32,
    pub flags: u32,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub cw: i32,
    pub ch: i32,
    /// Surface: stride GW, GH rows; only cw*ch of it is shown.
    pub pix: Vec<u32>,
    pub state: i32,
    rx: i32, ry: i32, rcw: i32, rch: i32,
    pub icon: i32,
    /// Last focus state told to the client.
    has_focus: bool,
    q: [GuiEvent; EVQ],
    seq: [u32; EVQ],
    qh: usize,
    qn: usize,
}

impl Win {
    fn empty() -> Win {
        Win { used: false, owner: -1, flags: 0, title: String::new(), x: 0, y: 0, cw: 0, ch: 0, pix: Vec::new(), state: NORMAL,
              rx: 0, ry: 0, rcw: 0, rch: 0, icon: ic::PROGRAM, has_focus: false, q: [GuiEvent::default(); EVQ], seq: [0; EVQ], qh: 0, qn: 0 }
    }
    fn framed(&self) -> bool { self.flags & (wf::NOFRAME | wf::FULLSCREEN) == 0 }
    /// Outer width / height of the frame.
    fn fw(&self) -> i32 { if self.framed() { self.cw + 8 } else { self.cw } }
    fn fh(&self) -> i32 { if self.framed() { self.ch + 26 } else { self.ch } }
    /// Top-left of the client area on the desktop.
    fn origin(&self) -> (i32, i32) { if self.framed() { (self.x + 4, self.y + 22) } else { (self.x, self.y) } }
    fn has_min(&self) -> bool { self.flags & wf::NOMIN == 0 }
    fn has_max(&self) -> bool { self.flags & wf::RESIZABLE != 0 }
    fn zone(&self, x: i32, y: i32) -> Zone {
        if !inside(x, y, self.x, self.y, self.fw(), self.fh()) { return Zone::None; }
        if !self.framed() { return Zone::Client; }
        let (tx, ty, tw) = (self.x + 4, self.y + 4, self.cw);
        if inside(x, y, tx, ty, 18, TITLE_H + 1) { return Zone::Sys; }
        let mut right = tx + tw;
        if inside(x, y, right - 18, ty, 18, TITLE_H + 1) { return Zone::Close; }   // the close button at the far right
        right -= 18;
        if self.has_max() { if inside(x, y, right - 18, ty, 18, TITLE_H + 1) { return Zone::Max; } right -= 18; }
        if self.has_min() && inside(x, y, right - 18, ty, 18, TITLE_H + 1) { return Zone::Min; }
        if inside(x, y, tx, ty, tw, TITLE_H + 1) { return Zone::Title; }
        if inside(x, y, self.x + 4, self.y + 22, self.cw, self.ch) { Zone::Client } else { Zone::Frame }
    }
    /// Which borders of a resizable frame is the point on? bit0 left, bit1 right, bit2 top, bit3 bottom.
    fn edge_bits(&self, x: i32, y: i32) -> u32 {
        let mut e = 0;
        if x < self.x + 6 { e |= 1; }
        if x >= self.x + self.fw() - 6 { e |= 2; }
        if y < self.y + 6 { e |= 4; }
        if y >= self.y + self.fh() - 6 { e |= 8; }
        e
    }
    fn sys_enabled(&self, k: usize) -> bool {
        match k {
            0 => self.state != NORMAL,
            1 => self.has_min() && self.state != MINIMIZED,
            2 => self.has_max() && self.state != MAXIMIZED,
            _ => true,
        }
    }
}

/// Where a point is on a window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zone { None, Title, Sys, Min, Max, Close, Client, Frame }

fn inside(x: i32, y: i32, rx: i32, ry: i32, rw: i32, rh: i32) -> bool { x >= rx && y >= ry && x < rx + rw && y < ry + rh }

/// A window button held down (minimise / maximise), until release.
#[derive(Clone, Copy)]
struct Press { win: usize, zone: Zone }

/// A move or border resize in progress.
#[derive(Clone, Copy, Default)]
struct Drag { dx: i32, dy: i32, edges: u32, ox: i32, oy: i32, ow: i32, oh: i32 }

const SYS_ITEMS: [(&str, u8); 4] = [("Restore", b'r'), ("Minimize", b'n'), ("Maximize", b'x'), ("Close", b'c')];

/// What the tests (and `wm_debug_window` of the C service) can see of a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WinDebug { pub title: String, pub x: i32, pub y: i32, pub w: i32, pub h: i32, pub state: i32, pub focused: bool, pub owner: i32, pub flags: u32 }

/// The whole desktop state.
pub struct Wm {
    wins: Vec<Win>,
    /// Z-order, back to front (slot numbers).
    zord: Vec<usize>,
    focus: Option<usize>,
    pub dirty: bool,
    /// A desktop session is running: windows can be created.
    pub session: bool,
    /// Set when the session must end (no graphics any more).
    pub shutting: bool,
    evseq: u32,
    /// Service milliseconds, set by the service before every call (event stamps, double clicks).
    pub now: u32,
    /// Size of the desktop in logical pixels (640x400 unless the platform says otherwise, see `set_desktop`).
    pub gw: i32,
    pub gh: i32,
    /// The composed desktop (`gw` x `gh`).
    pub frame: Buffer,
    mx: i32, my: i32, mbtn: i32,
    press: Option<Press>,
    sys_win: Option<usize>,
    sys_sel: usize,
    dc_t: u32, dc_x: i32, dc_y: i32, dc_id: i32,
    drag: Option<(usize, Drag)>,
    /// Window that gets the pointer until the button is released.
    capture: Option<usize>,
    nova_open: bool,
    nova_sel: Option<usize>,
    /// A Nova menu command chosen by the user, for the service to run (`take_nova_command`).
    nova_cmd: Option<&'static str>,
    /// The selected desktop icon.
    desk_sel: Option<usize>,
}

impl Default for Wm { fn default() -> Self { Wm::new() } }

impl Wm {
    pub fn new() -> Wm {
        Wm {
            wins: (0..MAXW).map(|_| Win::empty()).collect(), zord: Vec::new(), focus: None, dirty: true, session: false, shutting: false,
            evseq: 0, now: 0, gw: GW, gh: GH, frame: Buffer::new(GW, GH), mx: GW / 2, my: GH / 2, mbtn: 0, press: None, sys_win: None, sys_sel: 0,
            dc_t: 0, dc_x: 0, dc_y: 0, dc_id: -1, drag: None, capture: None,
            nova_open: false, nova_sel: None, nova_cmd: None, desk_sel: None,
        }
    }

    /// Resize the desktop (the platform's choice for this theme and screen). Only between sessions: existing windows keep
    /// their old surface stride.
    pub fn set_desktop(&mut self, w: i32, h: i32) {
        let (w, h) = (w.clamp(GW, 4096), h.clamp(GH, 4096));
        if (w, h) == (self.gw, self.gh) { return; }
        self.gw = w; self.gh = h; self.frame = Buffer::new(w, h);
        self.mx = w / 2; self.my = h / 2; self.dirty = true;
    }

    /// The usable desktop height (below the taskbar).
    pub fn work_h(&self) -> i32 { self.gh - TB_H }

    /// Forget every window and all interaction state (start of a session).
    pub fn reset(&mut self) {
        for w in self.wins.iter_mut() { w.used = false; w.pix = Vec::new(); }
        self.zord.clear();
        self.focus = None; self.dirty = true; self.shutting = false; self.press = None; self.sys_win = None;
        self.capture = None; self.drag = None; self.dc_id = -1; self.mbtn = 0; self.mx = self.gw / 2; self.my = self.gh / 2;
        self.nova_open = false; self.nova_sel = None; self.nova_cmd = None; self.desk_sel = None;
    }

    fn win_of(&self, h: i32) -> Option<usize> {
        if h >= 1 && (h as usize) <= MAXW && self.wins[h as usize - 1].used { Some(h as usize - 1) } else { None }
    }
    pub fn win(&self, h: i32) -> Option<&Win> { self.win_of(h).map(|i| &self.wins[i]) }
    pub fn used(&self, slot: usize) -> bool { self.wins[slot].used }

    // ---- events
    /// Queue an event for a window. Pointer moves are coalesced (only the latest matters); a full queue drops the oldest.
    fn post(&mut self, wi: usize, kind: i32, a: i32, b: i32, c: i32, d: i32) {
        let (now, win) = (self.now, wi as i32 + 1);
        self.evseq = self.evseq.wrapping_add(1);
        let seq = self.evseq;
        let w = &mut self.wins[wi];
        let last = (w.qh + w.qn + EVQ - 1) % EVQ;
        let i = if kind == ev::MOUSE && w.qn > 0 && w.q[last].kind == ev::MOUSE { last } else {
            if w.qn == EVQ { w.qh = (w.qh + 1) % EVQ; w.qn -= 1; }
            let i = (w.qh + w.qn) % EVQ;
            w.seq[i] = seq; w.qn += 1; i
        };
        w.q[i] = GuiEvent { kind, win, a, b, c, d, ms: now };
    }
    /// Oldest queued event over all windows of one task.
    pub fn pop_for(&mut self, owner: i32) -> Option<GuiEvent> {
        let mut best: Option<usize> = None;
        for i in 0..MAXW {
            let w = &self.wins[i];
            if !w.used || w.owner != owner || w.qn == 0 { continue; }
            if best.map_or(true, |b| (w.seq[w.qh].wrapping_sub(self.wins[b].seq[self.wins[b].qh]) as i32) < 0) { best = Some(i); }
        }
        let w = &mut self.wins[best?];
        let e = w.q[w.qh];
        w.qh = (w.qh + 1) % EVQ; w.qn -= 1;
        Some(e)
    }
    /// How many windows does a task own?
    pub fn window_count(&self) -> usize { self.wins.iter().filter(|w| w.used).count() }
    pub fn count_owned(&self, owner: i32) -> usize { self.wins.iter().filter(|w| w.used && w.owner == owner).count() }

    // ---- z-order and focus
    fn unlink_z(&mut self, i: usize) { self.zord.retain(|&z| z != i); }
    fn raise_win(&mut self, i: usize) {
        if self.wins[i].flags & wf::DESKTOP != 0 { self.focus = Some(i); self.dirty = true; return; }   // the desktop layer stays at the bottom
        self.unlink_z(i); self.zord.push(i); self.focus = Some(i); self.dirty = true;
    }
    fn active_win(&self) -> Option<usize> {
        if let Some(f) = self.focus { if self.wins[f].used && self.wins[f].state != MINIMIZED { return Some(f); } }
        self.zord.iter().rev().copied().find(|&z| self.wins[z].state != MINIMIZED)
    }
    fn fullscreen_win(&self) -> Option<usize> {
        self.zord.iter().rev().copied().find(|&z| self.wins[z].flags & wf::FULLSCREEN != 0 && self.wins[z].state != MINIMIZED)
    }
    /// Tell windows whose focus state changed (focus follows `active_win`).
    pub fn sync_focus(&mut self) {
        let a = self.active_win();
        for i in 0..MAXW {
            if !self.wins[i].used { continue; }
            let want = Some(i) == a;
            if want != self.wins[i].has_focus { self.wins[i].has_focus = want; self.post(i, ev::FOCUS, want as i32, 0, 0, 0); self.dirty = true; }
        }
    }

    // ---- geometry
    fn hit_window(&self, x: i32, y: i32) -> Option<(usize, Zone)> {
        for &i in self.zord.iter().rev() {
            if self.wins[i].state == MINIMIZED { continue; }
            let z = self.wins[i].zone(x, y);
            if z != Zone::None { return Some((i, z)); }
        }
        None
    }
    /// Keep the frame on the screen.
    fn clamp_pos(&mut self, i: usize) {
        let w = &mut self.wins[i];
        let (fw, fh) = (w.fw(), w.fh());
        if w.x > self.gw - fw { w.x = self.gw - fw; }
        if w.y > self.gh - fh { w.y = self.gh - fh; }
        if w.x < 0 { w.x = 0; }
        let miny = if w.flags & wf::FULLSCREEN != 0 { 0 } else { TB_H };
        if w.y < miny { w.y = miny; }
    }
    fn set_client_size(&mut self, i: usize, cw: i32, ch: i32) {
        let (cw, ch) = (cw.clamp(1, self.gw), ch.clamp(1, self.gh));      // fullscreen windows may use the whole screen
        let w = &mut self.wins[i];
        if cw == w.cw && ch == w.ch { return; }
        w.cw = cw; w.ch = ch;
        self.post(i, ev::RESIZE, cw, ch, 0, 0); self.dirty = true;
    }
    pub fn set_state(&mut self, i: usize, st: i32) {
        if st == self.wins[i].state { return; }
        let (has_max, has_min) = (self.wins[i].has_max(), self.wins[i].has_min());
        if st == MAXIMIZED && has_max {
            let w = &mut self.wins[i];
            if w.state == NORMAL { w.rx = w.x; w.ry = w.y; w.rcw = w.cw; w.rch = w.ch; }
            w.state = MAXIMIZED; w.x = 0; w.y = TB_H;
            self.set_client_size(i, self.gw - 8, self.gh - TB_H - 26);
        } else if st == NORMAL {
            if self.wins[i].state == MAXIMIZED {
                let (rx, ry, rcw, rch) = { let w = &self.wins[i]; (w.rx, w.ry, w.rcw, w.rch) };
                self.wins[i].x = rx; self.wins[i].y = ry;
                self.set_client_size(i, rcw, rch);
            }
            self.wins[i].state = NORMAL; self.raise_win(i);
        } else if st == MINIMIZED && has_min { self.wins[i].state = MINIMIZED; }
        self.dirty = true; self.sync_focus();
    }

    // ---- window lifetime
    fn free_win(&mut self, i: usize) {
        let w = &mut self.wins[i];
        w.pix = Vec::new(); w.used = false;
        self.unlink_z(i);
        if self.focus == Some(i) { self.focus = None; }
        if self.sys_win == Some(i) { self.sys_win = None; }
        if self.capture == Some(i) { self.capture = None; }
        if self.drag.map_or(false, |d| d.0 == i) { self.drag = None; }
        if matches!(self.press, Some(p) if p.win == i) { self.press = None; }
        self.dirty = true;
    }
    /// Free every window of a finished task.
    pub fn free_owned(&mut self, owner: i32) {
        for i in 0..MAXW {
            if self.wins[i].used && self.wins[i].owner == owner {
                wm_log!(Debug, "window {} (\"{}\") closed with its client", i + 1, self.wins[i].title);
                self.free_win(i);
            }
        }
        self.sync_focus();
    }
    pub fn free_all(&mut self) { for i in 0..MAXW { if self.wins[i].used { self.free_win(i); } } }

    pub fn api_create(&mut self, owner: i32, title: &str, cw: i32, ch: i32, flags: u32) -> i32 {
        let (mut cw, mut ch, mut flags) = (cw, ch, flags);
        if !self.session { return -E_NODEV; }
        if flags & wf::FULLSCREEN != 0 { cw = self.gw; ch = self.gh; flags |= wf::NOFRAME; }
        let maxh = if flags & wf::FULLSCREEN != 0 { self.gh } else { self.gh - TB_H };
        if cw < 1 || ch < 1 || cw > self.gw || ch > maxh { return -E_INVAL; }
        let Some(i) = (0..MAXW).find(|&i| !self.wins[i].used) else {
            wm_log!(Warn, "window \"{}\" refused: no free window slot", title);
            return -E_NOMEM;
        };
        let mut pix: Vec<u32> = Vec::new();
        if pix.try_reserve_exact((self.gw * self.gh) as usize).is_err() { return -E_NOMEM; }
        pix.resize((self.gw * self.gh) as usize, C_GRAY);
        let n = self.wins.iter().filter(|w| w.used && w.framed()).count() as i32;
        let w = &mut self.wins[i];
        *w = Win { used: true, owner, flags, title: clip_title(title), cw, ch, pix, state: NORMAL, icon: ic::PROGRAM, ..Win::empty() };
        let at = if flags & (wf::DESKTOP | wf::NOFRAME) != 0 { 0 } else { 40 + (n % 8) * 22 };
        w.x = at; w.y = at;
        self.clamp_pos(i);
        if flags & wf::DESKTOP != 0 { self.zord.insert(0, i); if self.focus.is_none() { self.focus = Some(i); } }
        else { self.zord.push(i); self.focus = Some(i); }
        self.dirty = true; self.sync_focus();
        wm_log!(Debug, "window {} created: \"{}\" {}x{} flags 0x{:x}, owner task {}", i + 1, self.wins[i].title, cw, ch, flags, owner);
        i as i32 + 1
    }
    pub fn api_destroy(&mut self, h: i32) -> i32 {
        let Some(i) = self.win_of(h) else { return -E_INVAL };
        wm_log!(Debug, "window {} (\"{}\") destroyed", h, self.wins[i].title);
        self.free_win(i); self.sync_focus(); 0
    }
    /// (pixels, width, height, stride) of a window's surface.
    pub fn api_surface(&mut self, h: i32) -> Result<(*mut u32, i32, i32, i32), i32> {
        let Some(i) = self.win_of(h) else { return Err(-E_INVAL) };
        let w = &mut self.wins[i];
        Ok((w.pix.as_mut_ptr(), w.cw, w.ch, self.gw))
    }
    pub fn api_present(&mut self, h: i32) -> i32 {
        if self.win_of(h).is_none() { return -E_INVAL; }
        self.dirty = true; 0
    }
    pub fn api_set_title(&mut self, h: i32, t: &str) -> i32 {
        let Some(i) = self.win_of(h) else { return -E_INVAL };
        self.wins[i].title = clip_title(t); self.dirty = true; 0
    }
    pub fn api_set_icon(&mut self, h: i32, icon: i32) -> i32 { match self.win_of(h) { Some(i) => { self.wins[i].icon = icon; 0 } None => -E_INVAL } }
    pub fn api_move(&mut self, h: i32, x: i32, y: i32) -> i32 {
        let Some(i) = self.win_of(h) else { return -E_INVAL };
        self.wins[i].x = x; self.wins[i].y = y; self.clamp_pos(i); self.dirty = true; 0
    }
    pub fn api_resize(&mut self, h: i32, cw: i32, ch: i32) -> i32 {
        let Some(i) = self.win_of(h) else { return -E_INVAL };
        self.set_client_size(i, cw, ch); self.clamp_pos(i); 0
    }
    pub fn api_raise(&mut self, h: i32) -> i32 {
        let Some(i) = self.win_of(h) else { return -E_INVAL };
        self.raise_win(i); self.sync_focus(); 0
    }
    pub fn api_set_state(&mut self, h: i32, st: i32) -> i32 { match self.win_of(h) { Some(i) => { self.set_state(i, st); 0 } None => -E_INVAL } }
    pub fn api_get_info(&self, h: i32) -> Result<GuiInfo, i32> {
        let Some(i) = self.win_of(h) else { return Err(-E_INVAL) };
        let w = &self.wins[i];
        let (x, y) = w.origin();
        Ok(GuiInfo { x, y, width: w.cw, height: w.ch, flags: w.flags, state: w.state, focused: (Some(i) == self.active_win()) as i32 })
    }
    pub fn api_fullscreen(&mut self, h: i32, on: bool) -> i32 {
        let Some(i) = self.win_of(h) else { return -E_INVAL };
        let is = self.wins[i].flags & wf::FULLSCREEN != 0;
        if on && !is {
            let w = &mut self.wins[i];
            w.rx = w.x; w.ry = w.y; w.rcw = w.cw; w.rch = w.ch;
            w.flags |= wf::FULLSCREEN; w.x = 0; w.y = 0;
            self.set_client_size(i, self.gw, self.gh); self.raise_win(i);
        } else if !on && is {
            let (rx, ry, rcw, rch) = { let w = &mut self.wins[i]; w.flags &= !wf::FULLSCREEN; (w.rx, w.ry, w.rcw, w.rch) };
            self.wins[i].x = rx; self.wins[i].y = ry;
            self.set_client_size(i, rcw, rch);
        }
        self.dirty = true; self.sync_focus(); 0
    }
    /// A second launch of a single-instance program: show its windows (restore + raise).
    pub fn show_owned(&mut self, owner: i32) {
        for k in 0..MAXW { if self.wins[k].used && self.wins[k].owner == owner { self.wins[k].state = NORMAL; self.raise_win(k); } }
        self.sync_focus();
    }
    /// Ask every window to close (the desktop is going away).
    pub fn request_close_all(&mut self) { for i in 0..MAXW { if self.wins[i].used { self.request_close(i); } } }
    fn request_close(&mut self, i: usize) { self.post(i, ev::CLOSE, 0, 0, 0, 0); }
    /// Back from the text console: forget interaction state that cannot have survived.
    pub fn after_console(&mut self) { self.press = None; self.mbtn = 0; self.capture = None; self.drag = None; self.sys_win = None; self.dirty = true; }

    // ---- drawing
    fn btn_down(&self, wi: usize, zone: Zone) -> bool {
        matches!(self.press, Some(p) if p.win == wi && p.zone == zone) && self.wins[wi].zone(self.mx, self.my) == zone
    }
    fn draw_window(&mut self, i: usize, active: bool) {
        let fl = { let w = &self.wins[i];
            (if active { FR_ACTIVE } else { 0 }) | (if w.has_min() { FR_MIN } else { 0 }) | (if w.has_max() { FR_MAX } else { 0 })
            | (if w.state == MAXIMIZED { FR_RESTORE } else { 0 }) | (if self.btn_down(i, Zone::Min) { FR_DOWN_MIN } else { 0 })
            | (if self.btn_down(i, Zone::Max) { FR_DOWN_MAX } else { 0 }) | (if self.btn_down(i, Zone::Close) { FR_DOWN_CLOSE } else { 0 }) };
        let w = &self.wins[i];
        if w.framed() { self.frame.frame(w.x, w.y, w.fw(), w.fh(), &w.title, fl); }
        let (ox, oy) = w.origin();
        self.frame.blit(ox, oy, &w.pix, w.cw, w.ch, self.gw as usize);
    }
    fn sys_rect(&self, sw: usize) -> (i32, i32, i32, i32) { (self.wins[sw].x + 4, self.wins[sw].y + 22, 104, 4 + 4 * 18) }
    fn draw_sysmenu(&mut self, sw: usize) {
        let (px, py, pw, ph) = self.sys_rect(sw);
        self.frame.rect(px, py, pw, ph, C_WHITE); self.frame.frame_box(px, py, pw, ph, C_BLACK);
        for k in 0..4 {
            let y = py + 2 + k as i32 * 18;
            let (sel, ok) = (k == self.sys_sel, self.wins[sw].sys_enabled(k));
            let fg = if sel { C_WHITE } else if ok { C_BLACK } else { C_DGRAY };
            if sel { self.frame.rect(px + 1, y, pw - 2, 18, C_NAVY); }
            self.frame.ui_text(px + 12, y + 4, SYS_ITEMS[k].0, fg);
        }
    }
    /// Compose the desktop into `frame`: all windows back to front, minimised icons, menu, pointer. A full-screen window
    /// is shown alone.
    pub fn compose(&mut self) {
        if let Some(fs) = self.fullscreen_win() { self.draw_window(fs, true); return; }
        let a = self.active_win();
        {
            for y in 0..self.gh { let c = nova_gui::theme::desktop_at(y, self.gh); self.frame.hline(0, y, self.gw, c); }
        }
        self.draw_desktop_icons();
        for j in 0..self.zord.len() {
            let i = self.zord[j];
            if self.wins[i].state != MINIMIZED { self.draw_window(i, Some(i) == a); }
        }
        if let Some(sw) = self.sys_win { self.draw_sysmenu(sw); }
        self.draw_taskbar();
        nova_gui::theme::recolor(self.frame.data_mut());
        let (mx, my) = (self.mx, self.my);
        self.frame.cursor(mx, my);
    }


    // ---- icons on the desktop background
    fn desktop_icon_at(&self, x: i32, y: i32) -> Option<usize> {
        (0..DESKTOP_ICONS.len()).find(|&k| inside(x, y, DI_X, DI_Y + k as i32 * DI_H, DI_W, DI_H))
    }
    /// A 32x32 folder icon (original art): a manila folder with a paper edge and a small magnifier mark.
    fn draw_files_icon(&mut self, x: i32, y: i32) {
        const K: u32 = 0x000000;
        self.frame.rect(x + 1, y + 6, 12, 5, 0xC8A000);   // the tab
        self.frame.frame_box(x + 1, y + 6, 12, 5, K);
        self.frame.rect(x + 1, y + 9, 30, 21, 0xE8C838);  // the back
        self.frame.frame_box(x + 1, y + 9, 30, 21, K);
        self.frame.rect(x + 4, y + 12, 24, 5, 0xFFFFFF);  // the paper edge
        self.frame.frame_box(x + 4, y + 12, 24, 5, 0x808080);
        self.frame.rect(x + 1, y + 15, 30, 15, 0xFFE860); // the front
        self.frame.frame_box(x + 1, y + 15, 30, 15, K);
        self.frame.hline(x + 2, y + 16, 28, 0xFFF8B0);
        self.frame.circle(x + 21, y + 22, 3, 0x404040);   // the magnifier on the front
        self.frame.line(x + 23, y + 24, x + 27, y + 28, 0x404040);
    }
    fn draw_desktop_icons(&mut self) {
        use nova_gui::surface::ui_text_w;
        for (k, (label, _)) in DESKTOP_ICONS.iter().enumerate() {
            let (cx, cy) = (DI_X, DI_Y + k as i32 * DI_H);
            self.draw_files_icon(cx + (DI_W - 32) / 2, cy);
            let (tw, ty) = (ui_text_w(label), cy + 38);
            let tx = cx + (DI_W - tw) / 2;
            if self.desk_sel == Some(k) { self.frame.rect(tx - 2, ty - 3, tw + 4, 16, nova_gui::theme::W_TITLE_L); }
            else { self.frame.ui_text(tx + 1, ty + 1, label, 0x000000); }
            self.frame.ui_text(tx, ty, label, 0xFFFFFF);
        }
    }

    // ---- taskbar and Nova menu (Windows 2000 theme)
    /// The taskbar buttons: (window slot, x, width), left to right after the Nova button.
    fn taskbar_buttons(&self) -> Vec<(usize, i32, i32)> {
        let list: Vec<usize> = (0..MAXW).filter(|&i| self.wins[i].used && self.wins[i].framed() && self.wins[i].flags & wf::DESKTOP == 0).collect();
        if list.is_empty() { return Vec::new(); }
        let x0 = NOVA_BTN.0 + NOVA_BTN.2 + 8;
        let bw = ((self.gw - x0 - 4) / list.len() as i32 - 4).clamp(20, 200);
        list.iter().enumerate().map(|(k, &i)| (i, x0 + k as i32 * (bw + 4), bw)).collect()
    }
    fn nova_menu_rect(&self) -> (i32, i32, i32, i32) {
        let h: i32 = NOVA_ITEMS.iter().map(|(l, _)| if *l == "-" { NM_SEP } else { NM_ITEM }).sum::<i32>() + 6;
        (NOVA_BTN.0, TB_H, NM_W, h)
    }
    /// The menu item under (x, y), None on separators and outside the menu.
    fn nova_item_at(&self, x: i32, y: i32) -> Option<usize> {
        let (mx, my, mw, mh) = self.nova_menu_rect();
        if !inside(x, y, mx + NM_BANNER + 2, my + 3, mw - NM_BANNER - 4, mh - 6) { return None; }
        let mut iy = my + 3;
        for (k, (l, _)) in NOVA_ITEMS.iter().enumerate() {
            let h = if *l == "-" { NM_SEP } else { NM_ITEM };
            if y >= iy && y < iy + h { return if *l == "-" { None } else { Some(k) }; }
            iy += h;
        }
        None
    }
    fn draw_taskbar(&mut self) {
        use nova_gui::theme::{W_FACE, W_HILIGHT, W_TITLE_L};
        use nova_gui::surface::ui_text_w;
        let (gw, th) = (self.gw, TB_H);
        let a = self.active_win();
        self.frame.rect(0, 0, gw, th, W_FACE);
        self.frame.hline(0, th - 1, gw, nova_gui::theme::W_BORDER);
        // the Nova button: a blue disc with an N, and the name
        let (bx, by, bw) = NOVA_BTN;
        let bh = th - 9;
        self.frame.rect(bx, by, bw, bh, if self.nova_open { 0xDCDCDC } else { W_FACE });
        self.frame.w2k_edge(bx, by, bw, bh, !self.nova_open);
        let o = self.nova_open as i32;
        self.frame.rect(bx + 8 + o, by + 3 + o, 16, bh - 6, W_TITLE_L);
        self.frame.ui_text_bold(bx + 12 + o, by + bh / 2 - 5 + o, "N", 0xFFFFFF);
        self.frame.ui_text_bold(bx + 30 + o, by + bh / 2 - 5 + o, "Nova", 0x000000);
        self.frame.vline(bx + bw + 3, by + 2, bh - 4, nova_gui::theme::W_BORDER);
        // one button per window
        for (i, x, w) in self.taskbar_buttons() {
            let on = a == Some(i) && self.wins[i].state != MINIMIZED;
            self.frame.rect(x, by, w, bh, if on { W_HILIGHT } else { W_FACE });
            self.frame.w2k_edge(x, by, w, bh, !on);
            if on { self.frame.rect(x + 1, by + bh - 3, w - 2, 2, W_TITLE_L); }
            let d = on as i32;
            let mut t = String::from(self.wins[i].title.as_str());
            while !t.is_empty() && ui_text_w(&t) > w - 20 { t.pop(); }
            if on { self.frame.ui_text_bold(x + 10 + d, by + bh / 2 - 5 + d, &t, 0x000000); } else { self.frame.ui_text(x + 10, by + bh / 2 - 5, &t, 0x000000); }
        }
        if self.nova_open { self.draw_nova_menu(); }
    }
    fn draw_nova_menu(&mut self) {
        use nova_gui::theme::{blend, W_FACE, W_TITLE_L, W_DESKTOP};
        let (mx, my, mw, mh) = self.nova_menu_rect();
        self.frame.rect(mx, my, mw, mh, W_FACE);
        self.frame.w2k_edge(mx, my, mw, mh, true);
        for r in 0..mh - 6 { let al = (r * 255 / (mh - 7).max(1)) as u32; self.frame.hline(mx + 3, my + 3 + r, NM_BANNER, blend(W_TITLE_L, W_DESKTOP, al)); }
        let mut iy = my + 3;
        for (k, (label, _)) in NOVA_ITEMS.iter().enumerate() {
            if *label == "-" {
                self.frame.hline(mx + NM_BANNER + 6, iy + 2, mw - NM_BANNER - 12, nova_gui::theme::W_BORDER);
                iy += NM_SEP; continue;
            }
            let sel = self.nova_sel == Some(k);
            if sel { self.frame.rect(mx + NM_BANNER + 2, iy, mw - NM_BANNER - 4, NM_ITEM, W_TITLE_L); }
            self.frame.ui_text(mx + NM_BANNER + 10, iy + (NM_ITEM - 10) / 2, label, if sel { 0xFFFFFF } else { 0x000000 });
            iy += NM_ITEM;
        }
    }
    /// A press with the taskbar or the open Nova menu involved; true when it was consumed.
    fn taskbar_press(&mut self, x: i32, y: i32) -> bool {
        if self.nova_open {
            self.nova_open = false; self.dirty = true;
            if let Some(k) = self.nova_item_at(x, y) { self.nova_cmd = Some(NOVA_ITEMS[k].1); return true; }
            let (bx, by, bw) = NOVA_BTN;
            let (mx, my, mw, mh) = self.nova_menu_rect();
            return inside(x, y, bx, by, bw, TB_H - 8) || inside(x, y, mx, my, mw, mh) || y < TB_H;   // the button toggles; a click elsewhere only closes
        }
        if y >= TB_H { return false; }
        self.dirty = true;
        let (bx, by, bw) = NOVA_BTN;
        if inside(x, y, bx, by, bw, TB_H - 8) { self.nova_open = true; self.nova_sel = None; return true; }
        for (i, bx, bw) in self.taskbar_buttons() {
            if inside(x, y, bx, NOVA_BTN.1, bw, TB_H - 8) {
                if self.wins[i].state == MINIMIZED { self.set_state(i, NORMAL); self.raise_win(i); }
                else if self.active_win() == Some(i) { if self.wins[i].has_min() { self.set_state(i, MINIMIZED); } }
                else { self.raise_win(i); }
                self.sync_focus();
                return true;
            }
        }
        true
    }
    /// The command the user chose in the Nova menu since the last call (the service runs it).
    pub fn take_nova_command(&mut self) -> Option<&'static str> { self.nova_cmd.take() }

    // ---- window commands from the user (frame buttons, system menu)
    fn sys_do(&mut self, k: usize) {
        let Some(wi) = self.sys_win.take() else { return };
        self.dirty = true;
        if !self.wins[wi].sys_enabled(k) { return; }
        match k { 0 => self.set_state(wi, NORMAL), 1 => self.set_state(wi, MINIMIZED), 2 => self.set_state(wi, MAXIMIZED), _ => self.request_close(wi) }
    }

    // ---- pointer
    /// A second click on the same thing, close in time and place?
    fn is_double(&mut self, id: i32, x: i32, y: i32) -> bool {
        let (dx, dy) = ((x - self.dc_x).abs(), (y - self.dc_y).abs());
        let dbl = id == self.dc_id && self.now.wrapping_sub(self.dc_t) < 400 && dx < 4 && dy < 4;
        self.dc_id = if dbl { -1 } else { id };
        self.dc_t = self.now; self.dc_x = x; self.dc_y = y;
        dbl
    }
    fn to_client(&self, i: usize, x: i32, y: i32) -> (i32, i32) { let (ox, oy) = self.wins[i].origin(); (x - ox, y - oy) }
    fn send_button(&mut self, i: usize, x: i32, y: i32, b: i32, changed: i32) { let (cx, cy) = self.to_client(i, x, y); self.post(i, ev::BUTTON, cx, cy, b, changed); }
    fn send_move(&mut self, i: usize, x: i32, y: i32, b: i32) { let (cx, cy) = self.to_client(i, x, y); self.post(i, ev::MOUSE, cx, cy, b, 0); }

    fn drag_resize(&mut self, i: usize, d: Drag, x: i32, y: i32) {
        let (mut nx, mut ny, mut nw, mut nh, dx, dy) = (d.ox, d.oy, d.ow, d.oh, x - d.dx, y - d.dy);
        if d.edges & 2 != 0 { nw += dx; }
        if d.edges & 1 != 0 { nw -= dx; nx += dx; }
        if d.edges & 8 != 0 { nh += dy; }
        if d.edges & 4 != 0 { nh -= dy; ny += dy; }
        if nw < MINCW + 8 { if d.edges & 1 != 0 { nx -= MINCW + 8 - nw; } nw = MINCW + 8; }
        if nh < MINCH + 26 { if d.edges & 4 != 0 { ny -= MINCH + 26 - nh; } nh = MINCH + 26; }
        self.wins[i].x = nx; self.wins[i].y = ny;
        self.set_client_size(i, nw - 8, nh - 26);
        self.clamp_pos(i); self.dirty = true;
    }
    fn press_in_window(&mut self, wi: usize, zone: Zone, x: i32, y: i32) {
        self.raise_win(wi);
        match zone {
            Zone::Title => {
                if self.wins[wi].has_max() && self.is_double(2000 + wi as i32, x, y) {
                    let st = if self.wins[wi].state == MAXIMIZED { NORMAL } else { MAXIMIZED };
                    self.set_state(wi, st);
                } else if self.wins[wi].state == NORMAL {
                    self.drag = Some((wi, Drag { dx: x - self.wins[wi].x, dy: y - self.wins[wi].y, ..Drag::default() }));
                }
            }
            Zone::Sys => { if self.is_double(3000 + wi as i32, x, y) { self.request_close(wi); } else { self.sys_win = Some(wi); self.sys_sel = 0; } }
            Zone::Min | Zone::Max | Zone::Close => self.press = Some(Press { win: wi, zone }),
            Zone::Client => { self.capture = Some(wi); self.send_button(wi, x, y, 1, 1); }
            Zone::Frame if self.wins[wi].has_max() && self.wins[wi].state == NORMAL => {
                let e = self.wins[wi].edge_bits(x, y);
                if e != 0 { let w = &self.wins[wi]; self.drag = Some((wi, Drag { dx: x, dy: y, edges: e, ox: w.x, oy: w.y, ow: w.fw(), oh: w.fh() })); }
            }
            _ => {}
        }
        self.dirty = true; self.sync_focus();
    }
    fn on_press(&mut self, x: i32, y: i32) {
        if let Some(sw) = self.sys_win {                       // the system menu is modal: pick an item or dismiss it
            let (px, py, pw, ph) = self.sys_rect(sw);
            if self.wins[sw].zone(x, y) == Zone::Sys && self.is_double(3000 + sw as i32, x, y) {   // double click on the gadget closes
                self.sys_win = None; self.request_close(sw); self.dirty = true; return;
            }
            if inside(x, y, px, py, pw, ph) { let k = (y - py - 2) / 18; self.sys_do(if k < 4 { k.max(0) as usize } else { 3 }); }
            else { self.sys_win = None; self.dirty = true; }
            return;
        }
        if self.taskbar_press(x, y) { return; }
        if let Some((wi, zone)) = self.hit_window(x, y) { self.desk_sel = None; self.press_in_window(wi, zone, x, y); return; }
        // the bare desktop: icons select on a click and run on a double click
        if let Some(k) = self.desktop_icon_at(x, y) {
            if self.is_double(5000 + k as i32, x, y) { self.desk_sel = None; self.nova_cmd = Some(DESKTOP_ICONS[k].1); }
            else { self.desk_sel = Some(k); }
            self.dirty = true;
        } else if self.desk_sel.take().is_some() { self.dirty = true; }
    }
    fn on_release(&mut self, x: i32, y: i32) {
        let p = self.press.take();
        self.drag = None; self.dirty = true;
        if let Some(c) = self.capture.take() { if self.wins[c].used { self.send_button(c, x, y, 0, 1); } }
        if let Some(p) = p {
            if self.wins[p.win].used && self.wins[p.win].zone(x, y) == p.zone {
                if p.zone == Zone::Min { self.set_state(p.win, MINIMIZED); }
                else if p.zone == Zone::Close { self.request_close(p.win); }
                else { let st = if self.wins[p.win].state == MAXIMIZED { NORMAL } else { MAXIMIZED }; self.set_state(p.win, st); }
            }
        }
    }
    fn on_move(&mut self, x: i32, y: i32) {
        if self.nova_open { let k = self.nova_item_at(x, y); if k != self.nova_sel { self.nova_sel = k; self.dirty = true; } return; }
        if let Some(sw) = self.sys_win {
            let (px, py, pw, ph) = self.sys_rect(sw);
            if inside(x, y, px, py, pw, ph) { self.sys_sel = ((y - py - 2) / 18).clamp(0, 3) as usize; self.dirty = true; }
            return;
        }
        if let Some((wi, d)) = self.drag {
            if d.edges != 0 { self.drag_resize(wi, d, x, y); }
            else { self.wins[wi].x = x - d.dx; self.wins[wi].y = y - d.dy; self.clamp_pos(wi); self.dirty = true; }
            return;
        }
        let b = self.mbtn;
        if let Some(c) = self.capture { if self.wins[c].used { self.send_move(c, x, y, b); } return; }
        if let Some((wi, Zone::Client)) = self.hit_window(x, y) { self.send_move(wi, x, y, b); }
    }
    /// A new pointer state: logical pixels and the button mask (bit0 left, bit1 right).
    pub fn on_pointer(&mut self, x: i32, y: i32, b: i32) {
        let (old, moved) = (self.mbtn, x != self.mx || y != self.my);
        self.mx = x; self.my = y; self.mbtn = b;
        if let Some(fs) = self.fullscreen_win() {              // exclusive window: everything goes to it, in screen coordinates
            if moved { self.send_move(fs, x, y, b); }
            if (b ^ old) & 3 != 0 { self.send_button(fs, x, y, b, (b ^ old) & 3); }
            return;
        }
        // only a real change repaints: an idle tablet is polled every iteration and must not keep the desktop busy
        if moved || b != old || self.press.is_some() { self.dirty = true; }
        if moved || matches!(self.press, Some(p) if p.zone != Zone::None) { self.on_move(x, y); }
        if b & 1 != 0 && old & 1 == 0 { self.on_press(x, y); }
        else if b & 1 == 0 && old & 1 != 0 { self.on_release(x, y); }
        else if (b ^ old) & 2 != 0 {                           // right button: a plain button event for the window under the pointer
            let wi = self.capture.or_else(|| self.hit_window(x, y).map(|h| h.0));
            if let Some(wi) = wi { if self.wins[wi].used { self.send_button(wi, x, y, b, 2); } }
        }
    }

    /// The wheel turned: to the full-screen or capturing window, else the one under the pointer when over its client area.
    pub fn on_wheel(&mut self, notches: i32) {
        let (x, y) = (self.mx, self.my);
        let target = self.fullscreen_win().or(self.capture).or_else(|| match self.hit_window(x, y) { Some((wi, Zone::Client)) => Some(wi), _ => None });
        if let Some(wi) = target {
            if self.wins[wi].used { let (cx, cy) = self.to_client(wi, x, y); self.post(wi, ev::WHEEL, cx, cy, notches, 0); }
        }
    }

    // ---- keyboard
    fn key_sysmenu(&mut self, sc: u16, c: u16) {
        if sc == 0x17 { self.sys_win = None; self.dirty = true; return; }
        if sc == 2 { self.sys_sel = (self.sys_sel + 1) % 4; }
        else if sc == 1 { self.sys_sel = (self.sys_sel + 3) % 4; }
        else if c == 13 || c == 10 { self.sys_do(self.sys_sel); return; }
        self.dirty = true;
    }
    /// A key goes to the full-screen window, else to the active one (or the system menu while it is open).
    pub fn on_key(&mut self, sc: u16, c: u16) {
        let (alt, sc) = (sc & ALT != 0, sc & !ALT);
        if alt && (sc == SCAN_F4 || c == 32) {                  // Alt+F4 closes, Alt+Space opens the system menu
            let Some(w) = self.fullscreen_win().or_else(|| self.active_win()) else { return };
            self.nova_open = false; self.dirty = true;
            if sc == SCAN_F4 { self.sys_win = None; self.request_close(w); }
            else if self.wins[w].framed() { self.sys_win = Some(w); self.sys_sel = 0; }
            return;
        }
        if self.sys_win.is_some() { self.key_sysmenu(sc, c); return; }
        let a = self.fullscreen_win().or_else(|| self.active_win());
        if let Some(a) = a { self.post(a, ev::KEY, sc as i32, c as i32, 0, 0); }
    }

    // ---- test support
    /// The i-th window from the back of the z-order (the C service's `wm_debug_window`).
    pub fn debug_window(&self, i: usize) -> Option<WinDebug> {
        let &s = self.zord.get(i)?;
        let w = &self.wins[s];
        Some(WinDebug { title: w.title.clone(), x: w.x, y: w.y, w: w.cw, h: w.ch, state: w.state, focused: Some(s) == self.active_win(), owner: w.owner, flags: w.flags })
    }
    pub fn has_sysmenu(&self) -> bool { self.sys_win.is_some() }
}

/// Titles are at most 39 bytes (the C service's `char title[40]`), cut on a character boundary.
fn clip_title(t: &str) -> String {
    let mut end = t.len().min(39);
    while !t.is_char_boundary(end) { end -= 1; }
    String::from(&t[..end])
}

#[cfg(test)]
mod tests;
