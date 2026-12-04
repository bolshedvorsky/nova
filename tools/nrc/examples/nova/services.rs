// Ask the kernel about itself through Nova's own interface crate, the same source the Rust programs use.
//   nrc --extern nova_sys=/usr/src/nova-sys/lib.rs /usr/src/nrc/examples/nova/services.rs -o services.efi
#![no_main]

use core::ffi::c_void;
use nova_sys::{Services, SystemTable, NOVA_SERVICES_GUID, SUCCESS};

extern "C" {
    fn system_table() -> *mut u8;
    fn putchar(c: i32) -> i32;
}

unsafe fn say(s: *const u8) {
    let mut i = 0;
    while *s.add(i) != 0 {
        putchar(*s.add(i) as i32);
        i += 1;
    }
}

unsafe fn num(v: u64) {
    if v >= 10 {
        num(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    let st = system_table() as *mut SystemTable;
    // a firmware call through a function pointer of the table
    let con = (*st).con_out;
    let hello: [u16; 11] = [102, 105, 114, 109, 119, 97, 114, 101, 13, 10, 0];
    ((*con).output_string)(con, hello.as_ptr());

    let bs = (*st).boot_services;
    let mut found = 0 as *mut c_void;
    let status = ((*bs).locate_protocol)(&NOVA_SERVICES_GUID, 0 as *mut c_void, &mut found);
    if status != SUCCESS {
        say(b"services: not available (not started by Nova)\n\0".as_ptr());
        return 1;
    }
    let s = found as *mut Services;
    say(b"services version \0".as_ptr());
    num((*s).version as u64);
    say(b", table of \0".as_ptr());
    num((*s).size as u64);
    say(b" bytes\ncores: \0".as_ptr());
    num(((*s).cores)() as u64);
    say(b"\nup \0".as_ptr());
    let ms = (*s).ms; // a function pointer in a local
    num(ms());
    say(b" ms\ncwd: \0".as_ptr());
    let mut cwd = [0u8; 256];
    ((*s).shell_getcwd)(cwd.as_mut_ptr(), 256);
    say(cwd.as_ptr());
    say(b"\n\0".as_ptr());
    ((*s).log_write)(b"app\0".as_ptr(), 3, b"hello from a program nrc compiled\0".as_ptr());
    0
}
