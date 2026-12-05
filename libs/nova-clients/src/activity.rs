//! Activity Monitor (apps/activity): the running tasks and what they use. One row per task from the GUI service's
//! `proc_info` (row 0 is the kernel: desktop and shell), four tabs like the macOS monitor: CPU, Memory, Disk, Network.
//! Rates are differences between two samples taken half a second apart; the graph below the table keeps the last two minutes.
//! Memory per task is an estimate (stack plus window surfaces); the heap line is the kernel's real allocator. The Network
//! tab counts the frames the network service moved for each task (what it answers by itself, ARP and pings, is the
//! system's) and says when the service is not loaded.
use crate::app::Client;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_gui::surface::ui_text_w;
use nova_gui::api::{GuiProc, GuiSys, PROC_KERNEL};
use nova_gui::ui::{self, pal, Rect};
use nova_gui::{ic, wf, Event, Gui, Surface, WinEvent};

pub const ROW_H: i32 = 18;
const TAB_H: i32 = 24;
const HEAD_H: i32 = 18;
const GRAPH_H: i32 = 64;
const STATUS_H: i32 = 20;
const SAMPLE_MS: u32 = 500;
const HISTORY: usize = 240;   // two minutes of samples

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab { Cpu, Memory, Disk, Network }
const TABS: [(Tab, &str); 4] = [(Tab::Cpu, "CPU"), (Tab::Memory, "Memory"), (Tab::Disk, "Disk"), (Tab::Network, "Network")];

/// One task with its numbers and the rates since the previous sample.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: u32,
    pub name: String,
    pub kernel: bool,
    pub windows: u32,
    pub cpu_ms: u32,
    /// percent of one CPU, tenths (123 = 12.3 %)
    pub cpu_tenths: u32,
    pub mem_kb: u32,
    pub disk_read: u64,
    pub disk_write: u64,
    pub read_rate: u64,
    pub write_rate: u64,
    pub net_rx: u64,
    pub net_tx: u64,
    pub rx_rate: u64,
    pub tx_rate: u64,
    pub age_s: u32,
}

/// "512 B", "1.5 KB", "12.0 MB".
pub fn bytes(n: u64) -> String {
    if n < 1024 { format!("{} B", n) }
    else if n < 1024 * 1024 { format!("{}.{} KB", n / 1024, n % 1024 * 10 / 1024) }
    else { format!("{}.{} MB", n / (1024 * 1024), n % (1024 * 1024) * 10 / (1024 * 1024)) }
}
pub fn rate(n: u64) -> String { format!("{}/s", bytes(n)) }
pub fn percent(tenths: u32) -> String { format!("{}.{} %", tenths / 10, tenths % 10) }
fn kb(n: u32) -> String { bytes(n as u64 * 1024) }
fn name_of(p: &GuiProc) -> String {
    let n = p.name.iter().position(|&b| b == 0).unwrap_or(p.name.len());
    String::from_utf8_lossy(&p.name[..n]).into_owned()
}

pub struct Monitor {
    win: i32,
    w: i32,
    h: i32,
    tab: Tab,
    /// column the table is sorted by (descending), index into the tab's columns; 0 = by name ascending
    sort: usize,
    rows: Vec<Row>,
    sys: GuiSys,
    prev: BTreeMap<u32, (u32, u64, u64, u64, u64)>,
    prev_ms: u32,
    last_wall: u32,
    cpu_hist: VecDeque<u32>,
    disk_hist: VecDeque<u64>,
    /// microseconds computed by each further core at the last sample, and its load then (percent, tenths)
    core_us: Vec<u64>,
    core_tenths: Vec<u32>,
    net_hist: VecDeque<u64>,
    prev_sys: (u64, u64, u64, u64),
    heap_hist: VecDeque<u64>,
    sel: Option<u32>,
    dirty: bool,
    quit: bool,
}

impl Monitor {
    pub fn open(gui: &mut dyn Gui) -> Result<Monitor, i32> {
        let win = gui.create_window("Activity Monitor", 640, 360, wf::RESIZABLE)?;
        gui.move_window(win, 30, 30);
        gui.set_icon(win, ic::PROGRAM);
        let mut m = Monitor::new(win);
        if let Some(s) = gui.surface(win) { m.w = s.width(); m.h = s.height(); }
        m.sample(gui);
        Ok(m)
    }
    /// A monitor without a window (tests).
    pub fn new(win: i32) -> Monitor {
        Monitor { win, w: 640, h: 360, tab: Tab::Cpu, sort: 2, rows: Vec::new(), sys: GuiSys::default(), prev: BTreeMap::new(), prev_ms: 0, last_wall: 0,
                  cpu_hist: VecDeque::new(), disk_hist: VecDeque::new(), net_hist: VecDeque::new(), heap_hist: VecDeque::new(), prev_sys: (0, 0, 0, 0),
                  core_us: Vec::new(), core_tenths: Vec::new(), sel: None, dirty: true, quit: false }
    }
    pub fn rows(&self) -> &[Row] { &self.rows }
    pub fn sys(&self) -> &GuiSys { &self.sys }
    pub fn tab(&self) -> Tab { self.tab }
    pub fn history(&self) -> (Vec<u32>, Vec<u64>) { (self.cpu_hist.iter().copied().collect(), self.disk_hist.iter().copied().collect()) }

    fn columns(&self) -> &'static [&'static str] {
        match self.tab {
            Tab::Cpu => &["Process", "PID", "% CPU", "CPU time", "Windows", "Running"],
            Tab::Memory => &["Process", "PID", "Memory (est.)", "Windows"],
            Tab::Disk => &["Process", "PID", "Read", "Written", "Read/s", "Write/s"],
            Tab::Network => &["Process", "PID", "Received", "Sent", "Rx/s", "Tx/s"],
        }
    }
    pub fn set_tab(&mut self, t: Tab) {
        if self.tab != t { self.tab = t; self.sort = 2; self.order(); self.dirty = true; }
    }
    pub fn set_sort(&mut self, col: usize) { if col < self.columns().len() { self.sort = col; self.order(); self.dirty = true; } }

    /// The value a column sorts by.
    fn sort_key(&self, r: &Row, col: usize) -> u64 {
        if col == 1 { return u64::MAX - r.id as u64; }                   // PID: ascending (the sort is descending by key)
        let col = col.saturating_sub(1);
        match (self.tab, col) {
            (Tab::Cpu, 1) => r.cpu_tenths as u64, (Tab::Cpu, 2) => r.cpu_ms as u64, (Tab::Cpu, 3) => r.windows as u64, (Tab::Cpu, 4) => r.age_s as u64,
            (Tab::Memory, 1) => r.mem_kb as u64, (Tab::Memory, 2) => r.windows as u64,
            (Tab::Disk, 1) => r.disk_read, (Tab::Disk, 2) => r.disk_write, (Tab::Disk, 3) => r.read_rate, (Tab::Disk, 4) => r.write_rate,
            (Tab::Network, 1) => r.net_rx, (Tab::Network, 2) => r.net_tx, (Tab::Network, 3) => r.rx_rate, (Tab::Network, 4) => r.tx_rate,
            _ => 0,
        }
    }
    fn order(&mut self) {
        let (col, me) = (self.sort, &*self);
        let mut idx: Vec<usize> = (0..me.rows.len()).collect();
        idx.sort_by(|&a, &b| {
            if col == 0 { me.rows[a].name.to_ascii_lowercase().cmp(&me.rows[b].name.to_ascii_lowercase()) }
            else { me.sort_key(&me.rows[b], col).cmp(&me.sort_key(&me.rows[a], col)).then(me.rows[a].id.cmp(&me.rows[b].id)) }
        });
        let old = core::mem::take(&mut self.rows);
        self.rows = idx.into_iter().map(|i| old[i].clone()).collect();
    }

    /// Take a sample now: read every row from the service and turn counter differences into rates.
    pub fn sample(&mut self, gui: &mut dyn Gui) {
        let now = gui.ms();
        let dt = now.wrapping_sub(self.prev_ms).max(1) as u64;
        let first = self.prev.is_empty();
        let mut rows = Vec::new();
        let mut i = 0;
        while let Some(p) = gui.proc_info(i) {
            i += 1;
            let (pc, pr, pw, prx, ptx) = self.prev.get(&p.id).copied().unwrap_or((p.cpu_ms, p.disk_read, p.disk_write, p.net_rx, p.net_tx));
            let per = |a: u64, b: u64| if first { 0 } else { a.saturating_sub(b) * 1000 / dt };
            rows.push(Row {
                id: p.id, name: name_of(&p), kernel: p.flags & PROC_KERNEL != 0, windows: p.windows, cpu_ms: p.cpu_ms,
                cpu_tenths: if first { 0 } else { (p.cpu_ms.saturating_sub(pc) as u64 * 1000 / dt).min(1000) as u32 },
                mem_kb: p.mem_kb, disk_read: p.disk_read, disk_write: p.disk_write, read_rate: per(p.disk_read, pr), write_rate: per(p.disk_write, pw),
                net_rx: p.net_rx, net_tx: p.net_tx, rx_rate: per(p.net_rx, prx), tx_rate: per(p.net_tx, ptx),
                age_s: if p.flags & PROC_KERNEL != 0 { now / 1000 } else { now.wrapping_sub(p.start_ms) / 1000 },
            });
        }
        self.prev = rows.iter().zip(0..).map(|(r, _)| (r.id, (r.cpu_ms, r.disk_read, r.disk_write, r.net_rx, r.net_tx))).collect();
        let busy = gui.core_busy_us();
        self.core_tenths = busy.iter().enumerate()
            .map(|(i, &us)| self.core_us.get(i).map_or(0, |&was| (us.saturating_sub(was) / dt).min(1000) as u32)).collect();
        self.core_us = busy;
        if let Some(s) = gui.sys_info() {
            let (pdr, pdw, prx, ptx) = self.prev_sys;
            let up = |h: &mut VecDeque<u64>, v: u64| { h.push_back(v); while h.len() > HISTORY { h.pop_front(); } };
            if !first {
                up(&mut self.disk_hist, (s.disk_read.saturating_sub(pdr) + s.disk_write.saturating_sub(pdw)) * 1000 / dt);
                up(&mut self.net_hist, (s.net_rx.saturating_sub(prx) + s.net_tx.saturating_sub(ptx)) * 1000 / dt);
            }
            up(&mut self.heap_hist, s.heap_kb as u64);
            self.prev_sys = (s.disk_read, s.disk_write, s.net_rx, s.net_tx);
            self.sys = s;
        }
        let total: u32 = rows.iter().map(|r| r.cpu_tenths).sum::<u32>().min(1000);
        // the graph shows the whole machine: the mean over the cores
        let total = (total + self.core_tenths.iter().sum::<u32>()) / (1 + self.core_tenths.len() as u32);
        if !first { self.cpu_hist.push_back(total); while self.cpu_hist.len() > HISTORY { self.cpu_hist.pop_front(); } }
        self.rows = rows;
        self.prev_ms = now;
        self.last_wall = now;
        self.order();
        if self.sel.is_some_and(|id| !self.rows.iter().any(|r| r.id == id)) { self.sel = None; }
        self.dirty = true;
    }

    // ---- painting
    fn col_x(&self) -> Vec<i32> {
        let n = self.columns().len() as i32;
        let first = (self.w * 2 / 5).max(120);
        let rest = ((self.w - first) / (n - 1).max(1)).max(40);
        (0..n).map(|c| if c == 0 { 0 } else { first + (c - 1) * rest }).collect()
    }
    fn cell(&self, r: &Row, c: usize) -> String {
        if c == 1 { return format!("{}", r.id); }
        let c = if c == 0 { 0 } else { c - 1 };
        match (self.tab, c) {
            (_, 0) => r.name.clone(),
            (Tab::Cpu, 1) => percent(r.cpu_tenths), (Tab::Cpu, 2) => format!("{}.{:02} s", r.cpu_ms / 1000, r.cpu_ms % 1000 / 10),
            (Tab::Cpu, 3) => format!("{}", r.windows), (Tab::Cpu, 4) => format!("{}:{:02}", r.age_s / 60, r.age_s % 60),
            (Tab::Memory, 1) => if r.kernel { String::from("-") } else { kb(r.mem_kb) }, (Tab::Memory, 2) => format!("{}", r.windows),
            (Tab::Disk, 1) => bytes(r.disk_read), (Tab::Disk, 2) => bytes(r.disk_write), (Tab::Disk, 3) => rate(r.read_rate), (Tab::Disk, 4) => rate(r.write_rate),
            (Tab::Network, 1) => bytes(r.net_rx), (Tab::Network, 2) => bytes(r.net_tx), (Tab::Network, 3) => rate(r.rx_rate), (Tab::Network, 4) => rate(r.tx_rate),
            _ => String::new(),
        }
    }
    fn list_y(&self) -> i32 { TAB_H + HEAD_H }
    fn list_h(&self) -> i32 { (self.h - self.list_y() - GRAPH_H - STATUS_H - 4).max(ROW_H) }
    fn tab_x(i: usize) -> i32 { 4 + i as i32 * 84 }

    /// "CPU load 12.0%   tasks 3", or with more cores the load of each one.
    fn cpu_title(&self) -> String {
        let load = percent(self.cpu_hist.back().copied().unwrap_or(0));
        if self.core_tenths.is_empty() { return format!("CPU load {}   tasks {}", load, self.sys.tasks); }
        let first = self.rows.iter().map(|r| r.cpu_tenths).sum::<u32>().min(1000);
        let mut t = format!("CPU load {}   core 0: {}", load, percent(first));
        for (i, &c) in self.core_tenths.iter().enumerate() { t += &format!("   core {}: {}", i + 1, percent(c)); }
        t
    }

    fn graph(&self, s: &mut dyn Surface, y: i32) {
        let (title, data, max): (String, Vec<u64>, u64) = match self.tab {
            Tab::Cpu => (self.cpu_title(), self.cpu_hist.iter().map(|&v| v as u64).collect(), 1000),
            Tab::Memory => {
                let d: Vec<u64> = self.heap_hist.iter().copied().collect();
                let m = d.iter().copied().max().unwrap_or(1).max(64) * 5 / 4;
                (format!("Kernel heap {} (peak {})", kb(self.sys.heap_kb), kb(self.sys.heap_peak_kb)), d, m)
            }
            Tab::Disk => {
                let d: Vec<u64> = self.disk_hist.iter().copied().collect();
                let m = d.iter().copied().max().unwrap_or(1).max(4096);
                (format!("Disk read {} ({} ops)  written {}", bytes(self.sys.disk_read), self.sys.disk_ops, bytes(self.sys.disk_write)), d, m)
            }
            Tab::Network => {
                let d: Vec<u64> = self.net_hist.iter().copied().collect();
                let m = d.iter().copied().max().unwrap_or(1).max(4096);
                let t = if self.sys.net_present != 0 { format!("Network received {}  sent {}  now {}", bytes(self.sys.net_rx), bytes(self.sys.net_tx), rate(d.last().copied().unwrap_or(0))) }
                        else { String::from("The network service is not loaded (net up)") };
                (t, d, m)
            }
        };
        s.ui_text(6, y + 2, &title, pal::TEXT);
        let (gx, gy, gw, gh) = (6, y + 18, self.w - 12, GRAPH_H - 22);
        s.rect(gx - 2, gy - 2, gw + 4, gh + 4, pal::BG_ALT);
        s.frame_box(gx - 2, gy - 2, gw + 4, gh + 4, pal::BORDER);
        let n = data.len() as i32;
        for (k, v) in data.iter().enumerate() {
            let x = gx + gw - (n - k as i32) * 2;
            if x < gx { continue; }
            let bh = ((*v).min(max) * gh as u64 / max.max(1)) as i32;
            s.rect(x, gy + gh - bh, 2, bh, pal::GOOD);
        }
    }

    pub fn paint(&self, s: &mut dyn Surface) {
        let (w, h) = (s.width(), s.height());
        s.rect(0, 0, w, h, pal::BG);
        s.rect(0, 0, w, TAB_H, pal::BG_ALT);
        for (i, (t, label)) in TABS.iter().enumerate() {
            let on = *t == self.tab;
            let x = Self::tab_x(i);
            if on { s.rect(x, 2, 80, TAB_H - 2, pal::BG); s.rect(x, 2, 80, 2, pal::ACCENT); }
            s.ui_text(x + (80 - ui_text_w(label)) / 2, 9, label, if on { pal::TEXT } else { pal::MUTED });
        }
        let xs = self.col_x();
        let cols = self.columns();
        s.rect(0, TAB_H, w, HEAD_H, pal::BG_BAR);
        for (c, label) in cols.iter().enumerate() {
            let x = xs[c];
            let cw = if c + 1 < cols.len() { xs[c + 1] - x } else { self.w - x };
            s.ui_text(x + 6, TAB_H + 5, label, if c == self.sort { pal::TEXT } else { pal::MUTED });
            if c > 0 { s.vline(x, TAB_H + 3, HEAD_H - 6, pal::BORDER); }
            if c == self.sort { for k in 0..3 { s.hline(x + cw - 14 + k, TAB_H + 7 + k, 7 - 2 * k, pal::ACCENT); } }
        }
        s.rect(0, TAB_H + HEAD_H - 1, w, 1, pal::BORDER);
        let (ly, lh) = (self.list_y(), self.list_h());
        for (i, r) in self.rows.iter().enumerate() {
            let y = ly + 2 + i as i32 * ROW_H;
            if y + ROW_H > ly + lh { break; }
            let on = self.sel == Some(r.id);
            if on { s.rect(2, y, w - 4, ROW_H, pal::SELECT); }
            let fg = if on { pal::WHITE } else if r.kernel { pal::MUTED } else { pal::TEXT };
            for c in 0..cols.len() {
                let t = self.cell(r, c);
                let x = xs[c] + 6;
                let cw = if c + 1 < cols.len() { xs[c + 1] - xs[c] - 8 } else { w - xs[c] - 10 };
                s.ui_text_clip(x, y + 4, cw, &t, fg);
            }
        }
        self.graph(s, ly + lh + 4);
        let up = self.sys.uptime_ms / 1000;
        let line = format!("{} processes   {} windows   up {}:{:02}:{:02}   (keys 1-4: tabs)", self.rows.len(), self.sys.windows, up / 3600, up / 60 % 60, up % 60);
        ui::status_bar(s, Rect::new(0, h - STATUS_H, w, STATUS_H), &line, "", false);
    }

    fn press(&mut self, x: i32, y: i32) {
        if y < TAB_H {
            for (i, (t, _)) in TABS.iter().enumerate() { if x >= Self::tab_x(i) && x < Self::tab_x(i) + 80 { self.set_tab(*t); } }
        } else if y < TAB_H + HEAD_H {
            let xs = self.col_x();
            let c = xs.iter().rposition(|&cx| x >= cx).unwrap_or(0);
            self.set_sort(c);
        } else if y >= self.list_y() && y < self.list_y() + self.list_h() {
            let i = (y - self.list_y() - 2) / ROW_H;
            self.sel = self.rows.get(i as usize).map(|r| r.id);
            self.dirty = true;
        }
    }
    fn key(&mut self, scan: u16, ch: u16) {
        let tab_i = TABS.iter().position(|(t, _)| *t == self.tab).unwrap_or(0);
        match (scan, ch) {
            (4, _) => self.set_tab(TABS[(tab_i + 3) % 4].0),
            (3, _) | (_, 9) => self.set_tab(TABS[(tab_i + 1) % 4].0),
            (1, _) | (2, _) => {
                let cur = self.sel.and_then(|id| self.rows.iter().position(|r| r.id == id));
                let n = self.rows.len();
                if n > 0 {
                    let to = match (cur, scan) { (None, _) => 0, (Some(i), 1) => i.saturating_sub(1), (Some(i), _) => (i + 1).min(n - 1) };
                    self.sel = Some(self.rows[to].id);
                    self.dirty = true;
                }
            }
            (_, c) if (b'1' as u16..=b'4' as u16).contains(&c) => self.set_tab(TABS[(c - b'1' as u16) as usize].0),
            (_, 27) => self.quit = true,
            _ => {}
        }
    }
}

impl Client for Monitor {
    fn event(&mut self, _gui: &mut dyn Gui, e: &WinEvent) {
        match e.ev {
            Event::Close => self.quit = true,
            Event::Key { scan, ch } => self.key(scan, ch),
            Event::Button { x, y, buttons, changed } if changed & 1 != 0 && buttons & 1 != 0 => self.press(x, y),
            Event::Resize { w, h } => { self.w = w; self.h = h; self.dirty = true; }
            Event::Focus(_) => self.dirty = true,
            _ => {}
        }
    }
    fn tick(&mut self, gui: &mut dyn Gui) { if gui.ms().wrapping_sub(self.last_wall) >= SAMPLE_MS { self.sample(gui); } }
    fn draw(&mut self, gui: &mut dyn Gui) {
        self.dirty = false;
        if let Some(s) = gui.surface(self.win) { self.w = s.width(); self.h = s.height(); self.paint(s); }
        gui.present_all(self.win);
    }
    fn dirty(&self) -> bool { self.dirty }
    fn done(&self) -> bool { self.quit }
    fn timeout(&self) -> i32 { SAMPLE_MS as i32 }
    fn win(&self) -> i32 { self.win }
}
