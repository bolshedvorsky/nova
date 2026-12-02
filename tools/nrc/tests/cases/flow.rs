// valid programs close to what the exhaustiveness, mutability and initialisation checks reject; and `for` over collections
#![no_main]
#![allow(warnings)]
include!("common.rs");

#[derive(Clone, Copy)]
enum Colour {
    Red,
    Green,
}

#[derive(Clone, Copy)]
enum Value {
    None,
    One(bool),
    Two(Colour, bool),
}

#[derive(Clone, Copy)]
struct Counter {
    n: i64,
    marks: [i64; 3],
}

fn describe(v: Value) -> i64 {
    match v {
        Value::None => 1,
        Value::One(true) => 2,
        Value::One(false) => 3,
        Value::Two(Colour::Red, _) => 4,
        Value::Two(Colour::Green, true) => 5,
        Value::Two(Colour::Green, false) => 6,
    }
}

fn byte_class(b: u8, s: i8) -> i64 {
    let a = match b {
        0..=127 => 1,
        128..=255 => 2,
    };
    let c = match s {
        -128..=-1 => 10,
        0 => 20,
        1..=127 => 30,
    };
    a + c
}

fn late(k: i32) -> i64 {
    let x: i64;
    let y: i64;
    if k > 0 {
        x = 1;
    } else if k < 0 {
        return 0;
    } else {
        x = 2;
    }
    match k {
        0 => y = 10,
        _ => y = 20,
    }
    x + y
}

fn bump(c: &mut Counter, mut by: i64) {
    by += 1;
    c.n += by;
    c.marks[0] += 1;
}

fn total(s: &[i64]) -> i64 {
    let mut sum = 0;
    for x in s {
        sum += *x;
    }
    for &x in s.iter() {
        sum += x;
    }
    sum
}

fn longest(a: &'static [u8]) -> &'static [u8] {
    a
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    unsafe {
        let values = [Value::None, Value::One(true), Value::One(false), Value::Two(Colour::Red, true), Value::Two(Colour::Green, false)];
        for v in values {
            show(b"value\0".as_ptr(), describe(v));
        }
        show(b"bytes\0".as_ptr(), byte_class(200, -5) + byte_class(3, 0) * 100 + byte_class(0, 7) * 10000);
        show(b"late\0".as_ptr(), late(1) + late(0) * 100 + late(-1) * 10000);
        let mut c = Counter { n: 0, marks: [0; 3] };
        bump(&mut c, 4);
        c.marks[2] = 9;
        show(b"counter\0".as_ptr(), c.n + c.marks[0] * 100 + c.marks[2] * 1000);
        let mut a = [1i64, 2, 3, 4];
        for x in &mut a {
            *x *= 10;
        }
        show(b"total\0".as_ptr(), total(&a));
        show(b"part\0".as_ptr(), total(&a[1..3]));
        for x in a {
            if x == 20 {
                continue;
            }
            if x == 40 {
                break;
            }
            show(b"element\0".as_ptr(), x);
        }
        let text = b"static\0";
        let part = longest(core::slice::from_raw_parts(text.as_ptr(), 6));
        let mut letters = 0;
        for &ch in part {
            letters += ch as i64;
        }
        show(b"raw\0".as_ptr(), letters + part.len() as i64 * 10000);
        let pairs = [(1i64, 2i64), (3, 4)];
        for p in &pairs {
            show(b"pair\0".as_ptr(), p.0 * 10 + p.1);
        }
        let boxes = [c, c];
        for b in &boxes {
            show(b"struct\0".as_ptr(), b.n);
        }
        // references to slices and arrays are looked through
        let rows = [&a[..2], &a[2..]];
        for row in &rows {
            show(b"row\0".as_ptr(), row[1] + row.len() as i64 * 1000);
        }
        let grid = [[1i64, 2], [3, 4]];
        for line in &grid {
            show(b"line\0".as_ptr(), line[1] * 10 + line.len() as i64);
        }
        // a byte string kept in a variable still knows its length
        let word = b"nova";
        let arr = [5i64, 6, 7];
        let by_ref = &arr;
        show(b"word\0".as_ptr(), longest(word).len() as i64 * 100 + word.len() as i64 * 10 + (word[1] == b'o') as i64);
        show(b"by ref\0".as_ptr(), total(by_ref) + by_ref.len() as i64 * 1000);
        let empty: [i64; 0] = [];
        show(b"empty\0".as_ptr(), total(&empty));
    }
    0
}
