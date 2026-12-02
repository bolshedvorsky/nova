// error: mismatched types
#![no_main]
#![allow(warnings)]
#[derive(PartialEq)]
enum A { X }
enum B { Y }
fn f(a: A) -> i32 { 0 }
#[no_mangle]
pub extern "C" fn main(_c: i32, _v: *const u8) -> i32 {
    f(B::Y)
}
