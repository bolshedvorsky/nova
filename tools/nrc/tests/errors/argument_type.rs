// error: mismatched types
#![no_main]
#![allow(warnings)]
fn f(x: u64) -> i32 { 0 }
#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *const u8) -> i32 {
    let a: i32 = 1;
    f(a)
}
