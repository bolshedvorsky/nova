// util.rs - libc seam, memory and string helpers. Everything is "C in Rust syntax": raw pointers, no std.
extern "C" {
    fn malloc(n: usize) -> *mut u8;
    fn memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8;
    fn memset(d: *mut u8, c: i32, n: usize) -> *mut u8;
    fn strlen(s: *const u8) -> usize;
    fn exit(c: i32) -> !;
    fn putchar(c: i32) -> i32;
    fn fopen(path: *const u8, mode: *const u8) -> *mut u8;
    fn fread(p: *mut u8, sz: usize, n: usize, f: *mut u8) -> usize;
    fn fwrite(p: *const u8, sz: usize, n: usize, f: *mut u8) -> usize;
    fn fclose(f: *mut u8) -> i32;
}

unsafe fn zalloc(n: usize) -> *mut u8 {
    let p = malloc(n + 16);
    if p as usize == 0 {
        out_str(b"nrc: out of memory\n\0".as_ptr());
        exit(1);
    }
    memset(p, 0, n + 16);
    p
}

unsafe fn out_str(s: *const u8) {
    let mut i = 0;
    while *s.add(i) != 0 {
        putchar(*s.add(i) as i32);
        i += 1;
    }
}

unsafe fn out_num(v: i64) {
    if v < 0 {
        putchar(45);
        out_num(0 - v);
        return;
    }
    if v >= 10 {
        out_num(v / 10);
    }
    putchar(48 + (v % 10) as i32);
}

// a line number carries its file in the upper bits (every token and node has one)
const FILE_SHIFT: i32 = 20;
static mut FILES: *mut *const u8 = 0 as *mut *const u8;
static mut NFILES: i32 = 0;

// the first line of a new source file
unsafe fn first_line(path: *const u8) -> i32 {
    if FILES as usize == 0 {
        FILES = zalloc(8 * 256) as *mut *const u8;
    }
    if NFILES >= 255 {
        return 1;
    }
    NFILES += 1;
    *FILES.add(NFILES as usize) = str_dup(path);
    (NFILES << FILE_SHIFT) + 1
}

unsafe fn error_at(line: i32) {
    out_str(b"nrc: error\0".as_ptr());
    if line > 0 {
        let file = line >> FILE_SHIFT;
        out_str(b" (\0".as_ptr());
        if file > 0 {
            out_str(*FILES.add(file as usize));
            out_str(b", \0".as_ptr());
        }
        out_str(b"line \0".as_ptr());
        out_num((line & ((1 << FILE_SHIFT) - 1)) as i64);
        out_str(b")\0".as_ptr());
    }
    out_str(b": \0".as_ptr());
}

unsafe fn fail(msg: *const u8, line: i32) {
    error_at(line);
    out_str(msg);
    putchar(10);
    exit(1);
}

unsafe fn fail2(msg: *const u8, what: *const u8, line: i32) {
    error_at(line);
    out_str(msg);
    out_str(b" '\0".as_ptr());
    out_str(what);
    out_str(b"'\n\0".as_ptr());
    exit(1);
}

unsafe fn streq(a: *const u8, b: *const u8) -> bool {
    let mut i = 0;
    while *a.add(i) != 0 && *a.add(i) == *b.add(i) {
        i += 1;
    }
    *a.add(i) == *b.add(i)
}

unsafe fn str_dup(s: *const u8) -> *mut u8 {
    let n = strlen(s);
    let p = zalloc(n + 1);
    memcpy(p, s, n);
    p
}

unsafe fn str_dup_n(s: *const u8, n: usize) -> *mut u8 {
    let p = zalloc(n + 1);
    memcpy(p, s, n);
    p
}

unsafe fn str_cat(a: *const u8, b: *const u8) -> *mut u8 {
    let la = strlen(a);
    let lb = strlen(b);
    let p = zalloc(la + lb + 1);
    memcpy(p, a, la);
    memcpy(p.add(la), b, lb);
    p
}

unsafe fn hash_str(s: *const u8) -> usize {
    let mut h: usize = 5381;
    let mut i = 0;
    while *s.add(i) != 0 {
        h = (h * 33 + *s.add(i) as usize) & 0xffffff;
        i += 1;
    }
    h
}

static mut CUR_FILE: *const u8 = 0 as *const u8;
static mut READ_LEN: i64 = 0;

// reads a whole file into a zero-terminated buffer; READ_LEN gets its size
unsafe fn read_file(path: *const u8) -> *mut u8 {
    let f = fopen(path, b"rb\0".as_ptr());
    if f as usize == 0 {
        fail2(b"cannot open\0".as_ptr(), path, 0);
    }
    let mut cap: usize = 65536;
    let mut buf = zalloc(cap);
    let mut n: usize = 0;
    loop {
        if n + 32768 > cap {
            let nb = zalloc(cap * 2);
            memcpy(nb, buf, n);
            buf = nb;
            cap = cap * 2;
        }
        let got = fread(buf.add(n), 1, 32768, f);
        if got == 0 {
            break;
        }
        n += got;
    }
    fclose(f);
    READ_LEN = n as i64;
    buf
}

unsafe fn write_file(path: *const u8, p: *const u8, n: usize) {
    let f = fopen(path, b"wb\0".as_ptr());
    if f as usize == 0 {
        fail2(b"cannot create\0".as_ptr(), path, 0);
    }
    if fwrite(p, 1, n, f) != n {
        fail2(b"write error on\0".as_ptr(), path, 0);
    }
    fclose(f);
}

// directory part of a path including the trailing slash ("" when there is none)
unsafe fn dir_of(path: *const u8) -> *mut u8 {
    let n = strlen(path);
    let mut i = n;
    while i > 0 && *path.add(i - 1) != 47 {
        i -= 1;
    }
    str_dup_n(path, i)
}
