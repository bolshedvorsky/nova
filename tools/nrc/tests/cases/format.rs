// println!, format! and friends: byte for byte what rustc prints
#![no_main]
#![allow(warnings)]
// the imports a no_std crate writes for what nrc has built in
extern crate alloc;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

extern "C" {
    fn putchar(c: i32) -> i32;
}

#[derive(Debug)]
struct Point {
    x: i32,
    y: i32,
}
#[derive(Debug)]
struct Id(u8, bool);
#[derive(Debug)]
struct Unit {}
#[derive(Debug, Clone, Copy)]
enum Colour {
    Red,
    Green,
}
#[derive(Debug)]
enum Shape {
    Dot,
    Line(Point, Point),
    Circle { at: Point, r: u16 },
}

fn describe(n: i64) -> String {
    format!("<{n}>")
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    println!("hello");
    println!();
    print!("a{}b{}\n", 1, "two");
    println!("{} {} {} {}", -5i64, 250u8, 18446744073709551615u64, true);
    println!("{:x} {:X} {:b} {:o} {:x}", 255, 255u16, 5u8, 64, -1i8);
    println!("[{:5}] [{:<5}] [{:>5}] [{:^5}] [{:05}] [{:05}]", 42, 42, 42, 42, 42, -42);
    println!("[{:5}] [{:>5}] [{:<4}]|", "ab", "cd", true);
    println!("{{}} 100%");
    let name = String::from("nova");
    let count = 3usize;
    println!("{name} has {count} {}", name.len());
    println!("[{name:>8}] [{count:02}]");
    println!("{} {:?} {:?}", &name, name, "q\"uo\tte");
    println!("{} {:?} {} {:?}", 'x', 'y', b'z', '\n');
    let p = Point { x: 1, y: -2 };
    println!("{:?}", p);
    println!("{:?} {:?}", Id(7, false), Unit {});
    println!("{:?} {:?}", Colour::Red, Colour::Green);
    println!("{:?}", Shape::Dot);
    println!("{:?}", Shape::Line(Point { x: 0, y: 0 }, p));
    println!("{:?}", Shape::Circle { at: Point { x: 5, y: 5 }, r: 9 });
    println!("{:?} {:?}", (1, "a"), [1u8, 2, 3]);
    let v = vec![10u32, 20, 30];
    println!("{:?} {:?}", v, &v[1..]);
    let words = vec![String::from("a"), String::from("b")];
    println!("{words:?} {}", words.len());
    let zeros = vec![0u8; 4];
    println!("{:?}", zeros);
    let empty: Vec<u8> = vec![];
    println!("{:?}", empty);
    let o: Option<i32> = Some(4);
    let none: Option<i32> = None;
    println!("{:?} {:?}", o, none);
    let r: Result<u8, &str> = Err("no");
    println!("{:?}", r);
    println!("{:?}", Some(Some((Colour::Green, 'c'))));
    let s = format!("{}-{}", describe(1), describe(-2));
    println!("{s}");
    let mut total = 0;
    for i in 0..2000 {
        let t = format!("item {i} of {}", s);
        total += t.len();
    }
    println!("{total}");
    println!("{}", matches!(o, Some(n) if n > 3));
    println!("{}", matches!(Colour::Red, Colour::Green));
    assert!(total > 0);
    assert_eq!(v.len(), 3, "length");
    assert_ne!(v[0], v[1]);
    match count {
        3 => println!("done"),
        _ => unreachable!(),
    }
    0
}
