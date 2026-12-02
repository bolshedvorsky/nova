// error: out of range
#![no_main]
#![allow(warnings)]
fn f(x: i8) -> i32 { 0 }
#[no_mangle]
pub extern "C" fn main(argc: i32, _v: *const u8) -> i32 {
    f(-129)
}
