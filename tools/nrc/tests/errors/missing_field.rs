// error: missing field
#![no_main]
#![allow(warnings)]
struct S { a: i32, b: i32 }
#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *const u8) -> i32 {
    let s = S { a: 1 };
    s.a
}
