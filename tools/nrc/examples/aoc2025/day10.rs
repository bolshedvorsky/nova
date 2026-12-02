// Advent of Code 2025, day 10: each line is a machine, [lights wanted] (button) (button)... {joltage levels wanted}. Prints
// two lines, the fewest presses added up over the machines: part one, a button toggles the lights it lists; part two, a
// button adds one to each counter it lists.
//   nrc /usr/src/nrc/examples/aoc2025/day10.rs -o /tmp/day10.efi
//   /tmp/day10.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

include!("lib/input.rs");

const MAX_BUTTONS: usize = 16;
const MAX_COUNTERS: usize = 10;

#[derive(Clone, Copy)]
struct Machine {
    wanted: u32, // bit i: light i should be on
    buttons: [u32; MAX_BUTTONS],
    count: usize,
    levels: [u32; MAX_COUNTERS],
    counters: usize,
}

// Pressing a button twice undoes it and the order does not matter, so try every set of buttons.
fn fewest(m: &Machine) -> u64 {
    let mut best: u64 = 0;
    let mut found = false;
    for set in 0..1u32 << m.count {
        let mut lights: u32 = 0;
        let mut presses: u64 = 0;
        for i in 0..m.count {
            if set & (1u32 << i) != 0 {
                lights ^= m.buttons[i];
                presses += 1;
            }
        }
        if lights == m.wanted && (!found || presses < best) {
            best = presses;
            found = true;
        }
    }
    if found { best } else { 0 }
}

// ---- part two ----
// Each button is pressed an even or an odd number of times. The set S of odd ones must give every counter the parity of
// its level; what remains after pressing S once is even, so it is twice a smaller problem:
//     cost(levels) = min over such S of  size(S) + 2 * cost((levels - S) / 2)
// All sets are tabulated once per machine, chained by the parities they produce, and costs are remembered.
const SETS: usize = 1 << MAX_BUTTONS;
const PARITIES: usize = 1 << MAX_COUNTERS;
const MEMO: usize = 1 << 18;
const NEVER: u64 = 1000000000; // no way to reach the levels

#[derive(Clone, Copy)]
struct Set {
    adds: [u32; MAX_COUNTERS],
    size: u64,
    next: usize, // the next set with the same parities (SETS: none)
}

#[derive(Clone, Copy)]
struct Entry {
    low: u64,  // the levels, 12 bits each
    high: u64,
    machine: u64, // 0: an empty entry; entries of earlier machines count as empty
    cost: u64,
}

static mut ALL: [Set; SETS] = [Set { adds: [0; MAX_COUNTERS], size: 0, next: 0 }; SETS];
static mut FIRST: [usize; PARITIES] = [0; PARITIES];
static mut REMEMBERED: [Entry; MEMO] = [Entry { low: 0, high: 0, machine: 0, cost: 0 }; MEMO];
static mut MACHINE: u64 = 0;
static mut USED: usize = 0;

unsafe fn tabulate(m: &Machine) {
    for i in 0..PARITIES {
        FIRST[i] = SETS;
    }
    for set in 0..1usize << m.count {
        let mut s = Set { adds: [0; MAX_COUNTERS], size: 0, next: 0 };
        for i in 0..m.count {
            if set & (1usize << i) != 0 {
                s.size += 1;
                for c in 0..m.counters {
                    s.adds[c] += (m.buttons[i] >> c as u32) & 1;
                }
            }
        }
        let mut parity: usize = 0;
        for c in 0..m.counters {
            parity |= (s.adds[c] as usize & 1) << c;
        }
        s.next = FIRST[parity];
        ALL[set] = s;
        FIRST[parity] = set;
    }
}

unsafe fn cost(levels: &[u32; MAX_COUNTERS]) -> u64 {
    let mut low: u64 = 0;
    let mut high: u64 = 0;
    let mut parity: usize = 0;
    for c in 0..MAX_COUNTERS / 2 {
        low = (low << 12) | levels[c] as u64;
        high = (high << 12) | levels[c + MAX_COUNTERS / 2] as u64;
    }
    for c in 0..MAX_COUNTERS {
        parity |= (levels[c] as usize & 1) << c;
    }
    if low == 0 && high == 0 {
        return 0;
    }
    let mut at = ((low.wrapping_mul(0x9E3779B97F4A7C15) ^ high).wrapping_mul(0xC2B2AE3D27D4EB4F) >> 40) as usize % MEMO;
    while REMEMBERED[at].machine == MACHINE {
        if REMEMBERED[at].low == low && REMEMBERED[at].high == high {
            return REMEMBERED[at].cost;
        }
        at = (at + 1) % MEMO;
    }
    let mut best = NEVER;
    let mut set = FIRST[parity];
    while set != SETS {
        let mut half = [0u32; MAX_COUNTERS];
        let mut fits = true;
        for c in 0..MAX_COUNTERS {
            if ALL[set].adds[c] > levels[c] {
                fits = false;
                break;
            }
            half[c] = (levels[c] - ALL[set].adds[c]) / 2;
        }
        if fits {
            let total = ALL[set].size + 2 * cost(&half);
            if total < best {
                best = total;
            }
        }
        set = ALL[set].next;
    }
    // the calls above may have filled the free entry found before
    while REMEMBERED[at].machine == MACHINE {
        at = (at + 1) % MEMO;
    }
    USED += 1;
    if USED > MEMO / 2 {
        exit(3);
    }
    REMEMBERED[at] = Entry { low: low, high: high, machine: MACHINE, cost: best };
    best
}

unsafe fn fewest_levels(m: &Machine) -> u64 {
    tabulate(m);
    MACHINE += 1;
    USED = 0;
    let best = cost(&m.levels);
    if best >= NEVER { 0 } else { best }
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let input = read_input(argc, argv);
    let mut total: u64 = 0;
    let mut total2: u64 = 0;
    let mut m = Machine { wanted: 0, buttons: [0u32; MAX_BUTTONS], count: 0, levels: [0u32; MAX_COUNTERS], counters: 0 };
    let mut light: u32 = 0; // position inside [...]
    let mut n: u32 = 0; // number being read inside (...)
    let mut open = b' '; // the bracket we are in
    for &c in input {
        match c {
            b'[' => {
                m = Machine { wanted: 0, buttons: [0u32; MAX_BUTTONS], count: 0, levels: [0u32; MAX_COUNTERS], counters: 0 };
                light = 0;
                open = c;
            }
            b'(' => {
                if m.count == MAX_BUTTONS {
                    return 2;
                }
                n = 0;
                open = c;
            }
            b'{' => {
                n = 0;
                open = c;
            }
            b'#' | b'.' if open == b'[' => {
                if c == b'#' {
                    m.wanted |= 1u32 << light;
                }
                light += 1;
            }
            b'0'..=b'9' if open == b'(' || open == b'{' => n = n * 10 + (c - b'0') as u32,
            b',' if open == b'{' => {
                if m.counters + 1 >= MAX_COUNTERS || n >= 4096 {
                    return 2;
                }
                m.levels[m.counters] = n;
                m.counters += 1;
                n = 0;
            }
            b',' if open == b'(' => {
                m.buttons[m.count] |= 1u32 << n;
                n = 0;
            }
            b')' => {
                m.buttons[m.count] |= 1u32 << n;
                m.count += 1;
                open = b' ';
            }
            b']' => open = b' ',
            b'}' => {
                if n >= 4096 {
                    return 2;
                }
                m.levels[m.counters] = n;
                m.counters += 1;
                total += fewest(&m);
                total2 += fewest_levels(&m);
                open = b' ';
            }
            _ => {}
        }
    }
    answer(total);
    answer(total2);
    0
}
