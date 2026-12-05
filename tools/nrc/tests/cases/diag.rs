// extern: diag_core=../../libs/diag-core/src/lib.rs
// Nova's diag-core compiled by nrc unchanged, and the string and slice methods it needed
#![no_main]
#![allow(warnings)]
extern crate diag_core;
use diag_core::*;
#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    println!("{}", usb_line(0x80ee, 0x21, 3, 0, 0));
    println!("{}", usb_line(0x46d, 0xc52b, 3, 1, 1));
    println!("{}", usb_line(1, 2, 8, 6, 80));
    println!("{}", report_line(3, &[0u8, 1, 0xff]));
    println!("{} {} {}", report_shown(12), report_shown(13), report_shown(200));
    println!("{}", tablet_header(0x81, 8, 10));
    println!("{}", gop_header(4, 1, 1280, 800, 4000));
    println!("{}", gop_mode_line(1, 1280, 800, 1, true));
    println!("{}", gop_mode_line(12, 640, 480, 0, false));
    println!("{}", set_mode_line(2, 0, 800, 600));
    println!("{} {} {} {}", atoi("12x"), atoi("-3"), atoi("x"), atoi("  +7"));
    edges();
    println!("{} {}", digit_after(b"-7"), digit_after(b""));
    0
}

fn edges() {
    for s in ["", "   ", "  a b  ", "\t\nx\x0c ", "y"] {
        println!("[{}][{}][{}]", s.trim(), s.trim_start(), s.trim_end());
    }
    let v: &[u32] = &[4, 5, 6];
    let none: &[u32] = &[];
    println!("{:?} {:?} {:?} {:?}", v.first(), v.last(), none.first(), none.last());
    for c in "09/:a".as_bytes() {
        print!("{} ", c.is_ascii_digit());
    }
    println!();
    let kind = match "-x".as_bytes().first() {
        Some(b'+') => 1,
        Some(b'-') => 2,
        Some(_) => 3,
        None => 4,
    };
    let bytes: &[u8] = &[200, 1];
    println!("{} {:?}", kind, bytes);
    println!("{:?} {:?} {:?}", v.get(0), v.get(2), v.get(3));
    for x in made(3) {
        print!("{x};");
    }
    let held = made(4);
    for x in held {
        if x == 2 {
            break;
        }
        print!("{x};");
    }
    println!();
    for round in 0..300u32 {
        // made, left early and dropped many times over: the heap stays sound
        for x in made(200) {
            if x > round {
                break;
            }
        }
    }
}

fn digit_after(b: &[u8]) -> u32 {
    let Some(sign) = b.first() else {
        println!("empty");
        return 100;
    };
    let Some(last) = b.last() else { return 101 };
    (*sign == b'-') as u32 * (*last - b'0') as u32
}

fn made(n: u32) -> Vec<u32> {
    let mut v: Vec<u32> = Vec::new();
    for i in 0..n {
        v.push(i);
    }
    v
}
