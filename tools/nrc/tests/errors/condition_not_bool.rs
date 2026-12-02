// error: mismatched types
#![no_main]
#![allow(warnings)]

#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *const u8) -> i32 {
    let a = 5;
    if a { 1 } else { 0 }
}
