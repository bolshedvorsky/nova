// Advent of Code 2025, day 10, part one: each line is a machine, [lights wanted] (button) (button)... {joltage}. A button
// toggles the lights it lists. Prints the fewest presses that give every machine its lights, added up.
//   nrc /usr/src/nrc/examples/aoc2025/day10.rs -o /tmp/day10.efi
//   /tmp/day10.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

include!("lib/input.rs");

const MAX_BUTTONS: usize = 20;

#[derive(Clone, Copy)]
struct Machine {
    wanted: u32, // bit i: light i should be on
    buttons: [u32; MAX_BUTTONS],
    count: usize,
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

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let input = read_input(argc, argv);
    let mut total: u64 = 0;
    let mut m = Machine { wanted: 0, buttons: [0u32; MAX_BUTTONS], count: 0 };
    let mut light: u32 = 0; // position inside [...]
    let mut n: u32 = 0; // number being read inside (...)
    let mut open = b' '; // the bracket we are in
    for &c in input {
        match c {
            b'[' => {
                m = Machine { wanted: 0, buttons: [0u32; MAX_BUTTONS], count: 0 };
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
            b'{' => open = c, // joltage: not needed here
            b'#' | b'.' if open == b'[' => {
                if c == b'#' {
                    m.wanted |= 1u32 << light;
                }
                light += 1;
            }
            b'0'..=b'9' if open == b'(' => n = n * 10 + (c - b'0') as u32,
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
                total += fewest(&m);
                open = b' ';
            }
            _ => {}
        }
    }
    answer(total);
    0
}
