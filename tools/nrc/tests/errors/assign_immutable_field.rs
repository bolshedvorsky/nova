// error: immutable
#![no_main]
#![allow(warnings)]
struct S { a: i32 }
#[no_mangle]
pub extern "C" fn main(argc: i32, _v: *const u8) -> i32 {
    let s = S { a: 1 };
    s.a = 2;
    s.a
}
