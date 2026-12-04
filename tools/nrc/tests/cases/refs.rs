// `==` and `<` on references look at the values; raw pointers at addresses
#![no_main]
#![allow(warnings)]
include!("common.rs");

#[derive(PartialEq)]
struct P {
    x: i32,
    y: i32,
}

#[derive(PartialEq)]
struct Holder<'a> {
    r: &'a i64,
}

fn same(a: &P, b: &P) -> bool {
    a == b
}
fn eq_int(a: &i64, b: &i64) -> bool {
    a == b
}
fn less(a: &u8, b: &u8) -> bool {
    a < b
}
fn twice(a: &&i64, b: &&i64) -> bool {
    a == b
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    let a = P { x: 1, y: 2 };
    let b = P { x: 1, y: 2 };
    let c = P { x: 1, y: 3 };
    show(b"struct\0".as_ptr(), same(&a, &b) as i64);
    show(b"struct differs\0".as_ptr(), same(&a, &c) as i64);
    let m = 7i64;
    let n = 7i64;
    show(b"int\0".as_ptr(), eq_int(&m, &n) as i64);
    show(b"ne\0".as_ptr(), (&m != &n) as i64);
    show(b"less\0".as_ptr(), less(&200u8, &3u8) as i64);
    let rm = &m;
    let rn = &n;
    show(b"ref ref\0".as_ptr(), twice(&rm, &rn) as i64);
    show(b"field\0".as_ptr(), (Holder { r: &m } == Holder { r: &n }) as i64);
    let pa = &a as *const P;
    let pb = &b as *const P;
    show(b"raw\0".as_ptr(), (pa == pb) as i64);
    show(b"raw same\0".as_ptr(), (pa == &a as *const P) as i64);
    0
}
