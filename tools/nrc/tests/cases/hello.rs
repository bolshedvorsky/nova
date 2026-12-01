#![no_main]
#![allow(warnings)]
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

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32 {
    say(b"hello, nrc\n\0".as_ptr());
    7
}
