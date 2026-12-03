//! The boundary between the kernel and the desktop program (`/bin/desktop`). The kernel publishes `Host` on its own
//! protocol GUID; the desktop calls it for everything the window system needs from the platform. Strings are
//! (pointer, length) UTF-8. Add fields at the end only and raise `VERSION` when you do.
use crate::{gui::Gui, Guid};

/// 2: `register_service`; the desktop is a resident driver that registers a `Desktop` service. 3: `slice`.
pub const VERSION: u32 = 3;
/// `key_poll` sets this bit in the scan code when Alt was held.
pub const KEY_ALT: u16 = 0x8000;
/// The name the desktop registers its `Desktop` table under.
pub const SERVICE_NAME: &str = "desktop";
/// 2: `current_task`, `kill_task`. 3: `abort_current`.
pub const SERVICE_VERSION: u32 = 3;

/// What the resident desktop offers the kernel.
#[repr(C)]
pub struct Desktop {
    pub version: u32,
    pub size: u32,
    /// Run one desktop session until the user leaves it: 0 done, 1 could not start, 2 no graphics.
    pub session: unsafe extern "efiapi" fn() -> i32,
    /// The slot of the client task that is running now, -1 outside one.
    pub current_task: unsafe extern "efiapi" fn() -> i32,
    /// End another client task: it never runs again and its windows go. 0, or -1 (no such task, or the running one).
    pub kill_task: unsafe extern "efiapi" fn(slot: i32) -> i32,
    /// End the running client task from inside it; returns only when none is running.
    pub abort_current: unsafe extern "efiapi" fn(),
}
/// "NovaDsk": 4e6f7661-4465-736b-a10b-4e6f76614473
pub const HOST_GUID: Guid = Guid { a: 0x4e6f7661, b: 0x4465, c: 0x736b, d: [0xa1, 0x0b, 0x4e, 0x6f, 0x76, 0x61, 0x44, 0x73] };

/// The desktop's receiver for disk and network traffic the kernel counts (kinds as in `Services::acct`).
pub type AcctSink = unsafe extern "efiapi" fn(kind: u32, bytes: u64);

#[repr(C)]
pub struct Host {
    pub version: u32,
    pub size: u32,
    /// Publish the window service to client programs and take the kernel's traffic counts; null / None withdraws.
    pub publish: unsafe extern "efiapi" fn(table: *mut Gui, acct: Option<AcctSink>),
    /// While true, programs that end must leave the screen alone.
    pub screen_owned: unsafe extern "efiapi" fn(owned: u32),
    pub ms: unsafe extern "efiapi" fn() -> u32,
    pub sleep: unsafe extern "efiapi" fn(ms: u32),
    pub heap_kb: unsafe extern "efiapi" fn(used: *mut u32, peak: *mut u32),
    pub gfx_open: unsafe extern "efiapi" fn() -> u32,
    pub gfx_close: unsafe extern "efiapi" fn(),
    pub desktop_size: unsafe extern "efiapi" fn(w: *mut i32, h: *mut i32),
    pub present: unsafe extern "efiapi" fn(frame: *const u32, pixels: usize),
    /// 1 and the state when the pointer changed.
    pub pointer: unsafe extern "efiapi" fn(x: *mut i32, y: *mut i32, buttons: *mut u32) -> u32,
    pub wheel: unsafe extern "efiapi" fn() -> i32,
    pub key_poll: unsafe extern "efiapi" fn(scan: *mut u16, ch: *mut u16) -> u32,
    pub host_attach: unsafe extern "efiapi" fn() -> u32,
    pub host_detach: unsafe extern "efiapi" fn(),
    pub host_read: unsafe extern "efiapi" fn(buf: *mut u8, cap: usize) -> usize,
    pub host_write: unsafe extern "efiapi" fn(data: *const u8, len: usize),
    pub run_program: unsafe extern "efiapi" fn(path: *const u8, path_len: usize, cmd: *const u8, cmd_len: usize) -> i32,
    pub console_run: unsafe extern "efiapi" fn(cmd: *const u8, len: usize) -> i32,
    pub console_print: unsafe extern "efiapi" fn(s: *const u8, len: usize),
    pub console_wait_key: unsafe extern "efiapi" fn(),
    /// level 0 debug, 1 info, 2 warning, 3 error
    pub log: unsafe extern "efiapi" fn(level: u32, msg: *const u8, len: usize),
    pub log_flush: unsafe extern "efiapi" fn(),
    /// Add `table` to the kernel's service registry under a name; 0, or -1 when the name is taken or invalid.
    pub register_service: unsafe extern "efiapi" fn(name: *const u8, name_len: usize, version: u32, table: *const core::ffi::c_void) -> i32,
    /// Preemption: the client about to run gets `ms` milliseconds, then `yield_now` is called from inside its own code;
    /// None ends the slice.
    pub slice: unsafe extern "efiapi" fn(yield_now: Option<unsafe extern "efiapi" fn()>, ms: u32),
}
