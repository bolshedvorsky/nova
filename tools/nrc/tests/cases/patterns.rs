#![no_main]
#![allow(warnings)]
include!("common.rs");

#[derive(Clone, Copy)]
enum Op {
    Add,
    Neg,
}

#[derive(Clone, Copy)]
enum Val {
    Int(i64),
    Big(u64),
    Flag(bool),
    Nothing,
}

#[derive(Clone, Copy)]
enum Token {
    Num(Val),
    Pair(Val, Val),
    Bin { op: Op, lhs: Val },
    Eof,
}

const LIMIT: i64 = 10;

fn yes_no(b: bool) -> i64 {
    match b {
        false => 0,
        true => 1,
    }
}

fn classify(x: i64, strict: bool) -> i64 {
    match x {
        0 => 100,
        n if n < 0 => 200 - n,
        1 | 2 | 3 if strict => 300,
        1..=5 if !strict => 400,
        LIMIT => 500,
        n if n % 2 == 0 => 600 + n,
        _ => 700,
    }
}

fn token(t: Token, k: i64) -> i64 {
    match t {
        Token::Num(Val::Int(0)) => 1,
        Token::Num(Val::Int(n)) if n > k => 1000 + n,
        Token::Num(Val::Int(1..=5)) => 2,
        Token::Num(Val::Int(LIMIT)) => 3,
        Token::Num(Val::Big(0..=9)) => 4,
        Token::Num(Val::Big(n)) => 5,
        Token::Num(Val::Flag(true)) => 6,
        Token::Num(Val::Flag(false)) => 7,
        Token::Num(Val::Nothing) => 8,
        Token::Num(v) => 9,
        Token::Pair(Val::Int(a), Val::Int(b)) if a == b => 2000 + a,
        Token::Pair(Val::Int(a), Val::Int(b)) => 3000 + a * 10 + b,
        Token::Pair(Val::Nothing, _) | Token::Pair(_, Val::Nothing) => 10,
        Token::Pair(..) => 11,
        Token::Bin { op: Op::Neg, lhs: Val::Int(n) } => 0 - n,
        Token::Bin { op: Op::Add, .. } => 12,
        Token::Bin { .. } => 13,
        Token::Eof => 14,
    }
}

// a failed guard moves on to the next alternative of the same arm
fn either(a: Val, b: i64) -> i64 {
    match Token::Pair(a, Val::Int(b)) {
        Token::Pair(Val::Int(x), _) | Token::Pair(_, Val::Int(x)) if x > 5 => x,
        _ => 0 - 1,
    }
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    unsafe {
        show(b"bool\0".as_ptr(), yes_no(false) * 10 + yes_no(true));
        let mut x: i64 = 0 - 2;
        while x <= 12 {
            show(b"strict\0".as_ptr(), classify(x, true));
            show(b"loose\0".as_ptr(), classify(x, false));
            x += 1;
        }
        let vals = [Val::Int(0), Val::Int(3), Val::Int(10), Val::Int(50), Val::Big(7), Val::Big(0xffff_ffff_ffff_fff0), Val::Flag(true), Val::Flag(false), Val::Nothing];
        let mut i = 0;
        while i < 9 {
            show(b"num\0".as_ptr(), token(Token::Num(vals[i]), 20));
            show(b"pair\0".as_ptr(), token(Token::Pair(vals[i], vals[(i + 1) % 9]), 20));
            show(b"same\0".as_ptr(), token(Token::Pair(vals[i], vals[i]), 20));
            show(b"neg\0".as_ptr(), token(Token::Bin { op: Op::Neg, lhs: vals[i] }, 0));
            show(b"add\0".as_ptr(), token(Token::Bin { op: Op::Add, lhs: vals[i] }, 0));
            i += 1;
        }
        let same = [Val::Int(77); 3];
        let flags = [Val::Flag(true); 2];
        show(b"rep\0".as_ptr(), token(Token::Pair(same[0], same[2]), 0));
        show(b"repflag\0".as_ptr(), token(Token::Num(flags[1]), 0));
        let pairs = [(1i64, 2i64), (3, 4)];
        show(b"tuples\0".as_ptr(), pairs[0].0 * 1000 + pairs[1].1);
        show(b"eof\0".as_ptr(), token(Token::Eof, 0));
        show(b"first\0".as_ptr(), either(Val::Int(9), 1));
        show(b"second\0".as_ptr(), either(Val::Int(2), 8));
        show(b"none\0".as_ptr(), either(Val::Int(2), 3));
        if let Token::Num(Val::Int(n)) = Token::Num(Val::Int(42)) {
            show(b"iflet\0".as_ptr(), n);
        }
    }
    0
}
