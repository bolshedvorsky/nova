//! The client-side view of the GUI service: an `Event` enum, the `Gui` trait (real service or fake) and the `Host` and
//! `LogSource` traits for the parts of the services protocol the desktop clients also use.
use crate::surface::Surface;
use alloc::string::String;
use alloc::vec::Vec;
use nova_sys::gui::{ev, GuiEvent};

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
    /// Start another client program ("/apps/clock") as a task of the desktop; >= 0 or -errno.
    fn launch(&mut self, path: &str, cmdline: &str, flags: u32) -> i32;
    /// Leave the graphics, run a command line on the text console, come back; the shell's exit status.
    fn run_console(&mut self, cmdline: &str) -> i32;
    /// Service milliseconds (the clock events are stamped with).
    fn ms(&mut self) -> u32;
    fn wallclock(&mut self) -> Option<WallClock>;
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
