// error: immutable
#![no_main]
#![allow(warnings)]

#[no_mangle]
pub extern "C" fn main(argc: i32, _v: *const u8) -> i32 {
    for i in 0..3 { i += 1; }
    0
}
