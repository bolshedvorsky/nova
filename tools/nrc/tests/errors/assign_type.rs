// error: mismatched types
#![no_main]
#![allow(warnings)]

#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *const u8) -> i32 {
    let mut a: i32 = 5;
    let b: u8 = 1;
    a = b;
    a
}
