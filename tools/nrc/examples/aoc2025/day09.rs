// Advent of Code 2025, day 9, part one: the largest rectangle of tiles with two listed (red) tiles as opposite corners.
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
    0
}
