#![no_main]
#![allow(warnings)]
include!("common.rs");

#[repr(C)]
#[derive(Clone, Copy)]
struct Pair(i64, i64);

#[repr(C)]
#[derive(Clone, Copy)]
struct Tagged(u8, i64);

unsafe fn minmax(a: i64, b: i64) -> (i64, i64) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

unsafe fn divmod(a: i64, b: i64) -> (i64, i64) {
    return (a / b, a % b);
}

unsafe fn swap(p: (i64, i64)) -> (i64, i64) {
    (p.1, p.0)
}

unsafe fn sum(xs: &[i64]) -> i64 {
    let mut t: i64 = 0;
    let mut i: usize = 0;
    while i < xs.len() {
        t += xs[i];
        i += 1;
    }
    t
}

unsafe fn fill(xs: &mut [u8], v: u8) {
    let mut i: usize = 0;
    while i < xs.len() {
        xs[i] = v;
        i += 1;
    }
}

unsafe fn count_byte(s: &[u8], b: u8) -> i64 {
    let mut n: i64 = 0;
    for i in 0..s.len() {
        if s[i] == b {
            n += 1;
        }
    }
    n
}

unsafe fn first_last(xs: &[i64]) -> (i64, i64) {
    (xs[0], xs[xs.len() - 1])
}

unsafe fn split(xs: &[i64], at: usize) -> (&[i64], &[i64]) {
    (&xs[..at], &xs[at..])
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32 {
    let t = (3, 4);
    show(b"fields\0".as_ptr(), t.0 * 10 + t.1);
    let (lo, hi) = minmax(9, 2);
    show(b"destructure\0".as_ptr(), lo * 100 + hi);
    let (q, r) = divmod(47, 5);
    show(b"divmod\0".as_ptr(), q * 100 + r);
    let (_, second) = swap((1, 2));
    show(b"swap\0".as_ptr(), second);
    let mut m = (1, 2);
    m.0 = 10;
    m.1 += 5;
    show(b"mutate\0".as_ptr(), m.0 * 100 + m.1);
    let typed: (u8, i64) = (200, 1000);
    show(b"typed\0".as_ptr(), typed.0 as i64 + typed.1);
    let nested = ((1, 2), (3, 4));
    show(b"nested\0".as_ptr(), (nested.0).1 * 10 + (nested.1).0);
    let p = Pair(5, 6);
    show(b"tuple struct\0".as_ptr(), p.0 * 10 + p.1);
    let tg = Tagged(7, 70);
    show(b"tagged\0".as_ptr(), tg.0 as i64 + tg.1);

    let a = [1i64, 2, 3, 4, 5, 6];
    show(b"len\0".as_ptr(), a.len() as i64);
    show(b"sum all\0".as_ptr(), sum(&a));
    show(b"sum range\0".as_ptr(), sum(&a[1..4]));
    show(b"sum from\0".as_ptr(), sum(&a[3..]));
    show(b"sum to\0".as_ptr(), sum(&a[..2]));
    show(b"sum inclusive\0".as_ptr(), sum(&a[2..=3]));
    let s = &a[1..5];
    show(b"slice len\0".as_ptr(), s.len() as i64);
    show(b"subslice\0".as_ptr(), sum(&s[1..3]));
    show(b"index\0".as_ptr(), s[2]);
    let (l, rr) = split(&a, 2);
    show(b"split\0".as_ptr(), sum(l) * 100 + sum(rr));
    let (f, e) = first_last(&a);
    show(b"first last\0".as_ptr(), f * 10 + e);
    show(b"empty\0".as_ptr(), (&a[2..2]).is_empty() as i64);
    let mut buf = [0u8; 8];
    fill(&mut buf[2..6], 9);
    let mut total: i64 = 0;
    for i in 0..8 {
        total = total * 2 + (buf[i] == 9) as i64;
    }
    show(b"fill\0".as_ptr(), total);
    show(b"count\0".as_ptr(), count_byte(b"banana", b'a'));
    let mut ms = [10i64, 20, 30];
    {
        let w = &mut ms[1..];
        w[0] = 99;
    }
    show(b"write through\0".as_ptr(), ms[1]);
    0
}
