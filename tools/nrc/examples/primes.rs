// The primes below 200 (sieve of Eratosthenes).   nrc /usr/src/nrc/examples/primes.rs -o primes.efi
#![no_main]

extern "C" {
    fn putchar(c: i32) -> i32;
}

static mut SIEVE: [u8; 200] = [0; 200];

unsafe fn num(v: i64) {
    if v >= 10 {
        num(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    for i in 2..200 {
        SIEVE[i] = 1;
    }
    for i in 2..200 {
        if SIEVE[i] != 0 {
            num(i as i64);
            putchar(10);
            let mut j = i * i;
            while j < 200 {
                SIEVE[j] = 0;
                j += i;
            }
        }
    }
    0
}
