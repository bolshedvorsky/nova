// valid Rust that the type checker must accept: integer types that rustc infers from their uses
#![no_main]
#![allow(warnings)]
include!("common.rs");

#[derive(Clone, Copy, PartialEq)]
enum Colour {
    Red,
    Green,
}

const MASK: u32 = 1 << 4;
const BIG: u64 = 2 * 8 + 1;

fn byte(x: u8) -> u8 {
    x
}
fn word(x: u32) -> u32 {
    x
}
fn signed(x: i32) -> i32 {
    x
}
fn pick(c: Colour) -> i64 {
    match c {
        Colour::Red => -1,
        Colour::Green => 1 + 1,
    }
}
fn diverges(x: i32) -> u8 {
    if x > 0 {
        return 1;
    }
    loop {
        return 2;
    }
}
fn size(n: usize) -> usize {
    n
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    unsafe {
        show(b"shift\0".as_ptr(), (word(1 << 3) + word(MASK | 2)) as i64);
        show(b"neg\0".as_ptr(), (signed(-5) + signed(!0) + signed(-(2 * 3))) as i64);
        let n = 3;
        show(b"infer usize\0".as_ptr(), size(n) as i64);
        let mut step = 1;
        let mut i: usize = 0;
        while i < 10 {
            i += step;
        }
        show(b"step\0".as_ptr(), i as i64);
        let small = 7;
        show(b"infer u8\0".as_ptr(), byte(small) as i64);
        let pair = (4, 5);
        show(b"tuple\0".as_ptr(), (size(pair.0) as u32 + word(pair.1)) as i64);
        let list = [1, 2, 3];
        let mut sum: u32 = 0;
        for k in 0..3 {
            sum += word(list[k]);
        }
        show(b"array\0".as_ptr(), sum as i64);
        let chosen = if argc > 0 { 10 } else { 20 };
        show(b"if value\0".as_ptr(), word(chosen) as i64);
        let c = Colour::Green;
        if c == Colour::Green && c != Colour::Red {
            show(b"enum\0".as_ptr(), pick(c) + pick(Colour::Red));
        }
        let wide: u64 = BIG + 1;
        show(b"const\0".as_ptr(), wide as i64);
        show(b"diverge\0".as_ptr(), (diverges(1) + diverges(0)) as i64);
        let p: *const u8 = b"xy\0".as_ptr();
        let q: *mut u8 = 0 as *mut u8;
        let ch = match *p {
            b'a'..=b'z' => 1u8,
            _ => 0,
        };
        show(b"bytes\0".as_ptr(), (byte(ch) + q.is_null() as u8) as i64);
    }
    0
}
