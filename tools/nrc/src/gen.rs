// gen.rs - AST to arm64 machine code in one pass (types are computed while generating).
// Stack machine: every expression leaves its value in x0 (aggregates: their address). Locals live at x29 + offset.

static mut DATA: *mut u8 = 0 as *mut u8;
static mut DATA_LEN: i64 = 0;
static mut BSS_LEN: i64 = 0;

struct Fixup {
    at: i64,
    off: i64,
    bss: i32,
    next: *mut Fixup,
}
static mut FIXUPS: *mut Fixup = 0 as *mut Fixup;

static mut LOCALS: *mut Local = 0 as *mut Local;
static mut NLOCALS: i64 = 0;
static mut FRAME_OFF: i64 = 0;
static mut FRAME_MAX: i64 = 0;
static mut RET_PATCHES: *mut Patch = 0 as *mut Patch;
static mut CUR_FN: *mut Sym = 0 as *mut Sym;
static mut LOOP_BRK: [*mut Patch; 32] = [0 as *mut Patch; 32];
static mut LOOP_BASE: [i64; 32] = [0; 32]; // the locals there were when the loop began
static mut LOOP_TMPS: [i64; 32] = [0; 32]; // and the borrowed temporaries
static mut BORROW_LET: *mut Node = 0 as *mut Node; // `let x = &make();`: it would have to outlive the statement
static mut LOOP_CONT: [*mut Patch; 32] = [0 as *mut Patch; 32];
static mut NLOOP: i64 = 0;
static mut EXPECT: *mut Type = 0 as *mut Type; // the declared type of the value being generated (array literals take their element type from it)
static mut LAST_TMP: *mut Local = 0 as *mut Local; // the temporary an aggregate literal was built in

unsafe fn add_patch(list: *mut Patch, at: i64) -> *mut Patch {
    let p = zalloc(core::mem::size_of::<Patch>()) as *mut Patch;
    (*p).at = at;
    (*p).next = list;
    p
}
unsafe fn patch_all(list: *mut Patch, target: i64) {
    let mut p = list;
    while p as usize != 0 {
        patch_br((*p).at, target);
        p = (*p).next;
    }
}

// ---- data section ----
unsafe fn data_alloc(n: i64, align: i64) -> i64 {
    let off = (DATA_LEN + align - 1) / align * align;
    if off + n > 4 * 1024 * 1024 {
        fail(b"data section too large\0".as_ptr(), 0);
    }
    DATA_LEN = off + n;
    off
}

// address of data (init data offset, or bss offset) into x0
unsafe fn data_addr(off: i64, bss: i32) {
    let f = zalloc(core::mem::size_of::<Fixup>()) as *mut Fixup;
    (*f).at = CODE_LEN;
    (*f).off = off;
    (*f).bss = bss;
    (*f).next = FIXUPS;
    FIXUPS = f;
    e(0x90000000); // adrp x0
    e(0x91000000); // add x0, x0, #lo
}

// ---- locals ----
unsafe fn alloc_local(name: *const u8, t: *mut Type) -> *mut Local {
    if NLOCALS >= 4096 {
        fail(b"too many locals\0".as_ptr(), 0);
    }
    let a = (*t).align;
    let mut al = a;
    if al < 8 {
        al = 8;
    }
    FRAME_OFF = (FRAME_OFF + al - 1) / al * al;
    // stay clear of the temporaries that are still alive
    let mut i: i64 = 0;
    while i < NTMPS {
        let tmp = TMPS.add(i as usize);
        let end = (*tmp).flag + 8;
        if FRAME_OFF < end && FRAME_OFF + (*t).size > (*tmp).off {
            FRAME_OFF = (end + al - 1) / al * al;
        }
        i += 1;
    }
    let l = LOCALS.add(NLOCALS as usize);
    NLOCALS += 1;
    (*l).name = name as *mut u8;
    (*l).ty = t;
    (*l).off = FRAME_OFF;
    (*l).frozen = 0;
    (*l).unset = 0;
    (*l).flag = -1;
    (*l).closure = 0 as *mut Node;
    FRAME_OFF += (*t).size;
    if FRAME_OFF > FRAME_MAX {
        FRAME_MAX = FRAME_OFF;
    }
    l
}

unsafe fn find_local(name: *const u8) -> *mut Local {
    let mut i = NLOCALS - 1;
    while i >= 0 {
        let l = LOCALS.add(i as usize);
        if (i < HIDE_FROM || i >= HIDE_TO) && streq((*l).name, name) {
            return l;
        }
        i -= 1;
    }
    0 as *mut Local
}

// copies size bytes from [x0] to [x1]
unsafe fn copy_agg(size: i64) {
    mov_imm(2, size);
    let top = CODE_LEN;
    let done = cbz(2);
    e(0x38401403); // ldrb w3, [x0], #1
    e(0x38001423); // strb w3, [x1], #1
    e(0xD1000442); // sub x2, x2, #1
    br_to(top);
    patch_br(done, CODE_LEN);
}

// ---- expressions ----
unsafe fn arith_type(a: *mut Type, b: *mut Type) -> *mut Type {
    if (*a).kind == K_LIT {
        return b;
    }
    if (*b).kind == K_LIT {
        return a;
    }
    if a == TY_INFER {
        return b;
    }
    if b == TY_INFER {
        return a;
    }
    if (*b).size > (*a).size && (*a).kind == K_INT && (*b).kind == K_INT {
        return b;
    }
    a
}

unsafe fn is_unsigned(t: *mut Type) -> bool {
    (*t).kind == K_PTR || (*t).kind == K_BOOL || ((*t).kind == K_INT && (*t).signed == 0)
}

unsafe fn cond_for(o: i32, uns: bool) -> u32 {
    if o == O_EQ {
        return C_EQ;
    }
    if o == O_NE {
        return C_NE;
    }
    if o == O_LT {
        return if uns { C_LO } else { C_LT };
    }
    if o == O_LE {
        return if uns { C_LS } else { C_LE };
    }
    if o == O_GT {
        return if uns { C_HI } else { C_GT };
    }
    if uns { C_HS } else { C_GE }
}

// ---- type checking ----
unsafe fn type_name(t: *mut Type) -> *const u8 {
    if (*t).name as usize != 0 && ((*t).is_enum != 0 || (*t).kind == K_STRUCT) {
        return (*t).name;
    }
    if (*t).kind == K_LIT {
        return b"an integer\0".as_ptr();
    }
    if (*t).kind == K_BOOL {
        return b"bool\0".as_ptr();
    }
    if (*t).kind == K_PTR {
        return b"a pointer\0".as_ptr();
    }
    if (*t).kind == K_INT {
        let s = (*t).signed != 0;
        if (*t).size == 1 {
            return if s { b"i8\0".as_ptr() } else { b"u8\0".as_ptr() };
        }
        if (*t).size == 2 {
            return if s { b"i16\0".as_ptr() } else { b"u16\0".as_ptr() };
        }
        if (*t).size == 4 {
            return if s { b"i32\0".as_ptr() } else { b"u32\0".as_ptr() };
        }
        return if s { b"i64\0".as_ptr() } else { b"u64\0".as_ptr() };
    }
    if (*t).kind == K_ARRAY {
        return b"an array\0".as_ptr();
    }
    b"another type\0".as_ptr()
}

// May a value of type `got` be used where `want` is expected? `()` also stands for `!` here, so it passes; pointers are
// not told apart (references and raw pointers are one type), and neither are arrays, slices and tuples.
unsafe fn compatible(want: *mut Type, got: *mut Type) -> bool {
    if want == got || (*want).kind == K_VOID || (*got).kind == K_VOID {
        return true;
    }
    // &String is a &str and &Vec<T> a &[T]: the address is the same
    if is_slice(want) && (*got).is_ref != 0 {
        let v = (*got).elem;
        if (*want).is_str != 0 && is_string(v) || (*want).is_str == 0 && is_vec(v) && compatible((*want).elem, (*(*v).targs).ty) {
            return true;
        }
    }
    if (*want).is_str != (*got).is_str {
        return false;
    }
    if (*want).is_enum == 1 || (*got).is_enum == 1 {
        return (*want).is_enum == (*got).is_enum && streq((*want).name, (*got).name);
    }
    if (want == TY_INFER && (*got).kind == K_INT) || (got == TY_INFER && (*want).kind == K_INT) {
        return true;
    }
    if (*got).kind == K_LIT {
        return (*want).kind == K_INT || (*want).kind == K_LIT;
    }
    if (*want).kind == K_LIT {
        return (*got).kind == K_INT;
    }
    if (*want).kind != (*got).kind {
        return false;
    }
    if (*want).kind == K_INT {
        return (*want).size == (*got).size && (*want).signed == (*got).signed;
    }
    if (*want).kind == K_STRUCT && (*want).name as usize != 0 && (*got).name as usize != 0 {
        return streq((*want).name, (*got).name);
    }
    true
}

unsafe fn check_type(want: *mut Type, got: *mut Type, line: i32) {
    if compatible(want, got) {
        return;
    }
    let m = str_cat(str_cat(b"mismatched types: expected \0".as_ptr(), type_name(want)), b", found \0".as_ptr());
    fail(str_cat(m, type_name(got)), line);
}

// an integer literal must fit the type it is used as (the parser has already folded a leading minus into it)
unsafe fn check_lit(want: *mut Type, n: *mut Node) {
    if (*n).kind != N_INT || (*want).kind != K_INT || (*want).size >= 8 {
        return;
    }
    let bits = (*want).size * 8;
    let v = (*n).val;
    let mut min: i64 = 0;
    let mut max: i64 = (1i64 << bits) - 1;
    if (*want).signed != 0 {
        max = (1i64 << (bits - 1)) - 1;
        min = -max - 1;
    }
    if v < min || v > max {
        fail2(b"literal out of range for\0".as_ptr(), type_name(want), (*n).line);
    }
}

// The type of a place that is stored directly in a local variable (null when it is reached through a pointer or a slice);
// PLACE_ROOT is that variable. Assigning to such a place changes the variable, so it needs `mut`.
static mut PLACE_ROOT: *mut Local = 0 as *mut Local;

unsafe fn place_type(n: *mut Node) -> *mut Type {
    if (*n).kind == N_ID {
        PLACE_ROOT = find_local((*n).name);
        if PLACE_ROOT as usize == 0 {
            return 0 as *mut Type;
        }
        return (*PLACE_ROOT).ty;
    }
    if (*n).kind == N_FIELD {
        let t = place_type((*n).a);
        if t as usize == 0 || (*t).kind != K_STRUCT {
            return 0 as *mut Type;
        }
        let f = find_field(t, (*n).name);
        if f as usize == 0 {
            return 0 as *mut Type;
        }
        return (*f).ty;
    }
    if (*n).kind == N_INDEX {
        let t = place_type((*n).a);
        if t as usize == 0 || (*t).kind != K_ARRAY {
            return 0 as *mut Type;
        }
        return (*t).elem;
    }
    0 as *mut Type
}

unsafe fn check_mutable(n: *mut Node) {
    if place_type(n) as usize == 0 {
        return;
    }
    if (*PLACE_ROOT).frozen != 0 && (*PLACE_ROOT).unset == 0 {
        fail2(b"cannot assign twice to an immutable variable (add `mut`)\0".as_ptr(), (*PLACE_ROOT).name, (*n).line);
    }
}

// which variables still have no value: saved and merged around branches
unsafe fn flow_save() -> *mut u8 {
    let p = zalloc(NLOCALS as usize + 1);
    let mut i: i64 = 0;
    while i < NLOCALS {
        *p.add(i as usize) = (*LOCALS.add(i as usize)).unset as u8;
        i += 1;
    }
    p
}
unsafe fn flow_restore(p: *mut u8, n: i64) {
    let mut i: i64 = 0;
    while i < n {
        (*LOCALS.add(i as usize)).unset = *p.add(i as usize) as i32;
        i += 1;
    }
}
// add the current state of a branch that continues to `into`
unsafe fn flow_merge(into: *mut u8, n: i64) {
    let mut i: i64 = 0;
    while i < n {
        if (*LOCALS.add(i as usize)).unset != 0 {
            *into.add(i as usize) = 1;
        }
        i += 1;
    }
}

// does control never get past this expression?
unsafe fn diverges(n: *mut Node) -> bool {
    if n as usize == 0 {
        return false;
    }
    let k = (*n).kind;
    if k == N_RETURN || k == N_BREAK || k == N_CONT || k == N_FORMAT && (*n).op == F_PANIC {
        return true;
    }
    if k == N_EXPR {
        return diverges((*n).a);
    }
    if k == N_IF {
        return diverges((*n).b) && diverges((*n).c);
    }
    if k == N_BLOCK {
        let mut s = (*n).a;
        while s as usize != 0 {
            if (*s).kind == N_EXPR && diverges((*s).a) {
                return true;
            }
            s = (*s).next;
        }
    }
    false
}

// ---- exhaustive match: do the patterns (a table with one column per value still to look at) cover every value? ----
struct Row {
    cells: *mut *mut Node, // null: matches anything
    next: *mut Row,
}

unsafe fn pat_any(p: *mut Node) -> bool {
    p as usize == 0 || (*p).op == P_WILD || ((*p).op == P_NAME && pat_variant(p) as usize == 0 && pat_const(p) as usize == 0)
}

// a new row in front of `list`: `k` fresh columns followed by the old row's columns after the first
unsafe fn row_expand(list: *mut Row, old: *mut Row, k: i64, ncols: i64) -> *mut Row {
    let r = zalloc(core::mem::size_of::<Row>()) as *mut Row;
    (*r).cells = zalloc(8 * (k + ncols) as usize) as *mut *mut Node;
    let mut i: i64 = 1;
    while i < ncols {
        *(*r).cells.add((k + i - 1) as usize) = *(*old).cells.add(i as usize);
        i += 1;
    }
    (*r).next = list;
    r
}

unsafe fn covers_value(rows: *mut Row, types: *mut *mut Type, ncols: i64, v: i64) -> bool {
    let mut out = 0 as *mut Row;
    let mut r = rows;
    while r as usize != 0 {
        let p = *(*r).cells;
        let mut hit = pat_any(p);
        if !hit {
            if (*p).op == P_VAL {
                hit = (*p).val == v;
            } else if (*p).op == P_RANGE {
                hit = (*p).val <= v && v <= (*p).val2;
            } else {
                let c = pat_const(p);
                hit = c as usize != 0 && (*c).val == v;
            }
        }
        if hit {
            out = row_expand(out, r, 0, ncols);
        }
        r = (*r).next;
    }
    covers(out, types.add(1), ncols - 1)
}

unsafe fn covers_variant(rows: *mut Row, types: *mut *mut Type, ncols: i64, v: *mut Sym) -> bool {
    let k = (*v).nfields;
    let nt = zalloc(8 * (k + ncols) as usize) as *mut *mut Type;
    let mut f = (*v).fields;
    let mut i: i64 = 0;
    while f as usize != 0 {
        *nt.add(i as usize) = (*f).ty;
        f = (*f).next;
        i += 1;
    }
    let mut j: i64 = 1;
    while j < ncols {
        *nt.add((k + j - 1) as usize) = *types.add(j as usize);
        j += 1;
    }
    let mut out = 0 as *mut Row;
    let mut r = rows;
    while r as usize != 0 {
        let p = *(*r).cells;
        if pat_any(p) {
            out = row_expand(out, r, k, ncols);
        } else if pat_variant(p) == v {
            out = row_expand(out, r, k, ncols);
            let mut sp = (*p).a;
            let mut idx: i64 = 0;
            while sp as usize != 0 {
                // the column of the field this sub-pattern is for
                let want = pat_field(v, sp, idx);
                let mut at: i64 = 0;
                let mut g = (*v).fields;
                while g != want {
                    g = (*g).next;
                    at += 1;
                }
                *(*out).cells.add(at as usize) = sp;
                sp = (*sp).next;
                idx += 1;
            }
        }
        r = (*r).next;
    }
    covers(out, nt, k + ncols - 1)
}

unsafe fn covers(rows: *mut Row, types: *mut *mut Type, ncols: i64) -> bool {
    if rows as usize == 0 {
        return false;
    }
    if ncols == 0 {
        return true;
    }
    // the rows that accept anything here may already be enough
    let mut rest = 0 as *mut Row;
    let mut r = rows;
    while r as usize != 0 {
        if pat_any(*(*r).cells) {
            rest = row_expand(rest, r, 0, ncols);
        }
        r = (*r).next;
    }
    if covers(rest, types.add(1), ncols - 1) {
        return true;
    }
    let t = *types;
    if (*t).is_enum == 2 || (*t).is_enum == 1 {
        let mut i: usize = 0;
        while i < SYM_BUCKETS {
            let mut s = *SYMTAB.add(i);
            while s as usize != 0 {
                if (*s).ty == t && (*t).is_enum == 2 && (*s).kind == G_VARIANT && !covers_variant(rows, types, ncols, s) {
                    return false;
                }
                if (*s).ty == t && (*t).is_enum == 1 && (*s).kind == G_CONST && !covers_value(rows, types, ncols, (*s).val) {
                    return false;
                }
                s = (*s).next;
            }
            i += 1;
        }
        return true;
    }
    if (*t).kind == K_BOOL {
        return covers_value(rows, types, ncols, 0) && covers_value(rows, types, ncols, 1);
    }
    if (*t).kind == K_INT && (*t).size == 1 {
        let low: i64 = if (*t).signed != 0 { -128 } else { 0 };
        for v in 0..256 {
            if !covers_value(rows, types, ncols, low + v) {
                return false;
            }
        }
        return true;
    }
    false
}

unsafe fn check_exhaustive(n: *mut Node, t: *mut Type) {
    let mut rows = 0 as *mut Row;
    let mut arm = (*n).b;
    while arm as usize != 0 {
        if (*arm).c as usize == 0 {
            // an arm with a guard may turn any value away
            let mut p = (*arm).a;
            while p as usize != 0 {
                let r = zalloc(core::mem::size_of::<Row>()) as *mut Row;
                (*r).cells = zalloc(8) as *mut *mut Node;
                *(*r).cells = p;
                (*r).next = rows;
                rows = r;
                p = (*p).next;
            }
        }
        arm = (*arm).next;
    }
    let types = zalloc(8) as *mut *mut Type;
    *types = t;
    if !covers(rows, types, 1) {
        fail(b"match does not cover every value (add the missing arms or `_`)\0".as_ptr(), (*n).line);
    }
}

unsafe fn gen_cond(n: *mut Node) {
    let t = gen_expr(n);
    check_type(TY_BOOL, t, (*n).line);
}

unsafe fn gen_bin_op(o: i32, ta: *mut Type, tb: *mut Type, line: i32) -> *mut Type {
    // both sides of an operator have one type (a shift takes any integer as its count)
    if o != O_SHL && o != O_SHR {
        if (*ta).kind == K_LIT {
            check_type(tb, ta, line);
        } else {
            check_type(ta, tb, line);
        }
    }
    // operands: x0 = a, x1 = b; result in x0
    if o >= O_EQ && o <= O_GE {
        let uns = (is_unsigned(ta) && (*tb).kind != K_LIT) || (is_unsigned(tb) && (*ta).kind != K_LIT) || (is_unsigned(ta) && is_unsigned(tb));
        cmp_reg(0, 1);
        cset(0, cond_for(o, uns));
        return TY_BOOL;
    }
    if o == O_SHL || o == O_SHR {
        let t = if (*ta).kind == K_LIT { TY_I64 } else { ta };
        if o == O_SHL {
            alu(A_LSL, 0, 0, 1);
        } else if is_unsigned(t) {
            alu(A_LSR, 0, 0, 1);
        } else {
            alu(A_ASR, 0, 0, 1);
        }
        extend(t);
        return ta;
    }
    let mut t = arith_type(ta, tb);
    let untyped = (*t).kind == K_LIT;
    if (*t).kind == K_LIT {
        t = TY_I64;
    }
    if o == O_ADD {
        alu(A_ADD, 0, 0, 1);
    } else if o == O_SUB {
        alu(A_SUB, 0, 0, 1);
    } else if o == O_MUL {
        alu(A_MUL, 0, 0, 1);
    } else if o == O_DIV {
        alu(if is_unsigned(t) { A_UDIV } else { A_SDIV }, 0, 0, 1);
    } else if o == O_REM {
        alu(if is_unsigned(t) { A_UDIV } else { A_SDIV }, 2, 0, 1);
        e(0x9B008000 | (1 << 16) | (0 << 10) | (2 << 5)); // msub x0, x2, x1, x0 : x0 = x0 - x2*x1
    } else if o == O_AND {
        alu(A_AND, 0, 0, 1);
    } else if o == O_OR {
        alu(A_ORR, 0, 0, 1);
    } else if o == O_XOR {
        alu(A_EOR, 0, 0, 1);
    } else {
        fail(b"bad operator\0".as_ptr(), 0);
    }
    extend(t);
    if untyped {
        return TY_LIT; // 2 * 8 takes its type from where it is used
    }
    t
}

unsafe fn need_scalar(t: *mut Type, line: i32) {
    if is_aggr(t) {
        fail(b"struct and array values cannot be used here\0".as_ptr(), line);
    }
}

static mut ASSIGN_TARGET: *mut Node = 0 as *mut Node;

unsafe fn check_set(l: *mut Local, n: *mut Node) {
    if (*l).unset != 0 {
        fail2(b"used before it is given a value:\0".as_ptr(), (*n).name, (*n).line);
    }
}

unsafe fn gen_expr(n: *mut Node) -> *mut Type {
    let mv = MOVING;
    MOVING = false;
    let k = (*n).kind;
    if k == N_BLOCK || k == N_IF || k == N_MATCH || k == N_EXPR {
        MOVING = mv;
        return gen_value(n);
    }
    let t = gen_value(n);
    take(n, t, mv);
    t
}

unsafe fn gen_value(n: *mut Node) -> *mut Type {
    let k = (*n).kind;
    let ex = EXPECT;
    EXPECT = 0 as *mut Type;
    if k == N_REPEAT {
        return gen_repeat(n, ex);
    }
    if k == N_ALIT {
        return gen_alit(n, ex);
    }
    if k == N_TUPLE {
        return gen_tuple(n, ex);
    }
    if ex as usize != 0 && is_slice(ex) {
        // coercions to a slice: &array, &mut array, b"bytes"
        if k == N_STR && (*n).op == 0 {
            return gen_str_slice(n, ex);
        }
        if k == N_UN && (*n).op == O_ADDR && !((*(*n).a).kind == N_INDEX && (*(*(*n).a).b).kind == N_RANGE) {
            return gen_slice_coerce(n, ex);
        }
    }
    if k == N_ID && ex as usize != 0 && is_slice(ex) {
        // a variable that refers to an array is made into the slice that is expected
        let t = gen_expr(n);
        if (*t).kind != K_PTR || (*(*t).elem).kind != K_ARRAY {
            return t;
        }
        let tmp = alloc_local(b"\0".as_ptr(), ex);
        store_ty(TY_U64, 0, 29, (*tmp).off);
        mov_imm(0, (*(*t).elem).len);
        store_ty(TY_U64, 0, 29, (*tmp).off + 8);
        add_imm(0, 29, (*tmp).off);
        LAST_TMP = tmp;
        return ex;
    }
    if k == N_INT {
        mov_imm(0, (*n).val);
        if (*n).ty as usize != 0 {
            check_lit((*n).ty, n);
            return (*n).ty;
        }
        return TY_LIT;
    }
    if k == N_UNIT {
        return TY_VOID;
    }
    if k == N_STR && (*n).op != 0 {
        return gen_str_slice(n, TY_STR);
    }
    if k == N_STR {
        let off = data_alloc((*n).val + 1, 1);
        memcpy(DATA.add(off as usize), (*n).name, (*n).val as usize);
        data_addr(off, 0);
        return TY_BYTEP;
    }
    if k == N_ID {
        let l = find_local((*n).name);
        if l as usize != 0 {
            check_set(l, n);
            if is_aggr((*l).ty) {
                add_imm(0, 29, (*l).off);
            } else {
                load_ty((*l).ty, 0, 29, (*l).off);
            }
            return (*l).ty;
        }
        let s = sym_find(global_name(n));
        if s as usize != 0 && (*s).kind == G_STRCONST {
            return gen_str_slice((*s).init, TY_STR);
        }
        if s as usize != 0 && (*s).kind == G_CONST {
            mov_imm(0, (*s).val);
            return (*s).ty;
        }
        if s as usize != 0 && (*s).kind == G_VARIANT {
            let tmp = variant_begin(s);
            return variant_end(tmp, s);
        }
        let vg = variant_template(global_name(n));
        if vg as usize != 0 {
            if ex as usize == 0 || (*ex).tmpl != vg {
                fail2(b"cannot tell which type is meant (write the type) for\0".as_ptr(), (*n).name, (*n).line);
            }
            let v = variant_of(ex, global_name(n));
            let tmp = variant_begin(v);
            return variant_end(tmp, v);
        }
        if s as usize != 0 && (*s).kind == G_STATIC {
            let t = gen_addr(n);
            if !is_aggr(t) {
                load_ty(t, 0, 0, 0);
            }
            return t;
        }
        fail2(b"unknown name\0".as_ptr(), (*n).name, (*n).line);
    }
    if k == N_FIELD || k == N_INDEX {
        let t = gen_addr(n);
        if !is_aggr(t) {
            load_ty(t, 0, 0, 0);
        }
        return t;
    }
    if k == N_UN {
        return gen_unary(n);
    }
    if k == N_BIN {
        let cmp = (*n).op == O_EQ || (*n).op == O_NE;
        let mut ta = if cmp { gen_value((*n).a) } else { gen_expr((*n).a) };
        if cmp {
            take((*n).a, ta, (*(*n).a).kind == N_CALL || (*(*n).a).kind == N_MCALL); // a temporary would leak
            if is_string(ta) {
                ta = TY_STR;
            }
        }
        if cmp && is_aggr(ta) {
            return gen_aggr_eq(n, ta);
        }
        if (*ta).is_ref != 0 && (*n).op >= O_EQ && (*n).op <= O_GE {
            return gen_ref_compare(n, ta);
        }
        ta = number_behind(ta);
        need_scalar(ta, (*n).line);
        push0();
        let mut tb = gen_expr((*n).b);
        tb = number_behind(tb);
        need_scalar(tb, (*n).line);
        mov_reg(1, 0);
        pop_to(0);
        if (*n).op != O_SHL && (*n).op != O_SHR {
            check_lit(ta, (*n).b);
            check_lit(tb, (*n).a);
        }
        return gen_bin_op((*n).op, ta, tb, (*n).line);
    }
    if k == N_AND || k == N_OR {
        gen_cond((*n).a);
        let skip = if k == N_AND { cbz(0) } else { cbnz(0) };
        let nl = NLOCALS;
        let before = flow_save();
        gen_cond((*n).b);
        flow_restore(before, nl);
        patch_br(skip, CODE_LEN);
        // normalise to 0/1
        e(0xF100001F); // cmp x0, #0
        cset(0, C_NE);
        return TY_BOOL;
    }
    if k == N_ASSIGN {
        return gen_assign(n);
    }
    if k == N_CAST {
        let t = gen_expr((*n).a);
        need_scalar(t, (*n).line);
        extend((*n).ty);
        return (*n).ty;
    }
    if k == N_SIZEOF {
        mov_imm(0, (*(*n).ty).size);
        return TY_U64;
    }
    if k == N_CALL {
        EXPECT = ex;
        return gen_call(n);
    }
    if k == N_ICALL {
        let ft = gen_expr((*n).a);
        return gen_indirect(ft, (*n).b, (*n).line);
    }
    if k == N_MCALL {
        let src = chain_source((*n).a);
        if src as usize != 0 && is_terminal((*n).name) {
            return gen_chain(n, src, ex);
        }
        if src as usize != 0 && is_adaptor((*n).name) {
            fail(b"an iterator chain has to be consumed where it is written\0".as_ptr(), (*n).line);
        }
        EXPECT = ex;
        return gen_mcall(n);
    }
    if k == N_BLOCK {
        EXPECT = ex;
        return gen_block(n);
    }
    if k == N_IF {
        EXPECT = ex;
        return gen_if(n);
    }
    if k == N_CLOSURE {
        fail(b"a closure can be called, or given to an iterator or Option method: it cannot be passed or stored otherwise\0".as_ptr(), (*n).line);
    }
    if k == N_RANGE {
        fail(b"a range is only a value inside an iterator chain\0".as_ptr(), (*n).line);
    }
    if k == N_TRY {
        if IN_CLOSURE > 0 {
            fail(b"`?` inside a closure is not supported\0".as_ptr(), (*n).line);
        }
        return gen_try(n);
    }
    if k == N_FORMAT {
        return gen_format(n);
    }
    if k == N_VEC {
        return gen_vec(n, ex);
    }
    if k == N_WHILE {
        gen_while(n);
        return TY_VOID;
    }
    if k == N_LOOP {
        gen_loop(n);
        return TY_VOID;
    }
    if k == N_FOR {
        gen_for(n);
        return TY_VOID;
    }
    if k == N_MATCH {
        EXPECT = ex;
        return gen_match(n);
    }
    if k == N_RETURN {
        if IN_CLOSURE > 0 {
            fail(b"`return` inside a closure is not supported\0".as_ptr(), (*n).line);
        }
        if (*n).a as usize != 0 {
            EXPECT = (*CUR_FN).ret;
            let t = gen_move((*n).a);
            check_type((*CUR_FN).ret, t, (*n).line);
            check_lit((*CUR_FN).ret, (*n).a);
            if is_aggr((*CUR_FN).ret) {
                ret_copy((*CUR_FN).ret);
            } else {
                need_scalar(t, (*n).line);
            }
        }
        drop_temps(0);
        drop_scope(0);
        RET_PATCHES = add_patch(RET_PATCHES, br());
        return TY_VOID;
    }
    if k == N_BREAK {
        if NLOOP == 0 {
            fail(b"break outside a loop\0".as_ptr(), (*n).line);
        }
        let i = (NLOOP - 1) as usize;
        drop_temps(LOOP_TMPS[i]);
        drop_scope(LOOP_BASE[i]);
        LOOP_BRK[i] = add_patch(LOOP_BRK[i], br());
        return TY_VOID;
    }
    if k == N_CONT {
        if NLOOP == 0 {
            fail(b"continue outside a loop\0".as_ptr(), (*n).line);
        }
        let i = (NLOOP - 1) as usize;
        drop_temps(LOOP_TMPS[i]);
        drop_scope(LOOP_BASE[i]);
        LOOP_CONT[i] = add_patch(LOOP_CONT[i], br());
        return TY_VOID;
    }
    if k == N_SLIT {
        EXPECT = ex;
        return gen_struct_lit(n);
    }
    if k == N_EXPR {
        EXPECT = ex;
        return gen_expr((*n).a);
    }
    fail(b"unsupported expression\0".as_ptr(), (*n).line);
    TY_VOID
}

// zeroes size bytes at x29 + off

// [value; N]: a temporary array filled with the value
unsafe fn gen_repeat(n: *mut Node, ex: *mut Type) -> *mut Type {
    let count = (*n).val;
    if ex as usize != 0 && (*ex).kind == K_ARRAY {
        EXPECT = (*ex).elem;
    }
    let tv = gen_expr((*n).a);
    if needs_drop(tv) {
        fail(b"[value; N] cannot repeat a value that owns something\0".as_ptr(), (*n).line);
    }
    let mut et = tv;
    if ex as usize != 0 && (*ex).kind == K_ARRAY {
        et = (*ex).elem;
    }
    if (*et).kind == K_LIT {
        et = TY_I64;
    }
    let at = array_of(et, count);
    let tmp = alloc_local(b"\0".as_ptr(), at);
    if is_aggr(et) {
        // x0 = the value's address: copy it into every element (x4 = destination, x5 = count, x6 = source)
        mov_reg(6, 0);
        add_imm(4, 29, (*tmp).off);
        mov_imm(5, count);
        let top = CODE_LEN;
        let done = cbz(5);
        mov_reg(0, 6);
        mov_reg(1, 4);
        copy_agg((*et).size);
        add_imm(4, 4, (*et).size);
        add_imm(5, 5, 0 - 1);
        br_to(top);
        patch_br(done, CODE_LEN);
    } else {
        add_imm(1, 29, (*tmp).off);
        mov_imm(2, count);
        let top = CODE_LEN;
        let done = cbz(2);
        let sz = log2_size((*et).size);
        e(0x38000400 | (sz << 30) | (((*et).size as u32) << 12) | (1 << 5)); // str x0, [x1], #size
        e(0xD1000442); // sub x2, x2, #1
        br_to(top);
        patch_br(done, CODE_LEN);
    }
    add_imm(0, 29, (*tmp).off);
    LAST_TMP = tmp;
    at
}

// [a, b, c]
unsafe fn gen_alit(n: *mut Node, ex: *mut Type) -> *mut Type {
    let count = (*n).val;
    let mut et = 0 as *mut Type;
    if ex as usize != 0 && (*ex).kind == K_ARRAY {
        et = (*ex).elem;
    }
    // element type: declared, or that of the first element (an untyped integer is i64)
    let mut p = (*n).a;
    let mut tmp = 0 as *mut Local;
    let mut at = 0 as *mut Type;
    let mut i: i64 = 0;
    while i == 0 || p as usize != 0 {
        let mut t = TY_VOID;
        if p as usize != 0 {
            EXPECT = et;
            t = gen_move(p);
        }
        if i == 0 {
            if et as usize == 0 {
                et = t;
                if (*et).kind == K_LIT || (*et).kind == K_VOID {
                    et = TY_INFER;
                }
            }
            at = array_of(et, count);
            tmp = alloc_local(b"\0".as_ptr(), at);
        }
        if p as usize == 0 {
            break;
        }
        if is_aggr(et) {
            add_imm(1, 29, (*tmp).off + i * (*et).size);
            copy_agg((*et).size);
        } else {
            need_scalar(t, (*n).line);
            store_ty(et, 0, 29, (*tmp).off + i * (*et).size);
        }
        i += 1;
        p = (*p).next;
    }
    add_imm(0, 29, (*tmp).off);
    LAST_TMP = tmp;
    at
}

// (a, b, c): a temporary struct with fields 0, 1, 2
unsafe fn gen_tuple(n: *mut Node, ex: *mut Type) -> *mut Type {
    let cnt = (*n).val;
    let ts = zalloc(8 * cnt as usize) as *mut *mut Type;
    let mut want = 0 as *mut Field;
    if ex as usize != 0 && is_tuple(ex) {
        want = (*ex).fields;
    }
    let mut p = (*n).a;
    let mut i: i64 = 0;
    while p as usize != 0 {
        if want as usize != 0 {
            EXPECT = (*want).ty;
            want = (*want).next;
        }
        let mut t = gen_move(p);
        if (*t).kind == K_LIT {
            t = TY_INFER;
        }
        *ts.add(i as usize) = t;
        push0();
        i += 1;
        p = (*p).next;
    }
    let mut tt = tuple_type(ts, cnt);
    if ex as usize != 0 && is_tuple(ex) {
        tt = ex; // keeps the declared field types (a literal 5 in (u8, i64) is a byte)
    }
    let tmp = alloc_local(b"\0".as_ptr(), tt);
    let mut k = cnt - 1;
    while k >= 0 {
        let mut f = (*tt).fields;
        let mut j: i64 = 0;
        while j < k {
            f = (*f).next;
            j += 1;
        }
        pop_to(0);
        if is_aggr((*f).ty) {
            add_imm(1, 29, (*tmp).off + (*f).off);
            copy_agg((*(*f).ty).size);
        } else {
            store_ty((*f).ty, 0, 29, (*tmp).off + (*f).off);
        }
        k -= 1;
    }
    add_imm(0, 29, (*tmp).off);
    LAST_TMP = tmp;
    tt
}

// let (a, b) = e;
unsafe fn gen_lett(s: *mut Node) {
    if (*s).ty as usize != 0 {
        EXPECT = (*s).ty;
    }
    let t = gen_expr((*s).c);
    if !is_tuple(t) {
        fail(b"destructuring needs a tuple\0".as_ptr(), (*s).line);
    }
    if needs_drop(t) {
        fail(b"destructuring a tuple that owns something is not supported\0".as_ptr(), (*s).line);
    }
    let src = alloc_local(b"\0".as_ptr(), TY_U64);
    store_ty(TY_U64, 0, 29, (*src).off);
    let mut f = (*t).fields;
    let mut nm = (*s).a;
    while nm as usize != 0 {
        if f as usize == 0 {
            fail(b"more names than tuple fields\0".as_ptr(), (*s).line);
        }
        if !streq((*nm).name, b"_\0".as_ptr()) {
            let l = alloc_local((*nm).name, (*f).ty);
            (*l).frozen = ((*nm).op == 0) as i32;
            ldst(3, 1, 1, 29, (*src).off);
            if is_aggr((*f).ty) {
                add_imm(0, 1, (*f).off);
                add_imm(1, 29, (*l).off);
                copy_agg((*(*f).ty).size);
            } else {
                load_ty((*f).ty, 0, 1, (*f).off);
                store_ty((*f).ty, 0, 29, (*l).off);
            }
        }
        f = (*f).next;
        nm = (*nm).next;
    }
}

// &array / &mut array / &slice where a slice is expected
// Vec and String begin with {pointer, length}: their address is that of a slice or a &str
unsafe fn is_vec(t: *mut Type) -> bool {
    (*t).tmpl as usize != 0 && streq((*(*t).tmpl).name, b"Vec\0".as_ptr())
}
unsafe fn is_string(t: *mut Type) -> bool {
    (*t).kind == K_STRUCT && (*t).name as usize != 0 && streq((*t).name, b"String\0".as_ptr())
}
unsafe fn view(t: *mut Type) -> *mut Type {
    if is_vec(t) {
        return slice_of((*(*t).targs).ty);
    }
    if is_string(t) {
        return TY_STR;
    }
    t
}

unsafe fn gen_slice_coerce(n: *mut Node, ex: *mut Type) -> *mut Type {
    let a = (*n).a;
    if (*a).kind == N_ALIT || (*a).kind == N_REPEAT {
        // &[1, 2] where a &[u8] is wanted: the elements are of the slice's type
        EXPECT = array_of((*ex).elem, (*a).val);
    }
    let mut t = gen_addr((*n).a);
    if (*t).is_ref != 0 && (is_vec((*t).elem) || is_string((*t).elem)) {
        ldst(3, 1, 0, 0, 0); // &r where r is a reference
        t = (*t).elem;
    }
    t = view(t);
    if is_slice(t) {
        return t;
    }
    if (*t).kind != K_ARRAY {
        fail(b"cannot make a slice from this\0".as_ptr(), (*n).line);
    }
    let tmp = alloc_local(b"\0".as_ptr(), ex);
    store_ty(TY_U64, 0, 29, (*tmp).off);
    mov_imm(0, (*t).len);
    store_ty(TY_U64, 0, 29, (*tmp).off + 8);
    add_imm(0, 29, (*tmp).off);
    LAST_TMP = tmp;
    ex
}

unsafe fn gen_str_slice(n: *mut Node, ex: *mut Type) -> *mut Type {
    let off = data_alloc((*n).val + 1, 1);
    memcpy(DATA.add(off as usize), (*n).name, (*n).val as usize);
    data_addr(off, 0);
    let tmp = alloc_local(b"\0".as_ptr(), ex);
    store_ty(TY_U64, 0, 29, (*tmp).off);
    mov_imm(0, (*n).val);
    store_ty(TY_U64, 0, 29, (*tmp).off + 8);
    add_imm(0, 29, (*tmp).off);
    LAST_TMP = tmp;
    ex
}

// &a[lo..hi] on an array, a slice or a pointer: a new slice {a + lo, hi - lo}
unsafe fn gen_slice_range(ix: *mut Node) -> *mut Type {
    let r = (*ix).b;
    let mut tb = gen_value((*ix).a);
    if (*tb).is_ref != 0 && (is_vec((*tb).elem) || is_string((*tb).elem) || is_slice((*tb).elem)) {
        tb = (*tb).elem;
    }
    tb = view(tb);
    let et = (*tb).elem;
    let mut have_len = true;
    if is_slice(tb) {
        // x0 = address of the fat pointer
    } else if (*tb).kind != K_ARRAY && (*tb).kind != K_PTR {
        fail(b"cannot slice this\0".as_ptr(), (*ix).line);
    }
    let st = if (*tb).is_str != 0 { TY_STR } else { slice_of(et) };
    let tmp = alloc_local(b"\0".as_ptr(), st);
    if is_slice(tb) {
        ldst(3, 1, 1, 0, 0);
        store_ty(TY_U64, 1, 29, (*tmp).off);
        ldst(3, 1, 1, 0, 8);
        store_ty(TY_U64, 1, 29, (*tmp).off + 8);
    } else if (*tb).kind == K_ARRAY {
        store_ty(TY_U64, 0, 29, (*tmp).off);
        mov_imm(0, (*tb).len);
        store_ty(TY_U64, 0, 29, (*tmp).off + 8);
    } else {
        store_ty(TY_U64, 0, 29, (*tmp).off);
        have_len = false;
        if (*r).b as usize == 0 {
            fail(b"slicing a raw pointer needs an end: &p[a..b]\0".as_ptr(), (*ix).line);
        }
    }
    let lo = alloc_local(b"\0".as_ptr(), TY_U64);
    if (*r).a as usize != 0 {
        gen_expr((*r).a);
    } else {
        mov_imm(0, 0);
    }
    store_ty(TY_U64, 0, 29, (*lo).off);
    if (*r).b as usize != 0 {
        gen_expr((*r).b);
        if (*r).val == 1 {
            add_imm(0, 0, 1);
        }
    } else {
        load_ty(TY_U64, 0, 29, (*tmp).off + 8);
    }
    load_ty(TY_U64, 1, 29, (*lo).off);
    alu(A_SUB, 0, 0, 1);
    store_ty(TY_U64, 0, 29, (*tmp).off + 8);
    load_ty(TY_U64, 0, 29, (*tmp).off);
    mov_imm(2, (*et).size);
    alu(A_MUL, 1, 1, 2);
    alu(A_ADD, 0, 0, 1);
    store_ty(TY_U64, 0, 29, (*tmp).off);
    add_imm(0, 29, (*tmp).off);
    LAST_TMP = tmp;
    st
}

// s.trim() and friends; x0 = the address of the &str, and of the result
unsafe fn gen_trim(front: bool, back: bool, line: i32) -> *mut Type {
    let s = alloc_local(b"\0".as_ptr(), TY_STR);
    add_imm(1, 29, (*s).off);
    copy_agg(16);
    if back {
        add_imm(0, 29, (*s).off);
        call_runtime(b"rt_trim_to\0".as_ptr(), line);
        store_ty(TY_U64, 0, 29, (*s).off + 8);
    }
    if front {
        add_imm(0, 29, (*s).off);
        call_runtime(b"rt_trim_from\0".as_ptr(), line);
        load_ty(TY_U64, 1, 29, (*s).off);
        alu(A_ADD, 1, 1, 0);
        store_ty(TY_U64, 1, 29, (*s).off);
        load_ty(TY_U64, 1, 29, (*s).off + 8);
        alu(A_SUB, 1, 1, 0);
        store_ty(TY_U64, 1, 29, (*s).off + 8);
    }
    add_imm(0, 29, (*s).off);
    LAST_TMP = s;
    TY_STR
}

// first() and last() of the slice whose address is in x0: Option<&T>
unsafe fn gen_end_element(t: *mut Type, last: bool, line: i32) -> *mut Type {
    let s = alloc_local(b"\0".as_ptr(), t);
    add_imm(1, 29, (*s).off);
    copy_agg(16);
    let rt = ref_to((*t).elem);
    let at = alloc_local(b"\0".as_ptr(), rt);
    let o = alloc_local(b"\0".as_ptr(), option_of(rt, line));
    set_option(o, 0 as *mut Local);
    load_ty(TY_U64, 0, 29, (*s).off + 8);
    let empty = cbz(0);
    if last {
        mov_imm(1, 1);
        alu(A_SUB, 0, 0, 1);
        mov_imm(1, (*(*t).elem).size);
        alu(A_MUL, 0, 0, 1);
        load_ty(TY_U64, 1, 29, (*s).off);
        alu(A_ADD, 0, 1, 0);
    } else {
        load_ty(TY_U64, 0, 29, (*s).off);
    }
    store_ty(TY_U64, 0, 29, (*at).off);
    set_option(o, at);
    patch_br(empty, CODE_LEN);
    add_imm(0, 29, (*o).off);
    LAST_TMP = o;
    (*o).ty
}

// v.get(i) of the slice whose address is in x0: Option<&T>
unsafe fn gen_get(n: *mut Node, t: *mut Type) -> *mut Type {
    let line = (*n).line;
    let s = alloc_local(b"\0".as_ptr(), t);
    add_imm(1, 29, (*s).off);
    copy_agg(16);
    if (*(*n).b).kind == N_RANGE {
        fail(b"get() of a range is not supported\0".as_ptr(), line);
    }
    let rt = ref_to((*t).elem);
    let at = alloc_local(b"\0".as_ptr(), rt);
    let o = alloc_local(b"\0".as_ptr(), option_of(rt, line));
    let index = alloc_local(b"\0".as_ptr(), TY_U64);
    let ti = gen_expr((*n).b);
    need_scalar(ti, line);
    store_ty(TY_U64, 0, 29, (*index).off);
    set_option(o, 0 as *mut Local);
    load_ty(TY_U64, 0, 29, (*index).off);
    load_ty(TY_U64, 1, 29, (*s).off + 8);
    cmp_reg(0, 1);
    let outside = bcond(C_HS);
    mov_imm(1, (*(*t).elem).size);
    alu(A_MUL, 0, 0, 1);
    load_ty(TY_U64, 1, 29, (*s).off);
    alu(A_ADD, 0, 1, 0);
    store_ty(TY_U64, 0, 29, (*at).off);
    set_option(o, at);
    patch_br(outside, CODE_LEN);
    add_imm(0, 29, (*o).off);
    LAST_TMP = o;
    (*o).ty
}

unsafe fn gen_unary(n: *mut Node) -> *mut Type {
    let o = (*n).op;
    if o == O_ADDR {
        if (*(*n).a).kind == N_INDEX && (*(*(*n).a).b).kind == N_RANGE {
            return gen_slice_range((*n).a);
        }
        if (*(*n).a).kind == N_INT {
            // &5: a temporary to refer to
            let mut it = gen_expr((*n).a);
            if (*it).kind == K_LIT {
                it = TY_INFER;
            }
            let tmp = alloc_local(b"\0".as_ptr(), it);
            store_ty(it, 0, 29, (*tmp).off);
            add_imm(0, 29, (*tmp).off);
            return ref_to(it);
        }
        let t = gen_addr((*n).a);
        return ref_to(t);
    }
    if o == O_DEREF {
        let t = gen_addr(n);
        if !is_aggr(t) {
            load_ty(t, 0, 0, 0);
        }
        return t;
    }
    let t = gen_expr((*n).a);
    need_scalar(t, (*n).line);
    let mut r = t;
    if (*r).kind == K_LIT {
        r = TY_I64;
    }
    if o == O_NEG {
        neg(0, 0);
        extend(r);
        if (*t).kind == K_LIT {
            return t;
        }
        return r;
    }
    // logical or bitwise not
    if (*t).kind == K_BOOL {
        mov_imm(1, 1);
        alu(A_EOR, 0, 0, 1);
        return t;
    }
    mvn(0, 0);
    extend(r);
    if (*t).kind == K_LIT {
        return t;
    }
    r
}

// address of an lvalue into x0; returns the type of the object
unsafe fn gen_addr(n: *mut Node) -> *mut Type {
    let k = (*n).kind;
    if k == N_ID {
        let l = find_local((*n).name);
        if l as usize != 0 {
            if n != ASSIGN_TARGET {
                check_set(l, n);
            }
            add_imm(0, 29, (*l).off);
            return (*l).ty;
        }
        let s = sym_find(global_name(n));
        if s as usize != 0 && (*s).kind == G_STATIC {
            data_addr((*s).val & 0xffffffffff, ((*s).val >> 40) as i32);
            return (*s).ty;
        }
        fail2(b"not an lvalue\0".as_ptr(), (*n).name, (*n).line);
    }
    if k == N_UN && (*n).op == O_DEREF {
        let t = gen_expr((*n).a);
        if (*t).kind != K_PTR {
            fail(b"dereference of a non-pointer\0".as_ptr(), (*n).line);
        }
        if (*(*t).elem).kind == K_VOID {
            fail(b"dereference of a void pointer\0".as_ptr(), (*n).line);
        }
        return (*t).elem;
    }
    if k == N_FIELD {
        let mut t = gen_expr((*n).a);
        t = outer_refs(t);
        if (*t).kind == K_PTR {
            t = (*t).elem;
        }
        if (*t).kind != K_STRUCT {
            fail(b"field access on a non-struct\0".as_ptr(), (*n).line);
        }
        let f = find_field(t, (*n).name);
        if f as usize == 0 {
            fail2(b"no such field\0".as_ptr(), (*n).name, (*n).line);
        }
        if (*f).off != 0 {
            add_imm(0, 0, (*f).off);
        }
        return (*f).ty;
    }
    if k == N_INDEX {
        let mut t = gen_expr((*n).a);
        if (*(*n).b).kind == N_RANGE {
            fail(b"a range index needs & in front: &a[1..3]\0".as_ptr(), (*n).line);
        }
        // r[i] through a reference to a slice or an array indexes what it refers to
        if (*t).kind == K_PTR && (is_slice((*t).elem) || (*(*t).elem).kind == K_ARRAY || (*t).is_ref != 0 && is_vec((*t).elem)) {
            t = (*t).elem;
        }
        t = view(t);
        if (*t).is_str != 0 {
            fail(b"a string cannot be indexed: use as_bytes()\0".as_ptr(), (*n).line);
        }
        if is_slice(t) {
            ldst(3, 1, 0, 0, 0); // the data pointer of the slice
        } else if (*t).kind != K_ARRAY && (*t).kind != K_PTR {
            fail(b"indexing a non-array\0".as_ptr(), (*n).line);
        }
        push0();
        let ti = gen_expr((*n).b);
        need_scalar(ti, (*n).line);
        let es = (*(*t).elem).size;
        if es != 1 {
            mov_imm(1, es);
            alu(A_MUL, 0, 0, 1);
        }
        pop_to(1);
        alu(A_ADD, 0, 1, 0);
        return (*t).elem;
    }
    if (k == N_CALL || k == N_MCALL || k == N_FORMAT || k == N_VEC) && n != BORROW_LET {
        // a call that makes a value which owns something, borrowed where it is made
        let t = gen_value(n);
        if needs_drop(t) {
            keep_temp(t, (*n).line);
            return t;
        }
        if k == N_CALL && is_aggr(t) {
            return t;
        }
        fail(b"not an lvalue\0".as_ptr(), (*n).line);
    }
    if k == N_SLIT || k == N_CALL || k == N_BLOCK || k == N_IF || k == N_ALIT || k == N_REPEAT {
        let t = gen_expr(n);
        if is_aggr(t) {
            return t;
        }
    }
    fail(b"not an lvalue\0".as_ptr(), (*n).line);
    TY_VOID
}

unsafe fn gen_assign(n: *mut Node) -> *mut Type {
    let o = (*n).op;
    let target = (*n).a;
    check_mutable(target);
    if o == 0 && (*target).kind == N_ID {
        ASSIGN_TARGET = target; // a plain `x = ...` is what gives x its value
    }
    let t = gen_addr(target);
    ASSIGN_TARGET = 0 as *mut Node;
    push0();
    if o != 0 {
        // compound: load the current value, apply op with the right side
        load_ty(t, 0, 0, 0);
        push0();
        let tb = gen_expr((*n).b);
        need_scalar(tb, (*n).line);
        mov_reg(1, 0);
        pop_to(0);
        check_lit(t, (*n).b);
        gen_bin_op(o, t, tb, (*n).line);
        pop_to(1);
        store_ty(t, 0, 1, 0);
        return TY_VOID;
    }
    let owned = needs_drop(t);
    EXPECT = t;
    let tb = gen_move((*n).b);
    let mut l = 0 as *mut Local;
    if (*target).kind == N_ID {
        l = find_local((*target).name);
        if l as usize != 0 {
            (*l).unset = 0;
        }
    }
    if owned {
        // the new value aside, drop the old one, then move the new one in
        check_type(t, tb, (*n).line);
        let fresh = alloc_local(b"\0".as_ptr(), t);
        add_imm(1, 29, (*fresh).off);
        copy_agg((*t).size);
        pop_to(0);
        let at = alloc_local(b"\0".as_ptr(), TY_U64);
        store_ty(TY_U64, 0, 29, (*at).off);
        if l as usize != 0 {
            if (*l).flag < 0 {
                fail2(b"cannot assign to a borrowed value\0".as_ptr(), (*l).name, (*n).line);
            }
            load_ty(TY_U8, 9, 29, (*l).flag);
            let empty = cbz(9);
            drop_at(t, (*at).off, 0, (*n).line);
            patch_br(empty, CODE_LEN);
        } else {
            drop_at(t, (*at).off, 0, (*n).line);
        }
        add_imm(0, 29, (*fresh).off);
        ldst(3, 1, 1, 29, (*at).off);
        copy_agg((*t).size);
        if l as usize != 0 {
            set_flag(l, 1);
        }
        return TY_VOID;
    }
    check_lit(t, (*n).b);
    pop_to(1);
    if is_aggr(t) {
        copy_agg((*t).size);
        return TY_VOID;
    }
    need_scalar(tb, (*n).line);
    check_type(t, tb, (*n).line);
    store_ty(t, 0, 1, 0);
    TY_VOID
}

// ---- enums that carry data: { tag: u32, payload at (*ty).len } ----
unsafe fn variant_begin(s: *mut Sym) -> *mut Local {
    let tmp = alloc_local(b"\0".as_ptr(), (*s).ty);
    mov_imm(0, (*s).val);
    store_ty(TY_U32, 0, 29, (*tmp).off);
    tmp
}

// stores the value of expression a into field f of the variant being built
unsafe fn variant_store(tmp: *mut Local, s: *mut Sym, f: *mut Field, a: *mut Node) {
    EXPECT = (*f).ty;
    let t = gen_move(a);
    if (*(*f).ty).kind == K_VOID {
        return; // Ok(())
    }
    let off = (*tmp).off + (*(*s).ty).len + (*f).off;
    if is_aggr((*f).ty) {
        add_imm(1, 29, off);
        copy_agg((*(*f).ty).size);
    } else {
        need_scalar(t, (*a).line);
        check_type((*f).ty, t, (*a).line);
        check_lit((*f).ty, a);
        store_ty((*f).ty, 0, 29, off);
    }
}

unsafe fn variant_end(tmp: *mut Local, s: *mut Sym) -> *mut Type {
    add_imm(0, 29, (*tmp).off);
    LAST_TMP = tmp;
    (*s).ty
}

// every declared field appears among the given ones (a chain of nodes named after fields)
unsafe fn check_all_fields(fields: *mut Field, given: *mut Node, line: i32) {
    let mut f = fields;
    while f as usize != 0 {
        let mut g = given;
        while g as usize != 0 && !streq((*g).name, (*f).name) {
            g = (*g).next;
        }
        if g as usize == 0 {
            fail2(b"missing field\0".as_ptr(), (*f).name, line);
        }
        f = (*f).next;
    }
}

unsafe fn gen_variant_lit(n: *mut Node, s: *mut Sym) -> *mut Type {
    check_all_fields((*s).fields, (*n).a, (*n).line);
    let tmp = variant_begin(s);
    let mut f = (*n).a;
    while f as usize != 0 {
        let mut fd = (*s).fields;
        while fd as usize != 0 && !streq((*fd).name, (*f).name) {
            fd = (*fd).next;
        }
        if fd as usize == 0 {
            fail2(b"no such field in variant\0".as_ptr(), (*f).name, (*f).line);
        }
        variant_store(tmp, s, fd, (*f).a);
        f = (*f).next;
    }
    variant_end(tmp, s)
}

unsafe fn gen_struct_lit(n: *mut Node) -> *mut Type {
    if (*n).name as usize != 0 {
        return gen_variant_lit(n, sym_find((*n).name));
    }
    let mut st = (*n).ty;
    let ex = EXPECT;
    EXPECT = 0 as *mut Type;
    if st as usize == 0 {
        if ex as usize == 0 || (*ex).tmpl != find_template((*n).full) {
            fail2(b"cannot tell which type is meant (write the type) for\0".as_ptr(), (*n).full, (*n).line);
        }
        st = ex;
    }
    check_all_fields((*st).fields, (*n).a, (*n).line);
    let tmp = alloc_local(b"\0".as_ptr(), st);
    let mut f = (*n).a;
    while f as usize != 0 {
        let fd = find_field(st, (*f).name);
        if fd as usize == 0 {
            fail2(b"no such field\0".as_ptr(), (*f).name, (*f).line);
        }
        EXPECT = (*fd).ty;
        let t = gen_move((*f).a);
        if is_aggr((*fd).ty) {
            add_imm(1, 29, (*tmp).off + (*fd).off);
            copy_agg((*(*fd).ty).size);
        } else {
            need_scalar(t, (*f).line);
            check_type((*fd).ty, t, (*f).line);
            check_lit((*fd).ty, (*f).a);
            store_ty((*fd).ty, 0, 29, (*tmp).off + (*fd).off);
        }
        f = (*f).next;
    }
    add_imm(0, 29, (*tmp).off);
    LAST_TMP = tmp;
    st
}

unsafe fn count_args(a: *mut Node) -> i64 {
    let mut n: i64 = 0;
    let mut p = a;
    while p as usize != 0 {
        n += 1;
        p = (*p).next;
    }
    n
}

// evaluates the argument list left to right and pops it into x0..x(n-1)
unsafe fn gen_args(a: *mut Node, params: *mut Node, line: i32) -> i64 {
    let n = count_args(a);
    if n > 8 {
        fail(b"too many arguments\0".as_ptr(), line);
    }
    let mut p = a;
    let mut pp = params;
    while p as usize != 0 {
        if pp as usize != 0 {
            EXPECT = (*pp).ty;
            let t = gen_move(p);
            check_type((*pp).ty, t, (*p).line);
            check_lit((*pp).ty, p);
            pp = (*pp).next;
        } else {
            gen_expr(p);
        }
        push0();
        p = (*p).next;
    }
    let mut i = n - 1;
    while i >= 0 {
        pop_to(i as u32);
        i -= 1;
    }
    n
}

// x0 holds a function pointer of type ft: call it with the arguments (the AAPCS64 convention for scalars)
unsafe fn gen_indirect(ft: *mut Type, args: *mut Node, line: i32) -> *mut Type {
    if (*ft).is_enum != 6 {
        fail(b"called value is not a function pointer\0".as_ptr(), line);
    }
    let mut want: i64 = 0;
    let mut p = (*ft).params;
    while p as usize != 0 {
        if is_aggr((*p).ty) {
            fail(b"a struct argument through a function pointer is not supported\0".as_ptr(), line);
        }
        want += 1;
        p = (*p).next;
    }
    if want != count_args(args) {
        fail(b"wrong number of arguments to a function pointer\0".as_ptr(), line);
    }
    if want > 8 {
        fail(b"too many arguments\0".as_ptr(), line);
    }
    let ret = (*ft).elem;
    if is_aggr(ret) {
        fail(b"a struct result through a function pointer is not supported\0".as_ptr(), line);
    }
    push0();
    let cnt = gen_args_pushed(args, (*ft).params, line);
    let mut i = cnt - 1;
    while i >= 0 {
        pop_to(i as u32);
        i -= 1;
    }
    pop_to(16);
    e(0xD63F0200); // blr x16
    extend(ret);
    ret
}

unsafe fn gen_call(n: *mut Node) -> *mut Type {
    let local = find_local((*n).name);
    if local as usize != 0 && (*local).closure as usize != 0 {
        return gen_closure_call(local, (*n).a, (*n).line);
    }
    if local as usize != 0 && (*(*local).ty).is_enum == 6 {
        load_ty((*local).ty, 0, 29, (*local).off);
        return gen_indirect((*local).ty, (*n).a, (*n).line);
    }
    let ex = EXPECT;
    EXPECT = 0 as *mut Type;
    let mut name = global_name(n);
    // a variant of a generic enum, a generic function, or a function of a generic type
    let vg = variant_template(name);
    if vg as usize != 0 && sym_find(name) as usize == 0 {
        if ex as usize != 0 && (*ex).tmpl == vg {
            name = (*variant_of(ex, name)).name;
        } else {
            return gen_inferred_variant(n, vg, name);
        }
    }
    let g = find_template(name);
    if g as usize != 0 && (*g).kind == G_FN {
        return gen_generic_call(n, g, ex);
    }
    if sym_find(name) as usize == 0 && last_segment(name) != name {
        let owner = find_template(parent_of(name));
        if owner as usize != 0 {
            if ex as usize == 0 || (*ex).tmpl != owner {
                fail2(b"cannot tell which type is meant (write the type) for\0".as_ptr(), name, (*n).line);
            }
            name = str_cat(str_cat((*ex).name, b"::\0".as_ptr()), last_segment(name));
        }
    }
    if sym_find(name) as usize == 0 && last_segment(name) != name && streq(last_segment(name), b"default\0".as_ptr()) {
        let dt = find_type_name(parent_of(name));
        if dt as usize != 0 && (*dt).kind == K_STRUCT && (*n).a as usize == 0 {
            let tmp = alloc_local(b"\0".as_ptr(), dt);
            gen_default(dt, (*tmp).off, (*n).line);
            add_imm(0, 29, (*tmp).off);
            LAST_TMP = tmp;
            return dt;
        }
    }
    if sym_find(name) as usize == 0 && streq(name, b"write\0".as_ptr()) && count_args((*n).a) == 2 {
        // core::ptr::write: no drop of what was there
        let pt = gen_expr((*n).a);
        if (*pt).kind != K_PTR {
            fail(b"write needs a pointer\0".as_ptr(), (*n).line);
        }
        push0();
        EXPECT = (*pt).elem;
        let vt = gen_move((*(*n).a).next);
        check_type((*pt).elem, vt, (*n).line);
        pop_to(1);
        if is_aggr((*pt).elem) {
            copy_agg((*(*pt).elem).size);
        } else {
            store_ty((*pt).elem, 0, 1, 0);
        }
        return TY_VOID;
    }
    if sym_find(name) as usize == 0 && streq(name, b"read\0".as_ptr()) && count_args((*n).a) == 1 {
        // core::ptr::read: the value, which the caller now owns
        let pt = gen_expr((*n).a);
        if (*pt).kind != K_PTR {
            fail(b"read needs a pointer\0".as_ptr(), (*n).line);
        }
        let et = (*pt).elem;
        if is_aggr(et) {
            let tmp = alloc_local(b"\0".as_ptr(), et);
            add_imm(1, 29, (*tmp).off);
            copy_agg((*et).size);
            add_imm(0, 29, (*tmp).off);
            LAST_TMP = tmp;
        } else {
            load_ty(et, 0, 0, 0);
        }
        return et;
    }
    if sym_find(name) as usize == 0 && streq(name, b"write_bytes\0".as_ptr()) && count_args((*n).a) == 3 {
        // core::ptr::write_bytes(p, byte, count of elements)
        let pt = gen_expr((*n).a);
        if (*pt).kind != K_PTR {
            fail(b"write_bytes needs a pointer\0".as_ptr(), (*n).line);
        }
        push0();
        let vt = gen_expr((*(*n).a).next);
        need_scalar(vt, (*n).line);
        push0();
        let ct = gen_expr((*(*(*n).a).next).next);
        need_scalar(ct, (*n).line);
        mov_imm(1, (*(*pt).elem).size);
        alu(A_MUL, 2, 0, 1);
        pop_to(1);
        pop_to(0);
        call_runtime(b"memset\0".as_ptr(), (*n).line);
        return TY_VOID;
    }
    if streq(name, b"forget\0".as_ptr()) && count_args((*n).a) == 1 {
        gen_move((*n).a);
        return TY_VOID;
    }
    if streq(name, b"null_mut\0".as_ptr()) || streq(name, b"null\0".as_ptr()) {
        mov_imm(0, 0);
        return TY_BYTEP;
    }
    if streq(name, b"from_raw_parts\0".as_ptr()) || streq(name, b"from_raw_parts_mut\0".as_ptr()) {
        if count_args((*n).a) != 2 {
            fail2(b"wrong number of arguments to\0".as_ptr(), name, (*n).line);
        }
        let pt = gen_expr((*n).a);
        if (*pt).kind != K_PTR {
            fail(b"from_raw_parts needs a pointer\0".as_ptr(), (*n).line);
        }
        push0();
        let lt = gen_expr((*(*n).a).next);
        check_type(TY_U64, lt, (*n).line);
        push0();
        let st = slice_of((*pt).elem);
        let tmp = alloc_local(b"\0".as_ptr(), st);
        pop_to(0);
        store_ty(TY_U64, 0, 29, (*tmp).off + 8);
        pop_to(0);
        store_ty(TY_U64, 0, 29, (*tmp).off);
        add_imm(0, 29, (*tmp).off);
        LAST_TMP = tmp;
        return st;
    }
    if streq(name, b"__call\0".as_ptr()) {
        // __call(fn, a0, ...): indirect call through x16
        let cnt = gen_args((*n).a, 0 as *mut Node, (*n).line);
        // the function address was the first argument, now in x0: shift down
        mov_reg(16, 0);
        let mut i: i64 = 1;
        while i < cnt {
            mov_reg((i - 1) as u32, i as u32);
            i += 1;
        }
        e(0xD63F0200); // blr x16
        return TY_U64;
    }
    let s = sym_find(name);
    if s as usize == 0 {
        let tt = find_type_name(name);
        if tt as usize != 0 && (*tt).kind == K_STRUCT && (*tt).is_enum == 3 {
            // a tuple struct: P(a, b)
            let tmp = alloc_local(b"\0".as_ptr(), tt);
            let mut f = (*tt).fields;
            let mut a = (*n).a;
            while f as usize != 0 && a as usize != 0 {
                EXPECT = (*f).ty;
                let t = gen_move(a);
                if is_aggr((*f).ty) {
                    add_imm(1, 29, (*tmp).off + (*f).off);
                    copy_agg((*(*f).ty).size);
                } else {
                    need_scalar(t, (*a).line);
                    check_type((*f).ty, t, (*a).line);
                    check_lit((*f).ty, a);
                    store_ty((*f).ty, 0, 29, (*tmp).off + (*f).off);
                }
                f = (*f).next;
                a = (*a).next;
            }
            if f as usize != 0 || a as usize != 0 {
                fail2(b"wrong number of values for\0".as_ptr(), name, (*n).line);
            }
            add_imm(0, 29, (*tmp).off);
            LAST_TMP = tmp;
            return tt;
        }
    }
    if s as usize != 0 && (*s).kind == G_VARIANT {
        let tmp = variant_begin(s);
        let mut f = (*s).fields;
        let mut a = (*n).a;
        while f as usize != 0 && a as usize != 0 {
            variant_store(tmp, s, f, a);
            f = (*f).next;
            a = (*a).next;
        }
        if f as usize != 0 || a as usize != 0 {
            fail2(b"wrong number of values for variant\0".as_ptr(), name, (*n).line);
        }
        return variant_end(tmp, s);
    }
    if s as usize == 0 || (*s).kind != G_FUNC {
        fail2(b"unknown function\0".as_ptr(), name, (*n).line);
    }
    let cnt = gen_args((*n).a, (*s).params, (*n).line);
    return emit_call(s, cnt, (*n).line);
}

// Some(x) where nothing says which Option: the value tells
unsafe fn gen_inferred_variant(n: *mut Node, g: *mut Template, path: *mut u8) -> *mut Type {
    let a = (*n).a;
    if count_args(a) != 1 {
        fail2(b"cannot tell which type is meant (write the type) for\0".as_ptr(), path, (*n).line);
    }
    let t = gen_move(a);
    push0();
    let env = fresh_env(g);
    let at = variant_at(g, last_segment(path));
    unify((*g).module, env, at + 1, t);
    let et = instantiate_type(g, env, (*n).line);
    let v = variant_of(et, path);
    let f = (*v).fields;
    let tmp = variant_begin(v);
    let off = (*tmp).off + (*et).len + (*f).off;
    pop_to(0);
    if is_aggr((*f).ty) {
        add_imm(1, 29, off);
        copy_agg((*(*f).ty).size);
    } else if (*(*f).ty).kind != K_VOID {
        check_type((*f).ty, t, (*a).line);
        store_ty((*f).ty, 0, 29, off);
    }
    variant_end(tmp, v)
}

// a call of a generic function: the arguments (and the expected result) tell the types
unsafe fn gen_generic_call(n: *mut Node, g: *mut Template, ex: *mut Type) -> *mut Type {
    let env = fresh_env(g);
    if (*n).ty as usize != 0 {
        (*env).ty = (*n).ty; // f::<T>()
    }
    let mut i = angle_end((*g).at + 2) + 1; // the first parameter
    let mut a = (*n).a;
    let mut cnt: i64 = 0;
    let mut end: i64 = 0;
    while a as usize != 0 && tok_kind(i) != 41 {
        while tok_kind(i) != 58 {
            i += 1;
        }
        i += 1;
        let mut want = 0 as *mut Type;
        if known(env, i) {
            want = type_at(g, env, i, &mut end);
        }
        EXPECT = want;
        let t = gen_move(a);
        if want as usize != 0 {
            check_type(want, t, (*a).line);
            check_lit(want, a);
        } else {
            unify((*g).module, env, i, t);
            // an &array given where &[T] is expected becomes a slice now that T is known
            if known(env, i) {
                let param = type_at(g, env, i, &mut end);
                if is_slice(param) && (*t).kind == K_PTR && (*(*t).elem).kind == K_ARRAY {
                    let tmp = alloc_local(b"\0".as_ptr(), param);
                    store_ty(TY_U64, 0, 29, (*tmp).off);
                    mov_imm(0, (*(*t).elem).len);
                    store_ty(TY_U64, 0, 29, (*tmp).off + 8);
                    add_imm(0, 29, (*tmp).off);
                }
            }
        }
        push0();
        cnt += 1;
        a = (*a).next;
        i = skip_type(i);
        if tok_kind(i) == 44 {
            i += 1;
        }
    }
    if a as usize != 0 || tok_kind(i) != 41 {
        fail2(b"wrong number of arguments to\0".as_ptr(), (*g).name, (*n).line);
    }
    if cnt > 8 {
        fail(b"too many arguments\0".as_ptr(), (*n).line);
    }
    if ex as usize != 0 && tok_kind(i + 1) == T_ARROW {
        unify((*g).module, env, i + 2, ex);
    }
    let s = instantiate_fn(g, env, (*n).line);
    let mut k = cnt - 1;
    while k >= 0 {
        pop_to(k as u32);
        k -= 1;
    }
    emit_call(s, cnt, (*n).line)
}

// e? : the value of Some / Ok, or return None / Err(..) from the function
unsafe fn gen_try(n: *mut Node) -> *mut Type {
    let t = gen_value((*n).a);
    let mut dt = t;
    if (*dt).kind == K_PTR {
        dt = (*dt).elem;
    }
    let option = (*dt).tmpl as usize != 0 && streq((*(*dt).tmpl).name, b"Option\0".as_ptr());
    let result = (*dt).tmpl as usize != 0 && streq((*(*dt).tmpl).name, b"Result\0".as_ptr());
    let ret = (*CUR_FN).ret;
    if !option && !result {
        fail(b"`?` needs an Option or a Result\0".as_ptr(), (*n).line);
    }
    if (*ret).tmpl != (*dt).tmpl {
        fail(b"`?` needs a function that returns the same kind of value\0".as_ptr(), (*n).line);
    }
    take((*n).a, dt, true);
    push0();
    let src = alloc_local(b"\0".as_ptr(), dt);
    pop_to(0);
    add_imm(1, 29, (*src).off);
    copy_agg((*dt).size);
    let good = variant_of(dt, if option { b"Some\0".as_ptr() as *mut u8 } else { b"Ok\0".as_ptr() as *mut u8 });
    ldst(2, 1, 0, 29, (*src).off); // the tag
    mov_imm(1, (*good).val);
    cmp_reg(0, 1);
    let ok = bcond(C_EQ);
    let bad = variant_of(ret, if option { b"None\0".as_ptr() as *mut u8 } else { b"Err\0".as_ptr() as *mut u8 });
    let out = variant_begin(bad);
    if result {
        let from = variant_of(dt, b"Err\0".as_ptr() as *mut u8);
        let et = (*(*from).fields).ty;
        check_type((*(*bad).fields).ty, et, (*n).line);
        let so = (*src).off + (*dt).len;
        let to = (*out).off + (*ret).len;
        if is_aggr(et) {
            add_imm(0, 29, so);
            add_imm(1, 29, to);
            copy_agg((*et).size);
        } else if (*et).kind != K_VOID {
            load_ty(et, 0, 29, so);
            store_ty(et, 0, 29, to);
        }
    }
    add_imm(0, 29, (*out).off);
    ret_copy(ret);
    drop_temps(0);
    drop_scope(0);
    RET_PATCHES = add_patch(RET_PATCHES, br());
    patch_br(ok, CODE_LEN);
    let f = (*good).fields;
    let vt = (*f).ty;
    let at = (*src).off + (*dt).len + (*f).off;
    if is_aggr(vt) {
        add_imm(0, 29, at);
    } else if (*vt).kind != K_VOID {
        load_ty(vt, 0, 29, at);
    }
    vt
}

// evaluates and pushes the arguments (left to right); returns how many
unsafe fn gen_args_pushed(a: *mut Node, params: *mut Node, line: i32) -> i64 {
    let mut cnt: i64 = 0;
    let mut p = a;
    let mut pp = params;
    while p as usize != 0 {
        if pp as usize != 0 {
            EXPECT = (*pp).ty;
            let t = gen_move(p);
            check_type((*pp).ty, t, (*p).line);
            check_lit((*pp).ty, p);
            pp = (*pp).next;
        } else {
            gen_expr(p);
        }
        push0();
        cnt += 1;
        p = (*p).next;
    }
    cnt
}

// x0..x(cnt-1) are loaded; call s
unsafe fn emit_call(s: *mut Sym, cnt0: i64, line: i32) -> *mut Type {
    let name = (*s).name;
    let mut cnt = cnt0;
    let mut np: i64 = 0;
    let mut p = (*s).params;
    while p as usize != 0 {
        np += 1;
        p = (*p).next;
    }
    if np != cnt {
        fail2(b"wrong number of arguments to\0".as_ptr(), name, line);
    }
    let mut rtmp = 0 as *mut Local;
    if is_aggr((*s).ret) {
        rtmp = alloc_local(b"\0".as_ptr(), (*s).ret);
        add_imm(8, 29, (*rtmp).off); // x8: where the callee puts the struct it returns
    }
    let at = bl();
    if (*s).code_off >= 0 {
        patch_br(at, (*s).code_off);
    } else {
        (*s).patches = add_patch((*s).patches, at);
    }
    if rtmp as usize != 0 {
        add_imm(0, 29, (*rtmp).off);
        return (*s).ret;
    }
    extend((*s).ret);
    (*s).ret
}

// compares the values of type t at *sa + off and *sb + off (sa, sb: frame slots holding addresses)
unsafe fn gen_eq(t: *mut Type, sa: i64, sb: i64, off: i64, list: *mut Patch, line: i32) -> *mut Patch {
    let mut fails = list;
    if (*t).is_str != 0 {
        ldst(3, 1, 0, 29, sa);
        add_imm(0, 0, off);
        ldst(3, 1, 1, 29, sb);
        add_imm(1, 1, off);
        call_runtime(b"rt_str_eq\0".as_ptr(), line);
        return add_patch(fails, cbz(0));
    }
    if (*t).is_ref != 0 {
        // a reference compares what it refers to
        let ra = alloc_local(b"\0".as_ptr(), TY_U64);
        let rb = alloc_local(b"\0".as_ptr(), TY_U64);
        ldst(3, 1, 1, 29, sa);
        load_ty(TY_U64, 0, 1, off);
        store_ty(TY_U64, 0, 29, (*ra).off);
        ldst(3, 1, 1, 29, sb);
        load_ty(TY_U64, 0, 1, off);
        store_ty(TY_U64, 0, 29, (*rb).off);
        return gen_eq((*t).elem, (*ra).off, (*rb).off, 0, fails, line);
    }
    if is_vec(t) {
        fail(b"comparing a Vec is not supported: compare slices element by element\0".as_ptr(), line);
    }
    // a type with its own `eq` decides for itself
    if ((*t).kind == K_STRUCT || (*t).is_enum == 2) && (*t).name as usize != 0 {
        let own = sym_find(str_cat((*t).name, b"::eq\0".as_ptr()));
        if own as usize != 0 && (*own).kind == G_FUNC {
            ldst(3, 1, 0, 29, sa);
            add_imm(0, 0, off);
            ldst(3, 1, 1, 29, sb);
            add_imm(1, 1, off);
            call_runtime((*own).name, line);
            return add_patch(fails, cbz(0));
        }
    }
    if (*t).is_enum == 2 {
        // the same tag, then the fields of that variant
        fails = gen_eq(TY_U32, sa, sb, off, fails, line);
        let mut i: usize = 0;
        while i < SYM_BUCKETS {
            let mut v = *SYMTAB.add(i);
            while v as usize != 0 {
                if (*v).ty == t && (*v).kind == G_VARIANT && (*v).fields as usize != 0 {
                    ldst(3, 1, 1, 29, sa);
                    add_imm(1, 1, off);
                    ldst(2, 1, 0, 1, 0);
                    mov_imm(1, (*v).val);
                    cmp_reg(0, 1);
                    let other = bcond(C_NE);
                    let mut f = (*v).fields;
                    while f as usize != 0 {
                        fails = gen_eq((*f).ty, sa, sb, off + (*t).len + (*f).off, fails, line);
                        f = (*f).next;
                    }
                    patch_br(other, CODE_LEN);
                }
                v = (*v).next;
            }
            i += 1;
        }
        return fails;
    }
    if (*t).kind == K_STRUCT && (*t).is_enum != 4 {
        let mut f = (*t).fields;
        while f as usize != 0 {
            fails = gen_eq((*f).ty, sa, sb, off + (*f).off, fails, line);
            f = (*f).next;
        }
        return fails;
    }
    if (*t).kind == K_ARRAY {
        if (*t).len > 64 {
            fail(b"comparing an array of more than 64 elements is not supported\0".as_ptr(), line);
        }
        let mut i: i64 = 0;
        while i < (*t).len {
            fails = gen_eq((*t).elem, sa, sb, off + i * (*(*t).elem).size, fails, line);
            i += 1;
        }
        return fails;
    }
    if is_aggr(t) {
        fail(b"these values cannot be compared\0".as_ptr(), line);
    }
    ldst(3, 1, 1, 29, sa);
    load_ty(t, 0, 1, off);
    push0();
    ldst(3, 1, 1, 29, sb);
    load_ty(t, 0, 1, off);
    pop_to(1);
    cmp_reg(1, 0);
    add_patch(fails, bcond(C_NE))
}

// a == b and a != b for strings, structs, enums, tuples and arrays; x0 = address of a
unsafe fn gen_aggr_eq(n: *mut Node, ta: *mut Type) -> *mut Type {
    let t = ta;
    let sa = alloc_local(b"\0".as_ptr(), TY_U64);
    store_ty(TY_U64, 0, 29, (*sa).off);
    EXPECT = t;
    let mut tb = gen_expr((*n).b);
    if is_string(tb) {
        tb = TY_STR;
    }
    if !is_aggr(tb) {
        fail(b"these values cannot be compared\0".as_ptr(), (*n).line);
    }
    check_type(t, tb, (*n).line);
    let sb = alloc_local(b"\0".as_ptr(), TY_U64);
    store_ty(TY_U64, 0, 29, (*sb).off);
    let fails = gen_eq(t, (*sa).off, (*sb).off, 0, 0 as *mut Patch, (*n).line);
    gen_eq_result((*n).op, fails)
}

// x0 holds a reference (type ta): a comparison with another reference compares the values referred to; with a raw
// pointer it compares addresses, as the reference turns into one
unsafe fn gen_ref_compare(n: *mut Node, ta: *mut Type) -> *mut Type {
    let o = (*n).op;
    push0();
    EXPECT = ta;
    let tb = gen_expr((*n).b);
    if (*tb).is_ref == 0 {
        need_scalar(tb, (*n).line);
        mov_reg(1, 0);
        pop_to(0);
        return gen_bin_op(o, ta, tb, (*n).line);
    }
    let t = (*ta).elem;
    check_type(t, (*tb).elem, (*n).line);
    if o == O_EQ || o == O_NE {
        let sb = alloc_local(b"\0".as_ptr(), TY_U64);
        store_ty(TY_U64, 0, 29, (*sb).off);
        pop_to(0);
        let sa = alloc_local(b"\0".as_ptr(), TY_U64);
        store_ty(TY_U64, 0, 29, (*sa).off);
        let fails = gen_eq(t, (*sa).off, (*sb).off, 0, 0 as *mut Patch, (*n).line);
        return gen_eq_result(o, fails);
    }
    if is_aggr(t) || (*t).kind == K_PTR {
        fail(b"these references cannot be ordered\0".as_ptr(), (*n).line);
    }
    load_ty(t, 0, 0, 0);
    mov_reg(1, 0);
    pop_to(0);
    load_ty(t, 0, 0, 0);
    gen_bin_op(o, t, t, (*n).line)
}

// x0 = a &&T (or deeper): follow it until one reference is left
unsafe fn outer_refs(t: *mut Type) -> *mut Type {
    let mut v = t;
    while (*v).is_ref != 0 && (*(*v).elem).is_ref != 0 {
        v = (*v).elem;
        ldst(3, 1, 0, 0, 0);
    }
    v
}

// Rust does arithmetic on &i32 and the like: x0 = such a reference, becomes the number
unsafe fn number_behind(t: *mut Type) -> *mut Type {
    let mut v = t;
    while (*v).is_ref != 0 && ((*(*v).elem).kind == K_INT || (*(*v).elem).is_ref != 0) {
        v = (*v).elem;
        load_ty(v, 0, 0, 0);
    }
    v
}

unsafe fn gen_eq_result(o: i32, fails: *mut Patch) -> *mut Type {
    mov_imm(0, if o == O_EQ { 1 } else { 0 });
    let done = br();
    patch_all(fails, CODE_LEN);
    mov_imm(0, if o == O_EQ { 0 } else { 1 });
    patch_br(done, CODE_LEN);
    TY_BOOL
}

// x0.min(y), x0.max(y) and, for unsigned types, x0.saturating_sub(y)
unsafe fn gen_int_method(n: *mut Node, t: *mut Type, min: bool, sat: bool) -> *mut Type {
    if count_args((*n).b) != 1 {
        fail(b"this method takes one argument\0".as_ptr(), (*n).line);
    }
    push0();
    if (*t).kind == K_INT {
        EXPECT = t;
    }
    let tb = gen_expr((*n).b);
    check_type(t, tb, (*n).line);
    check_lit(t, (*n).b);
    let rt = if (*t).kind == K_LIT { tb } else { t };
    mov_reg(1, 0);
    pop_to(0);
    let uns = is_unsigned(rt);
    if sat && !uns {
        fail(b"saturating_sub is only known for unsigned types\0".as_ptr(), (*n).line);
    }
    cmp_reg(0, 1);
    if sat {
        let big = bcond(C_HS);
        mov_imm(0, 0);
        let done = br();
        patch_br(big, CODE_LEN);
        alu(A_SUB, 0, 0, 1);
        patch_br(done, CODE_LEN);
        extend(rt);
        return rt;
    }
    // keep x0 when it is the one wanted
    let keep = if min {
        if uns { C_LS } else { C_LE }
    } else if uns {
        C_HS
    } else {
        C_GE
    };
    let done = bcond(keep);
    mov_reg(0, 1);
    patch_br(done, CODE_LEN);
    rt
}

// x0 = a slice or an array: s.copy_within(from..to, at)
unsafe fn gen_copy_within(n: *mut Node, t: *mut Type) -> *mut Type {
    let r = (*n).b;
    if count_args(r) != 2 || (*r).kind != N_RANGE {
        fail(b"copy_within takes a range and a position\0".as_ptr(), (*n).line);
    }
    if is_slice(t) {
        ldst(3, 1, 0, 0, 0);
    }
    let size = (*(*t).elem).size;
    push0(); // the data
    let ta = gen_expr((*r).a);
    need_scalar(ta, (*n).line);
    push0();
    let tb = gen_expr((*r).b);
    need_scalar(tb, (*n).line);
    push0();
    let tc = gen_expr((*r).next);
    need_scalar(tc, (*n).line);
    mov_imm(1, size);
    alu(A_MUL, 0, 0, 1);
    pop_to(2); // to
    pop_to(3); // from
    pop_to(4); // data
    // memmove(data + at, data + from, to - from)
    alu(A_SUB, 2, 2, 3);
    mov_imm(1, size);
    alu(A_MUL, 2, 2, 1);
    alu(A_MUL, 1, 3, 1);
    alu(A_ADD, 1, 4, 1);
    alu(A_ADD, 0, 4, 0);
    call_runtime(b"memmove\0".as_ptr(), (*n).line);
    TY_VOID
}

// a call of a runtime function whose arguments are in the registers already
unsafe fn call_runtime(name: *const u8, line: i32) {
    let s = sym_find(name);
    if s as usize == 0 || (*s).kind != G_FUNC {
        fail2(b"this needs the runtime function\0".as_ptr(), name, line);
    }
    let at = bl();
    if (*s).code_off >= 0 {
        patch_br(at, (*s).code_off);
    } else {
        (*s).patches = add_patch((*s).patches, at);
    }
}

unsafe fn gen_mcall(n: *mut Node) -> *mut Type {
    let ex = EXPECT;
    EXPECT = 0 as *mut Type;
    let m = (*n).name;
    let recv = (*n).a;
    if (*recv).kind == N_STR && streq(m, b"len\0".as_ptr()) {
        mov_imm(0, (*recv).val);
        return TY_U64;
    }
    let mut t = gen_value(recv);
    {
        let o = if (*t).is_ref != 0 { (*t).elem } else { t };
        if (*o).tmpl as usize != 0 && streq((*(*o).tmpl).name, b"Option\0".as_ptr()) && (streq(m, b"map\0".as_ptr()) || streq(m, b"and_then\0".as_ptr()) || streq(m, b"unwrap_or_else\0".as_ptr()) || streq(m, b"is_some_and\0".as_ptr()) || streq(m, b"map_or\0".as_ptr())) {
            take(recv, o, false);
            return gen_option_method(n, o, ex);
        }
    }
    {
        // through a reference, but never through a raw pointer: p.add(i) is the pointer's
        let base = if (*t).is_ref != 0 { (*t).elem } else { t };
        if (is_vec(base) || is_string(base)) && sym_find(str_cat(str_cat(impl_name(base), b"::\0".as_ptr()), m)) as usize == 0 {
            t = view(base);
        }
    }
    t = outer_refs(t);
    if (*t).is_ref != 0 && (*(*t).elem).is_str != 0 {
        t = (*t).elem; // &&str: the address of the string
    }
    if (*t).is_str != 0 {
        if streq(m, b"as_bytes\0".as_ptr()) {
            return slice_of(TY_U8);
        }
        let starts = streq(m, b"starts_with\0".as_ptr());
        if starts || streq(m, b"ends_with\0".as_ptr()) {
            push0();
            let ta = gen_expr((*n).b);
            check_type(TY_STR, ta, (*n).line);
            mov_reg(1, 0);
            pop_to(0);
            call_runtime(if starts { b"rt_starts_with\0".as_ptr() } else { b"rt_ends_with\0".as_ptr() }, (*n).line);
            return TY_BOOL;
        }
    }
    if (*t).is_str != 0 {
        let both = streq(m, b"trim\0".as_ptr());
        let front = both || streq(m, b"trim_start\0".as_ptr());
        let back = both || streq(m, b"trim_end\0".as_ptr());
        if front || back {
            return gen_trim(front, back, (*n).line);
        }
    }
    // a reference to a slice or an array is looked through (it holds the same address as the value)
    if (*t).kind == K_PTR && (is_slice((*t).elem) || (*(*t).elem).kind == K_ARRAY) {
        t = (*t).elem;
    }
    if is_slice(t) && (streq(m, b"first\0".as_ptr()) || streq(m, b"last\0".as_ptr())) {
        return gen_end_element(t, streq(m, b"last\0".as_ptr()), (*n).line);
    }
    if is_slice(t) && streq(m, b"get\0".as_ptr()) && count_args((*n).b) == 1 {
        return gen_get(n, t);
    }
    let own_len = (*t).kind == K_STRUCT && (*t).is_enum != 4 || (*t).kind == K_PTR && (*(*t).elem).kind == K_STRUCT;
    if !own_len && (streq(m, b"len\0".as_ptr()) || streq(m, b"is_empty\0".as_ptr())) {
        if (*t).kind == K_ARRAY {
            mov_imm(0, (*t).len);
        } else if is_slice(t) {
            ldst(3, 1, 0, 0, 8);
        } else {
            fail(b"len() needs an array or a slice\0".as_ptr(), (*n).line);
        }
        if streq(m, b"is_empty\0".as_ptr()) {
            e(0xF100001F);
            cset(0, C_EQ);
            return TY_BOOL;
        }
        return TY_U64;
    }
    if is_slice(t) && (streq(m, b"as_ptr\0".as_ptr()) || streq(m, b"as_mut_ptr\0".as_ptr())) {
        ldst(3, 1, 0, 0, 0);
        return ptr_to((*t).elem);
    }
    if streq(m, b"as_ptr\0".as_ptr()) || streq(m, b"as_mut_ptr\0".as_ptr()) {
        if (*t).kind == K_ARRAY {
            return ptr_to((*t).elem);
        }
        return t;
    }
    if streq(m, b"is_null\0".as_ptr()) {
        e(0xF100001F); // cmp x0, #0
        cset(0, C_EQ);
        return TY_BOOL;
    }
    if (*t).kind == K_PTR && (*(*t).elem).kind != K_STRUCT && streq(m, b"read\0".as_ptr()) && (*n).b as usize == 0 {
        load_ty((*t).elem, 0, 0, 0);
        return (*t).elem;
    }
    if (*t).kind == K_PTR && (*(*t).elem).kind != K_STRUCT && streq(m, b"write\0".as_ptr()) && count_args((*n).b) == 1 {
        push0();
        EXPECT = (*t).elem;
        let vt = gen_expr((*n).b);
        check_type((*t).elem, vt, (*n).line);
        pop_to(1);
        store_ty((*t).elem, 0, 1, 0);
        return TY_VOID;
    }
    if streq(m, b"cast\0".as_ptr()) {
        return ptr_to((*n).ty);
    }
    if (*t).kind == K_PTR && (streq(m, b"add\0".as_ptr()) || streq(m, b"sub\0".as_ptr()) || streq(m, b"offset\0".as_ptr())) {
        push0();
        let ti = gen_expr((*n).b);
        need_scalar(ti, (*n).line);
        let es = (*(*t).elem).size;
        if es != 1 {
            mov_imm(1, es);
            alu(A_MUL, 0, 0, 1);
        }
        pop_to(1);
        if streq(m, b"sub\0".as_ptr()) {
            alu(A_SUB, 0, 1, 0);
        } else {
            alu(A_ADD, 0, 1, 0);
        }
        return t;
    }
    if is_int(t) && (streq(m, b"wrapping_add\0".as_ptr()) || streq(m, b"wrapping_sub\0".as_ptr()) || streq(m, b"wrapping_mul\0".as_ptr())) {
        push0();
        let tb = gen_expr((*n).b);
        mov_reg(1, 0);
        pop_to(0);
        let o = if streq(m, b"wrapping_add\0".as_ptr()) { O_ADD } else if streq(m, b"wrapping_sub\0".as_ptr()) { O_SUB } else { O_MUL };
        return gen_bin_op(o, t, tb, (*n).line);
    }
    if (*t).kind == K_INT || (*t).kind == K_LIT {
        let min = streq(m, b"min\0".as_ptr());
        let sat = streq(m, b"saturating_sub\0".as_ptr());
        if min || sat || streq(m, b"max\0".as_ptr()) {
            return gen_int_method(n, t, min, sat);
        }
    }
    {
        let mut base = t;
        while (*base).is_ref != 0 {
            base = (*base).elem;
        }
        let digit = streq(m, b"is_ascii_digit\0".as_ptr());
        if base == TY_U8 && digit {
            let mut r = t;
            while (*r).is_ref != 0 {
                r = (*r).elem;
                load_ty(r, 0, 0, 0);
            }
            mov_imm(1, 48);
            alu(A_SUB, 0, 0, 1);
            mov_imm(1, 10);
            cmp_reg(0, 1);
            cset(0, C_LO);
            return TY_BOOL;
        }
    }
    if streq(m, b"copy_within\0".as_ptr()) && (is_slice(t) || (*t).kind == K_ARRAY) {
        return gen_copy_within(n, t);
    }
    // a method of an impl block: Type::method(receiver, args...)
    let mut st = t;
    if (*t).kind == K_PTR {
        st = (*t).elem;
    }
    if (*st).kind != K_PTR && (*st).kind != K_VOID {
        let s = sym_find(str_cat(str_cat(impl_name(st), b"::\0".as_ptr()), m));
        if s as usize != 0 && (*s).kind == G_FUNC && (*s).params as usize != 0 {
            let want = (*(*s).params).ty;
            let by_ref = (*want).kind == K_PTR && compatible_receiver((*want).elem, st);
            if by_ref && (*t).kind != K_PTR && !is_aggr(t) {
                // a scalar: give the method a copy to point at
                let tmp = alloc_local(b"\0".as_ptr(), st);
                store_ty(st, 0, 29, (*tmp).off);
                add_imm(0, 29, (*tmp).off);
            }
            if !by_ref && (*t).kind == K_PTR && !is_aggr(st) {
                load_ty(st, 0, 0, 0); // self by value through a reference
            }
            let recv_type = if (*t).kind == K_PTR { st } else { t };
            take(recv, recv_type, !by_ref);
            push0(); // the receiver
            let cnt = gen_args_pushed((*n).b, (*(*s).params).next, (*n).line) + 1;
            if cnt > 8 {
                fail(b"too many arguments\0".as_ptr(), (*n).line);
            }
            let mut i = cnt - 1;
            while i >= 0 {
                pop_to(i as u32);
                i -= 1;
            }
            return emit_call(s, cnt, (*n).line);
        }
    }
    if streq(m, b"clone\0".as_ptr()) && (*n).b as usize == 0 {
        // derive(Clone): the value itself (copying happens where it goes)
        if needs_drop(st) {
            fail(b"a derived clone of a type that owns something is not supported: write `clone`\0".as_ptr(), (*n).line);
        }
        if (*t).kind == K_PTR && !is_aggr(st) {
            load_ty(st, 0, 0, 0);
        }
        return st;
    }
    fail2(b"unknown method\0".as_ptr(), m, (*n).line);
    TY_VOID
}

// is a `&self` method's receiver type the type of this value?
unsafe fn compatible_receiver(a: *mut Type, b: *mut Type) -> bool {
    a == b || streq(impl_name(a), impl_name(b))
}

// derive(Default) where there is no `default` of the type's own: zeros, field by field
unsafe fn gen_default(t: *mut Type, off: i64, line: i32) {
    if (*t).kind == K_STRUCT && (*t).name as usize != 0 && (*t).is_str == 0 {
        let own = sym_find(join((*t).name, b"default\0".as_ptr() as *mut u8));
        if own as usize != 0 && (*own).kind == G_FUNC {
            emit_call(own, 0, line);
            add_imm(1, 29, off);
            copy_agg((*t).size);
            return;
        }
    }
    let option = (*t).tmpl as usize != 0 && streq((*(*t).tmpl).name, b"Option\0".as_ptr());
    if option {
        mov_imm(0, 0); // None
        store_ty(TY_U32, 0, 29, off);
        return;
    }
    if (*t).is_enum == 1 || (*t).is_enum == 2 || (*t).is_str != 0 {
        fail2(b"no default value is known for\0".as_ptr(), type_name(t), line);
    }
    if (*t).kind == K_STRUCT {
        let mut f = (*t).fields;
        while f as usize != 0 {
            gen_default((*f).ty, off + (*f).off, line);
            f = (*f).next;
        }
        return;
    }
    if (*t).kind == K_ARRAY {
        let mut i: i64 = 0;
        while i < (*t).len {
            gen_default((*t).elem, off + i * (*(*t).elem).size, line);
            i += 1;
        }
        return;
    }
    mov_imm(0, 0);
    store_ty(t, 0, 29, off);
}

unsafe fn gen_block(b: *mut Node) -> *mut Type {
    let mv = MOVING;
    MOVING = false;
    let ex = EXPECT;
    EXPECT = 0 as *mut Type;
    let save_locals = NLOCALS;
    let save_off = FRAME_OFF;
    let mut t = TY_VOID;
    let mut s = (*b).a;
    while s as usize != 0 {
        t = TY_VOID;
        let k = (*s).kind;
        let mark = NTMPS;
        let start = br();
        patch_br(start, CODE_LEN);
        if k == N_LET {
            let init = (*s).a;
            if init as usize != 0 && (*init).kind == N_UN && (*init).op == O_ADDR {
                BORROW_LET = (*init).a;
            }
            gen_let(s);
        } else if k == N_LETT {
            gen_lett(s);
        } else if k == N_EXPR {
            if (*s).val == 1 {
                EXPECT = ex;
                MOVING = mv;
            }
            let tt = gen_expr((*s).a);
            if (*s).val == 1 {
                t = tt;
            }
        } else {
            fail(b"bad statement\0".as_ptr(), (*s).line);
        }
        BORROW_LET = 0 as *mut Node;
        end_temps(mark, start);
        s = (*s).next;
    }
    drop_scope(save_locals);
    NLOCALS = save_locals;
    // a struct value may be one of the block's temporaries (or locals): its place stays taken
    if !is_aggr(t) {
        FRAME_OFF = save_off;
    }
    t
}

unsafe fn gen_let(s: *mut Node) {
    let init = (*s).a;
    if init as usize != 0 && (*init).kind == N_CLOSURE {
        let l = alloc_local((*s).name, TY_U64);
        (*l).closure = init;
        (*l).visible = NLOCALS - 1;
        return;
    }
    let mut ty = (*s).ty;
    if init as usize == 0 {
        if ty as usize == 0 {
            fail(b"let needs a type or a value\0".as_ptr(), (*s).line);
        }
        let l = alloc_local((*s).name, ty);
        (*l).unset = 1;
        (*l).frozen = ((*s).op == 0) as i32;
        own_local(l, 0);
        return;
    }
    if ty as usize != 0 {
        EXPECT = ty;
    }
    let ti = gen_move(init);
    if needs_drop(ti) && streq((*s).name, b"_\0".as_ptr()) {
        fail(b"`let _` of an owned value is not supported (name it `_x`)\0".as_ptr(), (*s).line);
    }
    if ty as usize != 0 {
        check_type(ty, ti, (*s).line);
        check_lit(ty, init);
    }
    if (*init).kind == N_REPEAT || (*init).kind == N_ALIT || (*init).kind == N_SLIT || (*init).kind == N_TUPLE {
        // the literal was built in a temporary: that temporary becomes the variable
        (*LAST_TMP).name = (*s).name;
        (*LAST_TMP).frozen = ((*s).op == 0) as i32;
        own_local(LAST_TMP, 1);
        return;
    }
    if ty as usize == 0 && (*init).kind == N_STR && (*init).op == 0 {
        ty = ptr_to(array_of(TY_U8, (*init).val)); // b"abc" is a &[u8; 3]: the variable remembers its length
    }
    if ty as usize == 0 {
        ty = ti;
        if (*ty).kind == K_LIT {
            ty = TY_INFER;
        }
        if (*ty).kind == K_VOID {
            fail(b"cannot bind a value of type ()\0".as_ptr(), (*s).line);
        }
    }
    if is_aggr(ty) {
        // x0 = source address; the new local is created after (the initialiser may mention an older binding)
        push0();
        let l = alloc_local((*s).name, ty);
        (*l).frozen = ((*s).op == 0) as i32;
        pop_to(0);
        add_imm(1, 29, (*l).off);
        copy_agg((*ty).size);
        own_local(l, 1);
        return;
    }
    let l = alloc_local((*s).name, ty);
    (*l).frozen = ((*s).op == 0) as i32;
    store_ty(ty, 0, 29, (*l).off);
}

unsafe fn gen_if(n: *mut Node) -> *mut Type {
    let mv = MOVING;
    MOVING = false;
    let ex = EXPECT;
    EXPECT = 0 as *mut Type;
    gen_cond((*n).a);
    let to_else = cbz(0);
    let nl = NLOCALS;
    let before = flow_save();
    if (*n).c as usize != 0 {
        EXPECT = ex;
        MOVING = mv;
    }
    let t = gen_expr((*n).b);
    let after = zalloc(nl as usize + 1);
    if !diverges((*n).b) {
        flow_merge(after, nl);
    }
    flow_restore(before, nl);
    if (*n).c as usize == 0 {
        flow_merge(after, nl);
        flow_restore(after, nl);
        patch_br(to_else, CODE_LEN);
        return TY_VOID;
    }
    let to_end = br();
    patch_br(to_else, CODE_LEN);
    EXPECT = ex;
    if ex as usize == 0 && (*t).kind == K_STRUCT {
        EXPECT = t;
    }
    MOVING = mv;
    let t2 = gen_expr((*n).c);
    if !diverges((*n).c) {
        flow_merge(after, nl);
    }
    flow_restore(after, nl);
    patch_br(to_end, CODE_LEN);
    check_type(t, t2, (*n).line);
    if (*t).kind == K_LIT {
        return t2;
    }
    t
}

unsafe fn loop_begin() {
    if NLOOP >= 32 {
        fail(b"loops nested too deeply\0".as_ptr(), 0);
    }
    LOOP_BASE[NLOOP as usize] = NLOCALS;
    LOOP_TMPS[NLOOP as usize] = NTMPS;
    LOOP_BRK[NLOOP as usize] = 0 as *mut Patch;
    LOOP_CONT[NLOOP as usize] = 0 as *mut Patch;
    NLOOP += 1;
}

unsafe fn gen_while(n: *mut Node) {
    loop_begin();
    let top = CODE_LEN;
    gen_cond((*n).a);
    let out = cbz(0);
    let nl = NLOCALS;
    let before = flow_save();
    gen_expr((*n).b);
    flow_restore(before, nl); // the body may not run
    let i = (NLOOP - 1) as usize;
    patch_all(LOOP_CONT[i], top);
    br_to(top);
    patch_br(out, CODE_LEN);
    patch_all(LOOP_BRK[i], CODE_LEN);
    NLOOP -= 1;
}

unsafe fn gen_loop(n: *mut Node) {
    loop_begin();
    let top = CODE_LEN;
    gen_expr((*n).b);
    let i = (NLOOP - 1) as usize;
    patch_all(LOOP_CONT[i], top);
    br_to(top);
    patch_all(LOOP_BRK[i], CODE_LEN);
    NLOOP -= 1;
}

// for x in collection: an array (x is the element), a reference to one, a slice or .iter() (x points at the element,
// unless written `for &x`)
unsafe fn gen_for_each(n: *mut Node) {
    let save_locals = NLOCALS;
    let save_off = FRAME_OFF;
    let mut src = (*n).a;
    let mut by_ref = false;
    if (*src).kind == N_MCALL && streq((*src).name, b"iter\0".as_ptr()) {
        src = (*src).a;
        by_ref = true;
    } else if (*src).kind == N_UN && (*src).op == O_ADDR {
        by_ref = true;
        if !((*(*src).a).kind == N_INDEX && (*(*(*src).a).b).kind == N_RANGE) {
            src = (*src).a;
        }
    }
    let mut t = gen_value(src);
    if (*t).is_ref != 0 && (is_vec((*t).elem) || is_slice((*t).elem)) {
        t = (*t).elem;
        by_ref = true;
    }
    let mut values = false;
    if is_vec(t) {
        if !by_ref {
            // `for x in v`: the loop takes the Vec and drops it at the end. Its elements are copied out.
            if needs_drop((*(*t).targs).ty) {
                fail(b"`for` by value over elements that own something is not supported: use `&v` or `.iter()`\0".as_ptr(), (*n).line);
            }
            take(src, t, true);
            let held = alloc_local(b"\0".as_ptr(), t);
            add_imm(1, 29, (*held).off);
            copy_agg((*t).size);
            own_local(held, 1);
            add_imm(0, 29, (*held).off);
            values = true;
        }
        t = view(t);
    }
    if (*t).kind == K_PTR && (*(*t).elem).kind == K_ARRAY {
        t = (*t).elem;
        by_ref = true;
    }
    let left = alloc_local(b"\0".as_ptr(), TY_U64);
    let cur = alloc_local(b"\0".as_ptr(), TY_U64);
    if is_slice(t) {
        by_ref = true;
        ldst(3, 1, 1, 0, 8);
        store_ty(TY_U64, 1, 29, (*left).off);
        ldst(3, 1, 0, 0, 0);
        store_ty(TY_U64, 0, 29, (*cur).off);
    } else if (*t).kind == K_ARRAY {
        store_ty(TY_U64, 0, 29, (*cur).off);
        mov_imm(0, (*t).len);
        store_ty(TY_U64, 0, 29, (*left).off);
    } else {
        fail(b"`for` needs a range, an array or a slice\0".as_ptr(), (*n).line);
    }
    let et = (*t).elem;
    let copy = values || !by_ref || (*n).op == 1;
    if copy && needs_drop(et) {
        fail(b"`for` by value over owned elements is not supported: use `&` or `.iter()`\0".as_ptr(), (*n).line);
    }
    let var = alloc_local((*n).name, if copy { et } else { ref_to(et) });
    (*var).frozen = 1;
    loop_begin();
    let top = CODE_LEN;
    load_ty(TY_U64, 0, 29, (*left).off);
    let out = cbz(0);
    load_ty(TY_U64, 0, 29, (*cur).off);
    if !copy {
        store_ty(TY_U64, 0, 29, (*var).off);
    } else if is_aggr(et) {
        add_imm(1, 29, (*var).off);
        copy_agg((*et).size);
    } else {
        load_ty(et, 0, 0, 0);
        store_ty(et, 0, 29, (*var).off);
    }
    let nl = NLOCALS;
    let before = flow_save();
    gen_expr((*n).b);
    flow_restore(before, nl);
    let i = (NLOOP - 1) as usize;
    patch_all(LOOP_CONT[i], CODE_LEN);
    load_ty(TY_U64, 0, 29, (*cur).off);
    add_imm(0, 0, (*et).size);
    store_ty(TY_U64, 0, 29, (*cur).off);
    load_ty(TY_U64, 0, 29, (*left).off);
    add_imm(0, 0, -1);
    store_ty(TY_U64, 0, 29, (*left).off);
    br_to(top);
    patch_br(out, CODE_LEN);
    patch_all(LOOP_BRK[i], CODE_LEN);
    NLOOP -= 1;
    drop_scope(save_locals); // a Vec the loop took
    NLOCALS = save_locals;
    FRAME_OFF = save_off;
}

// for pattern in a chain with adaptors (or with a tuple pattern)
unsafe fn gen_for_chain(n: *mut Node, src: *mut Node) {
    let save_locals = NLOCALS;
    let save_off = FRAME_OFF;
    let mut pat = (*n).full as *mut Node;
    if pat as usize == 0 {
        pat = new_node(N_PARAM);
        (*pat).name = (*n).name;
        (*pat).val = (*n).op as i64;
    }
    loop_begin();
    let c = chain_begin((*n).a, src);
    let i = (NLOOP - 1) as usize;
    LOOP_BASE[i] = NLOCALS;
    LOOP_TMPS[i] = NTMPS;
    bind(pat, (*c).item, false, (*n).line);
    let nl = NLOCALS;
    let before = flow_save();
    gen_expr((*n).b);
    flow_restore(before, nl);
    drop_scope(LOOP_BASE[i]);
    patch_all(LOOP_CONT[i], (*c).top);
    chain_end_here(c);
    patch_all((*c).stops, CODE_LEN);
    patch_all(LOOP_BRK[i], CODE_LEN);
    NLOOP -= 1;
    NLOCALS = save_locals;
    FRAME_OFF = save_off;
}

unsafe fn gen_for(n: *mut Node) {
    if (*n).c as usize == 0 {
        let src = chain_source((*n).a);
        if src as usize != 0 && (is_adaptor((*(*n).a).name) && (*(*n).a).kind == N_MCALL || (*src).kind == N_RANGE || (*n).full as usize != 0 || streq((*src).name, b"bytes\0".as_ptr())) {
            gen_for_chain(n, src);
            return;
        }
        if (*n).full as usize != 0 {
            fail(b"a tuple pattern needs an iterator\0".as_ptr(), (*n).line);
        }
        gen_for_each(n);
        return;
    }
    let save_locals = NLOCALS;
    let save_off = FRAME_OFF;
    let t1 = gen_expr((*n).a);
    push0();
    let t2 = gen_expr((*n).c);
    let mut ty = t1;
    if (*ty).kind == K_LIT {
        ty = t2;
    }
    if (*ty).kind == K_LIT {
        ty = TY_INFER;
    }
    let lim = alloc_local(b"\0".as_ptr(), ty);
    store_ty(ty, 0, 29, (*lim).off);
    pop_to(0);
    let var = alloc_local((*n).name, ty);
    (*var).frozen = 1;
    store_ty(ty, 0, 29, (*var).off);
    loop_begin();
    let top = CODE_LEN;
    load_ty(ty, 0, 29, (*var).off);
    load_ty(ty, 1, 29, (*lim).off);
    cmp_reg(0, 1);
    let uns = is_unsigned(ty);
    let out = if (*n).val == 1 { bcond(if uns { C_HI } else { C_GT }) } else { bcond(if uns { C_HS } else { C_GE }) };
    let nl = NLOCALS;
    let before = flow_save();
    gen_expr((*n).b);
    flow_restore(before, nl);
    let i = (NLOOP - 1) as usize;
    patch_all(LOOP_CONT[i], CODE_LEN);
    load_ty(ty, 0, 29, (*var).off);
    add_imm(0, 0, 1);
    store_ty(ty, 0, 29, (*var).off);
    br_to(top);
    patch_br(out, CODE_LEN);
    patch_all(LOOP_BRK[i], CODE_LEN);
    NLOOP -= 1;
    NLOCALS = save_locals;
    FRAME_OFF = save_off;
}

// the nth field of a variant, or the field named like the (struct-style) sub-pattern
unsafe fn pat_field(vs: *mut Sym, sp: *mut Node, idx: i64) -> *mut Field {
    let mut f = (*vs).fields;
    if (*sp).c as usize != 0 {
        while f as usize != 0 && !streq((*f).name, (*(*sp).c).name) {
            f = (*f).next;
        }
    } else {
        let mut i: i64 = 0;
        while f as usize != 0 && i < idx {
            f = (*f).next;
            i += 1;
        }
    }
    if f as usize == 0 {
        fail(b"pattern does not match the variant's fields\0".as_ptr(), (*sp).line);
    }
    f
}

// ---- match ----
// A pattern is applied to a value at [slot] + off: the frame slot `slot` holds the address of the scrutinee.

// the variant a pattern names, or null (a binding, a literal, a constant)
unsafe fn pat_variant(p: *mut Node) -> *mut Sym {
    if (*p).op != P_VARIANT && (*p).op != P_NAME {
        return 0 as *mut Sym;
    }
    let s = sym_find(global_name(p));
    if s as usize != 0 && (*s).kind == G_VARIANT {
        return s;
    }
    0 as *mut Sym
}

unsafe fn pat_const(p: *mut Node) -> *mut Sym {
    if (*p).op != P_NAME {
        return 0 as *mut Sym;
    }
    let s = sym_find(global_name(p));
    if s as usize != 0 && (*s).kind == G_CONST {
        return s;
    }
    0 as *mut Sym
}

// compare the scalar at [slot] + off with v and return the branch taken when `cond` holds
unsafe fn pat_compare(t: *mut Type, slot: i64, off: i64, v: i64, cond: u32) -> i64 {
    ldst(3, 1, 1, 29, slot);
    load_ty(t, 0, 1, off);
    mov_imm(1, v);
    cmp_reg(0, 1);
    bcond(cond)
}

// emits the tests of pattern p; returns the list of branches taken when it does not match
unsafe fn pat_test(p: *mut Node, t: *mut Type, slot: i64, off: i64, list: *mut Patch) -> *mut Patch {
    let mut fails = list;
    let vs = pat_variant(p);
    let cs = pat_const(p);
    if (*p).op == P_WILD || ((*p).op == P_NAME && vs as usize == 0 && cs as usize == 0) {
        return fails;
    }
    if (*p).op == P_STR {
        if (*t).is_str == 0 {
            fail(b"a string pattern needs a &str\0".as_ptr(), (*p).line);
        }
        let off0 = data_alloc((*p).val + 1, 1);
        memcpy(DATA.add(off0 as usize), (*p).name, (*p).val as usize);
        let lit = alloc_local(b"\0".as_ptr(), TY_STR);
        data_addr(off0, 0);
        store_ty(TY_U64, 0, 29, (*lit).off);
        mov_imm(0, (*p).val);
        store_ty(TY_U64, 0, 29, (*lit).off + 8);
        ldst(3, 1, 0, 29, slot);
        add_imm(0, 0, off);
        add_imm(1, 29, (*lit).off);
        call_runtime(b"rt_str_eq\0".as_ptr(), (*p).line);
        return add_patch(fails, cbz(0));
    }
    if vs as usize != 0 {
        if (*t).is_enum != 2 {
            fail(b"this pattern needs an enum value\0".as_ptr(), (*p).line);
        }
        ldst(3, 1, 1, 29, slot);
        add_imm(1, 1, off);
        ldst(2, 1, 0, 1, 0); // the tag
        mov_imm(1, (*vs).val);
        cmp_reg(0, 1);
        fails = add_patch(fails, bcond(C_NE));
        let mut sp = (*p).a;
        let mut idx: i64 = 0;
        while sp as usize != 0 {
            let f = pat_field(vs, sp, idx);
            fails = pat_test(sp, (*f).ty, slot, off + (*t).len + (*f).off, fails);
            sp = (*sp).next;
            idx += 1;
        }
        return fails;
    }
    if (*p).op == P_VARIANT {
        fail(b"unknown variant in pattern\0".as_ptr(), (*p).line);
    }
    if (*t).is_ref != 0 && !is_aggr((*t).elem) {
        // Some(b'-') against an Option<&u8>: the pattern is about what is referred to
        let at = alloc_local(b"\0".as_ptr(), TY_U64);
        ldst(3, 1, 1, 29, slot);
        add_imm(1, 1, off);
        ldst(3, 1, 0, 1, 0);
        store_ty(TY_U64, 0, 29, (*at).off);
        return pat_test(p, (*t).elem, (*at).off, 0, fails);
    }
    if is_aggr(t) {
        fail(b"this pattern cannot match an enum or struct\0".as_ptr(), (*p).line);
    }
    if (*p).ty as usize != 0 {
        check_type(t, (*p).ty, (*p).line);
    }
    let uns = is_unsigned(t);
    if (*p).op == P_RANGE {
        fails = add_patch(fails, pat_compare(t, slot, off, (*p).val, if uns { C_LO } else { C_LT }));
        return add_patch(fails, pat_compare(t, slot, off, (*p).val2, if uns { C_HI } else { C_GT }));
    }
    let mut v = (*p).val;
    if cs as usize != 0 {
        v = (*cs).val;
    }
    add_patch(fails, pat_compare(t, slot, off, v, C_NE))
}

// in a pattern for a value of a generic enum, `Some` and the like mean that instance's variants
unsafe fn settle_pattern(p: *mut Node, t: *mut Type) {
    if p as usize == 0 || (*p).op != P_VARIANT && (*p).op != P_NAME {
        return;
    }
    if (*t).tmpl as usize != 0 && variant_template(global_name(p)) == (*t).tmpl {
        (*p).full = (*variant_of(t, global_name(p))).name;
    }
    let vs = pat_variant(p);
    if vs as usize == 0 {
        return;
    }
    let mut sp = (*p).a;
    let mut idx: i64 = 0;
    while sp as usize != 0 {
        settle_pattern(sp, (*pat_field(vs, sp, idx)).ty);
        sp = (*sp).next;
        idx += 1;
    }
}

// copies the parts of a matched value into the pattern's names; alternatives of one arm share the locals (from `first`)
unsafe fn pat_bind(p: *mut Node, t: *mut Type, slot: i64, off: i64, first: i64) {
    let vs = pat_variant(p);
    if vs as usize != 0 {
        let mut sp = (*p).a;
        let mut idx: i64 = 0;
        while sp as usize != 0 {
            let f = pat_field(vs, sp, idx);
            pat_bind(sp, (*f).ty, slot, off + (*t).len + (*f).off, first);
            sp = (*sp).next;
            idx += 1;
        }
        return;
    }
    if (*p).op != P_NAME || pat_const(p) as usize != 0 {
        return;
    }
    let mut l = 0 as *mut Local;
    let mut k = NLOCALS - 1;
    while k >= first && l as usize == 0 {
        if streq((*LOCALS.add(k as usize)).name, (*p).name) {
            l = LOCALS.add(k as usize);
        }
        k -= 1;
    }
    if l as usize == 0 {
        l = alloc_local((*p).name, t);
        (*l).frozen = 1;
    }
    ldst(3, 1, 1, 29, slot);
    if is_aggr(t) {
        add_imm(0, 1, off);
        add_imm(1, 29, (*l).off);
        copy_agg((*t).size);
    } else {
        load_ty(t, 0, 1, off);
        store_ty(t, 0, 29, (*l).off);
    }
}

unsafe fn gen_match(n: *mut Node) -> *mut Type {
    let mv = MOVING;
    MOVING = false;
    let ex = EXPECT;
    EXPECT = 0 as *mut Type;
    let save_locals = NLOCALS;
    let save_off = FRAME_OFF;
    // what is matched: a place is looked at where it is, a new value is kept until the match ends
    let sk = (*(*n).a).kind;
    let ts = gen_value((*n).a);
    let mut dt = ts;
    if (*dt).kind == K_PTR {
        dt = (*dt).elem;
    }
    // an enum that carries data is matched in place (x0 is its address), a scalar from a copy
    let slot = alloc_local(b"\0".as_ptr(), TY_U64);
    let mut ty = dt;
    if (*dt).is_enum == 2 || (*dt).is_str != 0 {
        store_ty(TY_U64, 0, 29, (*slot).off);
    } else {
        need_scalar(ts, (*n).line);
        ty = ts;
        if (*ty).kind == K_LIT {
            ty = TY_I64;
        }
        let copy = alloc_local(b"\0".as_ptr(), ty);
        store_ty(ty, 0, 29, (*copy).off);
        add_imm(0, 29, (*copy).off);
        store_ty(TY_U64, 0, 29, (*slot).off);
    }
    let mut a0 = (*n).b;
    while a0 as usize != 0 {
        let mut p0 = (*a0).a;
        while p0 as usize != 0 {
            settle_pattern(p0, ty);
            p0 = (*p0).next;
        }
        a0 = (*a0).next;
    }
    check_exhaustive(n, ty);
    // the local that owns the matched value, when there is one
    let mut owner = 0 as *mut Local;
    if needs_drop(ty) && (*ts).kind != K_PTR {
        if sk == N_ID {
            owner = find_local((*(*n).a).name);
            if owner as usize != 0 && (*owner).flag < 0 {
                owner = 0 as *mut Local;
            }
        } else if sk != N_FIELD && sk != N_INDEX && sk != N_UN {
            let keep = alloc_local(b"\0".as_ptr(), ty);
            ldst(3, 1, 0, 29, (*slot).off);
            add_imm(1, 29, (*keep).off);
            copy_agg((*ty).size);
            add_imm(0, 29, (*keep).off);
            store_ty(TY_U64, 0, 29, (*slot).off);
            own_local(keep, 1);
            owner = LOCALS.add((NLOCALS - 2) as usize); // `keep`, before its flag
        }
    }
    let mut ends = 0 as *mut Patch;
    let mut rt = TY_VOID;
    let mut first = true;
    let nl = NLOCALS;
    let before = flow_save();
    let after = zalloc(nl as usize + 1);
    let mut arm = (*n).b;
    while arm as usize != 0 {
        flow_restore(before, nl);
        let sl = NLOCALS;
        let so = FRAME_OFF;
        // each alternative: test, bind, check the guard; success jumps to the body
        let mut hits = 0 as *mut Patch;
        let mut p = (*arm).a;
        while p as usize != 0 {
            let mut fails = pat_test(p, ty, (*slot).off, 0, 0 as *mut Patch);
            pat_bind(p, ty, (*slot).off, 0, sl);
            if (*arm).c as usize != 0 {
                gen_cond((*arm).c);
                fails = add_patch(fails, cbz(0));
            }
            hits = add_patch(hits, br());
            patch_all(fails, CODE_LEN);
            p = (*p).next;
        }
        let next_arm = br();
        patch_all(hits, CODE_LEN);
        // names given to owned parts take them over from the matched value
        let mut takes = false;
        let mut q = (*arm).a;
        while q as usize != 0 {
            if binds_owned(q, ty) {
                takes = true;
                if owner as usize == 0 {
                    fail(b"naming an owned part of a borrowed value is not supported\0".as_ptr(), (*q).line);
                }
                if (*arm).c as usize != 0 {
                    fail(b"a guard on an arm that takes an owned value is not supported\0".as_ptr(), (*q).line);
                }
                check_takes_all(q);
            }
            q = (*q).next;
        }
        if takes {
            set_flag(owner, 0);
        }
        let bound = NLOCALS;
        let mut b = sl;
        while b < bound {
            let l = LOCALS.add(b as usize);
            if *(*l).name != 0 && needs_drop((*l).ty) {
                if !takes {
                    fail(b"naming an owned part of a borrowed value is not supported\0".as_ptr(), (*arm).line);
                }
                own_local(l, 1);
            }
            b += 1;
        }
        EXPECT = ex;
        MOVING = mv;
        if ex as usize == 0 && !first && ((*rt).kind == K_STRUCT) {
            EXPECT = rt;
        }
        let t = gen_expr((*arm).b);
        if !diverges((*arm).b) {
            flow_merge(after, nl);
        }
        drop_scope(sl);
        NLOCALS = sl;
        if !is_aggr(t) {
            FRAME_OFF = so;
        }
        if !first && (*rt).kind != K_LIT {
            check_type(rt, t, (*arm).line);
        } else if !first {
            check_type(t, rt, (*arm).line);
        }
        if first {
            rt = t;
            first = false;
        } else if (*rt).kind == K_LIT || (*rt).kind == K_VOID {
            rt = t;
        }
        ends = add_patch(ends, br());
        patch_br(next_arm, CODE_LEN);
        arm = (*arm).next;
    }
    flow_restore(after, nl);
    patch_all(ends, CODE_LEN);
    drop_scope(save_locals);
    NLOCALS = save_locals;
    if !is_aggr(rt) {
        FRAME_OFF = save_off;
    }
    rt
}

static mut RET_SLOT: i64 = 0; // frame offset of the saved hidden result pointer (struct-returning functions)

// x0 = address of the struct to return: copy it to where the caller asked (the saved x8)
unsafe fn ret_copy(t: *mut Type) {
    ldst(3, 1, 1, 29, RET_SLOT);
    copy_agg((*t).size);
    ldst(3, 1, 0, 29, RET_SLOT);
}

// ---- functions and the whole program ----
unsafe fn gen_func(s: *mut Sym) {
    CUR_FN = s;
    (*s).code_off = CODE_LEN;
    patch_all((*s).patches, CODE_LEN);
    NLOCALS = 0;
    FRAME_OFF = 0;
    FRAME_MAX = 0;
    RET_PATCHES = 0 as *mut Patch;
    NLOOP = 0;
    e(0xA9BF7BFD); // stp x29, x30, [sp, #-16]!
    let frame_at = CODE_LEN;
    e(0xD2800010); // movz x16, #lo   (patched)
    e(0xF2A00010); // movk x16, #hi, lsl 16
    e(0xCB3063FF); // sub sp, sp, x16
    e(0x910003FD); // mov x29, sp
    if is_aggr((*s).ret) {
        let rl = alloc_local(b"\0".as_ptr(), TY_U64);
        RET_SLOT = (*rl).off;
        store_ty(TY_U64, 8, 29, (*rl).off);
    }
    // pass 1: store the argument registers (a struct argument arrives as the address of the caller's value)
    let mut i: u32 = 0;
    let mut p = (*s).params;
    while p as usize != 0 {
        if i >= 8 {
            fail(b"too many parameters\0".as_ptr(), (*p).line);
        }
        let pt = if is_aggr((*p).ty) { TY_U64 } else { (*p).ty };
        let l = alloc_local(if is_aggr((*p).ty) { b"\0".as_ptr() } else { (*p).name as *const u8 }, pt);
        (*l).frozen = ((*p).op == 0) as i32;
        store_ty(pt, i, 29, (*l).off);
        (*p).val = (*l).off;
        i += 1;
        p = (*p).next;
    }
    // pass 2: copy struct arguments into locals of their own (by-value semantics)
    p = (*s).params;
    while p as usize != 0 {
        if is_aggr((*p).ty) {
            let l = alloc_local((*p).name, (*p).ty);
            (*l).frozen = ((*p).op == 0) as i32;
            ldst(3, 1, 0, 29, (*p).val);
            add_imm(1, 29, (*l).off);
            copy_agg((*(*p).ty).size);
            own_local(l, 1);
        }
        p = (*p).next;
    }
    EXPECT = (*s).ret;
    if (*(*s).ret).kind == K_VOID {
        EXPECT = 0 as *mut Type;
    }
    MOVING = true;
    let t = gen_expr((*s).node);
    check_type((*s).ret, t, (*(*s).node).line);
    if is_aggr((*s).ret) {
        if is_aggr(t) {
            ret_copy((*s).ret);
        }
    } else if (*t).kind != K_VOID && (*(*s).ret).kind != K_VOID {
        extend((*s).ret);
    }
    drop_scope(0); // the parameters
    patch_all(RET_PATCHES, CODE_LEN);
    let frame = (FRAME_MAX + 15) / 16 * 16;
    put32(frame_at, 0xD2800010 | (((frame & 0xffff) as u32) << 5));
    put32(frame_at + 4, 0xF2A00010 | ((((frame >> 16) & 0xffff) as u32) << 5));
    e(0xD2800010 | (((frame & 0xffff) as u32) << 5));
    e(0xF2A00010 | ((((frame >> 16) & 0xffff) as u32) << 5));
    e(0x8B3063BF); // add sp, x29, x16
    e(0xA8C17BFD); // ldp x29, x30, [sp], #16
    e(0xD65F03C0); // ret
}

unsafe fn is_zero_init(n: *mut Node) -> bool {
    if (*n).kind == N_REPEAT {
        return is_zero_init((*n).a);
    }
    if (*n).kind == N_ALIT {
        let mut p = (*n).a;
        while p as usize != 0 {
            if !is_zero_init(p) {
                return false;
            }
            p = (*p).next;
        }
        return true;
    }
    if (*n).kind == N_SLIT && (*n).name as usize == 0 {
        // a struct of zeros (non-zero struct initialisers are not supported)
        check_all_fields((*(*n).ty).fields, (*n).a, (*n).line);
        let mut f = (*n).a;
        while f as usize != 0 {
            if !is_zero_init((*f).a) {
                return false;
            }
            f = (*f).next;
        }
        return true;
    }
    const_eval(n) == 0
}

// the bytes of a constant value of type t at DATA + off
unsafe fn write_const(off: i64, t: *mut Type, n: *mut Node) {
    if (*n).kind == N_ALIT || (*n).kind == N_REPEAT {
        if (*t).kind != K_ARRAY {
            fail(b"an array value where another type is expected\0".as_ptr(), (*n).line);
        }
        let et = (*t).elem;
        let mut j: i64 = 0;
        let mut item = (*n).a;
        while j < (*t).len && item as usize != 0 {
            write_const(off + j * (*et).size, et, item);
            if (*n).kind == N_ALIT {
                item = (*item).next;
            }
            j += 1;
        }
        return;
    }
    if (*n).kind == N_SLIT && (*n).name as usize == 0 {
        check_all_fields((*t).fields, (*n).a, (*n).line);
        let mut f = (*n).a;
        while f as usize != 0 {
            let fd = find_field(t, (*f).name);
            if fd as usize == 0 {
                fail2(b"no such field\0".as_ptr(), (*f).name, (*f).line);
            }
            write_const(off + (*fd).off, (*fd).ty, (*f).a);
            f = (*f).next;
        }
        return;
    }
    if is_aggr(t) {
        fail(b"unsupported constant value\0".as_ptr(), (*n).line);
    }
    let v = const_eval(n);
    memcpy(DATA.add(off as usize), &v as *const i64 as *const u8, (*t).size as usize);
}

// lays out statics: initialised ones into DATA, zero ones into BSS
unsafe fn layout_statics() {
    let mut i: i64 = 0;
    while i < NSTATICS {
        let s = *STATICS.add(i as usize);
        let t = (*s).ty;
        let init = (*s).init;
        let mut zero = true;
        if init as usize != 0 && !is_zero_init(init) {
            zero = false;
        }
        if zero {
            let al = (*t).align;
            BSS_LEN = (BSS_LEN + al - 1) / al * al;
            (*s).val = BSS_LEN | (1i64 << 40);
            BSS_LEN += (*t).size;
        } else {
            let off = data_alloc((*t).size, (*t).align);
            (*s).val = off;
            write_const(off, t, init);
        }
        i += 1;
    }
}

static mut TEXT_RVA: i64 = 0x1000;
static mut DATA_RVA: i64 = 0;

unsafe fn align_up(v: i64, a: i64) -> i64 {
    (v + a - 1) / a * a
}

// resolves the adrp/add pairs once the section addresses are known
unsafe fn link_data() {
    DATA_RVA = align_up(TEXT_RVA + CODE_LEN, 4096);
    let mut f = FIXUPS;
    let init_end = align_up(DATA_LEN, 16);
    while f as usize != 0 {
        let mut target = DATA_RVA + (*f).off;
        if (*f).bss != 0 {
            target = DATA_RVA + init_end + (*f).off;
        }
        let pc = TEXT_RVA + (*f).at;
        let pages = (target >> 12) - (pc >> 12);
        let w = get32((*f).at);
        let lo = (pages & 3) as u32;
        let hi = ((pages >> 2) & 0x7ffff) as u32;
        put32((*f).at, (w & 0x9F00001F) | (lo << 29) | (hi << 5));
        let w2 = get32((*f).at + 4);
        put32((*f).at + 4, w2 | (((target & 0xfff) as u32) << 10));
        f = (*f).next;
    }
}

unsafe fn gen_program() {
    CODE = zalloc(8 * 1024 * 1024);
    DATA = zalloc(4 * 1024 * 1024);
    LOCALS = zalloc(core::mem::size_of::<Local>() * 4096) as *mut Local;
    layout_statics();
    let mut i: i64 = 0;
    let mut again = true;
    while again {
        // generating code may add functions (new instances) and call methods that were left out
        again = false;
        i = 0;
        while i < NFUNCS {
            let s = *FUNCS.add(i as usize);
            if (*s).defined != 0 && (*s).code_off < 0 && ((*s).lazy == 0 || (*s).patches as usize != 0) {
                gen_func(s);
                again = true;
            }
            i += 1;
        }
    }
    i = 0;
    while i < NFUNCS {
        let s = *FUNCS.add(i as usize);
        if (*s).defined == 0 && (*s).patches as usize != 0 {
            fail2(b"undefined function\0".as_ptr(), (*s).name, 0);
        }
        i += 1;
    }
    link_data();
}
