// Advent of Code 2025, day 5: the input holds ranges of fresh ingredient IDs (3-5), a blank line, then IDs. Prints two lines:
// part one, how many of the IDs lie in a range; part two, how many IDs the ranges cover altogether.
//   nrc /usr/src/nrc/examples/aoc2025/day05.rs -o /tmp/day05.efi
//   /tmp/day05.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

include!("lib/input.rs");

#[derive(Clone, Copy)]
struct Range {
    lo: u64,
    hi: u64,
}

const MAX_RANGES: usize = 4096;
static mut RANGES: [Range; MAX_RANGES] = [Range { lo: 0, hi: 0 }; MAX_RANGES];

fn fresh(ranges: &[Range], id: u64) -> bool {
    for r in ranges {
        if r.lo <= id && id <= r.hi {
            return true;
        }
    }
    false
}

// insertion sort by the lower bound: there are only a few hundred ranges
fn sort(ranges: &mut [Range]) {
    for i in 1..ranges.len() {
        let r = ranges[i];
        let mut at = i;
        while at > 0 && ranges[at - 1].lo > r.lo {
            ranges[at] = ranges[at - 1];
            at -= 1;
        }
        ranges[at] = r;
    }
}

// the size of the union of ranges sorted by their lower bound (the bounds are inclusive)
fn covered(sorted: &[Range]) -> u64 {
    let mut total: u64 = 0;
    let mut next: u64 = 0; // the first ID not counted yet
    for r in sorted {
        let from = if r.lo > next { r.lo } else { next };
        if r.hi >= from {
            total += r.hi - from + 1;
            next = r.hi + 1;
        }
    }
    total
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let input = read_input(argc, argv);
    let mut count: usize = 0; // ranges read so far
    let mut found: u64 = 0;
    let mut n: u64 = 0;
    let mut lo: u64 = 0;
    let mut digits_seen = false;
    let mut is_range = false;
    // one pass more than the input, so that the last line needs no newline
    for i in 0..input.len() + 1 {
        let byte = if i < input.len() { input[i] } else { b'\n' };
        match byte {
            b'0'..=b'9' => {
                n = n * 10 + (byte - b'0') as u64;
                digits_seen = true;
            }
            b'-' => {
                lo = n;
                n = 0;
                is_range = true;
            }
            b'\n' if digits_seen => {
                if is_range {
                    if count == MAX_RANGES {
                        return 2;
                    }
                    RANGES[count] = Range { lo: lo, hi: n };
                    count += 1;
                } else if fresh(&RANGES[..count], n) {
                    found += 1;
                }
                n = 0;
                digits_seen = false;
                is_range = false;
            }
            _ => {}
        }
    }
    answer(found);
    sort(&mut RANGES[..count]);
    answer(covered(&RANGES[..count]));
    0
}
