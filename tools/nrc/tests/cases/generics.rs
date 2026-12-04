// generic structs, enums, functions and impls; Option, Result and `?`
#![no_main]
#![allow(warnings)]
include!("common.rs");

#[derive(Clone, Copy)]
struct Pair<T> {
    a: T,
    b: T,
}

impl<T: Copy + core::ops::Add<Output = T>> Pair<T> {
    fn new(a: T, b: T) -> Self {
        Pair { a: a, b: b }
    }
    fn sum(&self) -> T {
        self.a + self.b
    }
}

enum Tree<T> {
    Leaf,
    Node(T, T),
}

fn largest<T: Copy + PartialOrd>(a: T, b: T) -> T {
    if a > b {
        a
    } else {
        b
    }
}

fn first<T: Copy>(s: &[T]) -> Option<T> {
    if s.is_empty() {
        return None;
    }
    Some(s[0])
}

fn nothing<T>() -> Option<T> {
    None
}

#[derive(Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

#[derive(Clone, Copy)]
enum Error {
    Empty,
    BadDigit(u8),
}

fn digit(c: u8) -> Result<u32, Error> {
    if c < b'0' || c > b'9' {
        return Err(Error::BadDigit(c));
    }
    Ok((c - b'0') as u32)
}

fn number(s: &[u8]) -> Result<u32, Error> {
    if s.is_empty() {
        return Err(Error::Empty);
    }
    let mut v = 0u32;
    for &c in s {
        v = v * 10 + digit(c)?;
    }
    Ok(v)
}

fn check(s: &[u8]) -> Result<(), Error> {
    let n = number(s)?;
    if n == 0 {
        Err(Error::Empty)
    } else {
        Ok(())
    }
}

fn second(s: &[i64]) -> Option<i64> {
    let a = first(s)?;
    let rest = first(&s[1..])?;
    Some(a * 100 + rest)
}

fn both(a: Option<i64>, b: Option<i64>) -> i64 {
    a.unwrap_or(0) * 10 + b.unwrap_or(0)
}

unsafe fn report(label: *const u8, r: Result<u32, Error>) {
    match r {
        Ok(v) => show(label, v as i64),
        Err(Error::Empty) => show(label, -1),
        Err(Error::BadDigit(c)) => show(label, -(c as i64)),
    }
}

unsafe fn opt(label: *const u8, o: Option<i64>) {
    if let Some(v) = o {
        show(label, v);
    } else {
        say(label);
        say(b": none\n\0".as_ptr());
    }
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    let p: Pair<i32> = Pair::new(2, 3);
    let q: Pair<u8> = Pair { a: 200u8, b: 100u8 };
    show(b"pair\0".as_ptr(), p.sum() as i64);
    show(b"wraps\0".as_ptr(), q.sum() as i64);
    show(b"size\0".as_ptr(), core::mem::size_of::<Pair<u64>>() as i64);
    show(b"largest\0".as_ptr(), largest(3i64, 9i64));
    show(b"largest byte\0".as_ptr(), largest(250u8, 5u8) as i64);
    let t: Tree<u16> = Tree::Node(7, 8);
    match t {
        Tree::Leaf => show(b"leaf\0".as_ptr(), 0),
        Tree::Node(a, b) => show(b"node\0".as_ptr(), (a + b) as i64),
    }
    let list = [5i64, 6, 7];
    opt(b"first\0".as_ptr(), first(&list));
    opt(b"second\0".as_ptr(), second(&list));
    opt(b"short\0".as_ptr(), second(&list[..1]));
    opt(b"empty\0".as_ptr(), nothing());
    let o = Some(41u32);
    show(b"unwrap\0".as_ptr(), (o.unwrap() + 1) as i64);
    show(b"is_some\0".as_ptr(), o.is_some() as i64);
    let z: Option<u32> = None;
    show(b"unwrap_or\0".as_ptr(), z.unwrap_or(13) as i64);
    show(b"is_none\0".as_ptr(), z.is_none() as i64);
    let pt = Some(Point { x: 4, y: 5 });
    match pt {
        Some(v) => show(b"point\0".as_ptr(), (v.x * 10 + v.y) as i64),
        None => show(b"point\0".as_ptr(), 0),
    }
    show(b"point unwrap\0".as_ptr(), pt.unwrap().y as i64);
    let nested: Option<Option<u8>> = Some(Some(3));
    match nested {
        Some(Some(v)) => show(b"nested\0".as_ptr(), v as i64),
        Some(None) => show(b"nested\0".as_ptr(), -1),
        None => show(b"nested\0".as_ptr(), -2),
    }
    let pick: Option<i64> = if list.len() > 2 { Some(1) } else { None };
    opt(b"if\0".as_ptr(), pick);
    let from_match: Option<i64> = match list.len() {
        0 => None,
        _ => Some(2),
    };
    opt(b"match\0".as_ptr(), from_match);
    // struct values of blocks, ifs and matches must outlive the arguments that follow them
    show(b"match arg\0".as_ptr(), both(match list.len() { 0 => None, _ => Some(1) }, Some(2)));
    show(b"if arg\0".as_ptr(), both(if list.len() > 0 { Some(3) } else { None }, Some(4)));
    show(b"block arg\0".as_ptr(), both({ let v = 5; Some(v) }, { let w = 6; Some(w) }));
    report(b"number\0".as_ptr(), number(b"1234"));
    report(b"bad\0".as_ptr(), number(b"12x4"));
    report(b"none\0".as_ptr(), number(b""));
    show(b"check\0".as_ptr(), check(b"5").is_ok() as i64);
    show(b"check zero\0".as_ptr(), check(b"0").is_err() as i64);
    let r: Result<u32, Error> = Err(Error::Empty);
    show(b"result or\0".as_ptr(), r.unwrap_or(99) as i64);
    0
}
