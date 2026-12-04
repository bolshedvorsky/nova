// format.rs - println!, format! and their relatives: the format string is read here, at compile time, and each piece
// becomes a call into the runtime that appends to a String. `{:?}` of structs, enums, tuples, arrays and Vecs is
// generated from the type. Also vec!.

const F_PRINT: i32 = 1;
const F_PRINTLN: i32 = 2;
const F_FORMAT: i32 = 3;
const F_PANIC: i32 = 4;

// {:<08x?} and friends
const S_LEFT: i64 = 1;
const S_RIGHT: i64 = 2;
const S_CENTER: i64 = 3;
const S_ZERO: i64 = 4;

struct Spec {
    debug: bool,
    base: i64,
    upper: bool,
    width: i64,
    align: i64,
}

// the macros nrc knows, called with name!(..) or name![..]
unsafe fn is_macro() -> bool {
    if kind() != T_ID || kind_at(1) != 33 || (kind_at(2) != 40 && kind_at(2) != 91) {
        return false;
    }
    let w = (*tk()).s;
    streq(w, b"print\0".as_ptr()) || streq(w, b"println\0".as_ptr()) || streq(w, b"eprint\0".as_ptr()) || streq(w, b"eprintln\0".as_ptr()) || streq(w, b"format\0".as_ptr()) || streq(w, b"panic\0".as_ptr()) || streq(w, b"unreachable\0".as_ptr()) || streq(w, b"assert\0".as_ptr()) || streq(w, b"assert_eq\0".as_ptr()) || streq(w, b"assert_ne\0".as_ptr()) || streq(w, b"debug_assert\0".as_ptr()) || streq(w, b"vec\0".as_ptr()) || streq(w, b"matches\0".as_ptr())
}

// `"..", a, b` up to the closing bracket, as an N_FORMAT node
unsafe fn parse_format(op: i32, close: i32) -> *mut Node {
    let n = new_node(N_FORMAT);
    (*n).op = op;
    if kind() == T_STR {
        (*n).name = (*tk()).s;
        (*n).val = (*tk()).len;
        TP += 1;
        accept(44);
    } else {
        (*n).name = str_dup(b"\0".as_ptr());
        if kind() != close {
            fail(b"the format string must be a literal\0".as_ptr(), line());
        }
    }
    let mut last = 0 as *mut Node;
    while kind() != close {
        let a = parse_expr();
        if last as usize == 0 {
            (*n).a = a;
        } else {
            (*last).next = a;
        }
        last = a;
        if !accept(44) {
            break;
        }
    }
    expect(close);
    n
}

// if cond { panic!(..) }, from the tokens after `assert*!(`
unsafe fn parse_assert(op: i32, close: i32) -> *mut Node {
    let ln = line();
    let cond = new_node(N_IF);
    let mut a = parse_expr();
    if op != 0 {
        // assert_eq / assert_ne: panic when the comparison goes the other way
        expect(44);
        let c = new_node(N_BIN);
        (*c).op = op;
        (*c).a = a;
        (*c).b = parse_expr();
        (*cond).a = c;
    } else {
        let not = new_node(N_UN);
        (*not).op = O_NOT;
        (*not).a = a;
        (*cond).a = not;
    }
    let mut p = 0 as *mut Node;
    if accept(44) && kind() != close {
        p = parse_format(F_PANIC, close);
    } else {
        expect(close);
        p = new_node(N_FORMAT);
        (*p).op = F_PANIC;
        (*p).name = str_dup(b"assertion failed\0".as_ptr());
        (*p).val = 16;
    }
    (*p).line = ln;
    let st = new_node(N_EXPR);
    (*st).a = p;
    let blk = new_node(N_BLOCK);
    (*blk).a = st;
    (*cond).b = blk;
    cond
}

unsafe fn parse_macro() -> *mut Node {
    let w = ident();
    expect(33);
    let close = if kind() == 40 { 41 } else { 93 };
    TP += 1;
    let save = NO_STRUCT;
    NO_STRUCT = 0;
    let mut r = 0 as *mut Node;
    if streq(w, b"print\0".as_ptr()) || streq(w, b"eprint\0".as_ptr()) {
        r = parse_format(F_PRINT, close);
    } else if streq(w, b"println\0".as_ptr()) || streq(w, b"eprintln\0".as_ptr()) {
        r = parse_format(F_PRINTLN, close);
    } else if streq(w, b"format\0".as_ptr()) {
        r = parse_format(F_FORMAT, close);
    } else if streq(w, b"panic\0".as_ptr()) || streq(w, b"unreachable\0".as_ptr()) {
        r = parse_format(F_PANIC, close);
    } else if streq(w, b"assert\0".as_ptr()) || streq(w, b"debug_assert\0".as_ptr()) {
        r = parse_assert(0, close);
    } else if streq(w, b"assert_eq\0".as_ptr()) {
        r = parse_assert(O_NE, close);
    } else if streq(w, b"assert_ne\0".as_ptr()) {
        r = parse_assert(O_EQ, close);
    } else if streq(w, b"matches\0".as_ptr()) {
        // matches!(e, p | q if g)  ==>  match e { p | q if g => true, _ => false }
        r = new_node(N_MATCH);
        (*r).a = parse_expr();
        expect(44);
        let yes = new_node(N_ARM);
        let mut plast = 0 as *mut Node;
        accept(124);
        loop {
            let p = parse_pattern();
            if plast as usize == 0 {
                (*yes).a = p;
            } else {
                (*plast).next = p;
            }
            plast = p;
            if !accept(124) {
                break;
            }
        }
        if accept_kw(b"if\0".as_ptr()) {
            (*yes).c = parse_expr();
        }
        accept(44);
        expect(close);
        let t = new_node(N_INT);
        (*t).val = 1;
        (*t).ty = TY_BOOL;
        (*yes).b = t;
        let no = new_node(N_ARM);
        let any = new_node(N_PAT);
        (*any).op = P_WILD;
        (*no).a = any;
        let f = new_node(N_INT);
        (*f).ty = TY_BOOL;
        (*no).b = f;
        (*yes).next = no;
        (*r).b = yes;
    } else {
        // vec![a, b] or vec![x; n]
        r = new_node(N_VEC);
        if kind() != close {
            (*r).a = parse_expr();
            if accept(59) {
                (*r).op = 1;
                (*r).b = parse_expr();
            } else {
                let mut last = (*r).a;
                while accept(44) && kind() != close {
                    let e = parse_expr();
                    (*last).next = e;
                    last = e;
                }
            }
        }
        expect(close);
    }
    NO_STRUCT = save;
    r
}

// a zeroed String local (zeros are an empty one)
unsafe fn new_string() -> *mut Local {
    let t = find_type_name(b"String\0".as_ptr());
    if t as usize == 0 {
        fail(b"formatting needs the runtime's String\0".as_ptr(), 0);
    }
    let l = alloc_local(b"\0".as_ptr(), t);
    mov_imm(0, 0);
    store_ty(TY_U64, 0, 29, (*l).off);
    store_ty(TY_U64, 0, 29, (*l).off + 8);
    store_ty(TY_U64, 0, 29, (*l).off + 16);
    l
}

// rt_fmt_str(&mut out, "literal")
unsafe fn emit_text(out: i64, s: *const u8, len: i64, line: i32) {
    if len == 0 {
        return;
    }
    let off = data_alloc(len + 1, 1);
    memcpy(DATA.add(off as usize), s, len as usize);
    let lit = alloc_local(b"\0".as_ptr(), TY_STR);
    data_addr(off, 0);
    store_ty(TY_U64, 0, 29, (*lit).off);
    mov_imm(0, len);
    store_ty(TY_U64, 0, 29, (*lit).off + 8);
    add_imm(0, 29, out);
    add_imm(1, 29, (*lit).off);
    call_runtime(b"rt_fmt_str\0".as_ptr(), line);
}

unsafe fn emit_word(out: i64, s: *const u8, line: i32) {
    emit_text(out, s, strlen(s) as i64, line);
}

// a type's or variant's own name: without modules and type arguments ("m::Option<u8>::Some" is "Some")
unsafe fn plain_name(s: *mut u8) -> *mut u8 {
    let n = strlen(s);
    let out = zalloc(n + 1);
    let mut have: usize = 0;
    let mut depth = 0;
    let mut i: usize = 0;
    while i < n {
        let c = *s.add(i);
        if c == 60 {
            depth += 1;
        } else if c == 62 {
            depth -= 1;
        } else if depth == 0 {
            if c == 58 {
                have = 0;
            } else {
                *out.add(have) = c;
                have += 1;
            }
        }
        i += 1;
    }
    *out.add(have) = 0;
    out
}

// x0 or x1 = the scalar of type t at *slot + off
unsafe fn load_at(t: *mut Type, rt: u32, slot: i64, off: i64) {
    ldst(3, 1, 9, 29, slot);
    load_ty(t, rt, 9, off);
}

unsafe fn address_at(rt: u32, slot: i64, off: i64) {
    ldst(3, 1, rt, 29, slot);
    add_imm(rt, rt, off);
}

static mut FMT_DEPTH: i32 = 0;

// the elements data[0..len] (x-slot holding data, slot holding len) as [a, b]
unsafe fn format_list(out: i64, et: *mut Type, data: i64, len: i64, s: *mut Spec, line: i32) {
    emit_word(out, b"[\0".as_ptr(), line);
    let i = alloc_local(b"\0".as_ptr(), TY_U64);
    let cur = alloc_local(b"\0".as_ptr(), TY_U64);
    mov_imm(0, 0);
    store_ty(TY_U64, 0, 29, (*i).off);
    let top = CODE_LEN;
    load_ty(TY_U64, 0, 29, (*i).off);
    load_ty(TY_U64, 1, 29, len);
    cmp_reg(0, 1);
    let done = bcond(C_HS);
    load_ty(TY_U64, 0, 29, (*i).off);
    let first = cbz(0);
    emit_word(out, b", \0".as_ptr(), line);
    patch_br(first, CODE_LEN);
    load_ty(TY_U64, 0, 29, (*i).off);
    mov_imm(1, (*et).size);
    alu(A_MUL, 0, 0, 1);
    load_ty(TY_U64, 1, 29, data);
    alu(A_ADD, 0, 0, 1);
    store_ty(TY_U64, 0, 29, (*cur).off);
    format_value(out, et, (*cur).off, 0, s, line);
    load_ty(TY_U64, 0, 29, (*i).off);
    add_imm(0, 0, 1);
    store_ty(TY_U64, 0, 29, (*i).off);
    br_to(top);
    patch_br(done, CODE_LEN);
    emit_word(out, b"]\0".as_ptr(), line);
}

// "(a, b)" or " { x: a }"
unsafe fn format_fields(out: i64, fields: *mut Field, slot: i64, off: i64, braces: bool, s: *mut Spec, line: i32) {
    emit_word(out, if braces { b" { \0".as_ptr() } else { b"(\0".as_ptr() }, line);
    let mut f = fields;
    while f as usize != 0 {
        if braces {
            emit_word(out, (*f).name, line);
            emit_word(out, b": \0".as_ptr(), line);
        }
        format_value(out, (*f).ty, slot, off + (*f).off, s, line);
        f = (*f).next;
        if f as usize != 0 {
            emit_word(out, b", \0".as_ptr(), line);
        }
    }
    emit_word(out, if braces { b" }\0".as_ptr() } else { b")\0".as_ptr() }, line);
}

unsafe fn is_digit_name(s: *const u8) -> bool {
    *s >= 48 && *s <= 57
}

// appends the value of type t at *slot + off to the String at frame offset out
unsafe fn format_value(out: i64, t: *mut Type, slot: i64, off: i64, s: *mut Spec, line: i32) {
    FMT_DEPTH += 1;
    if FMT_DEPTH > 8 {
        fail(b"this value is nested too deeply to format\0".as_ptr(), line);
    }
    let debug = (*s).debug;
    if (*t).is_ref != 0 {
        let r = alloc_local(b"\0".as_ptr(), TY_U64);
        load_at(TY_U64, 0, slot, off);
        store_ty(TY_U64, 0, 29, (*r).off);
        format_value(out, (*t).elem, (*r).off, 0, s, line);
    } else if (*t).is_str != 0 || is_string(t) {
        add_imm(0, 29, out);
        address_at(1, slot, off);
        call_runtime(if debug { b"rt_fmt_quoted\0".as_ptr() } else { b"rt_fmt_str\0".as_ptr() }, line);
    } else if t == TY_CHAR {
        load_at(t, 1, slot, off);
        add_imm(0, 29, out);
        mov_imm(2, debug as i64);
        call_runtime(b"rt_fmt_char\0".as_ptr(), line);
    } else if (*t).kind == K_BOOL {
        load_at(t, 1, slot, off);
        add_imm(0, 29, out);
        call_runtime(b"rt_fmt_bool\0".as_ptr(), line);
    } else if (*t).is_enum == 1 {
        // a C-like enum: the name of the value
        if !debug {
            fail2(b"needs {:?}\0".as_ptr(), type_name(t), line);
        }
        let mut i: usize = 0;
        while i < SYM_BUCKETS {
            let mut v = *SYMTAB.add(i);
            while v as usize != 0 {
                if (*v).ty == t && (*v).kind == G_CONST {
                    load_at(t, 0, slot, off);
                    mov_imm(1, (*v).val);
                    cmp_reg(0, 1);
                    let other = bcond(C_NE);
                    emit_word(out, plain_name((*v).name), line);
                    patch_br(other, CODE_LEN);
                }
                v = (*v).next;
            }
            i += 1;
        }
    } else if (*t).kind == K_INT || (*t).kind == K_LIT {
        if (*s).base != 10 || (*t).signed == 0 {
            // hex shows the bits of the value's own width
            let u = if (*t).size == 1 { TY_U8 } else if (*t).size == 2 { TY_U16 } else if (*t).size == 4 { TY_U32 } else { TY_U64 };
            load_at(u, 1, slot, off);
            add_imm(0, 29, out);
            mov_imm(2, (*s).base);
            mov_imm(3, (*s).upper as i64);
            call_runtime(b"rt_fmt_u\0".as_ptr(), line);
        } else {
            load_at(t, 1, slot, off);
            add_imm(0, 29, out);
            call_runtime(b"rt_fmt_i\0".as_ptr(), line);
        }
    } else {
        if !debug {
            fail2(b"needs {:?} (there is no Display for\0".as_ptr(), type_name(t), line);
        }
        if (*t).kind == K_ARRAY || is_slice(t) || is_vec(t) {
            let data = alloc_local(b"\0".as_ptr(), TY_U64);
            let len = alloc_local(b"\0".as_ptr(), TY_U64);
            if (*t).kind == K_ARRAY {
                address_at(0, slot, off);
                store_ty(TY_U64, 0, 29, (*data).off);
                mov_imm(0, (*t).len);
                store_ty(TY_U64, 0, 29, (*len).off);
            } else {
                load_at(TY_U64, 0, slot, off);
                store_ty(TY_U64, 0, 29, (*data).off);
                load_at(TY_U64, 0, slot, off + 8);
                store_ty(TY_U64, 0, 29, (*len).off);
            }
            let et = if is_vec(t) { (*(*t).targs).ty } else { (*t).elem };
            format_list(out, et, (*data).off, (*len).off, s, line);
        } else if (*t).is_enum == 2 {
            let mut i: usize = 0;
            while i < SYM_BUCKETS {
                let mut v = *SYMTAB.add(i);
                while v as usize != 0 {
                    if (*v).ty == t && (*v).kind == G_VARIANT {
                        load_at(TY_U32, 0, slot, off);
                        mov_imm(1, (*v).val);
                        cmp_reg(0, 1);
                        let other = bcond(C_NE);
                        emit_word(out, plain_name((*v).name), line);
                        if (*v).fields as usize != 0 {
                            format_fields(out, (*v).fields, slot, off + (*t).len, !is_digit_name((*(*v).fields).name), s, line);
                        }
                        patch_br(other, CODE_LEN);
                    }
                    v = (*v).next;
                }
                i += 1;
            }
        } else if (*t).kind == K_STRUCT {
            if (*t).is_enum != 5 {
                emit_word(out, plain_name((*t).name), line);
            }
            if (*t).fields as usize != 0 {
                format_fields(out, (*t).fields, slot, off, (*t).is_enum != 3 && (*t).is_enum != 5, s, line);
            }
        } else {
            fail2(b"cannot format\0".as_ptr(), type_name(t), line);
        }
    }
    FMT_DEPTH -= 1;
}

// reads the spec after `:` up to `}`
unsafe fn read_spec(f: *const u8, from: usize, len: usize, line: i32, end: *mut usize) -> *mut Spec {
    let s = zalloc(core::mem::size_of::<Spec>()) as *mut Spec;
    (*s).base = 10;
    let mut i = from;
    if i < len && *f.add(i) == 58 {
        i += 1;
        if *f.add(i) == 60 {
            (*s).align = S_LEFT;
            i += 1;
        } else if *f.add(i) == 62 {
            (*s).align = S_RIGHT;
            i += 1;
        } else if *f.add(i) == 94 {
            (*s).align = S_CENTER;
            i += 1;
        }
        if *f.add(i) == 48 {
            (*s).align = S_ZERO;
            i += 1;
        }
        while is_digit(*f.add(i)) {
            (*s).width = (*s).width * 10 + (*f.add(i) - 48) as i64;
            i += 1;
        }
        loop {
            let c = *f.add(i);
            if c == 63 {
                (*s).debug = true;
            } else if c == 120 || c == 88 {
                (*s).base = 16;
                (*s).upper = c == 88;
            } else if c == 98 {
                (*s).base = 2;
            } else if c == 111 {
                (*s).base = 8;
            } else {
                break;
            }
            i += 1;
        }
    }
    if i >= len || *f.add(i) != 125 {
        fail(b"this format specifier is not supported\0".as_ptr(), line);
    }
    *end = i + 1;
    s
}

// evaluates a value to be formatted and keeps it; the new local holds its address
unsafe fn keep_value(a: *mut Node, types: *mut *mut Type, slots: *mut i64, k: usize) {
    let mut t = gen_value(a);
    let k0 = (*a).kind;
    if needs_drop(t) && (k0 == N_CALL || k0 == N_MCALL || k0 == N_FORMAT || k0 == N_VEC || k0 == N_SLIT) {
        // a new owned value: kept until the text has been made, then dropped
        let own = alloc_local(b"\0".as_ptr(), t);
        add_imm(1, 29, (*own).off);
        copy_agg((*t).size);
        own_local(own, 1);
        add_imm(0, 29, (*own).off);
    } else {
        take(a, t, false);
    }
    if (*t).kind == K_LIT {
        t = TY_I32;
    }
    if (*t).kind == K_VOID {
        fail(b"() cannot be formatted\0".as_ptr(), (*a).line);
    }
    let slot = alloc_local(b"\0".as_ptr(), TY_U64);
    if !is_aggr(t) {
        let v = alloc_local(b"\0".as_ptr(), t);
        store_ty(t, 0, 29, (*v).off);
        add_imm(0, 29, (*v).off);
    }
    store_ty(TY_U64, 0, 29, (*slot).off);
    *types.add(k) = t;
    *slots.add(k) = (*slot).off;
}

unsafe fn gen_format(n: *mut Node) -> *mut Type {
    let f = (*n).name as *const u8;
    let len = (*n).val as usize;
    let line = (*n).line;
    let save_locals = NLOCALS;
    // the arguments first, left to right
    let types = zalloc(8 * 64) as *mut *mut Type;
    let slots = zalloc(8 * 64) as *mut i64;
    let mut count: usize = 0;
    let mut a = (*n).a;
    while a as usize != 0 {
        if count >= 32 {
            fail(b"too many format arguments\0".as_ptr(), line);
        }
        keep_value(a, types, slots, count);
        count += 1;
        a = (*a).next;
    }
    let out = new_string();
    let piece = new_string();
    let mut next: usize = 0;
    let mut i: usize = 0;
    let text = zalloc(len + 2);
    let mut have: usize = 0;
    while i < len {
        let c = *f.add(i);
        if (c == 123 || c == 125) && *f.add(i + 1) == c {
            *text.add(have) = c;
            have += 1;
            i += 2;
            continue;
        }
        if c != 123 {
            *text.add(have) = c;
            have += 1;
            i += 1;
            continue;
        }
        emit_text((*out).off, text, have as i64, line);
        have = 0;
        i += 1;
        // {} takes the next argument, {name} the variable of that name
        let start = i;
        while i < len && *f.add(i) != 125 && *f.add(i) != 58 {
            i += 1;
        }
        let mut k = next;
        if i == start {
            next += 1;
            if k >= count {
                fail(b"more {} than arguments\0".as_ptr(), line);
            }
        } else {
            let name = str_dup_n(f.add(start), i - start);
            if is_digit(*name) {
                fail(b"numbered format arguments are not supported\0".as_ptr(), line);
            }
            let id = new_node(N_ID);
            (*id).name = name;
            (*id).full = resolve(name);
            (*id).line = line;
            k = 40 + (count % 8);
            keep_value(id, types, slots, k);
        }
        let s = read_spec(f, i, len, line, &mut i);
        let t = *types.add(k);
        if (*s).width == 0 {
            format_value((*out).off, t, *slots.add(k), 0, s, line);
        } else {
            format_value((*piece).off, t, *slots.add(k), 0, s, line);
            let mut align = (*s).align;
            if align == 0 {
                // numbers go to the right, everything else to the left
                let mut v = t;
                while (*v).is_ref != 0 {
                    v = (*v).elem;
                }
                align = if (*v).kind == K_INT && v != TY_CHAR && (*v).is_enum == 0 { S_RIGHT } else { S_LEFT };
            }
            add_imm(0, 29, (*out).off);
            add_imm(1, 29, (*piece).off);
            mov_imm(2, (*s).width);
            mov_imm(3, align);
            call_runtime(b"rt_fmt_pad\0".as_ptr(), line);
        }
    }
    if next < count {
        fail(b"more arguments than {}\0".as_ptr(), line);
    }
    if (*n).op == F_PRINTLN {
        *text.add(have) = 10;
        have += 1;
    }
    emit_text((*out).off, text, have as i64, line);
    // the scratch String and then, unless it is the result, the text
    let addr = alloc_local(b"\0".as_ptr(), TY_U64);
    add_imm(0, 29, (*piece).off);
    store_ty(TY_U64, 0, 29, (*addr).off);
    drop_at((*piece).ty, (*addr).off, 0, line);
    if (*n).op != F_PANIC {
        drop_scope(save_locals); // the temporaries among the arguments
    }
    if (*n).op == F_FORMAT {
        add_imm(0, 29, (*out).off);
        LAST_TMP = out;
        return (*out).ty;
    }
    add_imm(0, 29, (*out).off);
    call_runtime(if (*n).op == F_PANIC { b"rt_panic_with\0".as_ptr() } else { b"rt_print\0".as_ptr() }, line);
    add_imm(0, 29, (*out).off);
    store_ty(TY_U64, 0, 29, (*addr).off);
    drop_at((*out).ty, (*addr).off, 0, line);
    NLOCALS = save_locals;
    TY_VOID
}

// vec![a, b, c] and vec![x; n]
unsafe fn gen_vec(n: *mut Node, ex: *mut Type) -> *mut Type {
    let mut vt = 0 as *mut Type;
    if ex as usize != 0 && is_vec(ex) {
        vt = ex;
    }
    let mut out = 0 as *mut Local;
    let mut item = (*n).a;
    let mut count = 0 as *mut Local;
    if vt as usize != 0 {
        out = zeroed_local(vt);
    }
    while item as usize != 0 {
        if vt as usize != 0 {
            EXPECT = (*(*vt).targs).ty;
        }
        let t = gen_move(item);
        if vt as usize == 0 {
            // the first element tells the type
            let g = find_template(b"Vec\0".as_ptr());
            let env = fresh_env(g);
            (*env).ty = settled(t);
            vt = instantiate_type(g, env, (*n).line);
            push0();
            out = zeroed_local(vt);
            pop_to(0);
        }
        let et = (*(*vt).targs).ty;
        check_type(et, t, (*n).line);
        check_lit(et, item);
        let push = join((*vt).name, b"push\0".as_ptr() as *mut u8);
        if (*n).op == 1 {
            // [x; n]: x once, pushed n times
            if needs_drop(et) {
                fail(b"vec![x; n] cannot repeat a value that owns something\0".as_ptr(), (*n).line);
            }
            let x = alloc_local(b"\0".as_ptr(), et);
            if is_aggr(et) {
                add_imm(1, 29, (*x).off);
                copy_agg((*et).size);
            } else {
                store_ty(et, 0, 29, (*x).off);
            }
            let tn = gen_expr((*n).b);
            need_scalar(tn, (*n).line);
            count = alloc_local(b"\0".as_ptr(), TY_U64);
            store_ty(TY_U64, 0, 29, (*count).off);
            let top = CODE_LEN;
            load_ty(TY_U64, 0, 29, (*count).off);
            let done = cbz(0);
            if is_aggr(et) {
                add_imm(1, 29, (*x).off);
            } else {
                load_ty(et, 1, 29, (*x).off);
            }
            add_imm(0, 29, (*out).off);
            call_runtime(push, (*n).line);
            load_ty(TY_U64, 0, 29, (*count).off);
            add_imm(0, 0, -1);
            store_ty(TY_U64, 0, 29, (*count).off);
            br_to(top);
            patch_br(done, CODE_LEN);
            break;
        }
        mov_reg(1, 0);
        add_imm(0, 29, (*out).off);
        call_runtime(push, (*n).line);
        item = (*item).next;
    }
    if vt as usize == 0 {
        fail(b"cannot tell the type of this vec! (write the type)\0".as_ptr(), (*n).line);
    }
    add_imm(0, 29, (*out).off);
    LAST_TMP = out;
    vt
}

unsafe fn zeroed_local(t: *mut Type) -> *mut Local {
    let l = alloc_local(b"\0".as_ptr(), t);
    mov_imm(0, 0);
    let mut at: i64 = 0;
    while at < (*t).size {
        store_ty(TY_U64, 0, 29, (*l).off + at);
        at += 8;
    }
    l
}
