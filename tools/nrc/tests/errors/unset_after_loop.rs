// error: before it is given a value
#![no_main]
#![allow(warnings)]

#[no_mangle]
pub extern "C" fn main(argc: i32, _v: *const u8) -> i32 {
    let mut x: i32;
    let mut i = 0;
    while i < argc { x = i; i += 1; }
    x
}
