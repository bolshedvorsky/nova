//! The real backends (target only): the GUI service table, the shell side of the services protocol and the kernel log.
//! All `unsafe` of this crate is here; every call goes through a table the kernel installed.
use crate::api::*;
use crate::surface::Surface;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::mem::{offset_of, size_of};
use core::ptr::{null, null_mut};
use nova_fs::{Fs, FsError};
use nova_rt::fs::UefiFs;
use nova_sys::gui::{Gui as RawGui, GuiEvent, GuiSurface, RuntimeServicesHead};
use nova_sys::{EfiTime, LogEntry, Services, SUCCESS};

/// "text" + NUL for the C side.
fn cstr(s: &str) -> Vec<u8> { let mut v = Vec::from(s.as_bytes()); v.push(0); v }

/// The kernel's services table when it is at least `needed` bytes long (older kernels have shorter ones).
fn services_with(needed: usize) -> Option<&'static Services> {
    nova_rt::services().filter(|s| s.size as usize >= needed)
}

/// A window surface in the service's memory.
struct RawSurface { ptr: *mut u32, w: i32, h: i32, stride: i32 }

impl Surface for RawSurface {
    fn width(&self) -> i32 { self.w }
    fn height(&self) -> i32 { self.h }
    fn stride(&self) -> usize { self.stride as usize }
    fn pixels(&mut self) -> &mut [u32] {
        if self.ptr.is_null() || self.w <= 0 || self.h <= 0 { return &mut []; }
        // The service allocated stride*height pixels for the window and keeps them until the next resize; the client
        // fetches the surface again after a resize event (see nova/gui.h), so the slice is valid while it is used.
        unsafe { core::slice::from_raw_parts_mut(self.ptr, (self.h - 1) as usize * self.stride as usize + self.w as usize) }
    }
}

/// The GUI service of the running kernel.
pub struct UefiGui { g: &'static RawGui, cur: RawSurface }

impl UefiGui {
    /// None when the kernel has no GUI service (older kernel, or not a Nova kernel).
    pub fn connect() -> Option<UefiGui> {
        let s = services_with(offset_of!(Services, gui) + size_of::<*mut RawGui>())?;
        if s.gui.is_null() { return None; }
        let g: &'static RawGui = unsafe { &*s.gui };
        if (g.size as usize) < offset_of!(RawGui, ms) + size_of::<usize>() { return None; }
        Some(UefiGui { g, cur: RawSurface { ptr: null_mut(), w: 0, h: 0, stride: 0 } })
    }
}

impl Gui for UefiGui {
    fn create_window(&mut self, title: &str, w: i32, h: i32, flags: u32) -> Result<i32, Errno> {
        let t = cstr(title);
        let r = unsafe { (self.g.create_window)(t.as_ptr(), w, h, flags) };
        if r > 0 { Ok(r) } else if r < 0 { Err(r) } else { Err(ENODEV) }
    }
    fn destroy_window(&mut self, win: i32) { unsafe { (self.g.destroy_window)(win); } }
    fn surface(&mut self, win: i32) -> Option<&mut dyn Surface> {
        let mut s = GuiSurface { pixels: null_mut(), width: 0, height: 0, stride: 0 };
        if unsafe { (self.g.get_surface)(win, &mut s) } < 0 || s.pixels.is_null() { return None; }
        self.cur = RawSurface { ptr: s.pixels, w: s.width, h: s.height, stride: s.stride };
        Some(&mut self.cur)
    }
    fn present(&mut self, win: i32, x: i32, y: i32, w: i32, h: i32) { unsafe { (self.g.present)(win, x, y, w, h); } }
    fn wait_event(&mut self, timeout_ms: i32) -> Result<Option<WinEvent>, Errno> {
        let mut e = GuiEvent::default();
        let r = unsafe { (self.g.wait_event)(&mut e, timeout_ms) };
        if r < 0 { Err(r) } else if r == 0 { Ok(None) } else { Ok(Some(WinEvent::from_raw(&e))) }
    }
    fn set_title(&mut self, win: i32, title: &str) { let t = cstr(title); unsafe { (self.g.set_title)(win, t.as_ptr()); } }
    fn set_icon(&mut self, win: i32, icon: i32) { unsafe { (self.g.set_icon)(win, icon); } }
    fn move_window(&mut self, win: i32, x: i32, y: i32) { unsafe { (self.g.move_window)(win, x, y); } }
    fn resize_window(&mut self, win: i32, w: i32, h: i32) { unsafe { (self.g.resize_window)(win, w, h); } }
    fn set_fullscreen(&mut self, win: i32, on: bool) { unsafe { (self.g.set_fullscreen)(win, on as i32); } }
    fn screen_size(&mut self) -> (i32, i32) {
        let (mut w, mut h) = (640, 400);
        unsafe { (self.g.screen_size)(&mut w, &mut h); }
        (w, h)
    }
    fn launch(&mut self, path: &str, cmdline: &str, flags: u32) -> i32 {
        let (p, c) = (cstr(path), cstr(cmdline));
        unsafe { (self.g.launch)(p.as_ptr(), c.as_ptr(), flags) }
    }
    fn run_console(&mut self, cmdline: &str) -> i32 { let c = cstr(cmdline); unsafe { (self.g.run_console)(c.as_ptr()) } }
    fn ms(&mut self) -> u32 { unsafe { (self.g.ms)() } }
    fn proc_info(&mut self, index: i32) -> Option<GuiProc> {
        if (self.g.size as usize) < offset_of!(RawGui, sys_info) + size_of::<usize>() { return None; }
        let mut p = GuiProc::EMPTY;
        if unsafe { (self.g.proc_info)(index, &mut p) } == 1 { Some(p) } else { None }
    }
    fn sys_info(&mut self) -> Option<GuiSys> {
        if (self.g.size as usize) < offset_of!(RawGui, sys_info) + size_of::<usize>() { return None; }
        let mut s = GuiSys::default();
        unsafe { (self.g.sys_info)(&mut s); }
        Some(s)
    }
    fn core_busy_us(&mut self) -> alloc::vec::Vec<u64> { (1..nova_rt::smp::cores()).filter_map(nova_rt::smp::core_busy_us).collect() }
    fn clip_set(&mut self, text: &str) -> bool {
        if (self.g.size as usize) < offset_of!(RawGui, clip_get) + size_of::<usize>() { return false; }
        let b = text.as_bytes();
        let b = &b[..b.len().min(nova_sys::gui::CLIP_MAX)];
        unsafe { (self.g.clip_set)(b.as_ptr(), b.len() as u32) == 0 }
    }
    fn clip_get(&mut self) -> String {
        if (self.g.size as usize) < offset_of!(RawGui, clip_get) + size_of::<usize>() { return String::new(); }
        let n = unsafe { (self.g.clip_get)(null_mut(), 0) }.max(0) as usize;
        let mut v = vec![0u8; n];
        if n > 0 { unsafe { (self.g.clip_get)(v.as_mut_ptr(), n as u32); } }
        String::from_utf8_lossy(&v).into_owned()
    }
    fn wallclock(&mut self) -> Option<WallClock> {
        let rt = nova_rt::system_table().runtime_services as *const RuntimeServicesHead;
        if rt.is_null() { return None; }
        let mut t = EfiTime { year: 0, month: 0, day: 0, hour: 0, minute: 0, second: 0, pad1: 0, nanosecond: 0, timezone: 0, daylight: 0, pad2: 0 };
        if unsafe { ((*rt).get_time)(&mut t, null_mut()) } != SUCCESS { return None; }
        Some(WallClock { year: t.year as i32, month: t.month as i32, day: t.day as i32, hour: t.hour as i32, min: t.minute as i32, sec: t.second as i32 })
    }
}

/// The shell side: command capture, directories, files.
pub struct UefiHost { fs: UefiFs }
impl UefiHost { pub fn new() -> UefiHost { UefiHost { fs: UefiFs::new() } } }
impl Default for UefiHost { fn default() -> Self { UefiHost::new() } }

impl Host for UefiHost {
    fn cwd(&mut self) -> String { nova_rt::cwd() }
    fn is_dir(&mut self, path: &str) -> bool { matches!(self.fs.stat(path), Ok(st) if st.is_dir) }
    fn shell_chdir(&mut self, path: &str) {
        if let Some(s) = nova_rt::services() { let p = cstr(path); unsafe { (s.shell_chdir)(p.as_ptr()); } }
    }
    fn run_command(&mut self, line: &str, cwd: &str) -> Option<(i32, Vec<u8>)> {
        let s = nova_rt::services()?;
        let (l, d) = (cstr(line), cstr(cwd));
        let mut out = vec![0u8; 32768];
        let mut got = 0u64;
        let st = unsafe { (s.run_command)(l.as_ptr(), d.as_ptr(), null(), null(), 0, out.as_mut_ptr(), out.len() as u64 - 1, &mut got) };
        out.truncate((got as usize).min(32767));
        Some((st, out))
    }
    fn set_env(&mut self, name: &str, value: Option<&str>) { nova_rt::svc::shell_setenv(name, value); }
    fn read_file(&mut self, path: &str, max: usize) -> Option<Vec<u8>> {
        match nova_fs::read_file(&mut self.fs, path, max) { Ok(v) => Some(v), Err(FsError::NotFound) | Err(_) => None }
    }
}

/// The kernel log through services v4.
pub struct UefiLog;

impl UefiLog { fn svc() -> Option<&'static Services> { services_with(offset_of!(Services, log_clear) + size_of::<usize>()) } }

impl LogSource for UefiLog {
    fn available(&mut self) -> bool { UefiLog::svc().is_some() }
    fn read(&mut self, cursor: u64, max: usize) -> (Vec<LogRecord>, u64) {
        let Some(s) = UefiLog::svc() else { return (Vec::new(), cursor) };
        let mut buf: Vec<LogEntry> = Vec::new();
        buf.resize(max, LogEntry::EMPTY);
        let mut next = cursor;
        let n = unsafe { (s.log_read)(cursor, buf.as_mut_ptr(), max as u32, &mut next) };
        if n <= 0 { return (Vec::new(), if n == 0 { next } else { cursor }); }
        let recs = buf[..n as usize].iter().map(|e| {
            let len = (e.len as usize).min(e.text.len());
            let end = e.text[..len].iter().position(|&b| b == 0).unwrap_or(len);
            LogRecord { seq: e.seq, ms: e.ms, facility: e.facility, level: e.level, text: String::from_utf8_lossy(&e.text[..end]).into_owned() }
        }).collect();
        (recs, next)
    }
    fn facility(&mut self, index: usize) -> Option<String> {
        let s = UefiLog::svc()?;
        let p = unsafe { (s.log_facility)(index as u32) };
        if p.is_null() { return None; }
        // a NUL-terminated name owned by the kernel
        let mut n = 0;
        while unsafe { *p.add(n) } != 0 && n < 64 { n += 1; }
        Some(String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(p, n) }).into_owned())
    }
    fn clear(&mut self) { if let Some(s) = UefiLog::svc() { unsafe { (s.log_clear)(); } } }
}

/// A console window on the desktop for a text program (`quit` = the key that makes it leave when the window is closed).
/// None without the GUI service or a desktop session: the program then takes the whole screen like before.
pub fn console_window(title: &str, quit: nova_tui::keys::RawKey) -> Option<crate::console::WindowPlatform<UefiGui>> {
    let gui = UefiGui::connect()?;
    // started from a Terminal's command line: draw inside the Terminal's window instead of opening one
    if let Some(win) = nova_rt::svc::shell_getenv(crate::console::HOST_WINDOW).and_then(|v| v.trim().parse::<i32>().ok()) {
        if let Ok(p) = crate::console::WindowPlatform::attach(gui, win, quit) { return Some(p); }
        return crate::console::WindowPlatform::open(UefiGui::connect()?, title, quit).ok();
    }
    crate::console::WindowPlatform::open(gui, title, quit).ok()
}
