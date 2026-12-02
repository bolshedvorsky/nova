// error: does not cover
#![no_main]
#![allow(warnings)]

#[no_mangle]
pub extern "C" fn main(argc: i32, _v: *const u8) -> i32 {
    match argc { 0 => 1, 1..=9 => 2 }
}
