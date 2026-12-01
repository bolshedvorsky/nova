// Sieve of Eratosthenes:  nrc /demo/primes.rs -o /primes.efi
#![no_main]

extern "C" {
    fn putchar(c: i32) -> i32;
    fn calloc(n: usize, m: usize) -> *mut u8;
}

unsafe fn num(v: i64) {
    if v >= 10 {
        num(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32 {
    let n: usize = 2000;
    let sieve = calloc(1, n + 1);
    let mut count: i64 = 0;
    for i in 2..=n {
        if *sieve.add(i) == 0 {
            count += 1;
            if count <= 15 {
                num(i as i64);
                putchar(32);
            }
            let mut j = i * 2;
            while j <= n {
                *sieve.add(j) = 1;
                j += i;
            }
        }
    }
    putchar(10);
    num(count);
    putchar(32);
    putchar(112);
    putchar(10);
    0
}
