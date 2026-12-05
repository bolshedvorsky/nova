// Runtime for nrc programs on Nova (UEFI, aarch64). It is compiled together with every program, in the same Rust subset.
// UEFI services are reached with the intrinsic __call(fn, a0..a5), an indirect AAPCS64 call.
//
//   efi_main(image, systab)  entry point: builds argc/argv from the load options and calls main
//   console                  putchar puts getchar
//   memory                   malloc free calloc (bump allocator over UEFI pool chunks)
//   strings                  strlen mem* (memcpy memmove memset memcmp)
//   files                    fopen fread fwrite fseek ftell fclose
//   process                  exit
//
// UEFI layouts: SystemTable ConIn@0x30 ConOut@0x40 BootServices@0x60; BootServices slots start at byte 24 (AllocatePool 5,
// FreePool 6, HandleProtocol 16, Exit 24, LocateProtocol 37); file protocol Open@8 Close@16 Delete@24 Read@32 Write@40
// GetPosition@48 SetPosition@56.

// Option and Result: what rustc's programs get from std, here for nrc's
enum Option<T> {
    None,
    Some(T),
}

impl<T> Option<T> {
    fn is_some(&self) -> bool {
        match *self {
            Some(_) => true,
            None => false,
        }
    }
    fn is_none(&self) -> bool {
        !self.is_some()
    }
    unsafe fn unwrap(self) -> T {
        match self {
            Some(v) => v,
            None => rt_panic(b"unwrap of None\n\0".as_ptr()),
        }
    }
    fn unwrap_or(self, other: T) -> T {
        match self {
            Some(v) => v,
            None => other,
        }
    }
}

enum Result<T, E> {
    Ok(T),
    Err(E),
}

impl<T, E> Result<T, E> {
    fn is_ok(&self) -> bool {
        match *self {
            Ok(_) => true,
            Err(_) => false,
        }
    }
    fn is_err(&self) -> bool {
        !self.is_ok()
    }
    unsafe fn unwrap(self) -> T {
        match self {
            Ok(v) => v,
            Err(_) => rt_panic(b"unwrap of Err\n\0".as_ptr()),
        }
    }
    fn unwrap_or(self, other: T) -> T {
        match self {
            Ok(v) => v,
            Err(_) => other,
        }
    }
}

// Vec and String: {pointer, length} first, so that their address is also that of a slice or a &str
struct Vec<T> {
    ptr: *mut T,
    len: usize,
    cap: usize,
}

impl<T> Vec<T> {
    fn new() -> Vec<T> {
        Vec { ptr: 0 as *mut T, len: 0, cap: 0 }
    }
    unsafe fn push(&mut self, v: T) {
        if self.len == self.cap {
            let cap = if self.cap == 0 { 4 } else { self.cap * 2 };
            let more = malloc(cap * core::mem::size_of::<T>()) as *mut T;
            if more.is_null() {
                rt_panic(b"out of memory\n\0".as_ptr());
            }
            memcpy(more as *mut u8, self.ptr as *const u8, self.len * core::mem::size_of::<T>());
            free(self.ptr as *mut u8);
            self.ptr = more;
            self.cap = cap;
        }
        core::ptr::write(self.ptr.add(self.len), v);
        self.len += 1;
    }
    unsafe fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        Some(core::ptr::read(self.ptr.add(self.len)))
    }
    fn len(&self) -> usize {
        self.len
    }
    fn is_empty(&self) -> bool {
        self.len == 0
    }
    unsafe fn clear(&mut self) {
        let n = self.len;
        self.len = 0;
        let mut i: usize = 0;
        while i < n {
            let _gone = core::ptr::read(self.ptr.add(i));
            i += 1;
        }
    }
    unsafe fn clone(&self) -> Vec<T> {
        let mut out: Vec<T> = Vec::new();
        let mut i: usize = 0;
        while i < self.len {
            out.push((*self.ptr.add(i)).clone());
            i += 1;
        }
        out
    }
}

impl<T> Drop for Vec<T> {
    unsafe fn drop(&mut self) {
        self.clear();
        free(self.ptr as *mut u8);
    }
}

struct String {
    v: Vec<u8>,
}

impl String {
    fn new() -> String {
        String { v: Vec::new() }
    }
    unsafe fn from(s: &str) -> String {
        let mut out = String::new();
        out.push_str(s);
        out
    }
    unsafe fn push(&mut self, c: u8) {
        self.v.push(c);
    }
    unsafe fn push_str(&mut self, s: &str) {
        for &c in s.as_bytes() {
            self.v.push(c);
        }
    }
    unsafe fn pop(&mut self) -> Option<u8> {
        self.v.pop()
    }
    fn len(&self) -> usize {
        self.v.len
    }
    fn is_empty(&self) -> bool {
        self.v.len == 0
    }
    unsafe fn clear(&mut self) {
        self.v.clear();
    }
    unsafe fn clone(&self) -> String {
        String { v: self.v.clone() }
    }
}

fn drop<T>(_x: T) {}

// the arguments as nova_main! hands them over
unsafe fn rt_args(argc: i32, argv: *mut *mut u8) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < argc {
        let p = *argv.add(i as usize);
        let mut s = String::new();
        let mut k: usize = 0;
        while *p.add(k) != 0 {
            s.push(*p.add(k) as char);
            k += 1;
        }
        out.push(s);
        i += 1;
    }
    out
}

unsafe fn rt_panic(why: *const u8) -> ! {
    let mut i: usize = 0;
    while *why.add(i) != 0 {
        putchar(*why.add(i) as i32);
        i += 1;
    }
    exit(101);
}

static mut RT_IMAGE: usize = 0;
static mut RT_ST: usize = 0;
static mut RT_BS: usize = 0;
static mut RT_CON: usize = 0;
static mut RT_CIN: usize = 0;
static mut RT_ROOT: usize = 0;
static mut HEAP_CUR: usize = 0;
static mut HEAP_END: usize = 0;

unsafe fn ld64(a: usize) -> usize {
    *(a as *const usize)
}
unsafe fn ld32(a: usize) -> usize {
    *(a as *const u32) as usize
}
unsafe fn st64(a: usize, v: usize) {
    *(a as *mut usize) = v;
}
unsafe fn bs_fn(slot: usize) -> usize {
    ld64(RT_BS + 24 + 8 * slot)
}

pub unsafe fn strlen(s: *const u8) -> usize {
    let mut n: usize = 0;
    while *s.add(n) != 0 {
        n += 1;
    }
    n
}

pub unsafe fn memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    let mut i: usize = 0;
    if (d as usize) & 7 == 0 && (s as usize) & 7 == 0 {
        while i + 8 <= n {
            *(d.add(i) as *mut usize) = *(s.add(i) as *const usize);
            i += 8;
        }
    }
    while i < n {
        *d.add(i) = *s.add(i);
        i += 1;
    }
    d
}

pub unsafe fn memmove(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    if (d as usize) < (s as usize) {
        let mut i: usize = 0;
        while i < n {
            *d.add(i) = *s.add(i);
            i += 1;
        }
    } else {
        let mut i = n;
        while i > 0 {
            i -= 1;
            *d.add(i) = *s.add(i);
        }
    }
    d
}

pub unsafe fn memset(d: *mut u8, c: i32, n: usize) -> *mut u8 {
    let mut i: usize = 0;
    if c == 0 && (d as usize) & 7 == 0 {
        while i + 8 <= n {
            *(d.add(i) as *mut usize) = 0;
            i += 8;
        }
    }
    while i < n {
        *d.add(i) = c as u8;
        i += 1;
    }
    d
}

pub unsafe fn memcmp(x: *const u8, y: *const u8, n: usize) -> i32 {
    let mut i: usize = 0;
    while i < n {
        if *x.add(i) != *y.add(i) {
            return *x.add(i) as i32 - *y.add(i) as i32;
        }
        i += 1;
    }
    0
}

// ---- heap: bump allocation from 4 MB UEFI pool chunks; big blocks come straight from the pool; free only returns big blocks; freed blocks are filled with 0xCC ----
// Blocks up to 1 MB are cut from 4 MB chunks and, once freed, kept on a list for their size: exact up to 1 KB (in steps
// of 16), a power of two above. A block has a 16-byte header {size, next free block}; bigger ones are pool allocations.
static mut FREE_SMALL: [usize; 65] = [0; 65];
static mut FREE_BIG: [usize; 11] = [0; 11];
const HUGE: usize = 1048576;

unsafe fn free_list(sz: usize) -> *mut usize {
    if sz <= 1024 {
        return &mut FREE_SMALL[sz / 16] as *mut usize;
    }
    let mut k: usize = 0;
    let mut c: usize = 1024;
    while c < sz {
        c = c * 2;
        k += 1;
    }
    &mut FREE_BIG[k] as *mut usize
}

pub unsafe fn malloc(n0: usize) -> *mut u8 {
    let mut n = n0;
    if n < 1 {
        n = 1;
    }
    let mut got: usize = 0;
    if n > HUGE {
        if __call(bs_fn(5), 2, n + 16, &mut got as *mut usize as usize) != 0 || got == 0 {
            return 0 as *mut u8;
        }
        st64(got, n);
        return (got + 16) as *mut u8;
    }
    let mut sz = (n + 15) / 16 * 16;
    if sz > 1024 {
        let mut c: usize = 2048;
        while c < sz {
            c = c * 2;
        }
        sz = c;
    }
    let list = free_list(sz);
    if *list != 0 {
        let blk = *list;
        *list = ld64(blk + 8);
        return (blk + 16) as *mut u8;
    }
    if HEAP_CUR + sz + 16 > HEAP_END {
        let mut chunk: usize = 0;
        if __call(bs_fn(5), 2, 4194304 + 16, &mut chunk as *mut usize as usize) != 0 || chunk == 0 {
            return 0 as *mut u8;
        }
        HEAP_CUR = (chunk + 15) / 16 * 16;
        HEAP_END = chunk + 4194304 + 16;
    }
    let blk = HEAP_CUR;
    HEAP_CUR += sz + 16;
    st64(blk, sz);
    (blk + 16) as *mut u8
}

pub unsafe fn free(p: *mut u8) {
    if p as usize == 0 {
        return;
    }
    let blk = p as usize - 16;
    let sz = ld64(blk);
    memset(p, 0xCC, sz); // a use after free reads 0xCC.., not the old data
    if sz > HUGE {
        __call(bs_fn(6), blk);
        return;
    }
    let list = free_list(sz);
    st64(blk + 8, *list);
    *list = blk;
}

pub unsafe fn calloc(n: usize, m: usize) -> *mut u8 {
    let p = malloc(n * m);
    if p as usize != 0 {
        memset(p, 0, n * m);
    }
    p
}

// ---- console ----
unsafe fn con_write(s: *const u8, n: usize) {
    let mut b = [0u8; 512];
    let mut i: usize = 0;
    let mut k: usize = 0;
    while i < n {
        let c = *s.add(i);
        if c == 10 {
            b[k] = 13;
            b[k + 1] = 0;
            k += 2;
        }
        b[k] = c;
        b[k + 1] = 0;
        k += 2;
        i += 1;
        if k >= 500 {
            b[k] = 0;
            b[k + 1] = 0;
            __call(ld64(RT_CON + 8), RT_CON, b.as_ptr() as usize);
            k = 0;
        }
    }
    if k > 0 {
        b[k] = 0;
        b[k + 1] = 0;
        __call(ld64(RT_CON + 8), RT_CON, b.as_ptr() as usize);
    }
}

pub unsafe fn putchar(c: i32) -> i32 {
    let mut ch = [0u8; 8];
    ch[0] = c as u8;
    con_write(ch.as_ptr(), 1);
    c
}

pub unsafe fn getchar() -> i32 {
    let mut key = [0usize; 2];
    loop {
        let st = __call(ld64(RT_CIN + 8), RT_CIN, key.as_ptr() as usize);
        if st == 0 {
            let mut ch = ((key[0] >> 16) & 65535) as i32;
            if ch == 13 {
                ch = 10;
            }
            if ch != 0 {
                return ch;
            }
        }
    }
    0
}

// ---- files (UEFI simple file system / file protocol) ----
struct File {
    h: usize,
    size: usize,
    mode: usize,
}

unsafe fn open_root() -> usize {
    if RT_ROOT != 0 {
        return RT_ROOT;
    }
    let mut g = [0usize; 2];
    g[0] = 0x11D26459964E5B22;
    g[1] = 0x3B7269C9A000398E;
    let mut sfs: usize = 0;
    let mut root: usize = 0;
    if __call(bs_fn(37), g.as_ptr() as usize, 0, &mut sfs as *mut usize as usize) != 0 || sfs == 0 {
        return 0;
    }
    if __call(ld64(sfs + 8), sfs, &mut root as *mut usize as usize) != 0 {
        return 0;
    }
    RT_ROOT = root;
    root
}

// The current directory from the Nova services protocol, NUL terminated; empty under another loader.
unsafe fn current_dir(out: *mut u8, max: usize) {
    *out = 0;
    let mut g = [0usize; 2];
    g[0] = 0x727653654E6F7661;
    g[1] = 0x765361766F4E0BA1;
    let mut nova: usize = 0;
    if __call(bs_fn(37), g.as_ptr() as usize, 0, &mut nova as *mut usize as usize) != 0 || nova == 0 {
        return;
    }
    let mut env = [0u8; 4];
    __call(ld64(nova + 8), out as usize, max, env.as_mut_ptr() as usize, 4);
}

// opens a path (UTF-8 -> UCS-2, '/' -> '\') with the given UEFI mode; returns the handle or 0
unsafe fn efi_open(path0: *const u8, mode: usize) -> usize {
    let root = open_root();
    if root == 0 {
        return 0;
    }
    let mut path = path0;
    while *path == 46 && *path.add(1) == 47 {
        path = path.add(2);
    }
    let mut full = [0u8; 512];
    let mut n: usize = 0;
    if *path != 47 {
        // a relative name starts in the current directory
        current_dir(full.as_mut_ptr(), 256);
        while full[n] != 0 {
            n += 1;
        }
        if n > 0 && full[n - 1] != 47 {
            full[n] = 47;
            n += 1;
        }
    }
    let mut k: usize = 0;
    while *path.add(k) != 0 && n < 511 {
        full[n] = *path.add(k);
        n += 1;
        k += 1;
    }
    full[n] = 0;
    path = full.as_ptr();
    while *path == 47 {
        path = path.add(1);
    }
    let mut w = [0u8; 512];
    let mut i: usize = 0;
    while *path.add(i) != 0 && i < 250 {
        let mut c = *path.add(i);
        if c == 47 {
            c = 92;
        }
        w[2 * i] = c;
        w[2 * i + 1] = 0;
        i += 1;
    }
    w[2 * i] = 0;
    w[2 * i + 1] = 0;
    let mut h: usize = 0;
    if __call(ld64(root + 8), root, &mut h as *mut usize as usize, w.as_ptr() as usize, mode, 0) != 0 {
        return 0;
    }
    h
}

unsafe fn file_pos(h: usize) -> usize {
    let mut pos: usize = 0;
    __call(ld64(h + 48), h, &mut pos as *mut usize as usize);
    pos
}

pub unsafe fn fopen(path: *const u8, mode: *const u8) -> *mut u8 {
    let mut h: usize = 0;
    let m0 = *mode;
    if m0 == 114 {
        if *mode.add(1) == 43 {
            h = efi_open(path, 3);
        } else {
            h = efi_open(path, 1);
        }
    } else if m0 == 119 {
        h = efi_open(path, 3);
        if h != 0 {
            __call(ld64(h + 24), h); // Delete: UEFI cannot truncate, so remove and recreate
        }
        h = efi_open(path, 0x8000000000000003);
    } else if m0 == 97 {
        h = efi_open(path, 0x8000000000000003);
    } else {
        return 0 as *mut u8;
    }
    if h == 0 {
        return 0 as *mut u8;
    }
    __call(ld64(h + 56), h, 0 - 1); // seek to the end to learn the size
    let size = file_pos(h);
    if m0 != 97 {
        __call(ld64(h + 56), h, 0);
    }
    let f = calloc(1, core::mem::size_of::<File>()) as *mut File;
    (*f).h = h;
    (*f).size = size;
    (*f).mode = m0 as usize;
    f as *mut u8
}

pub unsafe fn fclose(fp: *mut u8) -> i32 {
    let f = fp as *mut File;
    if (fp as usize) < 4 {
        return 0;
    }
    __call(ld64((*f).h + 16), (*f).h);
    free(fp);
    0
}

// the next byte of a file, or -1 at its end
pub unsafe fn fgetc(fp: *mut u8) -> i32 {
    let mut b = [0u8; 1];
    if fread(b.as_mut_ptr(), 1, 1, fp) != 1 {
        return -1;
    }
    b[0] as i32
}

pub unsafe fn fread(p: *mut u8, size: usize, n: usize, fp: *mut u8) -> usize {
    let f = fp as *mut File;
    let mut want = size * n;
    if (fp as usize) < 4 || size == 0 {
        return 0;
    }
    if __call(ld64((*f).h + 32), (*f).h, &mut want as *mut usize as usize, p as usize) != 0 {
        return 0;
    }
    want / size
}

pub unsafe fn fwrite(p: *const u8, size: usize, n: usize, fp: *mut u8) -> usize {
    let f = fp as *mut File;
    let mut want = size * n;
    if (fp as usize) < 4 {
        con_write(p, want);
        return n;
    }
    if __call(ld64((*f).h + 40), (*f).h, &mut want as *mut usize as usize, p as usize) != 0 {
        return 0;
    }
    let pos = file_pos((*f).h);
    if pos > (*f).size {
        (*f).size = pos;
    }
    if size == 0 {
        return 0;
    }
    want / size
}

pub unsafe fn fseek(fp: *mut u8, off: i64, whence: i32) -> i32 {
    let f = fp as *mut File;
    if (fp as usize) < 4 {
        return 0 - 1;
    }
    let mut pos = off;
    if whence == 1 {
        pos = file_pos((*f).h) as i64 + off;
    } else if whence == 2 {
        pos = (*f).size as i64 + off;
    }
    if pos < 0 {
        return 0 - 1;
    }
    if __call(ld64((*f).h + 56), (*f).h, pos as usize) != 0 {
        return 0 - 1;
    }
    0
}

pub unsafe fn ftell(fp: *mut u8) -> i64 {
    let f = fp as *mut File;
    if (fp as usize) < 4 {
        return 0 - 1;
    }
    file_pos((*f).h) as i64
}

// The UEFI system table, for programs that talk to the firmware or the kernel themselves (with nova_sys):
//   extern "C" { fn system_table() -> *mut u8; }  ...  system_table() as *mut nova_sys::SystemTable
pub unsafe fn system_table() -> *mut u8 {
    RT_ST as *mut u8
}

// ---- formatting (the compiler reads the format strings; these append the pieces) ----
pub unsafe fn rt_fmt_str(out: &mut String, s: &[u8]) {
    let mut i: usize = 0;
    while i < s.len() {
        out.v.push(s[i]);
        i += 1;
    }
}

pub unsafe fn rt_fmt_u(out: &mut String, v: u64, base: u64, upper: u64) {
    if v >= base {
        rt_fmt_u(out, v / base, base, upper);
    }
    let d = (v % base) as u8;
    let c = if d < 10 {
        48 + d
    } else if upper != 0 {
        55 + d
    } else {
        87 + d
    };
    out.v.push(c);
}

pub unsafe fn rt_fmt_i(out: &mut String, v: i64) {
    if v < 0 {
        out.v.push(45);
        rt_fmt_u(out, 0u64.wrapping_sub(v as u64), 10, 0);
        return;
    }
    rt_fmt_u(out, v as u64, 10, 0);
}

pub unsafe fn rt_fmt_bool(out: &mut String, v: u64) {
    if v != 0 {
        rt_fmt_str(out, core::slice::from_raw_parts(b"true".as_ptr(), 4));
    } else {
        rt_fmt_str(out, core::slice::from_raw_parts(b"false".as_ptr(), 5));
    }
}

unsafe fn rt_escape(out: &mut String, c: u8, quote: u8) {
    if c == 10 {
        out.v.push(92);
        out.v.push(110);
    } else if c == 9 {
        out.v.push(92);
        out.v.push(116);
    } else if c == 13 {
        out.v.push(92);
        out.v.push(114);
    } else if c == 0 {
        out.v.push(92);
        out.v.push(48);
    } else {
        if c == 92 || c == quote {
            out.v.push(92);
        }
        out.v.push(c);
    }
}

pub unsafe fn rt_fmt_char(out: &mut String, c: u64, quoted: u64) {
    if quoted != 0 {
        out.v.push(39);
        rt_escape(out, c as u8, 39);
        out.v.push(39);
    } else {
        out.v.push(c as u8);
    }
}

pub unsafe fn rt_fmt_quoted(out: &mut String, s: &[u8]) {
    out.v.push(34);
    let mut i: usize = 0;
    while i < s.len() {
        rt_escape(out, s[i], 34);
        i += 1;
    }
    out.v.push(34);
}

// align: 1 left, 2 right, 3 centre, 4 zeros after the sign
pub unsafe fn rt_fmt_pad(out: &mut String, piece: &mut String, width: u64, align: u64) {
    let n = piece.v.len;
    let pad = if (width as usize) > n { width as usize - n } else { 0 };
    let before = if align == 2 { pad } else if align == 3 { pad / 2 } else { 0 };
    let mut i: usize = 0;
    while i < before {
        out.v.push(32);
        i += 1;
    }
    let mut from: usize = 0;
    if align == 4 {
        if n > 0 && *piece.v.ptr == 45 {
            out.v.push(45);
            from = 1;
        }
        i = 0;
        while i < pad {
            out.v.push(48);
            i += 1;
        }
    }
    while from < n {
        out.v.push(*piece.v.ptr.add(from));
        from += 1;
    }
    if align == 1 || align == 3 {
        i = before;
        while i < pad {
            out.v.push(32);
            i += 1;
        }
    }
    piece.v.len = 0;
}

pub unsafe fn rt_print(s: &String) {
    let mut i: usize = 0;
    while i < s.v.len {
        putchar(*s.v.ptr.add(i) as i32);
        i += 1;
    }
}

pub unsafe fn rt_panic_with(s: &String) {
    rt_panic_prefix();
    rt_print(s);
    putchar(10);
    exit(101);
}

unsafe fn rt_panic_prefix() {
    let p = b"panicked: \0".as_ptr();
    let mut i: usize = 0;
    while *p.add(i) != 0 {
        putchar(*p.add(i) as i32);
        i += 1;
    }
}

// ---- &str ----
pub unsafe fn rt_str_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && memcmp(a.as_ptr(), b.as_ptr(), a.len()) == 0
}
// where the text begins and ends without the ASCII white space around it
pub unsafe fn rt_trim_from(s: &[u8]) -> usize {
    let mut i = 0;
    while i < s.len() && (s[i] == 32 || s[i] >= 9 && s[i] <= 13) {
        i += 1;
    }
    i
}
pub unsafe fn rt_trim_to(s: &[u8]) -> usize {
    let mut n = s.len();
    while n > 0 && (s[n - 1] == 32 || s[n - 1] >= 9 && s[n - 1] <= 13) {
        n -= 1;
    }
    n
}
pub unsafe fn rt_starts_with(s: &[u8], p: &[u8]) -> bool {
    s.len() >= p.len() && memcmp(s.as_ptr(), p.as_ptr(), p.len()) == 0
}
pub unsafe fn rt_ends_with(s: &[u8], p: &[u8]) -> bool {
    s.len() >= p.len() && memcmp(s.as_ptr().add(s.len() - p.len()), p.as_ptr(), p.len()) == 0
}

// ---- process ----
pub unsafe fn exit(code: i32) {
    __call(bs_fn(24), RT_IMAGE, code as usize, 0, 0);
}

// UTF-16 load options -> argc/argv (words split on spaces, "double quotes" group)
pub unsafe fn efi_main(image: usize, st: usize) -> usize {
    RT_IMAGE = image;
    RT_ST = st;
    RT_CIN = ld64(st + 0x30);
    RT_CON = ld64(st + 0x40);
    RT_BS = ld64(st + 0x60);
    let mut g = [0usize; 2];
    g[0] = 0x11D295625B1B31A1;
    g[1] = 0x3B7269C9A0003F8E;
    let argv = calloc(66, 8) as *mut *mut u8;
    let cmd = calloc(1, 1024);
    let mut li: usize = 0;
    let mut n: usize = 0;
    if __call(bs_fn(16), image, g.as_ptr() as usize, &mut li as *mut usize as usize) == 0 && li != 0 {
        let opts = ld64(li + 56);
        let optsize = ld32(li + 48);
        if opts != 0 {
            let mut i: usize = 0;
            while i < optsize / 2 && i < 1000 {
                let mut ch = (*((opts + 2 * i) as *const u8) as usize) | ((*((opts + 2 * i + 1) as *const u8) as usize) << 8);
                if ch == 0 {
                    break;
                }
                if ch > 255 {
                    ch = 63;
                }
                *cmd.add(n) = ch as u8;
                n += 1;
                i += 1;
            }
        }
    }
    *cmd.add(n) = 0;
    let mut argc: i32 = 0;
    let mut i: usize = 0;
    while *cmd.add(i) != 0 && argc < 64 {
        while *cmd.add(i) == 32 {
            i += 1;
        }
        if *cmd.add(i) == 0 {
            break;
        }
        if *cmd.add(i) == 34 {
            i += 1;
            *argv.add(argc as usize) = cmd.add(i);
            while *cmd.add(i) != 0 && *cmd.add(i) != 34 {
                i += 1;
            }
        } else {
            *argv.add(argc as usize) = cmd.add(i);
            while *cmd.add(i) != 0 && *cmd.add(i) != 32 {
                i += 1;
            }
        }
        argc += 1;
        if *cmd.add(i) != 0 {
            *cmd.add(i) = 0;
            i += 1;
        }
    }
    let rc = main(argc, argv);
    exit(rc);
    rc as usize
}
