// error: out of range
#![no_main]
#![allow(warnings)]

#[no_mangle]
pub extern "C" fn main(argc: i32, _v: *const u8) -> i32 {
    let a: u8 = 1;
    (a + 256) as i32
}
