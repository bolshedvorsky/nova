// &str, and == on strings, structs, enums, tuples and arrays
#![no_main]
#![allow(warnings)]
include!("common.rs");

const NAME: &str = "nova";
const EMPTY: &'static str = "";

mod m {
    pub const PATH: &str = "/bin/hello";
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Entry {
    name: &'static str,
    size: u8,
    flags: [u16; 3],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    End,
    Number(i64),
    Word(&'static str, u8),
}

fn kind(s: &str) -> i64 {
    match s {
        "ls" | "dir" => 1,
        "cat" => 2,
        "" => 3,
        _ => 0,
    }
}

fn find(s: &str) -> Option<&str> {
    if s.starts_with("/bin/") {
        Some(&s[5..])
    } else {
        None
    }
}

unsafe fn text(label: *const u8, s: &str) {
    say(label);
    say(b": [\0".as_ptr());
    for &c in s.as_bytes() {
        putchar(c as i32);
    }
    say(b"]\n\0".as_ptr());
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    text(b"const\0".as_ptr(), NAME);
    text(b"module\0".as_ptr(), m::PATH);
    show(b"len\0".as_ptr(), NAME.len() as i64);
    show(b"empty\0".as_ptr(), EMPTY.is_empty() as i64);
    let s = "hello world";
    text(b"slice\0".as_ptr(), &s[6..]);
    text(b"head\0".as_ptr(), &s[..5]);
    show(b"starts\0".as_ptr(), s.starts_with("hell") as i64);
    show(b"ends\0".as_ptr(), s.ends_with("world") as i64);
    show(b"not ends\0".as_ptr(), s.ends_with("a much longer string than it") as i64);
    show(b"eq\0".as_ptr(), (&s[..5] == "hello") as i64);
    show(b"ne\0".as_ptr(), (s != NAME) as i64);
    show(b"ls\0".as_ptr(), kind("ls"));
    show(b"dir\0".as_ptr(), kind("dir"));
    show(b"cat\0".as_ptr(), kind("cat"));
    show(b"none\0".as_ptr(), kind(EMPTY));
    show(b"other\0".as_ptr(), kind("cats"));
    match find(m::PATH) {
        Some(p) => text(b"found\0".as_ptr(), p),
        None => text(b"found\0".as_ptr(), "-"),
    }
    show(b"option eq\0".as_ptr(), (find("/bin/x") == Some("x")) as i64);
    show(b"option ne\0".as_ptr(), (find("x") == None) as i64);
    let words = ["a", "bb", "ccc"];
    let mut total = 0;
    for w in words {
        total = total * 10 + w.len();
    }
    show(b"words\0".as_ptr(), total as i64);
    let a = Entry { name: "x", size: 1, flags: [1, 2, 3] };
    let mut b = a;
    show(b"struct same\0".as_ptr(), (a == b) as i64);
    b.flags[2] = 4;
    show(b"struct differs\0".as_ptr(), (a != b) as i64);
    show(b"tuple\0".as_ptr(), ((1u8, "q") == (1u8, "q")) as i64);
    let t = Token::Word("hi", 2);
    show(b"enum same\0".as_ptr(), (t == Token::Word("hi", 2)) as i64);
    show(b"enum field\0".as_ptr(), (t == Token::Word("ho", 2)) as i64);
    show(b"enum tag\0".as_ptr(), (t == Token::Number(2)) as i64);
    show(b"unit\0".as_ptr(), (Token::End == Token::End) as i64);
    match t {
        Token::Word("hi", n) => show(b"nested\0".as_ptr(), n as i64),
        _ => show(b"nested\0".as_ptr(), -1),
    }
    0
}
