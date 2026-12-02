// error: does not cover
#![no_main]
#![allow(warnings)]
#[derive(Clone, Copy)]
enum E { A, B(bool) }
#[no_mangle]
pub extern "C" fn main(argc: i32, _v: *const u8) -> i32 {
    let e = E::A;
    match e { E::A => 1, E::B(true) => 2 }
}
