// Byte strings and pointers: count the vowels of a line and print it backwards.   nrc /usr/src/nrc/examples/strings.rs -o strings.efi
#![no_main]

extern "C" {
    fn putchar(c: i32) -> i32;
}

unsafe fn num(v: i64) {
    if v >= 10 {
        num(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

unsafe fn len(s: *const u8) -> usize {
    let mut n = 0;
    while *s.add(n) != 0 {
        n += 1;
    }
    n
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    let text = b"nova runs rust programs\0";
    let n = len(text.as_ptr());
    let mut vowels = 0;
    let mut i = 0;
    while i < n {
        let c = *text.as_ptr().add(i);
        if c == b'a' || c == b'e' || c == b'i' || c == b'o' || c == b'u' {
            vowels += 1;
        }
        i += 1;
    }
    num(n as i64);
    putchar(32);
    num(vowels);
    putchar(10);
    let mut k = n;
    while k > 0 {
        k -= 1;
        putchar(*text.as_ptr().add(k) as i32);
    }
    putchar(10);
    0
}
