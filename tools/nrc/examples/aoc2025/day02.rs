// Advent of Code 2025, day 2: add up the invalid IDs in the ranges. Prints two lines:
// part one, some digits written twice (6464); part two, written two or more times (111, 121212).
//   nrc /usr/src/nrc/examples/aoc2025/day02.rs -o /tmp/day02.efi
//   /tmp/day02.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

extern "C" {
    fn putchar(c: i32) -> i32;
    fn fopen(path: *const u8, mode: *const u8) -> *mut u8;
    fn fgetc(f: *mut u8) -> i32;
    fn fclose(f: *mut u8) -> i32;
}

unsafe fn num(v: u64) {
    if v >= 10 {
        num(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

// The doubled numbers with `d` digits in each half are h * (10^d + 1), so those inside lo..=hi are an arithmetic series.
fn sum_doubled(lo: u64, hi: u64) -> u64 {
    let mut sum: u64 = 0;
    let mut pow: u64 = 10; // 10^d
    for _d in 1..=9 {
        let step = pow + 1;
        let mut first = (lo + step - 1) / step;
        if first < pow / 10 {
            first = pow / 10; // the half has no leading zero
        }
        let mut last = hi / step;
        if last > pow - 1 {
            last = pow - 1;
        }
        if first <= last {
            sum += step * ((first + last) * (last - first + 1) / 2);
        }
        pow *= 10;
    }
    sum
}

// the sum of first..=last (zero when empty), each times `step`
fn series(step: u64, first: u64, last: u64) -> u64 {
    if first > last {
        return 0;
    }
    step * ((first + last) * (last - first + 1) / 2)
}

// For every length, add the numbers made of a repeated block. 111111 has blocks of 1, 2 and 3 digits, so each number is
// counted only for its shortest block: own[d] is the sum for blocks of d digits minus what shorter blocks already gave.
fn sum_repeated(lo: u64, hi: u64) -> u64 {
    let mut pow = [1u64; 19];
    for i in 1..19 {
        pow[i] = pow[i - 1] * 10;
    }
    let mut total: u64 = 0;
    for len in 2..=18 {
        let mut own = [0u64; 19];
        for d in 1..len {
            if len % d != 0 {
                continue;
            }
            // a number of `len` digits with period d is block * step
            let step = (pow[len] - 1) / (pow[d] - 1);
            let mut first = (lo + step - 1) / step;
            if first < pow[d - 1] {
                first = pow[d - 1];
            }
            let mut last = hi / step;
            if last > pow[d] - 1 {
                last = pow[d] - 1;
            }
            let mut sum = series(step, first, last);
            for e in 1..d {
                if d % e == 0 {
                    sum -= own[e];
                }
            }
            own[d] = sum;
            total += sum;
        }
    }
    total
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let path = if argc > 1 { *argv.add(1) } else { b"input.txt\0".as_ptr() };
    let f = fopen(path, b"rb\0".as_ptr());
    if f.is_null() {
        return 1;
    }
    let mut total: u64 = 0;
    let mut total2: u64 = 0;
    let mut lo: u64 = 0;
    let mut n: u64 = 0;
    loop {
        let c = fgetc(f);
        // the end of the file also ends the last range
        let byte = if c < 0 { b',' } else { c as u8 };
        match byte {
            b'0'..=b'9' => n = n * 10 + (byte - b'0') as u64,
            b'-' => {
                lo = n;
                n = 0;
            }
            b',' if n > 0 => {
                total += sum_doubled(lo, n);
                total2 += sum_repeated(lo, n);
                n = 0;
            }
            _ => {}
        }
        if c < 0 {
            break;
        }
    }
    fclose(f);
    num(total);
    putchar(10);
    num(total2);
    putchar(10);
    0
}
