// error: before it is given a value
#![no_main]
#![allow(warnings)]

#[no_mangle]
pub extern "C" fn main(argc: i32, _v: *const u8) -> i32 {
    let x: i32;
    match argc { 0 => x = 1, _ => {} }
    x
}
