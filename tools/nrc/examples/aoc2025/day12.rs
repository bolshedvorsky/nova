// Advent of Code 2025, day 12: present shapes (3x3 pictures), then regions "WxH: count of each shape". Prints how many
// regions can hold all their presents, rotated and flipped as needed, without overlapping.
//   nrc /usr/src/nrc/examples/aoc2025/day12.rs -o /tmp/day12.efi
//   /tmp/day12.efi my-input.txt          (default: input.txt)
// Most regions are settled by counting; the others, if small, by trying placements.
#![no_main]
#![allow(warnings)]

include!("lib/input.rs");

const MAX_SHAPES: usize = 8;
const MAX_CELLS: usize = 256; // the largest region that is searched
const MAX_STEPS: u64 = 500000000;

#[derive(Clone, Copy)]
struct Shape {
    cells: u64,           // how many units it covers
    ways: [u32; 8],       // its distinct rotations and flips: bit 3*row+col
    count: usize,
}

#[derive(Clone, Copy)]
struct Region {
    width: usize,
    height: usize,
    wanted: [u64; MAX_SHAPES],
}

static mut SHAPES: [Shape; MAX_SHAPES] = [Shape { cells: 0, ways: [0; 8], count: 0 }; MAX_SHAPES];
static mut TAKEN: [bool; MAX_CELLS] = [false; MAX_CELLS];
static mut STEPS: u64 = 0;

// the picture turned a quarter, or mirrored
fn turned(p: u32, mirror: bool) -> u32 {
    let mut out: u32 = 0;
    for r in 0..3u32 {
        for c in 0..3u32 {
            if p & (1u32 << (3 * r + c)) != 0 {
                let at = if mirror { 3 * r + 2 - c } else { 3 * c + 2 - r };
                out |= 1u32 << at;
            }
        }
    }
    out
}

unsafe fn add_shape(index: usize, picture: u32) {
    let mut s = Shape { cells: 0, ways: [0; 8], count: 0 };
    for i in 0..9u32 {
        s.cells += ((picture >> i) & 1) as u64;
    }
    let mut p = picture;
    for k in 0..8 {
        let mut known = false;
        for j in 0..s.count {
            if s.ways[j] == p {
                known = true;
            }
        }
        if !known {
            s.ways[s.count] = p;
            s.count += 1;
        }
        p = turned(p, false);
        if k == 3 {
            p = turned(p, true);
        }
    }
    SHAPES[index] = s;
}

// Put the picture so that its first unit (in reading order) lands on cell `at`; false when it does not fit there.
unsafe fn place(r: &Region, at: usize, picture: u32, put: bool) -> bool {
    let mut first: u32 = 0;
    while picture & (1u32 << first) == 0 {
        first += 1;
    }
    let row = at / r.width;
    let col = at % r.width;
    for i in first..9 {
        if picture & (1u32 << i) == 0 {
            continue;
        }
        let y = row + (i / 3 - first / 3) as usize;
        let x = col + (i % 3) as usize;
        let back = (first % 3) as usize;
        if y >= r.height || x < back || x - back >= r.width {
            return false;
        }
        let cell = y * r.width + x - back;
        if put {
            TAKEN[cell] = !TAKEN[cell];
        } else if TAKEN[cell] {
            return false;
        }
    }
    true
}

// Fill the region cell by cell: each free cell either starts a present or stays empty, while empties are left to spend.
unsafe fn search(r: &Region, left: &mut [u64; MAX_SHAPES], presents: u64, mut at: usize, spare: u64) -> bool {
    if presents == 0 {
        return true;
    }
    while at < r.width * r.height && TAKEN[at] {
        at += 1;
    }
    if at == r.width * r.height {
        return false;
    }
    STEPS += 1;
    if STEPS > MAX_STEPS {
        exit(3); // too hard to decide this way
    }
    for s in 0..MAX_SHAPES {
        if left[s] == 0 {
            continue;
        }
        for w in 0..SHAPES[s].count {
            let picture = SHAPES[s].ways[w];
            if place(r, at, picture, false) {
                place(r, at, picture, true);
                left[s] -= 1;
                let found = search(r, left, presents - 1, at + 1, spare);
                left[s] += 1;
                place(r, at, picture, true);
                if found {
                    return true;
                }
            }
        }
    }
    spare > 0 && search(r, left, presents, at + 1, spare - 1)
}

unsafe fn fits(r: &Region) -> bool {
    let mut presents: u64 = 0;
    let mut needed: u64 = 0;
    for s in 0..MAX_SHAPES {
        presents += r.wanted[s];
        needed += r.wanted[s] * SHAPES[s].cells;
    }
    let area = (r.width * r.height) as u64;
    if needed > area {
        return false; // not enough cells, however they are arranged
    }
    if presents <= ((r.width / 3) * (r.height / 3)) as u64 {
        return true; // each present can have a 3x3 block of its own
    }
    if r.width * r.height > MAX_CELLS {
        exit(3);
    }
    TAKEN = [false; MAX_CELLS];
    STEPS = 0;
    let mut left = r.wanted;
    search(r, &mut left, presents, 0, area - needed)
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let input = read_input(argc, argv);
    let mut total: u64 = 0;
    let mut n: usize = 0; // the number being read
    let mut digits_seen = false;
    let mut shape: usize = 0; // the shape being drawn
    let mut picture: u32 = 0;
    let mut row: u32 = 0;
    let mut col: u32 = 0;
    let mut region = Region { width: 0, height: 0, wanted: [0u64; MAX_SHAPES] };
    let mut in_region = false;
    let mut counts: usize = 0;
    for i in 0..input.len() + 1 {
        let byte = if i < input.len() { input[i] } else { b'\n' };
        match byte {
            b'0'..=b'9' => {
                n = n * 10 + (byte - b'0') as usize;
                digits_seen = true;
            }
            b'#' | b'.' => {
                if col >= 3 || row >= 3 {
                    return 2; // shapes are at most 3x3
                }
                if byte == b'#' {
                    picture |= 1u32 << (3 * row + col);
                }
                col += 1;
            }
            b'x' => {
                region = Region { width: n, height: 0, wanted: [0u64; MAX_SHAPES] };
                in_region = true;
                counts = 0;
                n = 0;
                digits_seen = false;
            }
            b':' => {
                if in_region {
                    region.height = n;
                } else {
                    shape = n;
                    if shape >= MAX_SHAPES {
                        return 2;
                    }
                }
                n = 0;
                digits_seen = false;
            }
            b' ' | b'\n' => {
                if in_region && digits_seen {
                    if counts >= MAX_SHAPES {
                        return 2;
                    }
                    region.wanted[counts] = n as u64;
                    counts += 1;
                    n = 0;
                    digits_seen = false;
                }
                if byte == b'\n' {
                    if in_region {
                        if fits(&region) {
                            total += 1;
                        }
                        in_region = false;
                    } else if col > 0 {
                        row += 1;
                        col = 0;
                    } else if picture != 0 {
                        // the blank line after a picture
                        add_shape(shape, picture);
                        picture = 0;
                        row = 0;
                    }
                }
            }
            _ => {}
        }
    }
    answer(total);
    0
}
