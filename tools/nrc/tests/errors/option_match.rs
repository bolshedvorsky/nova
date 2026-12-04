// error: does not cover every value
#![no_main]
#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *mut *mut u8) -> i32 {
    let x: Option<i64> = None;
    match x {
        Some(_) => 1,
    }
}
