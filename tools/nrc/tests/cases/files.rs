#![no_main]
#![allow(warnings, arithmetic_overflow)]
include!("common.rs");

extern "C" {
    fn fopen(path: *const u8, mode: *const u8) -> *mut u8;
    fn fread(p: *mut u8, sz: usize, n: usize, f: *mut u8) -> usize;
    fn fwrite(p: *const u8, sz: usize, n: usize, f: *mut u8) -> usize;
    fn fclose(f: *mut u8) -> i32;
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32 {
    let f = fopen(b"nrc-test.tmp\0".as_ptr(), b"wb\0".as_ptr());
    if f.is_null() {
        say(b"cannot create\n\0".as_ptr());
        return 1;
    }
    fwrite(b"line one\nline two\n\0".as_ptr(), 1, 18, f);
    fclose(f);
    let g = fopen(b"nrc-test.tmp\0".as_ptr(), b"rb\0".as_ptr());
    let mut buf = [0u8; 64];
    let n = fread(buf.as_mut_ptr(), 1, 63, g);
    fclose(g);
    show(b"bytes read\0".as_ptr(), n as i64);
    buf[n] = 0;
    say(buf.as_ptr());
    let h = fopen(b"does-not-exist.tmp\0".as_ptr(), b"rb\0".as_ptr());
    show(b"missing file\0".as_ptr(), h.is_null() as i64);
    7 // a non-zero exit status must reach the caller
}
