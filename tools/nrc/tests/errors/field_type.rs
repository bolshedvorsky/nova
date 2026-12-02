// error: mismatched types
#![no_main]
#![allow(warnings)]
struct S { a: i32 }
#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *const u8) -> i32 {
    let b: u8 = 1;
    let s = S { a: b };
    s.a
}
