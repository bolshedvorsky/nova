// error: does not cover
#![no_main]
#![allow(warnings)]
enum P { Two(bool, bool) }
#[no_mangle]
pub extern "C" fn main(argc: i32, _v: *const u8) -> i32 {
    match P::Two(true, false) { P::Two(true, _) => 1, P::Two(_, true) => 2 }
}
