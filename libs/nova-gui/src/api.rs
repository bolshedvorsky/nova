//! The client-side view of the GUI service: an `Event` enum, the `Gui` trait (real service or fake) and the `Host` and
//! `LogSource` traits for the parts of the services protocol the desktop clients also use.
use crate::surface::Surface;
use alloc::string::String;
use alloc::vec::Vec;
use nova_sys::gui::{ev, GuiEvent};
pub use nova_sys::gui::{GuiProc, GuiSys, PROC_KERNEL};

/// What the service tells a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// `scan` = UEFI scan code (arrows, F-keys), `ch` = Unicode character (0 if none).
    Key { scan: u16, ch: u16 },
    /// The pointer moved (client coordinates); `buttons` = mask now.
    Mouse { x: i32, y: i32, buttons: i32 },
    /// A button changed: `buttons` = mask now (bit0 left, bit1 right), `changed` = the bits that changed.
    Button { x: i32, y: i32, buttons: i32, changed: i32 },
    Focus(bool),
    Close,
    /// New client size: fetch the surface again.
    Resize { w: i32, h: i32 },
    /// The mouse wheel turned over the window: `delta` notches, positive = scroll down.
    Wheel { x: i32, y: i32, delta: i32 },
    Other(i32),
}

/// An event with the window it is for and the service time stamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WinEvent { pub win: i32, pub ev: Event, pub ms: u32 }

impl WinEvent {
    pub fn from_raw(r: &GuiEvent) -> WinEvent {
        let e = match r.kind {
            ev::KEY => Event::Key { scan: r.a as u16, ch: r.b as u16 },
            ev::MOUSE => Event::Mouse { x: r.a, y: r.b, buttons: r.c },
            ev::BUTTON => Event::Button { x: r.a, y: r.b, buttons: r.c, changed: r.d },
            ev::FOCUS => Event::Focus(r.a != 0),
            ev::CLOSE => Event::Close,
            ev::RESIZE => Event::Resize { w: r.a, h: r.b },
            ev::WHEEL => Event::Wheel { x: r.a, y: r.b, delta: r.c },
            k => Event::Other(k),
        };
        WinEvent { win: r.win, ev: e, ms: r.ms }
    }
}

/// Wall-clock time (the RTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WallClock { pub year: i32, pub month: i32, pub day: i32, pub hour: i32, pub min: i32, pub sec: i32 }

/// A negative errno from the service.
pub type Errno = i32;
pub const ENODEV: Errno = -19;
pub const EINVAL: Errno = -22;

/// The GUI service as a client sees it. `UefiGui` (on the target) calls the kernel; `FakeGui` (host tests) is in memory.
pub trait Gui {
    /// Create a window with a w*h client area; the handle, or -errno (-ENODEV without a desktop session).
    fn create_window(&mut self, title: &str, w: i32, h: i32, flags: u32) -> Result<i32, Errno>;
    fn destroy_window(&mut self, win: i32);
    /// The window's pixels (fetch again after a resize event).
    fn surface(&mut self, win: i32) -> Option<&mut dyn Surface>;
    /// Show the changed rectangle (w <= 0: the whole window).
    fn present(&mut self, win: i32, x: i32, y: i32, w: i32, h: i32);
    fn present_all(&mut self, win: i32) { self.present(win, 0, 0, 0, 0); }
    /// Next event of any window of this client: waits up to `timeout_ms` (0 = just look, < 0 = until one arrives).
    /// `Ok(None)` on timeout, `Err` when the client has no windows and would wait forever.
    fn wait_event(&mut self, timeout_ms: i32) -> Result<Option<WinEvent>, Errno>;
    fn poll_event(&mut self) -> Option<WinEvent> { self.wait_event(0).ok().flatten() }
    fn set_title(&mut self, win: i32, title: &str);
    fn set_icon(&mut self, win: i32, icon: i32);
    fn move_window(&mut self, win: i32, x: i32, y: i32);
    fn resize_window(&mut self, win: i32, w: i32, h: i32);
    fn set_fullscreen(&mut self, win: i32, on: bool);
    fn screen_size(&mut self) -> (i32, i32);
    /// Start another client program ("/bin/clock") as a task of the desktop; >= 0 or -errno.
    fn launch(&mut self, path: &str, cmdline: &str, flags: u32) -> i32;
    /// Leave the graphics, run a command line on the text console, come back; the shell's exit status.
    fn run_console(&mut self, cmdline: &str) -> i32;
    /// Service milliseconds (the clock events are stamped with).
    fn ms(&mut self) -> u32;
    fn wallclock(&mut self) -> Option<WallClock>;
    /// Activity Monitor: process row `index` (0 = the kernel, then the client tasks); None past the last or without the call.
    fn proc_info(&mut self, _index: i32) -> Option<GuiProc> { None }
    /// Activity Monitor: system-wide numbers; None when the kernel does not offer them.
    fn sys_info(&mut self) -> Option<GuiSys> { None }
    /// Activity Monitor: for each processor core after the first, the microseconds it has computed since the boot (core 0
    /// is what `proc_info` accounts for). Empty with one core.
    fn core_busy_us(&mut self) -> Vec<u64> { Vec::new() }
    /// Replace the system clipboard (text shared by all programs). False when the service has none.
    fn clip_set(&mut self, _text: &str) -> bool { false }
    /// The system clipboard text ("" when empty or unavailable).
    fn clip_get(&mut self) -> String { String::new() }
}

/// Resize window `win` to a preset of the Window menu (`ui::window_size_items`): 90 small, 91 medium, 92 large (about 80% of the
/// desktop), 93 fill the screen (moved to the corner). Returns false for any other id. The client gets the usual `Resize` event.
pub fn apply_window_size(gui: &mut dyn Gui, win: i32, id: u8) -> bool {
    let (sw, sh) = gui.screen_size();
    let (fw, fh) = (8, 26);                       // the frame around the client area
    let (w, h) = match id {
        90 => (480, 300),
        91 => (720, 460),
        92 => (sw * 4 / 5 - fw, sh * 4 / 5 - fh),
        93 => (sw - fw, sh - fh),
        _ => return false,
    };
    let (w, h) = (w.min(sw - fw).max(200), h.min(sh - fh).max(120));
    gui.move_window(win, if id == 93 { 0 } else { 40 }, if id == 93 { 0 } else { 30 });
    gui.resize_window(win, w, h);
    true
}

/// Wait for one event, then take every event already queued: the loop shape every client uses. Empty on timeout.
pub fn next_events(gui: &mut dyn Gui, timeout_ms: i32) -> Result<Vec<WinEvent>, Errno> {
    let mut out = Vec::new();
    if let Some(e) = gui.wait_event(timeout_ms)? {
        out.push(e);
        while let Some(e) = gui.poll_event() { out.push(e); }
    }
    Ok(out)
}

/// The shell side of the services protocol that the terminal and Program Manager need.
pub trait Host {
    /// The program's current directory.
    fn cwd(&mut self) -> String;
    fn is_dir(&mut self, path: &str) -> bool;
    /// Make `path` the live shell's directory (before handing a command to the console).
    fn shell_chdir(&mut self, path: &str);
    /// Run a command line in `cwd`, capturing its console output (at most 32 KiB): (exit status, output). `None` when
    /// the kernel offers no services protocol.
    fn run_command(&mut self, line: &str, cwd: &str) -> Option<(i32, Vec<u8>)>;
    /// Read a whole file (at most `max` bytes).
    fn read_file(&mut self, path: &str, max: usize) -> Option<Vec<u8>>;
    /// Set (or with `None` remove) a variable of the live shell (the Terminal hands its window to a text program this way).
    fn set_env(&mut self, _name: &str, _value: Option<&str>) {}
}

/// One kernel log record (services v4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRecord { pub seq: u64, pub ms: u32, pub facility: u8, pub level: u8, pub text: String }

/// The kernel log through services v4 (`log_read`, `log_facility`, `log_clear`).
pub trait LogSource {
    /// False when the kernel has no log service.
    fn available(&mut self) -> bool;
    /// Up to `max` records with seq >= cursor, and the cursor to continue with.
    fn read(&mut self, cursor: u64, max: usize) -> (Vec<LogRecord>, u64);
    fn facility(&mut self, index: usize) -> Option<String>;
    fn clear(&mut self);
}

/// How a program behaves on the desktop (decided by its name).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgKind {
    /// A GUI client, or a text program that opens its own console window (`console::WindowPlatform`): launch it as a task.
    /// `single` = one instance only (a second launch raises the first).
    Window { single: bool },
    /// A full-screen game: needs the whole screen (`run_console` with the `!` prefix) until it is an exclusive-surface client.
    Game,
    /// Plain console output (hello, nrc, probe, user programs): run it inside a Terminal window.
    Console,
}

/// Classify a program by its file name ("/bin/edit.efi", "edit", "Edit.EFI" -> `edit`).
pub fn program_kind(path: &str) -> ProgKind {
    let base = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let base = base.strip_suffix(".efi").or_else(|| base.strip_suffix(".EFI")).unwrap_or(base);
    let mut n = [0u8; 16];
    let b = base.as_bytes();
    if b.len() > n.len() { return ProgKind::Console; }
    for (i, c) in b.iter().enumerate() { n[i] = c.to_ascii_lowercase(); }
    match &n[..b.len()] {
        b"files" | b"clock" | b"calc" | b"terminal" | b"logwin" | b"progman" | b"activity" | b"winmine" => ProgKind::Window { single: true },
        // `nc` was the file manager, now the network tool: the Terminal runs it inside its window and shows what it prints
        b"edit" | b"nano" | b"nc" | b"logview" | b"code" | b"man" => ProgKind::Window { single: false },
        b"doom" | b"realms" => ProgKind::Game,
        _ => ProgKind::Console,
    }
}

/// Start `cmdline` ("name arg ...", program `path`) the way the desktop wants it: windowed programs as clients, games on the
/// console, everything else inside a new Terminal window that runs the command. >= 0 or -errno.
pub fn launch_program(gui: &mut dyn Gui, path: &str, cmdline: &str) -> i32 {
    use alloc::format;
    match program_kind(path) {
        ProgKind::Window { single } => gui.launch(path, cmdline, if single { nova_sys::gui::LAUNCH_SINGLE } else { 0 }),
        ProgKind::Game => gui.run_console(&format!("!{}", cmdline)),
        ProgKind::Console => gui.launch("/bin/terminal", &format!("terminal {}", cmdline), 0),
    }
}
