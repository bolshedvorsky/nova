//! Raw definitions for UEFI and the Nova services protocol. `#![no_std]`, our own code; the layouts follow the UEFI
//! specification (table order matters) and `libs/libc/include/nova/services.h` (kept in sync by a test later).
#![no_std]
#![allow(non_snake_case, non_camel_case_types, clippy::missing_safety_doc)]

use core::ffi::c_void;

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
    pub mode: *mut c_void,
}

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
    pub connect_controller: Fp, pub disconnect_controller: Fp, pub open_protocol: Fp, pub close_protocol: Fp,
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
}

// ---- the Nova services protocol (nova/services.h), versions 1..3, new functions only ever appended ----
pub const SERVICES_VERSION: u32 = 3;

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
    pub gui: *mut c_void,
    pub pointer: unsafe extern "efiapi" fn(x: *mut u32, y: *mut u32, buttons: *mut u32) -> i32,
}
