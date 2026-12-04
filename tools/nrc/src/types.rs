// types.rs - type constructors, struct layout, global symbol table.

static mut TY_VOID: *mut Type = 0 as *mut Type;
static mut TY_BOOL: *mut Type = 0 as *mut Type;
static mut TY_I8: *mut Type = 0 as *mut Type;
static mut TY_I16: *mut Type = 0 as *mut Type;
static mut TY_I32: *mut Type = 0 as *mut Type;
static mut TY_I64: *mut Type = 0 as *mut Type;
static mut TY_U8: *mut Type = 0 as *mut Type;
static mut TY_U16: *mut Type = 0 as *mut Type;
static mut TY_U32: *mut Type = 0 as *mut Type;
static mut TY_U64: *mut Type = 0 as *mut Type;
static mut TY_LIT: *mut Type = 0 as *mut Type;
// `let n = 1;`: rustc would infer n's type from its uses; nrc computes in 64 bits and lets it match any integer
static mut TY_INFER: *mut Type = 0 as *mut Type;
static mut TY_STR: *mut Type = 0 as *mut Type; // &str
static mut TY_CHAR: *mut Type = 0 as *mut Type; // a byte that prints as a character
static mut TY_BYTEP: *mut Type = 0 as *mut Type;
static mut TYPES: *mut Type = 0 as *mut Type; // named types (structs, aliases)

unsafe fn new_type(kind: i32, size: i64, signed: i32) -> *mut Type {
    let t = zalloc(core::mem::size_of::<Type>()) as *mut Type;
    (*t).kind = kind;
    (*t).size = size;
    (*t).align = size;
    (*t).signed = signed;
    if size == 0 {
        (*t).align = 1;
    }
    t
}

unsafe fn init_types() {
    TY_VOID = new_type(K_VOID, 0, 0);
    TY_BOOL = new_type(K_BOOL, 1, 0);
    TY_I8 = new_type(K_INT, 1, 1);
    TY_I16 = new_type(K_INT, 2, 1);
    TY_I32 = new_type(K_INT, 4, 1);
    TY_I64 = new_type(K_INT, 8, 1);
    TY_U8 = new_type(K_INT, 1, 0);
    TY_U16 = new_type(K_INT, 2, 0);
    TY_U32 = new_type(K_INT, 4, 0);
    TY_U64 = new_type(K_INT, 8, 0);
    TY_LIT = new_type(K_LIT, 8, 1);
    TY_INFER = new_type(K_INT, 8, 1);
    TY_BYTEP = ptr_to(TY_U8);
    TY_CHAR = new_type(K_INT, 1, 0);
    TY_STR = slice_of(TY_U8);
    (*TY_STR).is_str = 1;
    (*TY_STR).name = str_dup(b"&str\0".as_ptr());
}

// Type.is_enum marks special structs: 1 C-like enum, 2 enum with data, 3 tuple struct, 4 slice {ptr, len}, 5 tuple
unsafe fn slice_of(t: *mut Type) -> *mut Type {
    let s = new_type(K_STRUCT, 16, 0);
    (*s).align = 8;
    (*s).elem = t;
    (*s).is_enum = 4;
    (*s).done = 1;
    s
}

unsafe fn is_slice(t: *mut Type) -> bool {
    (*t).kind == K_STRUCT && (*t).is_enum == 4
}

unsafe fn is_tuple(t: *mut Type) -> bool {
    (*t).kind == K_STRUCT && (*t).is_enum == 5
}

// fields named "0", "1", ... laid out like a C struct
unsafe fn tuple_type(ts: *mut *mut Type, n: i64) -> *mut Type {
    let t = new_type(K_STRUCT, 0, 0);
    (*t).is_enum = 5;
    let mut off: i64 = 0;
    let mut al: i64 = 1;
    let mut last = 0 as *mut Field;
    let mut i: i64 = 0;
    while i < n {
        let f = zalloc(core::mem::size_of::<Field>()) as *mut Field;
        (*f).name = zalloc(8);
        *(*f).name = 48 + i as u8;
        (*f).ty = *ts.add(i as usize);
        let a = (*(*f).ty).align;
        off = (off + a - 1) / a * a;
        (*f).off = off;
        off += (*(*f).ty).size;
        if a > al {
            al = a;
        }
        if last as usize == 0 {
            (*t).fields = f;
        } else {
            (*last).next = f;
        }
        last = f;
        i += 1;
    }
    (*t).size = (off + al - 1) / al * al;
    (*t).align = al;
    (*t).done = 1;
    t
}

unsafe fn ref_to(t: *mut Type) -> *mut Type {
    let r = ptr_to(t);
    (*r).is_ref = 1;
    r
}

unsafe fn ptr_to(t: *mut Type) -> *mut Type {
    let p = new_type(K_PTR, 8, 0);
    (*p).elem = t;
    p
}

unsafe fn array_of(t: *mut Type, n: i64) -> *mut Type {
    let a = new_type(K_ARRAY, (*t).size * n, 0);
    (*a).elem = t;
    (*a).len = n;
    (*a).align = (*t).align;
    a
}

// builtin and user-declared type names; 0 if unknown
unsafe fn find_type_name(w: *const u8) -> *mut Type {
    if streq(w, b"i8\0".as_ptr()) {
        return TY_I8;
    }
    if streq(w, b"i16\0".as_ptr()) {
        return TY_I16;
    }
    if streq(w, b"i32\0".as_ptr()) {
        return TY_I32;
    }
    if streq(w, b"i64\0".as_ptr()) || streq(w, b"isize\0".as_ptr()) {
        return TY_I64;
    }
    if streq(w, b"u8\0".as_ptr()) {
        return TY_U8;
    }
    if streq(w, b"u16\0".as_ptr()) {
        return TY_U16;
    }
    if streq(w, b"u32\0".as_ptr()) {
        return TY_U32;
    }
    if streq(w, b"u64\0".as_ptr()) || streq(w, b"usize\0".as_ptr()) {
        return TY_U64;
    }
    if streq(w, b"char\0".as_ptr()) {
        return TY_CHAR;
    }
    if streq(w, b"bool\0".as_ptr()) {
        return TY_BOOL;
    }
    let mut t = TYPES;
    while t as usize != 0 {
        if streq((*t).name, w) {
            return t;
        }
        t = (*t).next;
    }
    0 as *mut Type
}

unsafe fn is_int(t: *mut Type) -> bool {
    (*t).kind == K_INT || (*t).kind == K_LIT || (*t).kind == K_BOOL
}
unsafe fn is_aggr(t: *mut Type) -> bool {
    (*t).kind == K_ARRAY || (*t).kind == K_STRUCT
}

unsafe fn find_field(t: *mut Type, name: *const u8) -> *mut Field {
    let mut f = (*t).fields;
    while f as usize != 0 {
        if streq((*f).name, name) {
            return f;
        }
        f = (*f).next;
    }
    0 as *mut Field
}

// ---- global symbols (functions, statics, consts), hashed by name ----
static mut SYMTAB: *mut *mut Sym = 0 as *mut *mut Sym;
const SYM_BUCKETS: usize = 4096;

unsafe fn sym_find(name: *const u8) -> *mut Sym {
    if SYMTAB as usize == 0 {
        SYMTAB = zalloc(SYM_BUCKETS * 8) as *mut *mut Sym;
    }
    let mut s = *SYMTAB.add(hash_str(name) % SYM_BUCKETS);
    while s as usize != 0 {
        if streq((*s).name, name) {
            return s;
        }
        s = (*s).next;
    }
    0 as *mut Sym
}

unsafe fn sym_new(name: *const u8, kind: i32) -> *mut Sym {
    if SYMTAB as usize == 0 {
        SYMTAB = zalloc(SYM_BUCKETS * 8) as *mut *mut Sym;
    }
    let s = zalloc(core::mem::size_of::<Sym>()) as *mut Sym;
    (*s).name = str_dup(name);
    (*s).kind = kind;
    (*s).code_off = -1;
    let h = hash_str(name) % SYM_BUCKETS;
    (*s).next = *SYMTAB.add(h);
    *SYMTAB.add(h) = s;
    s
}
