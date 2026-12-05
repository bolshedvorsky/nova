// borrowed temporaries (`f(&format!(..))`): they live until the statement ends, also in loops and early exits
#![no_main]
#![allow(warnings)]

extern "C" {
    fn putchar(c: i32) -> i32;
}

fn show(s: &str) -> usize {
    println!("[{s}]");
    s.len()
}
fn name(i: u32) -> String {
    format!("n{i}")
}
fn two(a: &str, b: &str) -> usize {
    println!("{a}+{b}");
    a.len() + b.len()
}
fn sum(v: &[u32]) -> u32 {
    v.iter().sum()
}
fn early(i: u32) -> u32 {
    let n = show(&name(i)) + if i > 1 { return 99 } else { 0 };
    n as u32
}
fn maybe(i: u32) -> Option<usize> {
    if i > 1 {
        None
    } else {
        Some(i as usize)
    }
}
fn tried(i: u32) -> Option<usize> {
    let n = show(&name(i)) + maybe(i)?;
    Some(n)
}

fn run() {
    let mut s = String::new();
    for i in 0..3u32 {
        s.push_str(&format!(" {:02x}", i * 100));
        s.push_str(&name(i));
    }
    println!("{s}");
    println!("{}", two(&name(1), &format!("{}-{}", name(2), show(&name(3)))));
    println!("{}", sum(&vec![1u32, 2, 3]));
    if show(&name(4)) == 2 {
        println!("two");
    }
    let mut i = 0u32;
    while show(&name(i)) > 0 && i < 3 {
        i += 1;
    }
    for k in 0..4u32 {
        let n = show(&name(k));
        if k == 1 {
            continue;
        }
        let m = show(&name(k + 10)) + if k == 2 { break } else { n };
        println!("{m}");
    }
    let flag = i > 100 && show(&name(7)) > 0;
    let other = i == 3 || show(&name(8)) > 0;
    println!("{flag} {other}");
    for round in 0..2000u32 {
        // a leak or a double free here would run out of memory or break the heap
        s.clear();
        s.push_str(&format!("round {round} {}", "................................................................"));
    }
    println!("{s}");
    println!("{} {}", early(1), early(2));
    println!("{:?} {:?}", tried(1), tried(2));
    let tail = {
        let a = 5;
        a + show(&name(9))
    };
    println!("{tail}");
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    run();
    0
}
