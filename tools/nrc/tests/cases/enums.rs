#![no_main]
#![allow(warnings)]
include!("common.rs");

#[repr(i32)]
#[derive(Clone, Copy, PartialEq)]
enum Color {
    Red,
    Green = 5,
    Blue,
}

#[repr(u8)]
#[derive(Clone, Copy, PartialEq)]
enum Op {
    Add = 1,
    Sub = 2,
    Mul = 3,
}

#[repr(C)]
struct Cell {
    color: Color,
    op: Op,
    n: i64,
}

#[repr(C)]
struct Counter {
    value: i64,
    step: i64,
}

impl Counter {
    fn new(step: i64) -> Counter {
        Counter { value: 0, step: step }
    }
    fn tick(&mut self) {
        self.value += self.step;
    }
    fn get(&self) -> i64 {
        self.value
    }
    fn reset(&mut self, to: i64) -> i64 {
        let old = self.value;
        self.value = to;
        old
    }
}

impl Color {
    fn code(c: Color) -> i64 {
        match c {
            Color::Red => 10,
            Color::Green => 20,
            Color::Blue => 30,
        }
    }
    fn next(&self) -> Color {
        if *self == Color::Red {
            Color::Green
        } else if *self == Color::Green {
            Color::Blue
        } else {
            Color::Red
        }
    }
}

unsafe fn apply(op: Op, a: i64, b: i64) -> i64 {
    match op {
        Op::Add => a + b,
        Op::Sub => a - b,
        Op::Mul => a * b,
    }
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32 {
    show(b"red\0".as_ptr(), Color::Red as i64);
    show(b"green\0".as_ptr(), Color::Green as i64);
    show(b"blue\0".as_ptr(), Color::Blue as i64);
    show(b"op mul\0".as_ptr(), Op::Mul as i64);
    show(b"sizeof Color\0".as_ptr(), core::mem::size_of::<Color>() as i64);
    show(b"sizeof Op\0".as_ptr(), core::mem::size_of::<Op>() as i64);
    show(b"sizeof Cell\0".as_ptr(), core::mem::size_of::<Cell>() as i64);
    let mut c = Color::Green;
    show(b"eq\0".as_ptr(), (c == Color::Green) as i64);
    show(b"ne\0".as_ptr(), (c != Color::Green) as i64);
    show(b"code\0".as_ptr(), Color::code(c) + Color::code(Color::Blue));
    c = c.next();
    show(b"next\0".as_ptr(), c as i64);
    c = c.next().next();
    show(b"next next\0".as_ptr(), c as i64);
    show(b"add\0".as_ptr(), apply(Op::Add, 6, 7));
    show(b"sub\0".as_ptr(), apply(Op::Sub, 6, 7));
    show(b"mul\0".as_ptr(), apply(Op::Mul, 6, 7));
    let cell = Cell { color: Color::Blue, op: Op::Sub, n: 99 };
    show(b"cell\0".as_ptr(), cell.color as i64 * 1000 + cell.op as i64 * 100 + cell.n);
    let mut k = Counter::new(3);
    k.tick();
    k.tick();
    k.tick();
    show(b"counter\0".as_ptr(), k.get());
    show(b"reset returns old\0".as_ptr(), k.reset(100));
    show(b"after reset\0".as_ptr(), k.get());
    let pk = &mut k as *mut Counter;
    (*pk).tick();
    show(b"via pointer\0".as_ptr(), (*pk).get());
    show(b"assoc call\0".as_ptr(), Counter::new(7).step);
    0
}
