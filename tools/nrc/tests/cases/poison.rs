// The runtime fills freed memory with 0xCC (small blocks are never reused, so they can still be read).
#![no_main]

extern "C" {
    fn putchar(c: i32) -> i32;
    fn malloc(n: usize) -> *mut u8;
    fn free(p: *mut u8);
    fn memset(d: *mut u8, c: i32, n: usize) -> *mut u8;
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    let a = malloc(40);
    let b = malloc(8);
    memset(a, 7, 40);
    memset(b, 9, 8);
    free(a);
    let mut i: usize = 0;
    while i < 40 {
        if *a.add(i) != 0xCC {
            putchar(78); // N
            return 1;
        }
        i += 1;
    }
    if *b != 9 {
        putchar(66); // B
        return 2;
    }
    putchar(89); // Y
    putchar(10);
    0
}
