// freed blocks are used again, so a program that frees what it takes does not grow
#![no_main]
#![allow(warnings)]
include!("common.rs");

extern "C" {
    fn malloc(n: usize) -> *mut u8;
    fn free(p: *mut u8);
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    let sizes = [1usize, 100, 1024, 1025, 70000, 1048576];
    for &n in &sizes {
        let first = malloc(n);
        free(first);
        let mut same = 0;
        for i in 0..100 {
            let p = malloc(n);
            *p = i as u8;
            *p.add(n - 1) = 1;
            if p == first {
                same += 1;
            }
            free(p);
        }
        show(b"reused\0".as_ptr(), same);
    }
    let a = malloc(64);
    let b = malloc(64);
    *a = 1;
    *b = 2;
    show(b"distinct\0".as_ptr(), ((a != b) && *a == 1) as i64);
    0
}
