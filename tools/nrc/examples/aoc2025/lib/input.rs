// Shared by the puzzle programs: read the whole input file, print numbers.

extern "C" {
    fn putchar(c: i32) -> i32;
    fn malloc(n: usize) -> *mut u8;
    fn fopen(path: *const u8, mode: *const u8) -> *mut u8;
    fn fseek(f: *mut u8, off: i64, whence: i32) -> i32;
    fn ftell(f: *mut u8) -> i64;
    fn fread(p: *mut u8, size: usize, n: usize, f: *mut u8) -> usize;
    fn fclose(f: *mut u8) -> i32;
    fn exit(code: i32);
}

// The contents of the file named by the first argument (default: input.txt). Ends the program when it cannot be read.
unsafe fn read_input(argc: i32, argv: *const *const u8) -> &'static [u8] {
    let path = if argc > 1 { *argv.add(1) } else { b"input.txt\0".as_ptr() };
    let f = fopen(path, b"rb\0".as_ptr());
    if f.is_null() {
        exit(1);
    }
    fseek(f, 0, 2); // to the end, to learn the size
    let size = ftell(f) as usize;
    fseek(f, 0, 0);
    let data = malloc(size + 1);
    let got = fread(data, 1, size, f);
    fclose(f);
    core::slice::from_raw_parts(data, got)
}

unsafe fn digits(v: u64) {
    if v >= 10 {
        digits(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

// one number on its own line
unsafe fn answer(v: u64) {
    digits(v);
    putchar(10);
}
