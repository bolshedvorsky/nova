// traits (static dispatch), self by value, impls on built-in types, and what derive gives
#![no_main]
#![allow(warnings)]
include!("common.rs");

trait Shape {
    const SIDES: i64;
    fn area(&self) -> i64;
    fn describe(&self) -> i64 {
        self.area() * 100 + Self::SIDES
    }
    fn unit() -> Self;
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Square {
    side: i64,
}

#[derive(Clone, Copy)]
struct Tri {
    base: i64,
    height: i64,
}

impl Shape for Square {
    const SIDES: i64 = 4;
    fn area(&self) -> i64 {
        self.side * self.side
    }
    fn unit() -> Square {
        Square { side: 1 }
    }
}

impl Shape for Tri {
    const SIDES: i64 = 3;
    fn area(&self) -> i64 {
        self.base * self.height / 2
    }
    fn describe(&self) -> i64 {
        -1
    }
    fn unit() -> Self {
        Tri { base: 2, height: 1 }
    }
}

impl Square {
    fn grown(self, by: i64) -> Square {
        Square { side: self.side + by }
    }
    fn bump(mut self) -> i64 {
        self.side += 1;
        self.side
    }
}

mod ops {
    pub trait Twice {
        fn twice(self) -> Self;
        fn four(self) -> Self;
    }
}
use ops::Twice;

impl Twice for i64 {
    fn twice(self) -> i64 {
        self * 2
    }
    fn four(self) -> i64 {
        self.twice().twice()
    }
}

trait Size {
    fn size(&self) -> usize;
    fn is_big(&self) -> bool {
        self.size() > 3
    }
}
impl Size for u8 {
    fn size(&self) -> usize {
        *self as usize
    }
}
struct Bag<T> {
    one: T,
    two: T,
}
impl<T: Copy + Size> Size for Bag<T> {
    fn size(&self) -> usize {
        self.one.size() + self.two.size()
    }
}

fn total<T: Shape>(a: &T, b: &T) -> i64 {
    a.area() + b.area() + T::SIDES
}

fn unit_area<T: Shape>() -> i64 {
    T::unit().area()
}

#[derive(Clone, Copy)]
struct Tries {
    n: u8,
}
impl Default for Tries {
    fn default() -> Self {
        Tries { n: 3 }
    }
}

#[derive(Clone, Copy, Default)]
struct Config {
    width: u32,
    on: bool,
    name: [u8; 3],
    shape: Square,
    extra: Option<u8>,
    tries: Tries,
}

struct Odd {
    v: i32,
}
impl PartialEq for Odd {
    fn eq(&self, other: &Odd) -> bool {
        self.v % 2 == other.v % 2
    }
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    let s = Square { side: 3 };
    let t = Tri { base: 4, height: 5 };
    show(b"square\0".as_ptr(), s.area());
    show(b"provided\0".as_ptr(), s.describe());
    show(b"overridden\0".as_ptr(), t.describe());
    show(b"generic\0".as_ptr(), total(&s, &Square::unit()));
    show(b"generic tri\0".as_ptr(), total(&t, &t));
    show(b"associated\0".as_ptr(), unit_area::<Tri>());
    show(b"by value\0".as_ptr(), s.grown(2).side);
    show(b"copy\0".as_ptr(), s.bump() * 10 + s.side);
    let x = 5i64;
    show(b"on i64\0".as_ptr(), x.four());
    let b = 2u8;
    show(b"on u8\0".as_ptr(), b.is_big() as i64);
    let bag: Bag<u8> = Bag { one: 2, two: 3 };
    let bag2: Bag<u8> = Bag { one: 1, two: 1 };
    show(b"generic impl\0".as_ptr(), bag.size() as i64 * 100 + bag2.size() as i64 * 10 + bag.is_big() as i64);
    show(b"clone\0".as_ptr(), s.clone().side);
    show(b"derived eq\0".as_ptr(), (s == s.clone()) as i64);
    let c = Config::default();
    show(b"default\0".as_ptr(), c.width as i64 + c.on as i64 + c.name[2] as i64 + c.shape.side + c.extra.is_none() as i64 * 10 + c.tries.n as i64 * 100);
    show(b"own eq\0".as_ptr(), (Odd { v: 1 } == Odd { v: 3 }) as i64);
    show(b"own ne\0".as_ptr(), (Odd { v: 1 } != Odd { v: 2 }) as i64);
    0
}
