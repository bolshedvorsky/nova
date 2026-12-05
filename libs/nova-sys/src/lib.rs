//! Raw definitions for UEFI and the Nova services protocol. `#![no_std]`, our own code; the layouts follow the UEFI
//! specification (table order matters) and `libs/libc/include/nova/services.h` (kept in sync by a test later).
#![no_std]
#![allow(non_snake_case, non_camel_case_types, clippy::missing_safety_doc)]

use core::ffi::c_void;

pub mod desktop;
pub mod gui;
pub mod guard;
pub mod net;

pub type Status = usize;
pub type Handle = *mut c_void;
pub const SUCCESS: Status = 0;
const ERR: Status = 1 << (usize::BITS - 1);
pub const NOT_READY: Status = ERR | 6;
pub const NOT_FOUND: Status = ERR | 14;
pub const UNSUPPORTED: Status = ERR | 3;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Guid { pub a: u32, pub b: u16, pub c: u16, pub d: [u8; 8] }

pub const GOP_GUID: Guid = Guid { a: 0x9042a9de, b: 0x23dc, c: 0x4a38, d: [0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a] };
pub const LOADED_IMAGE_GUID: Guid = Guid { a: 0x5B1B31A1, b: 0x9562, c: 0x11d2, d: [0x8E, 0x3F, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B] };
pub const SIMPLE_FS_GUID: Guid = Guid { a: 0x964E5B22, b: 0x6459, c: 0x11D2, d: [0x8E, 0x39, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B] };
pub const USB_IO_GUID: Guid = Guid { a: 0x2B2F68D6, b: 0x0CD2, c: 0x44cf, d: [0x8E, 0x8B, 0xBB, 0xA2, 0x0B, 0x1B, 0x5B, 0x75] };
/// "NovaSrv": 4e6f7661-5365-7276-a10b-4e6f76615376
pub const NOVA_SERVICES_GUID: Guid = Guid { a: 0x4e6f7661, b: 0x5365, c: 0x7276, d: [0xa1, 0x0b, 0x4e, 0x6f, 0x76, 0x61, 0x53, 0x76] };

#[repr(C)]
pub struct TableHeader { pub signature: u64, pub revision: u32, pub header_size: u32, pub crc32: u32, pub reserved: u32 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct InputKey { pub scan_code: u16, pub unicode: u16 }

#[repr(C)]
pub struct SimpleTextInput {
    pub reset: unsafe extern "efiapi" fn(*mut SimpleTextInput, bool) -> Status,
    pub read_key_stroke: unsafe extern "efiapi" fn(*mut SimpleTextInput, *mut InputKey) -> Status,
    pub wait_for_key: *mut c_void,
}

#[repr(C)]
pub struct SimpleTextOutput {
    pub reset: unsafe extern "efiapi" fn(*mut SimpleTextOutput, bool) -> Status,
    pub output_string: unsafe extern "efiapi" fn(*mut SimpleTextOutput, *const u16) -> Status,
    pub test_string: *mut c_void,
    pub query_mode: unsafe extern "efiapi" fn(*mut SimpleTextOutput, usize, *mut usize, *mut usize) -> Status,
    pub set_mode: *mut c_void,
    pub set_attribute: unsafe extern "efiapi" fn(*mut SimpleTextOutput, usize) -> Status,
    pub clear_screen: unsafe extern "efiapi" fn(*mut SimpleTextOutput) -> Status,
    pub set_cursor_position: unsafe extern "efiapi" fn(*mut SimpleTextOutput, usize, usize) -> Status,
    pub enable_cursor: unsafe extern "efiapi" fn(*mut SimpleTextOutput, bool) -> Status,
    pub mode: *mut TextMode,
}

/// EFI_SIMPLE_TEXT_OUTPUT_MODE (what `SimpleTextOutput.mode` points at).
#[repr(C)]
pub struct TextMode { pub max_mode: i32, pub mode: i32, pub attribute: i32, pub cursor_column: i32, pub cursor_row: i32, pub cursor_visible: u8 }

// ---- graphics output protocol ----
#[repr(C)]
pub struct GopInfo {
    pub version: u32, pub hres: u32, pub vres: u32, pub pixel_format: u32, pub mask: [u32; 4], pub pixels_per_scan_line: u32,
}
#[repr(C)]
pub struct GopMode { pub max_mode: u32, pub mode: u32, pub info: *mut GopInfo, pub info_size: u64, pub frame_buffer_base: u64, pub frame_buffer_size: u64 }
pub const BLT_VIDEO_FILL: u32 = 0;
pub const BLT_BUFFER_TO_VIDEO: u32 = 2;
#[repr(C)]
pub struct Gop {
    pub query_mode: unsafe extern "efiapi" fn(this: *mut Gop, mode: u32, size: *mut usize, info: *mut *mut GopInfo) -> Status,
    pub set_mode: unsafe extern "efiapi" fn(this: *mut Gop, mode: u32) -> Status,
    /// buffer pixels are 4 bytes: blue, green, red, reserved
    pub blt: unsafe extern "efiapi" fn(this: *mut Gop, buffer: *mut c_void, op: u32, sx: usize, sy: usize, dx: usize, dy: usize,
                                       w: usize, h: usize, delta: usize) -> Status,
    pub mode: *mut GopMode,
}

// ---- simple file system / file protocol ----
pub const FILE_INFO_GUID: Guid = Guid { a: 0x09576e92, b: 0x6d3f, c: 0x11d2, d: [0x8E, 0x39, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B] };
pub const FILE_MODE_READ: u64 = 1;
pub const FILE_MODE_WRITE: u64 = 2;
pub const FILE_MODE_CREATE: u64 = 1 << 63;
pub const FILE_DIRECTORY: u64 = 0x10;

#[repr(C)]
pub struct FileProtocol {
    pub revision: u64,
    pub open: unsafe extern "efiapi" fn(*mut FileProtocol, *mut *mut FileProtocol, *const u16, mode: u64, attrs: u64) -> Status,
    pub close: unsafe extern "efiapi" fn(*mut FileProtocol) -> Status,
    pub delete: unsafe extern "efiapi" fn(*mut FileProtocol) -> Status,
    pub read: unsafe extern "efiapi" fn(*mut FileProtocol, *mut usize, *mut u8) -> Status,
    pub write: unsafe extern "efiapi" fn(*mut FileProtocol, *mut usize, *const u8) -> Status,
    pub get_position: unsafe extern "efiapi" fn(*mut FileProtocol, *mut u64) -> Status,
    pub set_position: unsafe extern "efiapi" fn(*mut FileProtocol, u64) -> Status,
    pub get_info: unsafe extern "efiapi" fn(*mut FileProtocol, *const Guid, *mut usize, *mut u8) -> Status,
    pub set_info: unsafe extern "efiapi" fn(*mut FileProtocol, *const Guid, usize, *const u8) -> Status,
    pub flush: unsafe extern "efiapi" fn(*mut FileProtocol) -> Status,
}
#[repr(C)]
pub struct SimpleFileSystem {
    pub revision: u64,
    pub open_volume: unsafe extern "efiapi" fn(*mut SimpleFileSystem, *mut *mut FileProtocol) -> Status,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EfiTime { pub year: u16, pub month: u8, pub day: u8, pub hour: u8, pub minute: u8, pub second: u8, pub pad1: u8,
                     pub nanosecond: u32, pub timezone: i16, pub daylight: u8, pub pad2: u8 }
/// EFI_FILE_INFO: this header, then the UCS-2 file name (NUL terminated).
#[repr(C)]
pub struct FileInfoHeader {
    pub size: u64, pub file_size: u64, pub physical_size: u64, pub create: EfiTime, pub access: EfiTime, pub modify: EfiTime, pub attribute: u64,
}
pub const FILE_INFO_NAME_OFFSET: usize = core::mem::size_of::<FileInfoHeader>();

pub const WARN_DELETE_FAILURE: Status = 1;
pub const INVALID_PARAMETER: Status = ERR | 2;
pub const BUFFER_TOO_SMALL: Status = ERR | 5;
pub const WRITE_PROTECTED: Status = ERR | 8;
pub const VOLUME_FULL: Status = ERR | 11;
pub const ACCESS_DENIED: Status = ERR | 15;

type Fp = *mut c_void; // a function we do not use yet: keeps the table layout exact

/// EFI_BOOT_SERVICES in spec order.
#[repr(C)]
pub struct BootServices {
    pub hdr: TableHeader,
    pub raise_tpl: Fp, pub restore_tpl: Fp, pub allocate_pages: Fp, pub free_pages: Fp, pub get_memory_map: Fp,
    pub allocate_pool: unsafe extern "efiapi" fn(memory_type: u32, size: usize, buffer: *mut *mut c_void) -> Status,
    pub free_pool: unsafe extern "efiapi" fn(*mut c_void) -> Status,
    pub create_event: Fp, pub set_timer: Fp,
    pub wait_for_event: unsafe extern "efiapi" fn(usize, *mut *mut c_void, *mut usize) -> Status,
    pub signal_event: Fp, pub close_event: Fp,
    pub check_event: unsafe extern "efiapi" fn(*mut c_void) -> Status,
    pub install_protocol_interface: Fp, pub reinstall_protocol_interface: Fp, pub uninstall_protocol_interface: Fp,
    pub handle_protocol: unsafe extern "efiapi" fn(Handle, *const Guid, *mut *mut c_void) -> Status,
    pub reserved: Fp, pub register_protocol_notify: Fp,
    pub locate_handle: Fp, pub locate_device_path: Fp, pub install_configuration_table: Fp,
    pub load_image: Fp, pub start_image: Fp,
    pub exit: unsafe extern "efiapi" fn(image: Handle, status: Status, data_size: usize, data: *mut u16) -> Status,
    pub unload_image: Fp, pub exit_boot_services: Fp, pub get_next_monotonic_count: Fp,
    pub stall: unsafe extern "efiapi" fn(microseconds: usize) -> Status,
    pub set_watchdog_timer: unsafe extern "efiapi" fn(usize, u64, usize, *const u16) -> Status,
    pub connect_controller: unsafe extern "efiapi" fn(controller: Handle, drivers: *mut Handle, remaining: *mut c_void, recursive: bool) -> Status,
    pub disconnect_controller: unsafe extern "efiapi" fn(controller: Handle, driver: Handle, child: Handle) -> Status,
    pub open_protocol: Fp, pub close_protocol: Fp,
    pub open_protocol_information: Fp, pub protocols_per_handle: Fp,
    pub locate_handle_buffer: unsafe extern "efiapi" fn(search_type: u32, *const Guid, *mut c_void, *mut usize, *mut *mut Handle) -> Status,
    pub locate_protocol: unsafe extern "efiapi" fn(*const Guid, *mut c_void, *mut *mut c_void) -> Status,
    pub install_multiple_protocol_interfaces: Fp, pub uninstall_multiple_protocol_interfaces: Fp,
    pub calculate_crc32: Fp, pub copy_mem: Fp, pub set_mem: Fp, pub create_event_ex: Fp,
}

#[repr(C)]
pub struct SystemTable {
    pub hdr: TableHeader,
    pub firmware_vendor: *const u16,
    pub firmware_revision: u32,
    pub console_in_handle: Handle,
    pub con_in: *mut SimpleTextInput,
    pub console_out_handle: Handle,
    pub con_out: *mut SimpleTextOutput,
    pub standard_error_handle: Handle,
    pub std_err: *mut SimpleTextOutput,
    pub runtime_services: *mut c_void,
    pub boot_services: *mut BootServices,
    pub number_of_table_entries: usize,
    pub configuration_table: *mut c_void,
}

#[repr(C)]
pub struct LoadedImage {
    pub revision: u32,
    pub parent: Handle,
    pub system_table: *mut SystemTable,
    pub device_handle: Handle,
    pub file_path: *mut c_void,
    pub reserved: *mut c_void,
    pub load_options_size: u32,
    pub load_options: *mut c_void,
    pub image_base: *mut c_void,
    pub image_size: u64,
    /// EfiLoaderCode (1) for an application, EfiBootServicesCode (3) for a driver that stays in memory.
    pub image_code_type: u32,
    pub image_data_type: u32,
}

// ---- the Nova services protocol (nova/services.h), versions 1..4, new functions only ever appended ----
pub const SERVICES_VERSION: u32 = 9;

#[repr(C)]
pub struct Services {
    pub version: u32,
    pub size: u32,
    pub get_context: unsafe extern "efiapi" fn(cwd: *mut u8, cwdmax: u64, env: *mut u8, envmax: u64) -> i32,
    pub run_command: unsafe extern "efiapi" fn(line: *const u8, cwd: *const u8, env: *const u8, input: *const u8, inlen: u64,
                                               out: *mut u8, outmax: u64, outlen: *mut u64) -> i32,
    pub shell_getcwd: unsafe extern "efiapi" fn(buf: *mut u8, max: u64) -> i32,
    pub shell_chdir: unsafe extern "efiapi" fn(path: *const u8) -> i32,
    pub shell_getenv: unsafe extern "efiapi" fn(name: *const u8, value: *mut u8, max: u64) -> i32,
    pub shell_setenv: unsafe extern "efiapi" fn(name: *const u8, value: *const u8) -> i32,
    pub shell_environ: unsafe extern "efiapi" fn(block: *mut u8, max: u64) -> i32,
    pub disk_rescan: unsafe extern "efiapi" fn(),
    pub spawn: unsafe extern "efiapi" fn(path: *const u8, cmdline: *const u8, cwd: *const u8, env: *const u8,
                                         out: *mut u8, outmax: u64, outlen: *mut u64, status: *mut u64) -> i32,
    pub ms: unsafe extern "efiapi" fn() -> u64,
    pub gui: *mut gui::Gui,
    pub pointer: unsafe extern "efiapi" fn(x: *mut u32, y: *mut u32, buttons: *mut u32) -> i32,
    // ---- version 4: the kernel log (see services.h for the semantics of each call) ----
    pub log_write: unsafe extern "efiapi" fn(facility: *const u8, level: i32, msg: *const u8) -> i32,
    pub log_read: unsafe extern "efiapi" fn(cursor: u64, buf: *mut LogEntry, max: u32, next: *mut u64) -> i32,
    pub log_get_level: unsafe extern "efiapi" fn(facility: *const u8) -> i32,
    pub log_set_level: unsafe extern "efiapi" fn(facility: *const u8, level: i32) -> i32,
    /// name of facility number `index` as a NUL-terminated string, null past the last
    pub log_facility: unsafe extern "efiapi" fn(index: u32) -> *const u8,
    pub log_clear: unsafe extern "efiapi" fn(),
    // ---- version 5: resource accounting ----
    /// Report `bytes` of traffic for the running task: kind 0 disk read, 1 disk write, 2 network received, 3 network sent.
    pub acct: unsafe extern "efiapi" fn(kind: u32, bytes: u64),
    // ---- version 6: standard streams ----
    /// Bytes of the piped-in text from `offset` (0 at the end), -1 when nothing is piped in.
    pub read_stdin: unsafe extern "efiapi" fn(offset: u64, buf: *mut u8, max: u64) -> i64,
    pub stdout_captured: unsafe extern "efiapi" fn() -> i32,
    // ---- version 7 ----
    /// Random bytes: 0 hardware seeded, 1 timing only.
    pub entropy: unsafe extern "efiapi" fn(buf: *mut u8, len: u64) -> i32,
    // ---- version 8: the other processor cores (see services.h) ----
    pub cores: unsafe extern "efiapi" fn() -> u32,
    pub job_start: unsafe extern "efiapi" fn(f: JobFn, arg: *mut u8, parts: u32) -> i32,
    pub job_poll: unsafe extern "efiapi" fn() -> i32,
    pub core_busy_us: unsafe extern "efiapi" fn(core: u32) -> u64,
    // ---- version 9: resident services (see services.h) ----
    pub service_register: unsafe extern "efiapi" fn(name: *const u8, version: u32, table: *const c_void) -> i32,
    pub service_lookup: unsafe extern "efiapi" fn(name: *const u8, version: *mut u32) -> *const c_void,
    pub idle_add: unsafe extern "efiapi" fn(f: IdleFn) -> i32,
}

/// A resident image's background work, called by the kernel while it waits (version 9).
pub type IdleFn = unsafe extern "efiapi" fn();

/// One part of a job for another core.
pub type JobFn = unsafe extern "efiapi" fn(arg: *mut u8, part: u32, parts: u32);

/// One kernel log record (NovaLogEntry, 128 bytes). Level 0 critical .. 5 verbose.
pub const LOG_TEXT: usize = 112;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LogEntry { pub seq: u64, pub ms: u32, pub facility: u8, pub level: u8, pub len: u16, pub text: [u8; LOG_TEXT] }
impl LogEntry {
    pub const EMPTY: LogEntry = LogEntry { seq: 0, ms: 0, facility: 0, level: 0, len: 0, text: [0; LOG_TEXT] };
}
/// Number of log levels (critical, error, warning, info, debug, verbose).
pub const LOG_LEVELS: usize = 6;

// ---- USB IO protocol (EFI_USB_IO_PROTOCOL; table order of the spec) ----
pub const TIMEOUT: Status = ERR | 18;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct UsbDeviceDescriptor {
    pub length: u8, pub descriptor_type: u8, pub bcd_usb: u16, pub device_class: u8, pub device_subclass: u8, pub device_protocol: u8,
    pub max_packet0: u8, pub id_vendor: u16, pub id_product: u16, pub bcd_device: u16, pub manufacturer: u8, pub product: u8,
    pub serial: u8, pub num_configurations: u8,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct UsbInterfaceDescriptor {
    pub length: u8, pub descriptor_type: u8, pub interface_number: u8, pub alternate_setting: u8, pub num_endpoints: u8,
    pub interface_class: u8, pub interface_subclass: u8, pub interface_protocol: u8, pub interface: u8,
}
#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub struct UsbEndpointDescriptor { pub length: u8, pub descriptor_type: u8, pub endpoint_address: u8, pub attributes: u8, pub max_packet_size: u16, pub interval: u8 }
#[repr(C)]
pub struct UsbIo {
    pub control_transfer: Fp, pub bulk_transfer: Fp, pub async_interrupt_transfer: Fp,
    pub sync_interrupt_transfer: unsafe extern "efiapi" fn(this: *mut UsbIo, endpoint: u8, data: *mut u8, len: *mut usize, timeout_ms: usize, status: *mut u32) -> Status,
    pub isochronous_transfer: Fp, pub async_isochronous_transfer: Fp,
    pub get_device_descriptor: unsafe extern "efiapi" fn(*mut UsbIo, *mut UsbDeviceDescriptor) -> Status,
    pub get_config_descriptor: Fp,
    pub get_interface_descriptor: unsafe extern "efiapi" fn(*mut UsbIo, *mut UsbInterfaceDescriptor) -> Status,
    pub get_endpoint_descriptor: unsafe extern "efiapi" fn(*mut UsbIo, u8, *mut UsbEndpointDescriptor) -> Status,
    pub get_string_descriptor: Fp, pub get_supported_languages: Fp, pub port_reset: Fp,
}

// ---- pointer protocols ----
/// EFI_SERIAL_IO_PROTOCOL: the firmware's UART driver (the host clipboard bridge talks through it).
pub const SERIAL_IO_GUID: Guid = Guid { a: 0xBB25CF6F, b: 0xF1D4, c: 0x11D2, d: [0x9A, 0x0C, 0x00, 0x90, 0x27, 0x3F, 0xC1, 0xFD] };
#[repr(C)]
pub struct SerialIo {
    pub revision: u32,
    pub reset: unsafe extern "efiapi" fn(*mut SerialIo) -> Status,
    pub set_attributes: unsafe extern "efiapi" fn(*mut SerialIo, u64, u32, u32, u32, u8, u32) -> Status,
    pub set_control_bits: Fp,
    pub get_control_bits: unsafe extern "efiapi" fn(*mut SerialIo, *mut u32) -> Status,
    pub write: unsafe extern "efiapi" fn(*mut SerialIo, *mut usize, *const u8) -> Status,
    pub read: unsafe extern "efiapi" fn(*mut SerialIo, *mut usize, *mut u8) -> Status,
    pub mode: *const SerialMode,
}
#[repr(C)]
pub struct SerialMode { pub control_mask: u32, pub timeout: u32, pub baud_rate: u64, pub receive_fifo_depth: u32, pub data_bits: u32, pub parity: u32, pub stop_bits: u32 }
pub const ABSOLUTE_POINTER_GUID: Guid = Guid { a: 0x8D59D32B, b: 0xC655, c: 0x4AE9, d: [0x9B, 0x15, 0xF2, 0x59, 0x04, 0x99, 0x2A, 0x43] };
pub const SIMPLE_POINTER_GUID: Guid = Guid { a: 0x31878c87, b: 0x0b75, c: 0x11d5, d: [0x9a, 0x4f, 0x00, 0x90, 0x27, 0x3f, 0xc1, 0x4d] };
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct AbsoluteState { pub x: u64, pub y: u64, pub z: u64, pub active_buttons: u32 }
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct AbsoluteMode { pub abs_min_x: u64, pub abs_min_y: u64, pub abs_min_z: u64, pub abs_max_x: u64, pub abs_max_y: u64, pub abs_max_z: u64, pub attributes: u32 }
#[repr(C)]
pub struct AbsolutePointer {
    pub reset: Fp,
    pub get_state: unsafe extern "efiapi" fn(*mut AbsolutePointer, *mut AbsoluteState) -> Status,
    pub wait_for_input: *mut c_void,
    pub mode: *mut AbsoluteMode,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SimpleState { pub rel_x: i32, pub rel_y: i32, pub rel_z: i32, pub left: u8, pub right: u8 }
#[repr(C)]
pub struct SimplePointer {
    pub reset: Fp,
    pub get_state: unsafe extern "efiapi" fn(*mut SimplePointer, *mut SimpleState) -> Status,
    pub wait_for_input: *mut c_void,
    pub mode: *mut c_void,
}
/// LocateHandleBuffer search types.
pub const ALL_HANDLES: u32 = 0;
pub const BY_PROTOCOL: u32 = 2;
