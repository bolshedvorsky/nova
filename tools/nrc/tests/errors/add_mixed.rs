// error: mismatched types
#![no_main]
#![allow(warnings)]

#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *const u8) -> i32 {
    let a: u8 = 1;
    let b: i32 = 2;
    (a + b) as i32
}
