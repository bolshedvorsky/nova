// Advent of Code 2025, day 1. The dial (0..99) starts at 50. Prints two lines:
// part one, how often a rotation ends at 0; part two, how often any click reaches 0.
//   nrc /usr/src/nrc/examples/aoc2025/day01.rs -o /tmp/day01.efi
//   /tmp/day01.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

include!("lib/input.rs");

struct Dial {
    pos: i64,
    zeros: i64,
    passes: i64,
}

impl Dial {
    // one rotation: sign is -1 (left) or 1 (right)
    fn turn(&mut self, sign: i64, clicks: i64) {
        // clicks to the right from `ahead` reach 0 once per hundred; turning left is the same on a mirrored dial
        let ahead = if sign > 0 { self.pos } else { (100 - self.pos) % 100 };
        self.passes += (ahead + clicks) / 100;
        self.pos = ((self.pos + sign * clicks) % 100 + 100) % 100;
        if self.pos == 0 {
            self.zeros += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let input = read_input(argc, argv);
    let mut dial = Dial { pos: 50, zeros: 0, passes: 0 };
    let mut sign: i64 = 0; // 0: no rotation being read
    let mut clicks: i64 = 0;
    for &byte in input {
        match byte {
            b'L' => sign = -1,
            b'R' => sign = 1,
            b'0'..=b'9' => clicks = clicks * 10 + (byte - b'0') as i64,
            _ => {
                if sign != 0 {
                    dial.turn(sign, clicks);
                }
                sign = 0;
                clicks = 0;
            }
        }
    }
    if sign != 0 {
        dial.turn(sign, clicks); // the last line need not end with a newline
    }
    answer(dial.zeros as u64);
    answer(dial.passes as u64);
    0
}
