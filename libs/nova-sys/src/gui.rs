//! The GUI service table (`libs/libc/include/nova/gui.h`) and the services-v4 log record, exact C layout, append-only.
//! `nova-gui` checks these against the C header in a host test.
use crate::{EfiTime, Status, TableHeader};
use core::ffi::c_void;

pub const GUI_VERSION: u32 = 1;

/// `NovaGuiEvent.type` values.
pub mod ev {
    pub const NONE: i32 = 0;
    pub const KEY: i32 = 1;
    pub const MOUSE: i32 = 2;
    pub const BUTTON: i32 = 3;
    pub const FOCUS: i32 = 4;
    pub const CLOSE: i32 = 5;
    pub const RESIZE: i32 = 6;
    pub const WHEEL: i32 = 7;
}
/// `create_window` flags.
pub mod wf {
    pub const RESIZABLE: u32 = 1;
    pub const NOFRAME: u32 = 2;
    pub const DESKTOP: u32 = 4;
    pub const FULLSCREEN: u32 = 8;
    pub const NOMIN: u32 = 16;
}
pub const NORMAL: i32 = 0;
pub const MINIMIZED: i32 = 1;
pub const MAXIMIZED: i32 = 2;
pub const LAUNCH_SINGLE: u32 = 1;

/// NovaGuiEvent: 28 bytes.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct GuiEvent { pub kind: i32, pub win: i32, pub a: i32, pub b: i32, pub c: i32, pub d: i32, pub ms: u32 }

/// NovaGuiSurface: pixels are 0x00RRGGBB (BGRX in memory), rows `stride` pixels apart.
#[repr(C)]
pub struct GuiSurface { pub pixels: *mut u32, pub width: i32, pub height: i32, pub stride: i32 }

/// NovaGuiInfo.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct GuiInfo { pub x: i32, pub y: i32, pub width: i32, pub height: i32, pub flags: u32, pub state: i32, pub focused: i32 }

/// NovaGuiProc: one row of the process list (96 bytes). Row 0 is the kernel itself (flags bit 0).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GuiProc {
    pub id: u32, pub flags: u32, pub windows: u32,
    /// total milliseconds the task has run
    pub cpu_ms: u32,
    /// service time the task started
    pub start_ms: u32,
    /// estimated memory: stack plus window surfaces, KiB
    pub mem_kb: u32,
    pub disk_read: u64, pub disk_write: u64, pub net_rx: u64, pub net_tx: u64,
    pub name: [u8; 40],
}
impl GuiProc { pub const EMPTY: GuiProc = GuiProc { id: 0, flags: 0, windows: 0, cpu_ms: 0, start_ms: 0, mem_kb: 0, disk_read: 0, disk_write: 0, net_rx: 0, net_tx: 0, name: [0; 40] }; }
pub const PROC_KERNEL: u32 = 1;

/// NovaGuiSys: system-wide numbers (64 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GuiSys {
    pub uptime_ms: u32, pub tasks: u32, pub windows: u32,
    /// the kernel's heap, KiB in use / most ever in use
    pub heap_kb: u32, pub heap_peak_kb: u32,
    /// 1 when a network interface exists (0 today: no networking yet)
    pub net_present: u32,
    pub disk_read: u64, pub disk_write: u64, pub disk_ops: u64, pub net_rx: u64, pub net_tx: u64,
}

type Cstr = *const u8;

/// NovaGui: the table behind `Services.gui`. Check `offset_of!(Gui, field) < size` before using newer functions.
#[repr(C)]
pub struct Gui {
    pub version: u32,
    pub size: u32,
    pub create_window: unsafe extern "efiapi" fn(title: Cstr, w: i32, h: i32, flags: u32) -> i32,
    pub destroy_window: unsafe extern "efiapi" fn(win: i32) -> i32,
    pub get_surface: unsafe extern "efiapi" fn(win: i32, s: *mut GuiSurface) -> i32,
    pub present: unsafe extern "efiapi" fn(win: i32, x: i32, y: i32, w: i32, h: i32) -> i32,
    pub wait_event: unsafe extern "efiapi" fn(ev: *mut GuiEvent, timeout_ms: i32) -> i32,
    pub poll_event: unsafe extern "efiapi" fn(ev: *mut GuiEvent) -> i32,
    pub set_title: unsafe extern "efiapi" fn(win: i32, title: Cstr) -> i32,
    pub set_icon: unsafe extern "efiapi" fn(win: i32, icon: i32) -> i32,
    pub move_window: unsafe extern "efiapi" fn(win: i32, x: i32, y: i32) -> i32,
    pub resize_window: unsafe extern "efiapi" fn(win: i32, w: i32, h: i32) -> i32,
    pub raise_window: unsafe extern "efiapi" fn(win: i32) -> i32,
    pub focus_window: unsafe extern "efiapi" fn(win: i32) -> i32,
    pub set_state: unsafe extern "efiapi" fn(win: i32, state: i32) -> i32,
    pub get_info: unsafe extern "efiapi" fn(win: i32, info: *mut GuiInfo) -> i32,
    pub set_fullscreen: unsafe extern "efiapi" fn(win: i32, on: i32) -> i32,
    pub screen_size: unsafe extern "efiapi" fn(w: *mut i32, h: *mut i32),
    pub launch: unsafe extern "efiapi" fn(path: Cstr, cmdline: Cstr, flags: u32) -> i32,
    pub run_console: unsafe extern "efiapi" fn(cmdline: Cstr) -> i32,
    pub ms: unsafe extern "efiapi" fn() -> u32,
    /// Activity Monitor: fill `p` with process row `index` (0 = the kernel, then the client tasks); 1, or 0 past the last.
    pub proc_info: unsafe extern "efiapi" fn(index: i32, p: *mut GuiProc) -> i32,
    pub sys_info: unsafe extern "efiapi" fn(s: *mut GuiSys),
    /// The system clipboard (UTF-8 text, at most `CLIP_MAX` bytes): replace it with `len` bytes; 0 or -errno.
    pub clip_set: unsafe extern "efiapi" fn(data: *const u8, len: u32) -> i32,
    /// Copy up to `cap` bytes of the clipboard into `buf` (may be null to ask the size); returns the full length.
    pub clip_get: unsafe extern "efiapi" fn(buf: *mut u8, cap: u32) -> i32,
}

/// Largest clipboard content in bytes.
pub const CLIP_MAX: usize = 65536;

/// The start of EFI_RUNTIME_SERVICES: the header and GetTime (the only function the clients use).
#[repr(C)]
pub struct RuntimeServicesHead {
    pub hdr: TableHeader,
    pub get_time: unsafe extern "efiapi" fn(time: *mut EfiTime, caps: *mut c_void) -> Status,
}

const _: () = {
    assert!(core::mem::size_of::<GuiEvent>() == 28);
    assert!(core::mem::size_of::<GuiInfo>() == 28);
    assert!(core::mem::size_of::<GuiProc>() == 96);
    assert!(core::mem::size_of::<GuiSys>() == 64);
};
