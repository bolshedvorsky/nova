// error: mismatched types
#![no_main]
fn f(a: Option<u8>) {}
#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *mut *mut u8) -> i32 {
    let x: Option<i64> = None;
    f(x);
    0
}
