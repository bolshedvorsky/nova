// Advent of Code 2025, day 7: a beam enters at S and moves down; a splitter (^) stops it and starts beams to its left and
// right. Prints two lines: part one, how many times a beam is split; part two, on how many different paths (timelines) a
// single particle can end up.
//   nrc /usr/src/nrc/examples/aoc2025/day07.rs -o /tmp/day07.efi
//   /tmp/day07.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

include!("lib/input.rs");

const MAX_WIDTH: usize = 1024;

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let input = read_input(argc, argv);
    // how many paths lead into each column of the current line, and of the one below it (0: no beam there)
    let mut beams = [0u64; MAX_WIDTH];
    let mut below = [0u64; MAX_WIDTH];
    let mut col: usize = 0;
    let mut splits: u64 = 0;
    for &c in input {
        if c == b'\n' {
            beams = below;
            below = [0u64; MAX_WIDTH];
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
            b'S' => below[col] = 1,
            b'^' if beams[col] > 0 => {
                splits += 1;
                if col > 0 {
                    below[col - 1] += beams[col];
                }
                below[col + 1] += beams[col];
            }
            b'.' => below[col] += beams[col],
            _ => {}
        }
        col += 1;
    }
    // the paths leaving the manifold: still in `below` if the last line had no newline
    let mut timelines: u64 = 0;
    for &n in if col > 0 { &below } else { &beams } {
        timelines += n;
    }
    answer(splits);
    answer(timelines);
    0
}
