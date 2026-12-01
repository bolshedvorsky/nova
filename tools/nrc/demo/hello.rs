// Compiled ON Nova by nrc:  nrc /demo/hello.rs -o /hello.efi   (then run /hello.efi)
#![no_main]

extern "C" {
    fn putchar(c: i32) -> i32;
}

unsafe fn say(s: *const u8) {
    let mut i = 0;
    while *s.add(i) != 0 {
        putchar(*s.add(i) as i32);
        i += 1;
    }
}

unsafe fn num(v: i64) {
    if v >= 10 {
        num(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

unsafe fn square(n: i64) -> i64 {
    n * n
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32 {
    say(b"Hello, this program was compiled on Nova by nrc!\n\0".as_ptr());
    for i in 1..=5 {
        say(b"  \0".as_ptr());
        num(i);
        say(b" squared = \0".as_ptr());
        num(square(i));
        putchar(10);
    }
    7
}
