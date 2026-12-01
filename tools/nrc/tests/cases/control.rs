#![no_main]
#![allow(warnings, arithmetic_overflow)]
include!("common.rs");

const LIMIT: i32 = 5;
const SPECIAL: i64 = 42;

unsafe fn fib(n: i64) -> i64 {
    if n < 2 {
        return n;
    }
    fib(n - 1) + fib(n - 2)
}

unsafe fn classify(n: i64) -> i64 {
    match n {
        0 => 100,
        1 | 2 | 3 => 200,
        4..=9 => 300,
        SPECIAL => 400,
        _ => 500,
    }
}

unsafe fn bind(n: i64) -> i64 {
    match n {
        0 => 0,
        k => k * 2,
    }
}

unsafe fn pick(flag: bool, a: i64, b: i64) -> i64 {
    if flag {
        a
    } else {
        b
    }
}

unsafe fn collatz(start: u64) -> i64 {
    let mut n = start;
    let mut steps: i64 = 0;
    while n != 1 {
        if n % 2 == 0 {
            n = n / 2;
        } else {
            n = 3 * n + 1;
        }
        steps += 1;
    }
    steps
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32 {
    show(b"fib 20\0".as_ptr(), fib(20));
    let mut i = 0;
    let mut total: i64 = 0;
    loop {
        i += 1;
        if i > 20 {
            break;
        }
        if i % 2 == 0 {
            continue;
        }
        total += i;
    }
    show(b"odd sum\0".as_ptr(), total);
    let mut t2: i64 = 0;
    for k in 0..10 {
        t2 += k;
    }
    show(b"for exclusive\0".as_ptr(), t2);
    let mut t3: i64 = 0;
    for k in 1..=10 {
        t3 += k * k;
    }
    show(b"for inclusive\0".as_ptr(), t3);
    let mut t4: i64 = 0;
    for a in 0..LIMIT {
        for b in 0..LIMIT {
            if b > a {
                break;
            }
            t4 += 1;
        }
    }
    show(b"nested\0".as_ptr(), t4);
    show(b"match 0\0".as_ptr(), classify(0));
    show(b"match 2\0".as_ptr(), classify(2));
    show(b"match 7\0".as_ptr(), classify(7));
    show(b"match const\0".as_ptr(), classify(42));
    show(b"match other\0".as_ptr(), classify(77));
    show(b"bind\0".as_ptr(), bind(21));
    show(b"if expr\0".as_ptr(), pick(true, 1, 2) * 10 + pick(false, 1, 2));
    let v = if total > 50 { 1 } else if total > 10 { 2 } else { 3 };
    show(b"else if\0".as_ptr(), v);
    let blockval = {
        let q = 6;
        q * 7
    };
    show(b"block value\0".as_ptr(), blockval);
    show(b"collatz 27\0".as_ptr(), collatz(27));
    let mut shadow = 1;
    let shadow = shadow + 1;
    let shadow = shadow * 10;
    show(b"shadow\0".as_ptr(), shadow);
    0
}
