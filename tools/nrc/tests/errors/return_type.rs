// error: mismatched types
#![no_main]
#![allow(warnings)]
fn f(x: u8) -> i32 { x }
#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *const u8) -> i32 {
    f(1)
}
