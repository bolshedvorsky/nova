// Advent of Code 2025, day 3: each line is a bank of digits; add up the largest number each bank gives by keeping some of its
// digits in order. Prints two lines: part one keeps 2 digits, part two keeps 12.
//   nrc /usr/src/nrc/examples/aoc2025/day03.rs -o /tmp/day03.efi
//   /tmp/day03.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

extern "C" {
    fn putchar(c: i32) -> i32;
    fn fopen(path: *const u8, mode: *const u8) -> *mut u8;
    fn fgetc(f: *mut u8) -> i32;
    fn fclose(f: *mut u8) -> i32;
}

const MAX_BANK: usize = 1024;

unsafe fn num(v: u64) {
    if v >= 10 {
        num(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

// The largest number made of `count` digits kept in order (0 for a bank that is too short). Digits are chosen from the
// left: each is the first largest one that still leaves enough digits behind it for the rest.
fn joltage(bank: &[u8], count: usize) -> u64 {
    if bank.len() < count {
        return 0;
    }
    let mut value: u64 = 0;
    let mut start: usize = 0;
    for picked in 0..count {
        let end = bank.len() - (count - picked - 1);
        let mut at = start;
        for i in start + 1..end {
            if bank[i] > bank[at] {
                at = i;
            }
        }
        value = value * 10 + (bank[at] - b'0') as u64;
        start = at + 1;
    }
    value
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let path = if argc > 1 { *argv.add(1) } else { b"input.txt\0".as_ptr() };
    let f = fopen(path, b"rb\0".as_ptr());
    if f.is_null() {
        return 1;
    }
    let mut bank = [0u8; MAX_BANK];
    let mut len: usize = 0;
    let mut total: u64 = 0;
    let mut total2: u64 = 0;
    loop {
        let c = fgetc(f);
        // the end of the file also ends the last bank
        let byte = if c < 0 { b'\n' } else { c as u8 };
        match byte {
            b'0'..=b'9' if len < MAX_BANK => {
                bank[len] = byte;
                len += 1;
            }
            b'0'..=b'9' => return 2, // a longer bank than the buffer holds
            b'\n' => {
                total += joltage(&bank[..len], 2);
                total2 += joltage(&bank[..len], 12);
                len = 0;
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
