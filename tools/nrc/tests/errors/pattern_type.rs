// error: mismatched types
#![no_main]
#![allow(warnings)]

#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *const u8) -> i32 {
    let c: i32 = 5;
    match c { b'L' => 1, _ => 0 }
}
