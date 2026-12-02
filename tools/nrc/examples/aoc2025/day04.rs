// Advent of Code 2025, day 4: in a grid of paper rolls (@), a roll with fewer than four rolls among its eight neighbours can
// be reached. Prints two lines: part one, how many can be reached at the start; part two, how many can be removed in total
// when every removal may free others.
//   nrc /usr/src/nrc/examples/aoc2025/day04.rs -o /tmp/day04.efi
//   /tmp/day04.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

extern "C" {
    fn putchar(c: i32) -> i32;
    fn fopen(path: *const u8, mode: *const u8) -> *mut u8;
    fn fgetc(f: *mut u8) -> i32;
    fn fclose(f: *mut u8) -> i32;
}

// the grid has an empty border, so every roll has eight neighbours to look at
const STRIDE: usize = 256;
const SIDE: usize = STRIDE - 2; // the largest grid that fits

static mut GRID: [u8; STRIDE * STRIDE] = [0; STRIDE * STRIDE];

unsafe fn num(v: u64) {
    if v >= 10 {
        num(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

// 1 if there is a roll at the cell
unsafe fn roll(at: usize) -> u32 {
    (GRID[at] == b'@') as u32
}

unsafe fn neighbours(at: usize) -> u32 {
    let above = at - STRIDE;
    let below = at + STRIDE;
    roll(above - 1) + roll(above) + roll(above + 1) + roll(at - 1) + roll(at + 1) + roll(below - 1) + roll(below)
        + roll(below + 1)
}

// Look at every roll of a rows x cols grid; count the reachable ones, and take them away when `remove` is set.
unsafe fn sweep(rows: usize, cols: usize, remove: bool) -> u64 {
    let mut found: u64 = 0;
    for r in 1..=rows {
        for k in 1..=cols {
            let at = r * STRIDE + k;
            if GRID[at] == b'@' && neighbours(at) < 4 {
                found += 1;
                if remove {
                    GRID[at] = b'.';
                }
            }
        }
    }
    found
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let path = if argc > 1 { *argv.add(1) } else { b"input.txt\0".as_ptr() };
    let f = fopen(path, b"rb\0".as_ptr());
    if f.is_null() {
        return 1;
    }
    let mut row: usize = 0;
    let mut col: usize = 0;
    let mut rows: usize = 0; // the size of the grid that was read
    let mut cols: usize = 0;
    loop {
        let c = fgetc(f);
        if c < 0 {
            break;
        }
        match c as u8 {
            b'.' | b'@' if row < SIDE && col < SIDE => {
                GRID[(row + 1) * STRIDE + col + 1] = c as u8;
                col += 1;
                rows = row + 1;
                if col > cols {
                    cols = col;
                }
            }
            b'.' | b'@' => return 2, // the grid is too large
            b'\n' => {
                row += 1;
                col = 0;
            }
            _ => {}
        }
    }
    fclose(f);
    num(sweep(rows, cols, false));
    putchar(10);
    // a removal never makes another roll harder to reach, so the order does not matter
    let mut removed: u64 = 0;
    loop {
        let n = sweep(rows, cols, true);
        if n == 0 {
            break;
        }
        removed += n;
    }
    num(removed);
    putchar(10);
    0
}
