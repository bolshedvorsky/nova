// Advent of Code 2025, day 7, part one: a beam enters at S and moves down; a splitter (^) stops it and starts beams to
// its left and right. Prints how many times a beam is split.
//   nrc /usr/src/nrc/examples/aoc2025/day07.rs -o /tmp/day07.efi
//   /tmp/day07.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

include!("lib/input.rs");

const MAX_WIDTH: usize = 1024;

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let input = read_input(argc, argv);
    // which columns carry a beam into the current line, and into the one below it
    let mut beams = [false; MAX_WIDTH];
    let mut below = [false; MAX_WIDTH];
    let mut col: usize = 0;
    let mut splits: u64 = 0;
    for &c in input {
        if c == b'\n' {
            beams = below;
            below = [false; MAX_WIDTH];
            col = 0;
            continue;
        }
        if c == b'\r' {
            continue;
        }
        if col + 1 >= MAX_WIDTH {
            return 2; // the manifold is too wide
        }
        match c {
            b'S' => below[col] = true,
            b'^' if beams[col] => {
                splits += 1;
                if col > 0 {
                    below[col - 1] = true;
                }
                below[col + 1] = true;
            }
            b'.' if beams[col] => below[col] = true,
            _ => {}
        }
        col += 1;
    }
    answer(splits);
    0
}
