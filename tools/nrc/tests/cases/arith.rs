#![no_main]
#![allow(warnings, arithmetic_overflow)]
include!("common.rs");

unsafe fn sum_to(n: i64) -> i64 {
    let mut s: i64 = 0;
    let mut i: i64 = 1;
    while i <= n {
        s += i;
        i += 1;
    }
    s
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32 {
    show(b"add\0".as_ptr(), 40 + 2);
    show(b"sub\0".as_ptr(), 40 - 50);
    show(b"mul\0".as_ptr(), 123456 * 789);
    show(b"div\0".as_ptr(), 100 / 7);
    show(b"neg div\0".as_ptr(), (0 - 100) / 7);
    show(b"rem\0".as_ptr(), 100 % 7);
    show(b"neg rem\0".as_ptr(), (0 - 100) % 7);
    show(b"and\0".as_ptr(), 0xF0F0 & 0x0FF0);
    show(b"or\0".as_ptr(), 0xF0 | 0x0F);
    show(b"xor\0".as_ptr(), 0xFF ^ 0x0F);
    show(b"shl\0".as_ptr(), 1 << 20);
    show(b"shr\0".as_ptr(), 1048576 >> 3);
    let neg: i64 = 0 - 64;
    show(b"asr\0".as_ptr(), neg >> 2);
    let big: u64 = 0xFFFFFFFFFFFFFFF0;
    show(b"lsr\0".as_ptr(), (big >> 60) as i64);
    // narrow types wrap
    let a: u8 = 250;
    let b: u8 = a + 10;
    show(b"u8 wrap\0".as_ptr(), b as i64);
    let c: i8 = 127;
    let d: i8 = c + 1;
    show(b"i8 wrap\0".as_ptr(), d as i64);
    let e: i16 = 32767;
    let f: i16 = e + 2;
    show(b"i16 wrap\0".as_ptr(), f as i64);
    let g: u32 = 4000000000;
    let h: u32 = g + g;
    show(b"u32 wrap\0".as_ptr(), h as i64);
    let i: i32 = 2147483647;
    let j: i32 = i + 1;
    show(b"i32 wrap\0".as_ptr(), j as i64);
    // casts
    show(b"cast u8\0".as_ptr(), 300i64 as u8 as i64);
    show(b"cast i8\0".as_ptr(), 200 as u8 as i8 as i64);
    show(b"cast i32 to u32\0".as_ptr(), (0 - 1) as i32 as u32 as i64);
    show(b"cast u16\0".as_ptr(), 70000i64 as u16 as i64);
    // signed and unsigned compares
    let sm: i32 = 0 - 5;
    let um: u32 = 5;
    show(b"slt\0".as_ptr(), (sm < 3) as i64);
    show(b"ult\0".as_ptr(), ((sm as u32) < 3) as i64);
    show(b"ge\0".as_ptr(), (um >= 5) as i64);
    show(b"ne\0".as_ptr(), (um != 5) as i64);
    show(b"not bool\0".as_ptr(), (!(um == 5)) as i64);
    show(b"bitnot\0".as_ptr(), (!0xF0u8) as i64);
    show(b"and and\0".as_ptr(), (um > 1 && um < 9) as i64);
    show(b"or or\0".as_ptr(), (um > 9 || um < 3) as i64);
    show(b"sum\0".as_ptr(), sum_to(100));
    show(b"precedence\0".as_ptr(), 2 + 3 * 4 - 10 / 5 + (1 << 2 | 1));
    let mut x: i64 = 10;
    x += 5;
    x *= 3;
    x -= 4;
    x /= 2;
    x %= 7;
    x <<= 3;
    x >>= 1;
    x |= 1;
    x &= 0xFF;
    x ^= 2;
    show(b"compound\0".as_ptr(), x);
    show(b"hex bin oct\0".as_ptr(), 0xff + 0b101 + 0o17);
    show(b"char\0".as_ptr(), 'A' as i64 + b'b' as i64);
    0
}
