// Hello from Nova.  Build and run it:  nrc /usr/src/nrc/examples/hello.rs -o hello.efi   then   hello
#![no_main]

extern "C" {
    fn putchar(c: i32) -> i32;
}

unsafe fn say(s: &[u8]) {
    let mut i = 0;
    while s[i] != 0 {
        putchar(s[i] as i32);
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    say(b"Hello from Nova!\n\0");
    0
}
