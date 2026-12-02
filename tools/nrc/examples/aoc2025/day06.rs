// Advent of Code 2025, day 6: a worksheet of problems side by side, their operators (+ or *) on the last line. Prints the
// sum of all answers twice: part one reads one number per problem on each line; part two reads one number from each
// character column (digits top to bottom), problems being separated by a blank column.
//   nrc /usr/src/nrc/examples/aoc2025/day06.rs -o /tmp/day06.efi
//   /tmp/day06.efi my-input.txt          (default: input.txt)
#![no_main]
#![allow(warnings)]

include!("lib/input.rs");

// both results are kept until the operator is known
#[derive(Clone, Copy)]
struct Problem {
    sum: u64,
    product: u64,
    count: u64,
}

const MAX_PROBLEMS: usize = 4096;
static mut PROBLEMS: [Problem; MAX_PROBLEMS] = [Problem { sum: 0, product: 0, count: 0 }; MAX_PROBLEMS];

fn add(p: &mut Problem, n: u64) {
    p.sum += n;
    p.product = if p.count == 0 { n } else { p.product * n };
    p.count += 1;
}

const MAX_LINES: usize = 16;

// Part two: walk the character columns from right to left, so a problem's operator (in its leftmost column) comes last.
fn by_columns(input: &[u8]) -> u64 {
    // cut the input into its lines, without the line ends
    let mut lines = [&input[0..0]; MAX_LINES];
    let mut count: usize = 0;
    let mut width: usize = 0;
    let mut start: usize = 0;
    for i in 0..input.len() + 1 {
        if i == input.len() || input[i] == b'\n' {
            let mut end = i;
            if end > start && input[end - 1] == b'\r' {
                end -= 1;
            }
            if end > start && count < MAX_LINES {
                lines[count] = &input[start..end];
                count += 1;
                if end - start > width {
                    width = end - start;
                }
            }
            start = i + 1;
        }
    }
    if count < 2 {
        return 0;
    }
    let ops = lines[count - 1];
    let mut total: u64 = 0;
    let mut p = Problem { sum: 0, product: 0, count: 0 };
    for k in 0..width {
        let col = width - 1 - k;
        let mut n: u64 = 0;
        let mut digits_seen = false;
        for line in &lines[..count - 1] {
            // a line may be shorter than the widest one
            if col < line.len() && line[col] != b' ' {
                n = n * 10 + (line[col] - b'0') as u64;
                digits_seen = true;
            }
        }
        if digits_seen {
            add(&mut p, n);
        }
        let op = if col < ops.len() { ops[col] } else { b' ' };
        if op == b'+' || op == b'*' {
            total += if op == b'+' { p.sum } else { p.product };
            p = Problem { sum: 0, product: 0, count: 0 };
        }
    }
    total
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let input = read_input(argc, argv);
    let mut total: u64 = 0;
    let mut column: usize = 0; // which problem the next number or operator on this line belongs to
    let mut n: u64 = 0;
    let mut digits_seen = false;
    // one pass more than the input, so that the last number needs no newline
    for i in 0..input.len() + 1 {
        let byte = if i < input.len() { input[i] } else { b'\n' };
        if byte >= b'0' && byte <= b'9' {
            n = n * 10 + (byte - b'0') as u64;
            digits_seen = true;
            continue;
        }
        if digits_seen {
            if column == MAX_PROBLEMS {
                return 2;
            }
            add(&mut PROBLEMS[column], n);
            column += 1;
            n = 0;
            digits_seen = false;
        }
        match byte {
            b'+' => {
                total += PROBLEMS[column].sum;
                column += 1;
            }
            b'*' => {
                total += PROBLEMS[column].product;
                column += 1;
            }
            b'\n' => column = 0,
            _ => {}
        }
    }
    answer(total);
    answer(by_columns(input));
    0
}
