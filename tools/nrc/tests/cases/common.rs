// shared by the test programs: console output through libc / the Nova runtime
extern "C" {
    fn putchar(c: i32) -> i32;
}

unsafe fn say(s: *const u8) {
    let mut i = 0;
    while *s.add(i) != 0 {
        putchar(*s.add(i) as i32);
        i += 1;
    }
}

unsafe fn num(v: i64) {
    if v < 0 {
        putchar(45);
        unum((0 - v) as u64);
        return;
    }
    unum(v as u64);
}

unsafe fn unum(v: u64) {
    if v >= 10 {
        unum(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

unsafe fn nl() {
    putchar(10);
}

// label: value
unsafe fn show(label: *const u8, v: i64) {
    say(label);
    say(b": \0".as_ptr());
    num(v);
    nl();
}
