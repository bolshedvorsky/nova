// error: mismatched types
#![no_main]
#![allow(warnings)]

#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *const u8) -> i32 {
    let b: u8 = 1;
    let w: i64 = 2;
    let x = match 1 { 1 => b, _ => w };
    x as i32
}
