// error: does not cover
#![no_main]
#![allow(warnings)]
enum C { X, Y }
#[no_mangle]
pub extern "C" fn main(argc: i32, _v: *const u8) -> i32 {
    match C::X { C::X => 1, C::Y if argc > 0 => 2 }
}
