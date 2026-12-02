// Advent of Code 2025, day 9: the largest rectangle of tiles with two listed (red) tiles as opposite corners. The list is
// also a loop of straight lines. Prints two lines: part one, any rectangle; part two, only rectangles with no tile outside
// the loop.
//   nrc /usr/src/nrc/examples/aoc2025/day09.rs -o /tmp/day09.efi
//   /tmp/day09.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

include!("lib/input.rs");

#[derive(Clone, Copy)]
struct Tile {
    x: u64,
    y: u64,
}

const MAX_TILES: usize = 2000;
static mut TILES: [Tile; MAX_TILES] = [Tile { x: 0, y: 0 }; MAX_TILES];

// the number of tiles from a to b along one axis, both included
fn side(a: u64, b: u64) -> u64 {
    1 + if a > b { a - b } else { b - a }
}

fn largest(tiles: &[Tile]) -> u64 {
    let mut best: u64 = 0;
    for i in 0..tiles.len() {
        for j in i + 1..tiles.len() {
            let area = side(tiles[i].x, tiles[j].x) * side(tiles[i].y, tiles[j].y);
            if area > best {
                best = area;
            }
        }
    }
    best
}

// Part two. The floor is too large to hold, but only the listed coordinates matter, so it is compressed: along each axis,
// index 2k+1 stands for the k-th distinct coordinate and index 2k for the gap before it. Every tile of such a cell is on
// the same side of the loop. OUTSIDE[j][i] counts the cells with tiles outside the loop in the rectangle from (0,0) up to
// (i,j), so any rectangle can be checked with four lookups.
const MAX_LINES: usize = 400; // distinct coordinates per axis
const SPAN: usize = 2 * MAX_LINES + 1;

static mut XS: [u64; MAX_TILES] = [0; MAX_TILES];
static mut YS: [u64; MAX_TILES] = [0; MAX_TILES];
static mut BORDER: [u8; SPAN * SPAN] = [0; SPAN * SPAN];
static mut OUTSIDE: [u32; SPAN * SPAN] = [0; SPAN * SPAN];

// sorts the values and removes repeats; returns how many remain
fn distinct(v: &mut [u64]) -> usize {
    for i in 1..v.len() {
        let x = v[i];
        let mut at = i;
        while at > 0 && v[at - 1] > x {
            v[at] = v[at - 1];
            at -= 1;
        }
        v[at] = x;
    }
    let mut n: usize = 0;
    for i in 0..v.len() {
        if n == 0 || v[n - 1] != v[i] {
            v[n] = v[i];
            n += 1;
        }
    }
    n
}

// the compressed index of a coordinate that is in the sorted list
fn index(v: &[u64], x: u64) -> usize {
    let mut lo: usize = 0;
    let mut hi = v.len();
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if v[mid] <= x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    2 * lo + 1
}

// does the cell with this index hold any tile? (a gap between neighbouring coordinates does not)
fn has_tiles(v: &[u64], i: usize) -> bool {
    i % 2 == 1 || i == 0 || i == 2 * v.len() || v[i / 2] - v[i / 2 - 1] > 1
}

fn low(a: usize, b: usize) -> usize {
    if a < b { a } else { b }
}
fn high(a: usize, b: usize) -> usize {
    if a > b { a } else { b }
}

unsafe fn largest_inside(tiles: &[Tile]) -> u64 {
    for i in 0..tiles.len() {
        XS[i] = tiles[i].x;
        YS[i] = tiles[i].y;
    }
    let nx = distinct(&mut XS[..tiles.len()]);
    let ny = distinct(&mut YS[..tiles.len()]);
    if nx > MAX_LINES || ny > MAX_LINES {
        exit(3);
    }
    let xs: &[u64] = &XS[..nx];
    let ys: &[u64] = &YS[..ny];
    let (w, h) = (2 * nx + 1, 2 * ny + 1);
    // draw the loop
    for i in 0..tiles.len() {
        let next = (i + 1) % tiles.len();
        let (a, b) = (index(xs, tiles[i].x), index(ys, tiles[i].y));
        let (c, d) = (index(xs, tiles[next].x), index(ys, tiles[next].y));
        for y in low(b, d)..=high(b, d) {
            for x in low(a, c)..=high(a, c) {
                BORDER[y * SPAN + x] = 1;
            }
        }
    }
    // a cell off the loop is inside it when an odd number of upright edges lie to its left on its row
    let mut crossing = [false; SPAN];
    for y in 0..h {
        crossing = [false; SPAN];
        for i in 0..tiles.len() {
            let next = (i + 1) % tiles.len();
            if tiles[i].x == tiles[next].x {
                let (b, d) = (index(ys, tiles[i].y), index(ys, tiles[next].y));
                if low(b, d) <= y && y < high(b, d) {
                    let x = index(xs, tiles[i].x);
                    crossing[x] = !crossing[x];
                }
            }
        }
        let mut inside = false;
        let mut row: u32 = 0; // outside cells so far on this row
        for x in 0..w {
            if crossing[x] {
                inside = !inside;
            }
            if BORDER[y * SPAN + x] == 0 && !inside && has_tiles(xs, x) && has_tiles(ys, y) {
                row += 1;
            }
            let above: u32 = if y > 0 { OUTSIDE[(y - 1) * SPAN + x] } else { 0 };
            OUTSIDE[y * SPAN + x] = above + row;
        }
    }
    let mut best: u64 = 0;
    for i in 0..tiles.len() {
        for j in i + 1..tiles.len() {
            let area = side(tiles[i].x, tiles[j].x) * side(tiles[i].y, tiles[j].y);
            if area <= best {
                continue;
            }
            let (a, c) = (index(xs, tiles[i].x), index(xs, tiles[j].x));
            let (b, d) = (index(ys, tiles[i].y), index(ys, tiles[j].y));
            // coordinate indices are odd, so there is always a row and a column before the rectangle
            let (left, right) = (low(a, c) - 1, high(a, c));
            let (top, bottom) = (low(b, d) - 1, high(b, d));
            let bad = OUTSIDE[bottom * SPAN + right] + OUTSIDE[top * SPAN + left] - OUTSIDE[top * SPAN + right] - OUTSIDE[bottom * SPAN + left];
            if bad == 0 {
                best = area;
            }
        }
    }
    best
}

// reads x,y lines; returns the number of tiles
unsafe fn parse(input: &[u8]) -> usize {
    let mut count: usize = 0;
    let mut x: u64 = 0;
    let mut n: u64 = 0;
    let mut digits_seen = false;
    for i in 0..input.len() + 1 {
        let byte = if i < input.len() { input[i] } else { b'\n' };
        match byte {
            b'0'..=b'9' => {
                n = n * 10 + (byte - b'0') as u64;
                digits_seen = true;
            }
            b',' => {
                x = n;
                n = 0;
            }
            b'\n' if digits_seen => {
                if count == MAX_TILES {
                    exit(2);
                }
                TILES[count] = Tile { x: x, y: n };
                count += 1;
                n = 0;
                digits_seen = false;
            }
            _ => {}
        }
    }
    count
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let count = parse(read_input(argc, argv));
    answer(largest(&TILES[..count]));
    answer(largest_inside(&TILES[..count]));
    0
}
