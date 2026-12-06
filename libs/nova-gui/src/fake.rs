//! In-memory stand-ins for the kernel side (feature `std`, for host tests): windows with real pixel buffers, an event
//! queue the test fills, a virtual clock, and scripted shell / log services.
use crate::api::*;
use crate::surface::{Buffer, Surface};
use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// One window of the fake service.
pub struct FakeWin {
    pub id: i32,
    pub title: String,
    pub flags: u32,
    pub buf: Buffer,
    pub x: i32,
    pub y: i32,
    pub icon: i32,
    pub presents: u32,
}

/// The GUI service in memory. Tests push events and read the windows' pixels back.
pub struct FakeGui {
    pub wins: Vec<FakeWin>,
    queue: VecDeque<WinEvent>,
    /// virtual service milliseconds (advances by the timeout of every wait that finds nothing)
    pub now: u32,
    pub clock: WallClock,
    pub screen: (i32, i32),
    /// every launch(): (path, cmdline, flags)
    pub launched: Vec<(String, String, u32)>,
    pub launch_result: i32,
    /// every run_console() command line
    pub console: Vec<String>,
    /// no desktop session: create_window fails with -ENODEV
    pub no_desktop: bool,
    /// what proc_info / sys_info report (the Activity Monitor)
    pub procs: Vec<GuiProc>,
    pub sys: Option<GuiSys>,
    /// the system clipboard
    pub clipboard: String,
    /// consecutive empty waits after which wait_event gives up with an error (ends a client's loop in tests)
    pub idle_limit: u32,
    idle: u32,
    next_id: i32,
}

impl Default for FakeGui { fn default() -> Self { FakeGui::new() } }

impl FakeGui {
    pub fn new() -> FakeGui {
        FakeGui {
            wins: Vec::new(), queue: VecDeque::new(), now: 0,
            clock: WallClock { year: 2026, month: 11, day: 28, hour: 10, min: 9, sec: 30 },
            screen: (640, 400), procs: Vec::new(), sys: None, clipboard: String::new(), launched: Vec::new(), launch_result: 0, console: Vec::new(), no_desktop: false,
            idle_limit: 50, idle: 0, next_id: 1,
        }
    }
    pub fn win(&self, id: i32) -> Option<&FakeWin> { self.wins.iter().find(|w| w.id == id) }
    /// The first window (most clients have exactly one).
    pub fn first(&self) -> &FakeWin { &self.wins[0] }
    pub fn push(&mut self, win: i32, ev: Event) { self.queue.push_back(WinEvent { win, ev, ms: self.now }); }
    pub fn pending(&self) -> usize { self.queue.len() }
    pub fn key(&mut self, win: i32, ch: char) { self.push(win, Event::Key { scan: 0, ch: ch as u16 }); }
    pub fn scan(&mut self, win: i32, scan: u16) { self.push(win, Event::Key { scan, ch: 0 }); }
    pub fn type_text(&mut self, win: i32, s: &str) { for c in s.chars() { self.key(win, c); } }
    /// Pointer move (buttons as given).
    pub fn mv(&mut self, win: i32, x: i32, y: i32, buttons: i32) { self.push(win, Event::Mouse { x, y, buttons }); }
    pub fn press(&mut self, win: i32, x: i32, y: i32, button: i32) {
        self.mv(win, x, y, 0);
        self.push(win, Event::Button { x, y, buttons: button, changed: button });
    }
    pub fn release(&mut self, win: i32, x: i32, y: i32, button: i32) { self.push(win, Event::Button { x, y, buttons: 0, changed: button }); }
    /// Move, press and release the left button.
    pub fn click(&mut self, win: i32, x: i32, y: i32) { self.press(win, x, y, 1); self.release(win, x, y, 1); }
    /// The wheel turned over (x, y): `delta` notches, positive = down.
    pub fn wheel(&mut self, win: i32, x: i32, y: i32, delta: i32) { self.push(win, Event::Wheel { x, y, delta }); }
    pub fn rclick(&mut self, win: i32, x: i32, y: i32) { self.press(win, x, y, 2); self.release(win, x, y, 2); }
    /// Resize a window as the service does: new surface, a resize event.
    pub fn user_resize(&mut self, win: i32, w: i32, h: i32) {
        if let Some(i) = self.wins.iter().position(|x| x.id == win) { self.wins[i].buf.resize(w, h); }
        self.push(win, Event::Resize { w, h });
    }
    /// Pixel fingerprint of a window.
    pub fn hash(&self, win: i32) -> u64 { self.win(win).map(|w| w.buf.hash()).unwrap_or(0) }
}

impl Gui for FakeGui {
    fn create_window(&mut self, title: &str, w: i32, h: i32, flags: u32) -> Result<i32, Errno> {
        if self.no_desktop { return Err(ENODEV); }
        let id = self.next_id;
        self.next_id += 1;
        self.wins.push(FakeWin { id, title: title.to_string(), flags, buf: Buffer::new(w, h), x: 0, y: 0, icon: 0, presents: 0 });
        Ok(id)
    }
    fn destroy_window(&mut self, win: i32) { self.wins.retain(|w| w.id != win); }
    fn surface(&mut self, win: i32) -> Option<&mut dyn Surface> {
        self.wins.iter_mut().find(|w| w.id == win).map(|w| &mut w.buf as &mut dyn Surface)
    }
    fn present(&mut self, win: i32, _x: i32, _y: i32, _w: i32, _h: i32) {
        if let Some(w) = self.wins.iter_mut().find(|w| w.id == win) { w.presents += 1; }
    }
    fn wait_event(&mut self, timeout_ms: i32) -> Result<Option<WinEvent>, Errno> {
        if self.wins.is_empty() { return Err(EINVAL); }
        if let Some(e) = self.queue.pop_front() { self.idle = 0; return Ok(Some(e)); }
        if timeout_ms < 0 { return Err(EINVAL); }          // nothing will ever arrive: the real service would block
        if timeout_ms > 0 {
            self.now += timeout_ms as u32;
            self.idle += 1;
            if self.idle > self.idle_limit { return Err(EINVAL); }
        }
        Ok(None)
    }
    fn set_title(&mut self, win: i32, title: &str) { if let Some(w) = self.wins.iter_mut().find(|w| w.id == win) { w.title = title.to_string(); } }
    fn set_icon(&mut self, win: i32, icon: i32) { if let Some(w) = self.wins.iter_mut().find(|w| w.id == win) { w.icon = icon; } }
    fn move_window(&mut self, win: i32, x: i32, y: i32) { if let Some(w) = self.wins.iter_mut().find(|w| w.id == win) { w.x = x; w.y = y; } }
    fn resize_window(&mut self, win: i32, w: i32, h: i32) { self.user_resize(win, w, h); }
    fn set_fullscreen(&mut self, _win: i32, _on: bool) {}
    fn screen_size(&mut self) -> (i32, i32) { self.screen }
    fn launch(&mut self, path: &str, cmdline: &str, flags: u32) -> i32 {
        self.launched.push((path.to_string(), cmdline.to_string(), flags));
        self.launch_result
    }
    fn run_console(&mut self, cmdline: &str) -> i32 { self.console.push(cmdline.to_string()); 0 }
    fn ms(&mut self) -> u32 { self.now }
    fn wallclock(&mut self) -> Option<WallClock> { Some(self.clock) }
    fn proc_info(&mut self, index: i32) -> Option<GuiProc> { self.procs.get(index as usize).copied() }
    fn sys_info(&mut self) -> Option<GuiSys> { self.sys }
    fn clip_set(&mut self, text: &str) -> bool { self.clipboard = text.into(); true }
    fn clip_get(&mut self) -> String { self.clipboard.clone() }
}

/// The shell services in memory: a few directories, canned command output, files.
pub struct FakeHost {
    pub cwd: String,
    pub dirs: BTreeSet<String>,
    pub files: BTreeMap<String, Vec<u8>>,
    /// every command line given to run_command, with its cwd
    pub commands: Vec<(String, String)>,
    /// the directories handed to shell_chdir
    pub chdirs: Vec<String>,
    /// every set_env(): (name, value)
    pub envs: Vec<(String, Option<String>)>,
}

impl Default for FakeHost { fn default() -> Self { FakeHost::new() } }

impl FakeHost {
    /// Directories / and /apps and /docs, like the C test harness.
    pub fn new() -> FakeHost {
        let dirs = ["/", "/apps", "/docs"].iter().map(|s| s.to_string()).collect();
        FakeHost { cwd: "/".to_string(), dirs, files: BTreeMap::new(), commands: Vec::new(), chdirs: Vec::new(), envs: Vec::new() }
    }
}

impl Host for FakeHost {
    fn cwd(&mut self) -> String { self.cwd.clone() }
    fn is_dir(&mut self, path: &str) -> bool { self.dirs.contains(path) }
    fn shell_chdir(&mut self, path: &str) { self.chdirs.push(path.to_string()); }
    fn set_env(&mut self, name: &str, value: Option<&str>) { self.envs.push((name.to_string(), value.map(|v| v.to_string()))); }
    /// The C harness' fake shell: echo, ver, dir, long (40 lines), wide (100 columns), anything else is unknown.
    fn run_command(&mut self, line: &str, cwd: &str) -> Option<(i32, Vec<u8>)> {
        self.commands.push((line.to_string(), cwd.to_string()));
        let (mut st, mut out) = (0, String::new());
        if let Some(rest) = line.strip_prefix("echo ") { out = alloc::format!("{}\n", rest); }
        else if line == "ver" { out.push_str("Nova 0.5 (host test)\n"); }
        else if line == "dir" { out = alloc::format!(" Directory of {}\n\nHELLO   C        28\nNOTES   TXT       0\n        2 file(s)\n", cwd); }
        else if line == "long" { for i in 1..=40 { out.push_str(&alloc::format!("line {}\n", i)); } }
        else if line == "wide" { out.push_str("0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789\n"); }
        // `nc` is a network tool now; the C-era golden terminal session still types it as a text program
        else if ["edit", "nano", "logview", "code", "nc"].contains(&line.split(' ').next().unwrap_or("")) {}   // text programs draw in the window, no output
        else { out.push_str("Bad command or file name\n"); st = 127; }
        Some((st, out.into_bytes()))
    }
    fn read_file(&mut self, path: &str, max: usize) -> Option<Vec<u8>> {
        self.files.get(path).map(|v| v[..v.len().min(max)].to_vec())
    }
}

/// The kernel log in memory.
pub struct FakeLog {
    pub records: Vec<LogRecord>,
    pub facilities: Vec<String>,
    pub present: bool,
    /// how many times clear() was called
    pub cleared: u32,
    seq: u64,
}

impl FakeLog {
    pub fn new() -> FakeLog {
        let facilities = ["kernel", "disk", "fs", "exec", "shell", "display", "input", "gui", "posix", "app"].iter().map(|s| s.to_string()).collect();
        FakeLog { records: Vec::new(), facilities, present: true, cleared: 0, seq: 0 }
    }
    pub fn add(&mut self, ms: u32, facility: u8, level: u8, text: &str) {
        let seq = self.seq;
        self.seq += 1;
        self.records.push(LogRecord { seq, ms, facility, level, text: text.to_string() });
    }
}

impl Default for FakeLog { fn default() -> Self { FakeLog::new() } }

impl LogSource for FakeLog {
    fn available(&mut self) -> bool { self.present }
    fn read(&mut self, cursor: u64, max: usize) -> (Vec<LogRecord>, u64) {
        let v: Vec<LogRecord> = self.records.iter().filter(|r| r.seq >= cursor).take(max).cloned().collect();
        let next = v.last().map(|r| r.seq + 1).unwrap_or(cursor);
        (v, next)
    }
    fn facility(&mut self, index: usize) -> Option<String> { self.facilities.get(index).cloned() }
    /// Forget the records; sequence numbers go on (cursors stay valid), as in the kernel.
    fn clear(&mut self) { self.cleared += 1; self.records.clear(); }
}
