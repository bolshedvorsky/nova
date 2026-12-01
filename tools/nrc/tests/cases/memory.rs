#![no_main]
#![allow(warnings, arithmetic_overflow)]
include!("common.rs");

const N: usize = 8;
static mut TABLE: [i32; 8] = [0; 8];
static mut COUNTER: i64 = 5;
static mut SEED: u32 = 12345;
static mut GRID: [[u8; 4]; 3] = [[0; 4]; 3];

unsafe fn next_rand() -> u32 {
    SEED = SEED * 1103515245 + 12345;
    (SEED >> 16) & 0x7fff
}

unsafe fn str_len(s: *const u8) -> usize {
    let mut n = 0;
    while *s.add(n) != 0 {
        n += 1;
    }
    n
}

unsafe fn swap(a: *mut i64, b: *mut i64) {
    let t = *a;
    *a = *b;
    *b = t;
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32 {
    let mut i = 0;
    while i < N {
        TABLE[i] = (i * i) as i32;
        i += 1;
    }
    let mut sum: i64 = 0;
    for k in 0..N {
        sum += TABLE[k] as i64;
    }
    show(b"table sum\0".as_ptr(), sum);
    COUNTER += 10;
    show(b"counter\0".as_ptr(), COUNTER);
    next_rand();
    show(b"rand\0".as_ptr(), next_rand() as i64);
    GRID[1][2] = 7;
    GRID[2][3] = 9;
    show(b"grid\0".as_ptr(), (GRID[1][2] as i64) * 10 + GRID[2][3] as i64);
    show(b"strlen\0".as_ptr(), str_len(b"hello, world\0".as_ptr()) as i64);
    let mut buf = [0u8; 16];
    let mut j = 0;
    while j < 5 {
        buf[j] = 65 + j as u8;
        j += 1;
    }
    buf[5] = 0;
    say(buf.as_ptr());
    nl();
    let mut a: i64 = 1;
    let mut b: i64 = 2;
    swap(&mut a, &mut b);
    show(b"swap\0".as_ptr(), a * 10 + b);
    let arr = [10i64; 4];
    let p = &arr[0] as *const i64;
    show(b"ptr add\0".as_ptr(), *p.add(3) + *p);
    let q = p.add(3);
    show(b"ptr sub\0".as_ptr(), *q.sub(1));
    let words = [0u32; 6];
    let bytes = words.as_ptr() as *const u8;
    show(b"byte string len\0".as_ptr(), b"abc\0".len() as i64);
    let mut local: [i32; 6] = [0; 6];
    local[3] = 8;
    show(b"local array\0".as_ptr(), local[3] as i64 + local[0] as i64);
    show(b"ptr diff\0".as_ptr(), (q as usize - p as usize) as i64);
    0
}
