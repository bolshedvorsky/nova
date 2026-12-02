// The first fifteen Fibonacci numbers.   nrc /usr/src/nrc/examples/fib.rs -o fib.efi
#![no_main]

extern "C" {
    fn putchar(c: i32) -> i32;
}

unsafe fn num(v: i64) {
    if v >= 10 {
        num(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

fn fib(n: i64) -> i64 {
    if n < 2 {
        return n;
    }
    fib(n - 1) + fib(n - 2)
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    for i in 0..15 {
        num(fib(i));
        putchar(10);
    }
    0
}
