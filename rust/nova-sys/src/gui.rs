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
}

pub const LOG_TEXT: usize = 112;
/// NovaLogEntry (services v4): 128 bytes, the kernel ring entry as it is.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LogEntry { pub seq: u64, pub ms: u32, pub facility: u8, pub level: u8, pub len: u16, pub text: [u8; LOG_TEXT] }

/// The start of EFI_RUNTIME_SERVICES: the header and GetTime (the only function the clients use).
#[repr(C)]
pub struct RuntimeServicesHead {
    pub hdr: TableHeader,
    pub get_time: unsafe extern "efiapi" fn(time: *mut EfiTime, caps: *mut c_void) -> Status,
}

const _: () = {
    assert!(core::mem::size_of::<GuiEvent>() == 28);
    assert!(core::mem::size_of::<GuiInfo>() == 28);
    assert!(core::mem::size_of::<LogEntry>() == 128);
};
