// error: immutable
#![no_main]
#![allow(warnings)]
fn f(x: i32) -> i32 { x = 1; x }
#[no_mangle]
pub extern "C" fn main(argc: i32, _v: *const u8) -> i32 {
    f(0)
}
