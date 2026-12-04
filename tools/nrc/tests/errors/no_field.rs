// error: no such field
#![no_main]
struct P {
    x: i32,
}
#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *mut *mut u8) -> i32 {
    let p = P { x: 1 };
    p.y
}
