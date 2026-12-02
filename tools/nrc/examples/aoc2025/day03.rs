// Advent of Code 2025, day 3: each line is a bank of digits; add up the largest number each bank gives by keeping some of its
// digits in order. Prints two lines: part one keeps 2 digits, part two keeps 12.
//   nrc /usr/src/nrc/examples/aoc2025/day03.rs -o /tmp/day03.efi
//   /tmp/day03.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

include!("lib/input.rs");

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
    let input = read_input(argc, argv);
    let mut total: u64 = 0;
    let mut total2: u64 = 0;
    let mut start: usize = 0; // where the current line begins
    for i in 0..input.len() + 1 {
        if i == input.len() || input[i] == b'\n' {
            let mut end = i;
            if end > start && input[end - 1] == b'\r' {
                end -= 1;
            }
            total += joltage(&input[start..end], 2);
            total2 += joltage(&input[start..end], 12);
            start = i + 1;
        }
    }
    answer(total);
    answer(total2);
    0
}
