// error: moving out of
#![no_main]
struct H {
    s: String,
}
fn eat(s: String) {}
#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *mut *mut u8) -> i32 {
    let h = H { s: String::new() };
    let r = &h;
    eat(r.s);
    0
}
