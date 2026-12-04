// error: `?` needs a function
#![no_main]
fn g() -> Option<u8> {
    None
}
fn f() -> u8 {
    g()?
}
#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *mut *mut u8) -> i32 {
    f() as i32
}
