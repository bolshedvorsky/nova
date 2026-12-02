// error: immutable
#![no_main]
#![allow(warnings)]

#[no_mangle]
pub extern "C" fn main(argc: i32, _v: *const u8) -> i32 {
    let a = [1, 2];
    a[0] += 1;
    a[0]
}
