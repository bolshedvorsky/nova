#![no_main]
#![allow(warnings)]
include!("common.rs");

extern "C" {
    fn malloc(n: usize) -> *mut u8;
}

#[derive(Clone, Copy)]
enum Shape {
    Circle(i64),
    Rect(i64, i64),
    Tri { a: i64, b: i64, c: i64 },
    Empty,
}

#[derive(Clone, Copy)]
enum Maybe {
    Some(i64),
    None,
}

#[derive(Clone, Copy)]
enum Expr {
    Num(i64),
    Add(*const Expr, *const Expr),
    Mul(*const Expr, *const Expr),
    Neg(*const Expr),
}

#[derive(Clone, Copy)]
enum Mixed {
    Byte(u8),
    Word(i32),
    Pair(u8, i64),
    Flag(bool),
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Holder {
    shape: Shape,
    id: i64,
}

impl Maybe {
    fn unwrap_or(&self, d: i64) -> i64 {
        match *self {
            Maybe::Some(v) => v,
            Maybe::None => d,
        }
    }
    fn is_some(&self) -> bool {
        match *self {
            Maybe::Some(_) => true,
            _ => false,
        }
    }
}

impl Shape {
    fn area(&self) -> i64 {
        match *self {
            Shape::Circle(r) => 3 * r * r,
            Shape::Rect(0, h) => h,
            Shape::Rect(w, h) => w * h,
            Shape::Tri { a, b, c } => a + b + c,
            Shape::Empty => 0,
        }
    }
}

unsafe fn area(s: Shape) -> i64 {
    match s {
        Shape::Circle(r) => 3 * r * r,
        Shape::Rect(w, h) => w * h,
        Shape::Tri { a, b, .. } => a * b,
        Shape::Empty => 0,
    }
}

unsafe fn find(v: i64) -> Maybe {
    if v > 0 {
        return Maybe::Some(v * 2);
    }
    Maybe::None
}

unsafe fn lit(n: i64) -> *const Expr {
    let p = malloc(core::mem::size_of::<Expr>()) as *mut Expr;
    *p = Expr::Num(n);
    p as *const Expr
}
unsafe fn add(a: *const Expr, b: *const Expr) -> *const Expr {
    let p = malloc(core::mem::size_of::<Expr>()) as *mut Expr;
    *p = Expr::Add(a, b);
    p as *const Expr
}
unsafe fn mul(a: *const Expr, b: *const Expr) -> *const Expr {
    let p = malloc(core::mem::size_of::<Expr>()) as *mut Expr;
    *p = Expr::Mul(a, b);
    p as *const Expr
}
unsafe fn neg(a: *const Expr) -> *const Expr {
    let p = malloc(core::mem::size_of::<Expr>()) as *mut Expr;
    *p = Expr::Neg(a);
    p as *const Expr
}

unsafe fn eval(e: *const Expr) -> i64 {
    match *e {
        Expr::Num(n) => n,
        Expr::Add(a, b) => eval(a) + eval(b),
        Expr::Mul(a, b) => eval(a) * eval(b),
        Expr::Neg(a) => 0 - eval(a),
    }
}

unsafe fn mixed(m: Mixed) -> i64 {
    match m {
        Mixed::Byte(b) => b as i64,
        Mixed::Word(w) => w as i64 * 10,
        Mixed::Pair(b, q) => b as i64 + q,
        Mixed::Flag(f) => if f { 1000 } else { 2000 },
    }
}

static mut STEPS: i64 = 0;
unsafe fn countdown() -> Maybe {
    if STEPS > 0 {
        STEPS -= 1;
        return Maybe::Some(STEPS);
    }
    Maybe::None
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32 {
    show(b"circle\0".as_ptr(), area(Shape::Circle(4)));
    show(b"rect\0".as_ptr(), area(Shape::Rect(3, 5)));
    show(b"tri\0".as_ptr(), area(Shape::Tri { a: 6, b: 7, c: 8 }));
    show(b"empty\0".as_ptr(), area(Shape::Empty));
    let r = Shape::Rect(0, 9);
    show(b"literal pattern\0".as_ptr(), r.area());
    show(b"method\0".as_ptr(), Shape::Tri { a: 1, b: 2, c: 3 }.area());
    show(b"unwrap_or some\0".as_ptr(), find(5).unwrap_or(-1));
    show(b"unwrap_or none\0".as_ptr(), find(0).unwrap_or(-1));
    show(b"is_some\0".as_ptr(), find(3).is_some() as i64 * 10 + find(-3).is_some() as i64);
    if let Maybe::Some(v) = find(21) {
        show(b"if let\0".as_ptr(), v);
    } else {
        show(b"if let\0".as_ptr(), -1);
    }
    if let Maybe::Some(v) = find(-1) {
        show(b"unreachable\0".as_ptr(), v);
    } else {
        show(b"else branch\0".as_ptr(), 0);
    }
    STEPS = 4;
    let mut total: i64 = 0;
    while let Maybe::Some(v) = countdown() {
        total = total * 10 + v;
    }
    show(b"while let\0".as_ptr(), total);
    let e = add(mul(lit(6), lit(7)), neg(add(lit(1), lit(2))));
    show(b"expression tree\0".as_ptr(), eval(e));
    show(b"byte\0".as_ptr(), mixed(Mixed::Byte(200)));
    show(b"word\0".as_ptr(), mixed(Mixed::Word(-7)));
    show(b"pair\0".as_ptr(), mixed(Mixed::Pair(5, 1000000)));
    show(b"flag\0".as_ptr(), mixed(Mixed::Flag(true)) + mixed(Mixed::Flag(false)));
    let h = Holder { shape: Shape::Rect(2, 21), id: 7 };
    show(b"nested in struct\0".as_ptr(), h.shape.area() + h.id);
    let mut s = Shape::Empty;
    s = Shape::Circle(2);
    show(b"reassign\0".as_ptr(), s.area());
    let copy = s;
    s = Shape::Empty;
    show(b"copy kept\0".as_ptr(), copy.area());
    0
}
