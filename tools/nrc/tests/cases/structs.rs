#![no_main]
#![allow(warnings, arithmetic_overflow)]
include!("common.rs");

extern "C" {
    fn malloc(n: usize) -> *mut u8;
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Rect {
    tl: Point,
    br: Point,
    tag: u8,
}

#[repr(C)]
struct Node {
    value: i64,
    next: *mut Node,
}

#[repr(C)]
struct Mixed {
    a: u8,
    b: i64,
    c: u16,
    d: [u8; 5],
}

unsafe fn area(r: *const Rect) -> i64 {
    (((*r).br.x - (*r).tl.x) * ((*r).br.y - (*r).tl.y)) as i64
}

unsafe fn push(head: *mut Node, v: i64) -> *mut Node {
    let n = malloc(core::mem::size_of::<Node>()) as *mut Node;
    (*n).value = v;
    (*n).next = head;
    n
}

unsafe fn sum_list(mut p: *mut Node) -> i64 {
    let mut s: i64 = 0;
    while !p.is_null() {
        s += (*p).value;
        p = (*p).next;
    }
    s
}

unsafe fn bump(p: &mut Point) {
    p.x += 1;
    p.y += 2;
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32 {
    let p = Point { x: 3, y: 4 };
    show(b"point\0".as_ptr(), (p.x * 10 + p.y) as i64);
    let r = Rect { tl: Point { x: 1, y: 1 }, br: Point { x: 11, y: 6 }, tag: 9 };
    show(b"area\0".as_ptr(), area(&r));
    show(b"tag\0".as_ptr(), r.tag as i64);
    let mut q = p;
    q.x = 100;
    show(b"copy keeps original\0".as_ptr(), p.x as i64);
    show(b"copy changed\0".as_ptr(), q.x as i64);
    bump(&mut q);
    show(b"bumped\0".as_ptr(), (q.x * 1000 + q.y) as i64);
    let mut head = 0 as *mut Node;
    let mut i: i64 = 1;
    while i <= 10 {
        head = push(head, i * i);
        i += 1;
    }
    show(b"list\0".as_ptr(), sum_list(head));
    show(b"sizeof Point\0".as_ptr(), core::mem::size_of::<Point>() as i64);
    show(b"sizeof Rect\0".as_ptr(), core::mem::size_of::<Rect>() as i64);
    show(b"sizeof Mixed\0".as_ptr(), core::mem::size_of::<Mixed>() as i64);
    let mut m = Mixed { a: 1, b: 2, c: 3, d: [0u8; 5] };
    m.d[2] = 7;
    m.d[4] = 9;
    show(b"mixed\0".as_ptr(), (m.a as i64) + m.b * 10 + (m.c as i64) * 100 + (m.d[2] as i64) * 1000 + (m.d[4] as i64) * 10000);
    let pr = &mut m as *mut Mixed;
    (*pr).b = 55;
    show(b"through pointer\0".as_ptr(), m.b);
    by_value_checks();
    0
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Vec2 {
    x: i64,
    y: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Span {
    a: Vec2,
    b: Vec2,
    tag: u8,
}

unsafe fn add(a: Vec2, b: Vec2) -> Vec2 {
    Vec2 { x: a.x + b.x, y: a.y + b.y }
}

unsafe fn scale(mut v: Vec2, k: i64) -> Vec2 {
    v.x *= k;
    v.y *= k;
    v
}

unsafe fn span(a: Vec2, b: Vec2, tag: u8) -> Span {
    let s = Span { a: a, b: b, tag: tag };
    return s;
}

unsafe fn length2(s: Span) -> i64 {
    let dx = s.b.x - s.a.x;
    let dy = s.b.y - s.a.y;
    dx * dx + dy * dy + s.tag as i64
}

unsafe fn by_value_checks() {
    let a = Vec2 { x: 1, y: 2 };
    let b = Vec2 { x: 10, y: 20 };
    let c = add(a, b);
    show(b"add vec\0".as_ptr(), c.x * 100 + c.y);
    let d = scale(c, 3);
    show(b"scaled copy\0".as_ptr(), d.x * 100 + d.y);
    show(b"original untouched\0".as_ptr(), c.x * 100 + c.y);
    let s = span(a, d, 5);
    show(b"span\0".as_ptr(), length2(s));
    show(b"nested call\0".as_ptr(), add(add(a, b), scale(b, 2)).y);
    let mut e = a;
    e = add(e, e);
    show(b"assign result\0".as_ptr(), e.x * 100 + e.y);
}
