// when values are dropped: every line printed by `drop` must come where rustc puts it
#![no_main]
#![allow(warnings)]
include!("common.rs");

struct Noisy {
    id: i64,
}
impl Drop for Noisy {
    fn drop(&mut self) {
        unsafe { show(b"drop\0".as_ptr(), self.id) }
    }
}
fn noisy(id: i64) -> Noisy {
    Noisy { id: id }
}

struct Pair {
    a: Noisy,
    b: Noisy,
}
struct Outer {
    pair: Pair,
    tag: u8,
}
impl Drop for Outer {
    fn drop(&mut self) {
        unsafe { show(b"outer first\0".as_ptr(), self.tag as i64) }
    }
}

enum Maybe {
    Nothing,
    One(Noisy),
    Two(Noisy, Noisy),
}

unsafe fn mark(n: i64) {
    show(b"-- mark\0".as_ptr(), n);
}

fn consume(n: Noisy) -> i64 {
    n.id
}
fn pass(n: Noisy) -> Noisy {
    n
}
fn look(n: &Noisy) -> i64 {
    n.id
}

struct Wrap(Noisy);
enum Named {
    Of { n: Noisy, k: u8 },
}
impl Noisy {
    fn end(self) -> i64 {
        self.id
    }
}
struct Boxed<T> {
    inner: T,
}
unsafe fn replace(slot: &mut Noisy, id: i64) {
    *slot = noisy(id);
}

unsafe fn early(x: i64) -> i64 {
    let _a = noisy(10);
    if x > 0 {
        let _b = noisy(11);
        return x;
    }
    let _c = noisy(12);
    0
}

fn maybe(fail: bool) -> Option<u8> {
    if fail {
        None
    } else {
        Some(1)
    }
}
unsafe fn question(fail: bool) -> Option<u8> {
    let _g = noisy(20);
    let v = maybe(fail)?;
    mark(21);
    Some(v)
}

fn noisy_id(n: Noisy) -> i64 {
    n.end()
}

fn make_tail() -> Noisy {
    let _scratch = noisy(30);
    let result = noisy(31);
    result
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    {
        let _a = noisy(1);
        let _b = noisy(2);
        mark(0);
    }
    mark(1);
    {
        let a = noisy(3);
        let b = a;
        mark(2);
        show(b"consumed\0".as_ptr(), consume(b));
        mark(3);
    }
    {
        let a = noisy(4);
        let b = pass(a);
        show(b"look\0".as_ptr(), look(&b));
        mark(4);
    }
    for i in 0..2 {
        let a = noisy(40 + i);
        if i == 1 {
            consume(a);
            mark(41);
        }
        mark(42);
    }
    {
        let mut a = noisy(5);
        mark(5);
        a = noisy(6);
        mark(6);
        consume(a);
        a = noisy(7);
        mark(7);
    }
    {
        let later: Noisy;
        mark(8);
        later = noisy(8);
        mark(9);
    }
    {
        let _p = Pair { a: noisy(9), b: noisy(13) };
        let _o = Outer { pair: Pair { a: noisy(14), b: noisy(15) }, tag: 99 };
        mark(10);
    }
    {
        let mut p = Pair { a: noisy(16), b: noisy(17) };
        p.a = noisy(18);
        mark(11);
    }
    early(1);
    mark(12);
    early(0);
    mark(13);
    let mut n = 0;
    while n < 3 {
        let _w = noisy(50 + n);
        n += 1;
        if n == 1 {
            continue;
        }
        if n == 2 {
            break;
        }
    }
    mark(14);
    question(false);
    mark(15);
    question(true);
    mark(16);
    let _kept = make_tail();
    mark(17);
    {
        let m = Maybe::Two(noisy(60), noisy(61));
        let o = Maybe::One(noisy(62));
        let e = Maybe::Nothing;
        mark(18);
        match o {
            Maybe::One(x) => show(b"taken\0".as_ptr(), x.id),
            _ => mark(19),
        }
        mark(20);
        match m {
            Maybe::Nothing => mark(21),
            _ => mark(22),
        }
    }
    mark(23);
    match Some(noisy(63)) {
        Some(x) => show(b"temporary\0".as_ptr(), x.id),
        None => mark(24),
    }
    mark(25);
    match Some(noisy(64)) {
        Some(_) => mark(26),
        None => mark(27),
    }
    mark(28);
    {
        let s = noisy(65);
        let _s = noisy(66);
        let s = noisy(67);
        mark(29);
    }
    {
        let x = noisy(68);
        let y = {
            let z = noisy(69);
            let _inner = noisy(70);
            z
        };
        let w = if look(&x) > 0 { x } else { noisy(71) };
        mark(30);
    }
    {
        let o = Some(noisy(72));
        let got = o.unwrap();
        mark(31);
        drop(got);
        mark(32);
    }
    let mut v: Vec<Noisy> = Vec::new();
    v.push(noisy(80));
    v.push(noisy(81));
    v.push(noisy(82));
    show(b"len\0".as_ptr(), v.len() as i64);
    show(b"second\0".as_ptr(), v[1].id);
    for item in &v {
        show(b"each\0".as_ptr(), item.id);
    }
    {
        let last = v.pop();
        mark(33);
    }
    mark(34);
    drop(v);
    mark(35);
    {
        let a = noisy(100);
        let b = noisy(101);
        let c = noisy(102);
        let d = noisy(103);
        let _t = (a, b);
        let _arr = [c, d];
        mark(36);
    }
    mark(37);
    {
        let a = noisy(104);
        let mut b = noisy(105);
        let c = if look(&a) > 0 { a } else { noisy(106) };
        b = pass(b);
        let w = Some(c);
        mark(38);
    }
    mark(39);
    {
        let a = noisy(110);
        let a = a;
        let b = noisy(111);
        let c = noisy(112);
        consume(if look(&a) > 0 { b } else { c });
        mark(40);
        let d = noisy(113);
        let e = match look(&a) {
            0 => a,
            _ => d,
        };
        mark(41);
        consume({ e });
        mark(42);
    }
    mark(43);
    {
        let mut a = noisy(114);
        replace(&mut a, 115);
        mark(44);
        let mut arr = [noisy(116), noisy(117)];
        arr[1] = noisy(118);
        mark(45);
        let n = Named::Of { n: noisy(119), k: 1 };
        let w = Wrap(noisy(120));
        let g2: Boxed<Noisy> = Boxed { inner: noisy(122) };
        show(b"end\0".as_ptr(), noisy_id(a));
        mark(46);
        match n {
            other => mark(47),
        }
        mark(48);
    }
    mark(49);
    {
        let mut list: Vec<Noisy> = Vec::new();
        let x = noisy(123);
        list.push(x);
        list.push(noisy(124));
        list[0] = noisy(125);
        mark(50);
        while let Some(item) = list.pop() {
            show(b"popped\0".as_ptr(), item.id);
        }
        mark(51);
        let mut again = noisy(126);
        again = pass(again);
        mark(52);
    }
    mark(53);
    let _end = noisy(90);
    0
}
