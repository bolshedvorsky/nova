// Vec and String
#![no_main]
#![allow(warnings)]
include!("common.rs");

struct Table {
    names: Vec<String>,
    total: usize,
}

unsafe fn text(label: *const u8, s: &str) {
    say(label);
    say(b": [\0".as_ptr());
    for &c in s.as_bytes() {
        putchar(c as i32);
    }
    say(b"]\n\0".as_ptr());
}

fn sum(s: &[u64]) -> u64 {
    let mut t = 0;
    for &x in s {
        t += x;
    }
    t
}

unsafe fn squares(n: u64) -> Vec<u64> {
    let mut v: Vec<u64> = Vec::new();
    for i in 0..n {
        v.push(i * i);
    }
    v
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    let mut v = squares(100);
    show(b"len\0".as_ptr(), v.len() as i64);
    show(b"sum\0".as_ptr(), sum(&v) as i64);
    show(b"part\0".as_ptr(), sum(&v[1..4]) as i64);
    show(b"at\0".as_ptr(), v[99] as i64);
    v[0] = 7;
    show(b"set\0".as_ptr(), v[0] as i64);
    show(b"pop\0".as_ptr(), v.pop().unwrap() as i64);
    let c = v.clone();
    v.clear();
    show(b"cleared\0".as_ptr(), v.len() as i64);
    show(b"clone kept\0".as_ptr(), sum(&c) as i64);
    let mut s = String::from("nova");
    s.push('!');
    s.push_str(" os");
    text(b"string\0".as_ptr(), &s);
    text(b"part\0".as_ptr(), &s[..4]);
    show(b"eq\0".as_ptr(), (s == "nova! os") as i64);
    show(b"starts\0".as_ptr(), s.starts_with("nova") as i64);
    let t = s.clone();
    s.clear();
    s.push_str("x");
    text(b"copy\0".as_ptr(), &t);
    show(b"ne\0".as_ptr(), (s != t) as i64);
    let mut table = Table { names: Vec::new(), total: 0 };
    for word in ["ls", "cat", "grep"] {
        table.names.push(String::from(word));
        table.total += word.len();
    }
    for name in &table.names {
        text(b"name\0".as_ptr(), name);
    }
    show(b"total\0".as_ptr(), (table.total + table.names.len()) as i64);
    // far more than the heap would hold if nothing were given back
    let mut check = 0u64;
    for i in 0..20000u64 {
        let w = squares(512);
        let name = String::from("a string that is made and thrown away again and again");
        check += w[511] % 7 + name.len() as u64;
    }
    show(b"churn\0".as_ptr(), check as i64);
    0
}
