// Advent of Code 2025, day 11, part one: each line is a device and the devices it feeds (aaa: you hhh). Prints the number
// of different paths from `you` to `out`.
//   nrc /usr/src/nrc/examples/aoc2025/day11.rs -o /tmp/day11.efi
//   /tmp/day11.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

include!("lib/input.rs");

// a name is three letters, so it is its own index
const NAMES: usize = 26 * 26 * 26;
const MAX_LINKS: usize = 8192;
const NONE: usize = MAX_LINKS;

#[derive(Clone, Copy)]
struct Link {
    to: usize,
    next: usize, // the next link from the same device
}

static mut LINKS: [Link; MAX_LINKS] = [Link { to: 0, next: 0 }; MAX_LINKS];
static mut FIRST: [usize; NAMES] = [0; NAMES];

// a device is not visited yet (0), on the current path (1), or its count is known (2)
static mut MEMO: [u8; NAMES] = [0; NAMES];
static mut COUNT: [u64; NAMES] = [0; NAMES];

unsafe fn paths(device: usize, target: usize) -> u64 {
    if device == target {
        return 1;
    }
    match MEMO[device] {
        2 => return COUNT[device],
        1 => exit(3), // met again on the current path: the wiring has a loop
        _ => {}
    }
    MEMO[device] = 1;
    let mut total: u64 = 0;
    let mut link = FIRST[device];
    while link != NONE {
        total += paths(LINKS[link].to, target);
        link = LINKS[link].next;
    }
    MEMO[device] = 2;
    COUNT[device] = total;
    total
}

fn name(letters: &[u8]) -> usize {
    let mut n: usize = 0;
    for &c in letters {
        n = n * 26 + (c - b'a') as usize;
    }
    n
}

unsafe fn parse(input: &[u8]) {
    for i in 0..NAMES {
        FIRST[i] = NONE;
    }
    let mut count: usize = 0;
    let mut from: usize = NAMES; // the device of this line (NAMES: not read yet)
    let mut start: usize = 0; // where the current word began
    for i in 0..input.len() + 1 {
        let byte = if i < input.len() { input[i] } else { b'\n' };
        if byte >= b'a' && byte <= b'z' {
            continue;
        }
        if i > start {
            if i - start != 3 {
                exit(2);
            }
            let word = name(&input[start..i]);
            if from == NAMES {
                from = word;
            } else {
                if count == MAX_LINKS {
                    exit(2);
                }
                LINKS[count] = Link { to: word, next: FIRST[from] };
                FIRST[from] = count;
                count += 1;
            }
        }
        start = i + 1;
        if byte == b'\n' {
            from = NAMES;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    parse(read_input(argc, argv));
    let you = b"you";
    let out = b"out";
    answer(paths(name(you), name(out)));
    0
}
