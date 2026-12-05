// parser.rs - tokens to AST. Recursive descent; items are registered in the symbol table as they are parsed.

static mut FUNCS: *mut *mut Sym = 0 as *mut *mut Sym;
static mut NFUNCS: i64 = 0;
static mut STATICS: *mut *mut Sym = 0 as *mut *mut Sym;
static mut NSTATICS: i64 = 0;
static mut NO_STRUCT: i32 = 0;
static mut CUR_IMPL: *mut Type = 0 as *mut Type; // the type of the impl block being parsed (Self)
static mut LAST_REPR: *mut Type = 0 as *mut Type; // the integer type of the last #[repr(T)] attribute
static mut LAST_PACKED: bool = false; // #[repr(C, packed)]

unsafe fn global_name(n: *mut Node) -> *mut u8 {
    if (*n).full as usize != 0 {
        return (*n).full;
    }
    (*n).name
}

unsafe fn tk() -> *mut Token {
    TOKS.add(TP as usize)
}
unsafe fn kind() -> i32 {
    (*TOKS.add(TP as usize)).kind
}
unsafe fn kind_at(n: i64) -> i32 {
    if TP + n >= NTOKS {
        return T_EOF;
    }
    (*TOKS.add((TP + n) as usize)).kind
}
unsafe fn line() -> i32 {
    (*TOKS.add(TP as usize)).line
}
unsafe fn is_kw(w: *const u8) -> bool {
    let t = tk();
    (*t).kind == T_ID && streq((*t).s, w)
}
unsafe fn is_kw_at(n: i64, w: *const u8) -> bool {
    if TP + n >= NTOKS {
        return false;
    }
    let t = TOKS.add((TP + n) as usize);
    (*t).kind == T_ID && streq((*t).s, w)
}
unsafe fn accept(k: i32) -> bool {
    if kind() == k {
        TP += 1;
        return true;
    }
    false
}
unsafe fn accept_kw(w: *const u8) -> bool {
    if is_kw(w) {
        TP += 1;
        return true;
    }
    false
}
unsafe fn expect(k: i32) {
    if kind() != k {
        if k < 128 {
            let mut m = [0u8; 4];
            m[0] = k as u8;
            fail2(b"expected\0".as_ptr(), m.as_ptr(), line());
        }
        fail(b"unexpected token\0".as_ptr(), line());
    }
    TP += 1;
}
unsafe fn expect_kw(w: *const u8) {
    if !accept_kw(w) {
        fail2(b"expected\0".as_ptr(), w, line());
    }
}
unsafe fn ident() -> *mut u8 {
    if kind() != T_ID {
        fail(b"expected a name\0".as_ptr(), line());
    }
    let s = (*tk()).s;
    TP += 1;
    s
}

unsafe fn new_node(k: i32) -> *mut Node {
    let n = zalloc(core::mem::size_of::<Node>()) as *mut Node;
    (*n).kind = k;
    (*n).line = line();
    n
}

// ---- constant expressions (array lengths, consts, static initialisers) ----
unsafe fn const_eval(n: *mut Node) -> i64 {
    if (*n).kind == N_INT {
        return (*n).val;
    }
    if (*n).kind == N_ID {
        let s = sym_find(global_name(n));
        if s as usize != 0 && (*s).kind == G_CONST {
            return (*s).val;
        }
        fail2(b"not a constant\0".as_ptr(), (*n).name, (*n).line);
    }
    if (*n).kind == N_SIZEOF {
        return (*(*n).ty).size;
    }
    if (*n).kind == N_CAST {
        let v = const_eval((*n).a);
        let t = (*n).ty;
        if (*t).kind == K_INT && (*t).size < 8 {
            let bits = (*t).size * 8;
            let m = (1i64 << bits) - 1;
            let mut r = v & m;
            if (*t).signed != 0 && (r >> (bits - 1)) & 1 != 0 {
                r = r - (1i64 << bits);
            }
            return r;
        }
        return v;
    }
    if (*n).kind == N_UN {
        let v = const_eval((*n).a);
        if (*n).op == O_NEG {
            return 0 - v;
        }
        if (*n).op == O_NOT {
            return !v;
        }
    }
    if (*n).kind == N_BIN {
        let a = const_eval((*n).a);
        let b = const_eval((*n).b);
        let o = (*n).op;
        if o == O_ADD {
            return a + b;
        }
        if o == O_SUB {
            return a - b;
        }
        if o == O_MUL {
            return a * b;
        }
        if o == O_DIV && b != 0 {
            return a / b;
        }
        if o == O_REM && b != 0 {
            return a % b;
        }
        if o == O_AND {
            return a & b;
        }
        if o == O_OR {
            return a | b;
        }
        if o == O_XOR {
            return a ^ b;
        }
        if o == O_SHL {
            return a << b;
        }
        if o == O_SHR {
            return a >> b;
        }
    }
    fail(b"not a constant expression\0".as_ptr(), (*n).line);
    0
}

// ---- types ----
unsafe fn parse_type() -> *mut Type {
    if accept(42) {
        // *mut T / *const T
        if !accept_kw(b"mut\0".as_ptr()) {
            expect_kw(b"const\0".as_ptr());
        }
        return ptr_to(parse_type());
    }
    if accept(T_AND2) {
        return ref_to(ref_to(parse_type()));
    }
    if accept(38) {
        accept_kw(b"mut\0".as_ptr());
        if accept_kw(b"str\0".as_ptr()) {
            return TY_STR;
        }
        if kind() == 91 {
            // &[T] (a slice) or &[T; N] (a pointer to an array)
            TP += 1;
            let et = parse_type();
            if accept(93) {
                return slice_of(et);
            }
            expect(59);
            let n = const_eval(parse_expr());
            expect(93);
            return ref_to(array_of(et, n));
        }
        return ref_to(parse_type());
    }
    if accept(91) {
        let t = parse_type();
        expect(59);
        let n = const_eval(parse_expr());
        expect(93);
        return array_of(t, n);
    }
    if accept(40) {
        if accept(41) {
            return TY_VOID;
        }
        let ts = zalloc(8 * 16) as *mut *mut Type;
        let mut cnt: i64 = 0;
        let mut comma = false;
        while kind() != 41 {
            if cnt >= 16 {
                fail(b"tuple too large\0".as_ptr(), line());
            }
            *ts.add(cnt as usize) = parse_type();
            cnt += 1;
            comma = false;
            if !accept(44) {
                break;
            }
            comma = true;
        }
        expect(41);
        if cnt == 1 && !comma {
            return *ts;
        }
        return tuple_type(ts, cnt);
    }
    if accept(33) {
        return TY_VOID;
    }
    if is_kw(b"unsafe\0".as_ptr()) || is_kw(b"extern\0".as_ptr()) || is_kw(b"fn\0".as_ptr()) {
        return parse_fn_type();
    }
    let mut name = ident();
    while accept(T_COL2) {
        name = join(name, ident());
    }
    let bound = find_binding(GENV, name);
    if bound as usize != 0 && (*bound).ty as usize != 0 {
        return (*bound).ty;
    }
    if streq(name, b"Self\0".as_ptr()) && CUR_IMPL as usize != 0 {
        return CUR_IMPL;
    }
    name = resolve(name);
    let g = find_template(name);
    if g as usize != 0 && (*g).kind != G_FN {
        let ln = line();
        if kind() != 60 {
            // inside its own impl the type may go without arguments
            if CUR_IMPL as usize != 0 && (*CUR_IMPL).tmpl == g {
                return CUR_IMPL;
            }
            fail2(b"missing type arguments for\0".as_ptr(), name, ln);
        }
        TP += 1;
        let env = fresh_env(g);
        let mut b = env;
        while kind() != 62 && kind() != T_SHR {
            if b as usize == 0 {
                fail2(b"too many type arguments for\0".as_ptr(), name, ln);
            }
            (*b).ty = parse_type();
            b = (*b).next;
            if !accept(44) {
                break;
            }
        }
        close_angle();
        // Option<fn(..)> is the function pointer itself, null for None (the layout rustc uses)
        if streq(name, b"Option\0".as_ptr()) && (*env).ty as usize != 0 && (*(*env).ty).is_enum == 6 {
            return (*env).ty;
        }
        return instantiate_type(g, env, ln);
    }
    if streq(name, b"c_void\0".as_ptr()) {
        return TY_U8;
    }
    let t = find_type_name(name);
    if t as usize == 0 {
        fail2(b"unknown type\0".as_ptr(), name, line());
    }
    t
}

// [unsafe] [extern "abi"] fn(name: T, U) -> R
unsafe fn parse_fn_type() -> *mut Type {
    accept_kw(b"unsafe\0".as_ptr());
    if accept_kw(b"extern\0".as_ptr()) && kind() == T_STR {
        TP += 1;
    }
    expect_kw(b"fn\0".as_ptr());
    expect(40);
    let t = new_type(K_PTR, 8, 0);
    (*t).elem = TY_VOID;
    (*t).is_enum = 6;
    let mut last = 0 as *mut Node;
    while kind() != 41 {
        if kind() == T_ID && kind_at(1) == 58 {
            TP += 2;
        }
        let p = new_node(N_PARAM);
        (*p).ty = parse_type();
        if last as usize == 0 {
            (*t).params = p;
        } else {
            (*last).next = p;
        }
        last = p;
        if !accept(44) {
            break;
        }
    }
    expect(41);
    if accept(T_ARROW) {
        (*t).elem = parse_type();
    }
    t
}

// ---- expressions ----
unsafe fn binop_of(k: i32) -> i32 {
    if k == 43 {
        return O_ADD;
    }
    if k == 45 {
        return O_SUB;
    }
    if k == 42 {
        return O_MUL;
    }
    if k == 47 {
        return O_DIV;
    }
    if k == 37 {
        return O_REM;
    }
    if k == 38 {
        return O_AND;
    }
    if k == 124 {
        return O_OR;
    }
    if k == 94 {
        return O_XOR;
    }
    if k == T_SHL {
        return O_SHL;
    }
    if k == T_SHR {
        return O_SHR;
    }
    if k == T_EQ2 {
        return O_EQ;
    }
    if k == T_NE {
        return O_NE;
    }
    if k == 60 {
        return O_LT;
    }
    if k == T_LE {
        return O_LE;
    }
    if k == 62 {
        return O_GT;
    }
    if k == T_GE {
        return O_GE;
    }
    0
}

unsafe fn prec_of(k: i32) -> i32 {
    if k == T_OR2 {
        return 1;
    }
    if k == T_AND2 {
        return 2;
    }
    if k == T_EQ2 || k == T_NE || k == 60 || k == 62 || k == T_LE || k == T_GE {
        return 3;
    }
    if k == 124 {
        return 4;
    }
    if k == 94 {
        return 5;
    }
    if k == 38 {
        return 6;
    }
    if k == T_SHL || k == T_SHR {
        return 7;
    }
    if k == 43 || k == 45 {
        return 8;
    }
    if k == 42 || k == 47 || k == 37 {
        return 9;
    }
    0
}

unsafe fn assign_op_of(k: i32) -> i32 {
    if k == T_PLUSEQ {
        return O_ADD;
    }
    if k == T_MINUSEQ {
        return O_SUB;
    }
    if k == T_STAREQ {
        return O_MUL;
    }
    if k == T_SLASHEQ {
        return O_DIV;
    }
    if k == T_PERCEQ {
        return O_REM;
    }
    if k == T_ANDEQ {
        return O_AND;
    }
    if k == T_OREQ {
        return O_OR;
    }
    if k == T_XOREQ {
        return O_XOR;
    }
    if k == T_SHLEQ {
        return O_SHL;
    }
    if k == T_SHREQ {
        return O_SHR;
    }
    0
}

unsafe fn parse_expr() -> *mut Node {
    let l = parse_binary(1);
    let k = kind();
    if k == 61 {
        let n = new_node(N_ASSIGN);
        TP += 1;
        (*n).a = l;
        (*n).b = parse_expr();
        return n;
    }
    let o = assign_op_of(k);
    if o != 0 {
        let n = new_node(N_ASSIGN);
        TP += 1;
        (*n).op = o;
        (*n).a = l;
        (*n).b = parse_expr();
        return n;
    }
    l
}

unsafe fn parse_binary(minp: i32) -> *mut Node {
    let mut l = parse_unary();
    loop {
        let k = kind();
        let p = prec_of(k);
        if p == 0 || p < minp {
            break;
        }
        let n = new_node(N_BIN);
        TP += 1;
        let r = parse_binary(p + 1);
        if k == T_AND2 {
            (*n).kind = N_AND;
        } else if k == T_OR2 {
            (*n).kind = N_OR;
        } else {
            (*n).op = binop_of(k);
        }
        (*n).a = l;
        (*n).b = r;
        l = n;
    }
    l
}

unsafe fn parse_unary() -> *mut Node {
    let mut e = parse_prefix();
    while is_kw(b"as\0".as_ptr()) {
        let n = new_node(N_CAST);
        TP += 1;
        (*n).a = e;
        (*n).ty = parse_type();
        e = n;
    }
    e
}

unsafe fn parse_prefix() -> *mut Node {
    let k = kind();
    if k == 45 {
        let n = new_node(N_UN);
        TP += 1;
        (*n).op = O_NEG;
        (*n).a = parse_prefix();
        if (*(*n).a).kind == N_INT {
            (*(*n).a).val = 0 - (*(*n).a).val;
            return (*n).a;
        }
        return n;
    }
    if k == 124 || k == T_OR2 {
        return parse_closure();
    }
    if is_kw(b"move\0".as_ptr()) && (kind_at(1) == 124 || kind_at(1) == T_OR2) {
        TP += 1;
        return parse_closure();
    }
    if k == 33 {
        let n = new_node(N_UN);
        TP += 1;
        (*n).op = O_NOT;
        (*n).a = parse_prefix();
        return n;
    }
    if k == 42 {
        let n = new_node(N_UN);
        TP += 1;
        (*n).op = O_DEREF;
        (*n).a = parse_prefix();
        return n;
    }
    if k == 38 || k == T_AND2 {
        let n = new_node(N_UN);
        TP += 1;
        (*n).op = O_ADDR;
        accept_kw(b"mut\0".as_ptr());
        (*n).a = parse_prefix();
        if k == T_AND2 {
            let m = new_node(N_UN);
            (*m).op = O_ADDR;
            (*m).a = n;
            return m;
        }
        return n;
    }
    parse_postfix()
}

unsafe fn parse_args(first: *mut *mut Node) {
    // after '(' : comma separated expressions up to ')'
    let mut last = 0 as *mut Node;
    while kind() != 41 {
        let mut a = parse_expr();
        if kind() == T_DOT2 {
            // a range argument: s.copy_within(a..b, at)
            let r = new_node(N_RANGE);
            TP += 1;
            (*r).a = a;
            (*r).b = parse_expr();
            a = r;
        }
        if last as usize == 0 {
            *first = a;
        } else {
            (*last).next = a;
        }
        last = a;
        if !accept(44) {
            break;
        }
    }
    expect(41);
}

unsafe fn parse_postfix() -> *mut Node {
    let mut e = parse_primary();
    loop {
        let k = kind();
        if k == 46 {
            TP += 1;
            let mut name = 0 as *mut u8;
            if kind() == T_INT {
                name = zalloc(24);
                let mut v = (*tk()).val;
                let mut digits: usize = 0;
                let mut tmp = [0u8; 24];
                if v == 0 {
                    tmp[0] = 48;
                    digits = 1;
                }
                while v > 0 {
                    tmp[digits] = 48 + (v % 10) as u8;
                    v = v / 10;
                    digits += 1;
                }
                let mut k: usize = 0;
                while k < digits {
                    *name.add(k) = tmp[digits - 1 - k];
                    k += 1;
                }
                TP += 1;
            } else {
                name = ident();
            }
            if kind() == 40 || kind() == T_COL2 {
                let n = new_node(N_MCALL);
                (*n).name = name;
                (*n).a = e;
                if streq(name, b"collect\0".as_ptr()) && kind() == T_COL2 {
                    TP = angle_end(TP + 1); // the element type is the chain's
                }
                if accept(T_COL2) {
                    // turbofish: .cast::<T>()
                    expect(60);
                    (*n).ty = parse_type();
                    close_angle();
                }
                expect(40);
                parse_args(&mut (*n).b);
                e = n;
            } else {
                let n = new_node(N_FIELD);
                (*n).name = name;
                (*n).a = e;
                e = n;
            }
        } else if k == 63 {
            let n = new_node(N_TRY);
            TP += 1;
            (*n).a = e;
            e = n;
        } else if k == 40 {
            let n = new_node(N_ICALL);
            TP += 1;
            (*n).a = e;
            parse_args(&mut (*n).b);
            e = n;
        } else if k == 91 {
            let n = new_node(N_INDEX);
            TP += 1;
            (*n).a = e;
            let save = NO_STRUCT;
            NO_STRUCT = 0;
            let mut lo = 0 as *mut Node;
            if kind() != T_DOT2 && kind() != T_DOTEQ {
                lo = parse_expr();
            }
            if kind() == T_DOT2 || kind() == T_DOTEQ {
                let r = new_node(N_RANGE);
                if kind() == T_DOTEQ {
                    (*r).val = 1;
                }
                TP += 1;
                (*r).a = lo;
                if kind() != 93 {
                    (*r).b = parse_expr();
                }
                (*n).b = r;
            } else {
                (*n).b = lo;
            }
            NO_STRUCT = save;
            expect(93);
            e = n;
        } else {
            break;
        }
    }
    e
}

unsafe fn parse_block() -> *mut Node {
    let b = new_node(N_BLOCK);
    expect(123);
    let save = NO_STRUCT;
    NO_STRUCT = 0;
    let mut last = 0 as *mut Node;
    while kind() != 125 {
        if kind() == T_EOF {
            fail(b"unexpected end of file in block\0".as_ptr(), line());
        }
        if accept(59) {
            continue;
        }
        let s = parse_stmt();
        if s as usize == 0 {
            continue;
        }
        if last as usize == 0 {
            (*b).a = s;
        } else {
            (*last).next = s;
        }
        last = s;
    }
    expect(125);
    NO_STRUCT = save;
    b
}

unsafe fn is_blocklike() -> bool {
    let k = kind();
    k == 123 || is_kw(b"if\0".as_ptr()) || is_kw(b"match\0".as_ptr()) || is_kw(b"while\0".as_ptr()) || is_kw(b"loop\0".as_ptr()) || is_kw(b"for\0".as_ptr()) || is_kw(b"unsafe\0".as_ptr())
}

unsafe fn parse_stmt() -> *mut Node {
    if is_kw(b"let\0".as_ptr()) && kind_at(1) == 40 {
        let n = new_node(N_LETT);
        TP += 2;
        let mut last = 0 as *mut Node;
        while kind() != 41 {
            let m = accept_kw(b"mut\0".as_ptr());
            let v = new_node(N_ID);
            if m {
                (*v).op = 1;
            }
            (*v).name = ident();
            if last as usize == 0 {
                (*n).a = v;
            } else {
                (*last).next = v;
            }
            last = v;
            if !accept(44) {
                break;
            }
        }
        expect(41);
        if accept(58) {
            (*n).ty = parse_type();
        }
        expect(61);
        (*n).c = parse_expr();
        expect(59);
        return n;
    }
    if is_kw(b"let\0".as_ptr()) && kind_at(1) == T_ID && (kind_at(2) == 40 || kind_at(2) == T_COL2) {
        // let P(x) = e else { .. };  ==>  let x = match e { P(x) => x, _ => { .. } };
        TP += 1;
        let m = new_node(N_MATCH);
        let arm1 = new_node(N_ARM);
        let pat = parse_pattern();
        let bound = (*pat).a;
        if (*pat).op != P_VARIANT || bound as usize == 0 || (*bound).next as usize != 0 || (*bound).op != P_NAME {
            fail(b"`let ... else` is supported for a variant that binds one name, like Some(x)\0".as_ptr(), line());
        }
        (*arm1).a = pat;
        let id = new_node(N_ID);
        (*id).name = (*bound).name;
        (*id).full = (*bound).full;
        (*arm1).b = id;
        expect(61);
        (*m).a = parse_expr();
        if !accept_kw(b"else\0".as_ptr()) {
            fail(b"this `let` pattern needs an `else`\0".as_ptr(), line());
        }
        let arm2 = new_node(N_ARM);
        let w = new_node(N_PAT);
        (*w).op = P_WILD;
        (*arm2).a = w;
        (*arm2).b = parse_block();
        (*arm1).next = arm2;
        (*m).b = arm1;
        expect(59);
        let n = new_node(N_LET);
        (*n).name = (*bound).name;
        (*n).a = m;
        return n;
    }
    if is_kw(b"let\0".as_ptr()) {
        let n = new_node(N_LET);
        TP += 1;
        if accept_kw(b"mut\0".as_ptr()) {
            (*n).op = 1;
        }
        (*n).name = ident();
        if accept(58) {
            (*n).ty = parse_type();
        }
        if accept(61) {
            (*n).a = parse_expr();
        }
        expect(59);
        return n;
    }
    if is_kw(b"const\0".as_ptr()) || is_kw(b"static\0".as_ptr()) || is_kw(b"fn\0".as_ptr()) || is_kw(b"struct\0".as_ptr()) {
        parse_item();
        return 0 as *mut Node;
    }
    let n = new_node(N_EXPR);
    if is_blocklike() {
        (*n).a = parse_primary();
        if accept(59) {
            return n;
        }
        if kind() == 125 {
            (*n).val = 1; // the value of the block
        }
        return n;
    }
    (*n).a = parse_expr();
    if accept(59) {
        return n;
    }
    if kind() == 125 {
        (*n).val = 1;
        return n;
    }
    fail(b"expected ';'\0".as_ptr(), line());
    n
}

unsafe fn parse_cond() -> *mut Node {
    let save = NO_STRUCT;
    NO_STRUCT = 1;
    let c = parse_expr();
    NO_STRUCT = save;
    c
}

unsafe fn parse_pattern() -> *mut Node {
    let n = new_node(N_PAT);
    if kind() == T_ID && streq((*tk()).s, b"_\0".as_ptr()) {
        TP += 1;
        (*n).op = P_WILD;
        return n;
    }
    if kind() == 40 && kind_at(1) == 41 {
        TP += 2;
        (*n).op = P_WILD; // `()` has one value
        return n;
    }
    if kind() == T_STR && (*tk()).val != 0 {
        (*n).op = P_STR;
        (*n).name = (*tk()).s;
        (*n).val = (*tk()).len;
        TP += 1;
        return n;
    }
    if kind() == T_INT || kind() == 45 {
        let e = parse_unary();
        (*n).op = P_VAL;
        (*n).val = const_eval(e);
        if (*e).kind == N_INT {
            (*n).ty = (*e).ty; // b'x' and 5u8 are typed
        }
        if kind() == T_DOTEQ || kind() == T_DOT2 {
            let incl = kind() == T_DOTEQ;
            TP += 1;
            let hi = const_eval(parse_unary());
            (*n).op = P_RANGE;
            (*n).val2 = if incl { hi } else { hi - 1 };
        }
        return n;
    }
    if is_kw(b"true\0".as_ptr()) || is_kw(b"false\0".as_ptr()) {
        (*n).op = P_VAL;
        if is_kw(b"true\0".as_ptr()) {
            (*n).val = 1;
        }
        (*n).ty = TY_BOOL;
        TP += 1;
        return n;
    }
    let name = ident();
    let mut path = name;
    let mut segs = 1;
    while accept(T_COL2) {
        path = join(path, ident());
        segs += 1;
    }
    (*n).full = path_name(path);
    (*n).name = if segs == 1 { name } else { (*n).full };
    (*n).op = P_NAME;
    if kind() == 40 || kind() == 123 {
        // E::V(p, q) or E::V { a, b: p, .. }
        let named = kind() == 123;
        TP += 1;
        let close = if named { 125 } else { 41 };
        (*n).op = P_VARIANT;
        let mut plast = 0 as *mut Node;
        let mut idx: i64 = 0;
        while kind() != close {
            if kind() == T_DOT2 {
                TP += 1;
                break;
            }
            let mut sp = 0 as *mut Node;
            if named {
                let fname = ident();
                if accept(58) {
                    sp = parse_pattern();
                } else {
                    sp = new_node(N_PAT);
                    (*sp).op = P_NAME;
                    (*sp).name = fname;
                }
                let fid = new_node(N_ID);
                (*fid).name = fname;
                (*sp).c = fid;
            } else {
                sp = parse_pattern();
            }
            if plast as usize == 0 {
                (*n).a = sp;
            } else {
                (*plast).next = sp;
            }
            plast = sp;
            idx += 1;
            if !accept(44) {
                break;
            }
        }
        expect(close);
    }
    n
}

// the item a path names; `Self::x` is an item of the type being implemented
unsafe fn path_name(path: *mut u8) -> *mut u8 {
    if CUR_IMPL as usize != 0 && *path == 83 && *path.add(1) == 101 && *path.add(2) == 108 && *path.add(3) == 102 {
        if *path.add(4) == 0 {
            return impl_name(CUR_IMPL);
        }
        if *path.add(4) == 58 {
            return join(impl_name(CUR_IMPL), path.add(6));
        }
    }
    // `T::x` inside a generic item is an item of the type T stands for
    let n = strlen(path);
    let mut i: usize = 0;
    while i < n && *path.add(i) != 58 {
        i += 1;
    }
    if i < n {
        let b = find_binding(GENV, str_dup_n(path, i));
        if b as usize != 0 && (*b).ty as usize != 0 {
            return join(impl_name((*b).ty), path.add(i + 2));
        }
    }
    resolve(path)
}

unsafe fn parse_primary() -> *mut Node {
    let k = kind();
    if k == T_INT {
        let n = new_node(N_INT);
        (*n).val = (*tk()).val;
        (*n).ty = (*tk()).ty;
        TP += 1;
        return n;
    }
    if k == T_STR {
        let n = new_node(N_STR);
        (*n).name = (*tk()).s;
        (*n).val = (*tk()).len;
        (*n).op = (*tk()).val as i32;
        TP += 1;
        return n;
    }
    if k == 40 {
        TP += 1;
        if accept(41) {
            return new_node(N_UNIT);
        }
        let save = NO_STRUCT;
        NO_STRUCT = 0;
        let e = parse_expr();
        if kind() == T_DOT2 || kind() == T_DOTEQ {
            // (a..b), to be iterated
            let r = new_node(N_RANGE);
            if kind() == T_DOTEQ {
                (*r).val = 1;
            }
            TP += 1;
            (*r).a = e;
            (*r).b = parse_expr();
            NO_STRUCT = save;
            expect(41);
            return r;
        }
        if kind() == 44 {
            // a tuple: (a, b, ...)
            let tn = new_node(N_TUPLE);
            (*tn).a = e;
            let mut last = e;
            let mut cnt: i64 = 1;
            while accept(44) {
                if kind() == 41 {
                    break;
                }
                let x = parse_expr();
                (*last).next = x;
                last = x;
                cnt += 1;
            }
            (*tn).val = cnt;
            NO_STRUCT = save;
            expect(41);
            return tn;
        }
        NO_STRUCT = save;
        expect(41);
        return e;
    }
    if k == 123 {
        return parse_block();
    }
    if k == 91 {
        // [a, b, c] or [value; N]
        TP += 1;
        let n = new_node(N_ALIT);
        if accept(93) {
            return n; // []
        }
        let first = parse_expr();
        if accept(59) {
            (*n).kind = N_REPEAT;
            (*n).a = first;
            (*n).val = const_eval(parse_expr());
            expect(93);
            return n;
        }
        (*n).a = first;
        let mut last = first;
        let mut cnt = 1;
        while accept(44) {
            if kind() == 93 {
                break;
            }
            let e = parse_expr();
            (*last).next = e;
            last = e;
            cnt += 1;
        }
        expect(93);
        (*n).val = cnt;
        return n;
    }
    if k != T_ID {
        fail(b"unexpected token in expression\0".as_ptr(), line());
    }
    // keywords
    if accept_kw(b"true\0".as_ptr()) {
        let n = new_node(N_INT);
        (*n).val = 1;
        (*n).ty = TY_BOOL;
        return n;
    }
    if accept_kw(b"false\0".as_ptr()) {
        let n = new_node(N_INT);
        (*n).ty = TY_BOOL;
        return n;
    }
    if accept_kw(b"unsafe\0".as_ptr()) {
        return parse_block();
    }
    if is_kw(b"if\0".as_ptr()) && is_kw_at(1, b"let\0".as_ptr()) {
        // if let P = e { a } else { b }  ==>  match e { P => { a } _ => { b } }
        TP += 2;
        let m = new_node(N_MATCH);
        let arm1 = new_node(N_ARM);
        (*arm1).a = parse_pattern();
        expect(61);
        (*m).a = parse_cond();
        (*arm1).b = parse_block();
        let arm2 = new_node(N_ARM);
        let w = new_node(N_PAT);
        (*w).op = P_WILD;
        (*arm2).a = w;
        if accept_kw(b"else\0".as_ptr()) {
            if is_kw(b"if\0".as_ptr()) {
                (*arm2).b = parse_primary();
            } else {
                (*arm2).b = parse_block();
            }
        } else {
            (*arm2).b = new_node(N_BLOCK);
        }
        (*arm1).next = arm2;
        (*m).b = arm1;
        return m;
    }
    if is_kw(b"while\0".as_ptr()) && is_kw_at(1, b"let\0".as_ptr()) {
        // while let P = e { body }  ==>  loop { match e { P => { body } _ => break } }
        TP += 2;
        let lp = new_node(N_LOOP);
        let blk = new_node(N_BLOCK);
        let st = new_node(N_EXPR);
        let m = new_node(N_MATCH);
        let arm1 = new_node(N_ARM);
        (*arm1).a = parse_pattern();
        expect(61);
        (*m).a = parse_cond();
        (*arm1).b = parse_block();
        let arm2 = new_node(N_ARM);
        let w = new_node(N_PAT);
        (*w).op = P_WILD;
        (*arm2).a = w;
        (*arm2).b = new_node(N_BREAK);
        (*arm1).next = arm2;
        (*m).b = arm1;
        (*st).a = m;
        (*blk).a = st;
        (*lp).b = blk;
        return lp;
    }
    if accept_kw(b"if\0".as_ptr()) {
        let n = new_node(N_IF);
        (*n).a = parse_cond();
        (*n).b = parse_block();
        if accept_kw(b"else\0".as_ptr()) {
            if is_kw(b"if\0".as_ptr()) {
                (*n).c = parse_primary();
            } else {
                (*n).c = parse_block();
            }
        }
        return n;
    }
    if accept_kw(b"while\0".as_ptr()) {
        let n = new_node(N_WHILE);
        (*n).a = parse_cond();
        (*n).b = parse_block();
        return n;
    }
    if accept_kw(b"loop\0".as_ptr()) {
        let n = new_node(N_LOOP);
        (*n).b = parse_block();
        return n;
    }
    if accept_kw(b"for\0".as_ptr()) {
        let n = new_node(N_FOR);
        if accept(38) {
            (*n).op = 1; // for &x in ...: x is a copy of the element
        }
        if kind() == 40 {
            (*n).ty = 0 as *mut Type;
            let pat = parse_binding();
            (*n).next = 0 as *mut Node;
            (*n).full = pat as *mut u8; // a tuple pattern (N_FOR only)
            (*n).name = str_dup(b"\0".as_ptr());
        } else {
            (*n).name = ident();
        }
        expect_kw(b"in\0".as_ptr());
        let save = NO_STRUCT;
        NO_STRUCT = 1;
        (*n).a = parse_binary(1);
        if accept(T_DOTEQ) {
            (*n).val = 1;
            (*n).c = parse_binary(1);
        } else if accept(T_DOT2) {
            (*n).c = parse_binary(1);
        }
        NO_STRUCT = save;
        (*n).b = parse_block();
        return n;
    }
    if accept_kw(b"match\0".as_ptr()) {
        let n = new_node(N_MATCH);
        (*n).a = parse_cond();
        expect(123);
        let mut last = 0 as *mut Node;
        while kind() != 125 {
            let arm = new_node(N_ARM);
            let mut plast = 0 as *mut Node;
            accept(124);
            loop {
                let p = parse_pattern();
                if plast as usize == 0 {
                    (*arm).a = p;
                } else {
                    (*plast).next = p;
                }
                plast = p;
                if !accept(124) {
                    break;
                }
            }
            if accept_kw(b"if\0".as_ptr()) {
                (*arm).c = parse_expr(); // the guard
            }
            expect(T_FAT);
            (*arm).b = parse_expr();
            if last as usize == 0 {
                (*n).b = arm;
            } else {
                (*last).next = arm;
            }
            last = arm;
            if !accept(44) {
                if kind() != 125 && (*(*arm).b).kind != N_BLOCK {
                    fail(b"expected ',' after match arm\0".as_ptr(), line());
                }
            }
        }
        expect(125);
        return n;
    }
    if accept_kw(b"return\0".as_ptr()) {
        let n = new_node(N_RETURN);
        if kind() != 59 && kind() != 125 {
            (*n).a = parse_expr();
        }
        return n;
    }
    if accept_kw(b"break\0".as_ptr()) {
        return new_node(N_BREAK);
    }
    if accept_kw(b"continue\0".as_ptr()) {
        return new_node(N_CONT);
    }
    if is_macro() {
        return parse_macro();
    }
    // path: a::b::c, optional turbofish, call or struct literal
    let ln = line();
    let name = ident();
    let mut path = name;
    let mut segs = 1;
    let mut ty = 0 as *mut Type;
    while kind() == T_COL2 {
        TP += 1;
        if kind() == 60 {
            TP += 1;
            ty = parse_type();
            close_angle();
        } else {
            path = join(path, ident());
            segs += 1;
        }
    }
    if streq(path, b"usize::BITS\0".as_ptr()) {
        let n = new_node(N_INT);
        (*n).val = 64;
        (*n).ty = TY_U32;
        return n;
    }
    let mut full = path_name(path);
    // `Self` and a generic type's own name in its impl mean this instance
    if CUR_IMPL as usize != 0 && (*CUR_IMPL).tmpl as usize != 0 && streq(full, (*(*CUR_IMPL).tmpl).name) {
        full = (*CUR_IMPL).name;
    }
    let short = if segs == 1 { name } else { full };
    if streq(full, b"size_of\0".as_ptr()) && ty as usize != 0 {
        let n = new_node(N_SIZEOF);
        (*n).ty = ty;
        expect(40);
        expect(41);
        return n;
    }
    if kind() == 40 {
        let n = new_node(N_CALL);
        (*n).name = short;
        (*n).full = full;
        (*n).line = ln;
        (*n).ty = ty;
        TP += 1;
        parse_args(&mut (*n).a);
        return n;
    }
    if kind() == 123 && NO_STRUCT == 0 {
        let st = find_type_name(full);
        let vs = sym_find(full);
        let mut g = find_template(full);
        if CUR_IMPL as usize != 0 && (*CUR_IMPL).tmpl as usize != 0 && find_template(full) == (*CUR_IMPL).tmpl {
            g = (*CUR_IMPL).tmpl;
        }
        let generic = g as usize != 0 && (*g).kind == G_STRUCT;
        if (st as usize != 0 && (*st).kind == K_STRUCT) || (vs as usize != 0 && (*vs).kind == G_VARIANT) || generic {
            let n = new_node(N_SLIT);
            (*n).ty = st;
            if generic && (st as usize == 0) {
                (*n).full = full; // the expected type says which instance
            }
            if vs as usize != 0 && (*vs).kind == G_VARIANT {
                (*n).ty = (*vs).ty;
                (*n).name = full;
            }
            TP += 1;
            let mut last = 0 as *mut Node;
            while kind() != 125 {
                let f = new_node(N_FINIT);
                (*f).name = ident();
                if accept(58) {
                    (*f).a = parse_expr();
                } else {
                    let v = new_node(N_ID);
                    (*v).name = (*f).name;
                    (*v).full = resolve((*f).name);
                    (*f).a = v;
                }
                if last as usize == 0 {
                    (*n).a = f;
                } else {
                    (*last).next = f;
                }
                last = f;
                if !accept(44) {
                    break;
                }
            }
            expect(125);
            return n;
        }
    }
    let n = new_node(N_ID);
    (*n).name = short;
    (*n).full = full;
    (*n).line = ln;
    n
}

// ---- items ----
unsafe fn skip_attr() {
    // # [ ... ] or # ! [ ... ]
    expect(35);
    accept(33);
    expect(91);
    let mut depth = 1;
    while depth > 0 {
        if kind() == T_EOF {
            fail(b"unterminated attribute\0".as_ptr(), line());
        }
        if kind() == T_ID && streq((*tk()).s, b"repr\0".as_ptr()) && kind_at(1) == 40 && kind_at(2) == T_ID {
            let rt = find_type_name((*TOKS.add((TP + 2) as usize)).s);
            if rt as usize != 0 && (*rt).kind == K_INT {
                LAST_REPR = rt;
            }
        }
        if is_kw(b"packed\0".as_ptr()) {
            LAST_PACKED = true;
        }
        if kind() == 91 {
            depth += 1;
        }
        if kind() == 93 {
            depth -= 1;
        }
        TP += 1;
    }
}

unsafe fn add_func(s: *mut Sym) {
    if FUNCS as usize == 0 {
        FUNCS = zalloc(8 * 4096) as *mut *mut Sym;
    }
    if NFUNCS >= 4096 {
        fail(b"too many functions\0".as_ptr(), 0);
    }
    *FUNCS.add(NFUNCS as usize) = s;
    NFUNCS += 1;
}

unsafe fn parse_fn(is_extern: bool) {
    expect_kw(b"fn\0".as_ptr());
    let ln = line();
    let mut name = ident();
    let instance = INSTANCE;
    INSTANCE = 0 as *mut u8;
    if kind() == 60 {
        TP = angle_end(TP);
    }
    if instance as usize != 0 {
        name = instance;
    } else if CUR_IMPL as usize != 0 {
        name = str_cat(str_cat(impl_name(CUR_IMPL), b"::\0".as_ptr()), name);
    } else if !is_extern {
        name = qualify(name);
    }
    expect(40);
    let mut params = 0 as *mut Node;
    let mut last = 0 as *mut Node;
    while kind() != 41 {
        let p = new_node(N_PARAM);
        if CUR_IMPL as usize != 0 && (is_kw(b"self\0".as_ptr()) || (is_kw(b"mut\0".as_ptr()) && is_kw_at(1, b"self\0".as_ptr())) || (kind() == 38 && (is_kw_at(1, b"self\0".as_ptr()) || (is_kw_at(1, b"mut\0".as_ptr()) && is_kw_at(2, b"self\0".as_ptr()))))) {
            let by_ref = accept(38);
            if accept_kw(b"mut\0".as_ptr()) && !by_ref {
                (*p).op = 1;
            }
            TP += 1;
            (*p).name = b"self\0".as_ptr() as *mut u8;
            (*p).ty = if by_ref { ref_to(CUR_IMPL) } else { CUR_IMPL };
            params = p;
            last = p;
            if !accept(44) {
                break;
            }
            continue;
        }
        if accept_kw(b"mut\0".as_ptr()) {
            (*p).op = 1;
        }
        (*p).name = ident();
        expect(58);
        (*p).ty = parse_type();
        if last as usize == 0 {
            params = p;
        } else {
            (*last).next = p;
        }
        last = p;
        if !accept(44) {
            break;
        }
    }
    expect(41);
    let mut ret = TY_VOID;
    if accept(T_ARROW) {
        ret = parse_type();
    }
    if is_kw(b"where\0".as_ptr()) {
        while kind() != 123 && kind() != 59 {
            TP += 1;
        }
    }
    let mut s = sym_find(name);
    if s as usize == 0 {
        s = sym_new(name, G_FUNC);
        add_func(s);
    } else if (*s).kind != G_FUNC {
        fail2(b"name already used\0".as_ptr(), name, ln);
    }
    if kind() != 123 && (*s).defined != 0 {
        // a declaration of something already defined (the runtime's functions): keep the definition
        expect(59);
        return;
    }
    (*s).params = params;
    (*s).ret = ret;
    if kind() == 123 {
        if (*s).defined != 0 {
            fail2(b"function defined twice\0".as_ptr(), name, ln);
        }
        (*s).defined = 1;
        (*s).node = parse_block();
    } else {
        expect(59);
        (*s).extern_fn = 1;
    }
}

// a value of a struct needs its size, so the struct has to be defined first
unsafe fn check_complete(t: *mut Type, ln: i32) {
    if (*t).kind == K_ARRAY {
        check_complete((*t).elem, ln);
    } else if (*t).kind == K_STRUCT && (*t).done == 0 && (*t).name as usize != 0 {
        fail2(b"used by value before it is defined\0".as_ptr(), (*t).name, ln);
    }
}

unsafe fn skip_pub() {
    if accept_kw(b"pub\0".as_ptr()) && kind() == 40 {
        while kind() != 41 {
            TP += 1;
        }
        TP += 1;
    }
}

// the name of the struct or enum being parsed, past its `<..>`
unsafe fn item_name() -> *mut u8 {
    let mut name = qualify(ident());
    if kind() == 60 {
        TP = angle_end(TP);
    }
    if INSTANCE as usize != 0 {
        name = INSTANCE;
        INSTANCE = 0 as *mut u8;
    }
    if is_kw(b"where\0".as_ptr()) {
        while kind() != 123 && kind() != 59 {
            TP += 1;
        }
    }
    name
}

unsafe fn parse_struct() {
    expect_kw(b"struct\0".as_ptr());
    let name = item_name();
    let packed = LAST_PACKED;
    LAST_PACKED = false;
    let mut t = find_type_name(name);
    if t as usize == 0 {
        t = new_type(K_STRUCT, 0, 0);
        (*t).name = str_dup(name);
        (*t).next = TYPES;
        TYPES = t;
    }
    if accept(59) {
        return;
    }
    if accept(40) {
        // struct P(T, U);  fields "0", "1"; P(a, b) builds one
        let ts = zalloc(8 * 16) as *mut *mut Type;
        let mut cnt: i64 = 0;
        while kind() != 41 {
            accept_kw(b"pub\0".as_ptr());
            *ts.add(cnt as usize) = parse_type();
            cnt += 1;
            if !accept(44) {
                break;
            }
        }
        expect(41);
        expect(59);
        let tt = tuple_type(ts, cnt);
        (*t).fields = (*tt).fields;
        (*t).size = (*tt).size;
        (*t).align = (*tt).align;
        (*t).done = 1;
        (*t).is_enum = 3;
        return;
    }
    expect(123);
    let mut off: i64 = 0;
    let mut al: i64 = 1;
    let mut last = 0 as *mut Field;
    while kind() != 125 {
        while kind() == 35 {
            skip_attr();
        }
        skip_pub();
        let f = zalloc(core::mem::size_of::<Field>()) as *mut Field;
        (*f).name = ident();
        expect(58);
        (*f).ty = parse_type();
        check_complete((*f).ty, line());
        let a = if packed { 1 } else { (*(*f).ty).align };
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
        if !accept(44) {
            break;
        }
    }
    expect(125);
    (*t).size = (off + al - 1) / al * al;
    (*t).align = al;
    (*t).done = 1;
}

unsafe fn parse_enum() {
    expect_kw(b"enum\0".as_ptr());
    let name = item_name();
    let t = find_type_name(name);
    if LAST_REPR as usize != 0 {
        (*t).size = (*LAST_REPR).size;
        (*t).align = (*LAST_REPR).size;
        (*t).signed = (*LAST_REPR).signed;
    }
    LAST_REPR = 0 as *mut Type;
    expect(123);
    let mut next: i64 = 0;
    let mut tag: i64 = 0;
    let mut maxsz: i64 = 0;
    let mut maxal: i64 = 1;
    let mut has_data = false;
    while kind() != 125 {
        while kind() == 35 {
            skip_attr();
        }
        let vname = ident();
        let full = str_cat(str_cat(name, b"::\0".as_ptr()), vname);
        if kind() == 40 || kind() == 123 {
            // a variant with data: tuple (T, U) or struct { a: T }
            has_data = true;
            let named = kind() == 123;
            TP += 1;
            let close = if named { 125 } else { 41 };
            let s = sym_new(full, G_VARIANT);
            (*s).ty = t;
            (*s).val = tag;
            let mut off: i64 = 0;
            let mut last = 0 as *mut Field;
            let mut idx: i64 = 0;
            while kind() != close {
                let f = zalloc(core::mem::size_of::<Field>()) as *mut Field;
                if named {
                    (*f).name = ident();
                    expect(58);
                } else {
                    (*f).name = zalloc(8);
                    *(*f).name = 48 + idx as u8;
                }
                (*f).ty = parse_type();
                check_complete((*f).ty, line());
                let a = (*(*f).ty).align;
                off = (off + a - 1) / a * a;
                (*f).off = off;
                off += (*(*f).ty).size;
                if a > maxal {
                    maxal = a;
                }
                if last as usize == 0 {
                    (*s).fields = f;
                } else {
                    (*last).next = f;
                }
                last = f;
                idx += 1;
                if !accept(44) {
                    break;
                }
            }
            expect(close);
            (*s).nfields = idx;
            if off > maxsz {
                maxsz = off;
            }
            tag += 1;
        } else {
            if accept(61) {
                next = const_eval(parse_expr());
                tag = next;
            }
            // unit variant: a constant now; turned into a payload-less variant below if the enum carries data elsewhere
            let s = sym_new(full, G_CONST);
            (*s).ty = t;
            (*s).val = tag;
            next = tag + 1;
            tag += 1;
        }
        if !accept(44) {
            break;
        }
    }
    expect(125);
    if has_data {
        // layout: tag (4 bytes), then the payload at the strictest alignment of any variant; constants become variants
        (*t).kind = K_STRUCT;
        (*t).is_enum = 2;
        let al = if maxal > 4 { maxal } else { 4 };
        let poff = (4 + maxal - 1) / maxal * maxal;
        (*t).len = poff;
        (*t).size = (poff + maxsz + al - 1) / al * al;
        (*t).align = al;
        (*t).done = 1;
        let mut i: i64 = 0;
        while i < SYM_BUCKETS as i64 {
            let mut s = *SYMTAB.add(i as usize);
            while s as usize != 0 {
                if (*s).kind == G_CONST && (*s).ty == t {
                    (*s).kind = G_VARIANT;
                }
                s = (*s).next;
            }
            i += 1;
        }
    }
}

// impl Type { .. } and impl Trait for Type { .. } (static dispatch: the methods become the type's own)
unsafe fn parse_impl() {
    expect_kw(b"impl\0".as_ptr());
    let target = impl_target(TP - 1);
    let mut name = 0 as *mut u8;
    if target != TP {
        name = ident();
        while accept(T_COL2) {
            name = join(name, ident());
        }
        TP = target;
        name = resolve(name);
    }
    let t = parse_type();
    if name as usize != 0 && streq(name, b"Drop\0".as_ptr()) {
        if (*t).kind != K_STRUCT {
            fail(b"Drop is only supported for structs and enums with data\0".as_ptr(), line());
        }
        (*t).has_drop = 1;
    }
    CUR_IMPL = t;
    parse_impl_body(false);
    CUR_IMPL = 0 as *mut Type;
    if name as usize != 0 {
        provided_methods(name, t);
    }
}

unsafe fn parse_impl_body(lazy: bool) {
    expect(123);
    while kind() != 125 {
        while kind() == 35 {
            skip_attr();
        }
        skip_pub();
        if is_kw(b"const\0".as_ptr()) && !is_kw_at(1, b"fn\0".as_ptr()) {
            parse_const();
            continue;
        }
        accept_kw(b"const\0".as_ptr());
        accept_kw(b"unsafe\0".as_ptr());
        let before = NFUNCS;
        parse_fn(false);
        if lazy && NFUNCS > before {
            (**FUNCS.add(before as usize)).lazy = 1;
        }
    }
    expect(125);
}

unsafe fn parse_alias() {
    expect_kw(b"type\0".as_ptr());
    let name = qualify(ident());
    expect(61);
    let t = parse_type();
    expect(59);
    // an alias is a copy of the type under another name
    let a = zalloc(core::mem::size_of::<Type>()) as *mut Type;
    memcpy(a as *mut u8, t as *const u8, core::mem::size_of::<Type>());
    (*a).name = name;
    (*a).next = TYPES;
    TYPES = a;
}

// an immutable static (a struct or array constant) or a number
unsafe fn add_static(s: *mut Sym) {
    if STATICS as usize == 0 {
        STATICS = zalloc(8 * 4096) as *mut *mut Sym;
    }
    *STATICS.add(NSTATICS as usize) = s;
    NSTATICS += 1;
}

unsafe fn parse_const() {
    if is_kw_at(1, b"_\0".as_ptr()) {
        TP = item_end(TP); // `const _: () = { assert!(..) };` is for rustc to check
        return;
    }
    expect_kw(b"const\0".as_ptr());
    let mut name = ident();
    if CUR_IMPL as usize != 0 {
        name = join(impl_name(CUR_IMPL), name);
    } else {
        name = qualify(name);
    }
    expect(58);
    let t = parse_type();
    expect(61);
    let e = parse_expr();
    expect(59);
    if t == TY_STR {
        if (*e).kind != N_STR {
            fail(b"a &str constant needs a string literal\0".as_ptr(), (*e).line);
        }
        let s = sym_new(name, G_STRCONST);
        (*s).ty = t;
        (*s).init = e;
        return;
    }
    if is_aggr(t) {
        check_complete(t, line());
        let s = sym_new(name, G_STATIC);
        (*s).ty = t;
        (*s).init = e;
        add_static(s);
        return;
    }
    let s = sym_new(name, G_CONST);
    (*s).ty = t;
    (*s).val = const_eval(e);
}

// the items of `mod x { .. }` and of the module files
unsafe fn parse_module(name: *mut u8) {
    let save = CUR_MOD;
    CUR_MOD = module(name, (*save).root);
    expect(123);
    while kind() != 125 && kind() != T_EOF {
        parse_item();
    }
    expect(125);
    CUR_MOD = save;
}

unsafe fn parse_item() {
    LAST_REPR = 0 as *mut Type;
    LAST_PACKED = false;
    while kind() == 35 {
        skip_attr();
    }
    skip_pub();
    if kind() == T_EOF || kind() == 125 {
        return;
    }
    if accept_kw(b"@crate\0".as_ptr()) {
        parse_module(ident());
        return;
    }
    if accept_kw(b"@mod\0".as_ptr()) {
        let name = ident();
        TP += 1;
        parse_module(name);
        return;
    }
    if is_kw(b"mod\0".as_ptr()) && kind_at(2) == 123 {
        TP += 1;
        parse_module(qualify(ident()));
        return;
    }
    if is_kw(b"use\0".as_ptr()) || is_kw(b"mod\0".as_ptr()) || is_kw(b"type\0".as_ptr()) || is_kw(b"extern\0".as_ptr()) && is_kw_at(1, b"crate\0".as_ptr()) {
        TP = item_end(TP); // dealt with by scan_items
        return;
    }
    let mut kw = TP;
    while tok_is(kw, b"unsafe\0".as_ptr()) || tok_is(kw, b"const\0".as_ptr()) {
        kw += 1;
    }
    if (tok_is(kw, b"struct\0".as_ptr()) || tok_is(kw, b"enum\0".as_ptr()) || tok_is(kw, b"fn\0".as_ptr())) && is_generic_at(kw) || tok_is(kw, b"impl\0".as_ptr()) && tok_kind(kw + 1) == 60 {
        TP = item_end(TP); // parsed for each use (generics.rs)
        return;
    }
    if is_kw(b"trait\0".as_ptr()) {
        TP = item_end(TP); // see provided_methods
        return;
    }
    if is_kw(b"struct\0".as_ptr()) {
        parse_struct();
        return;
    }
    if is_kw(b"enum\0".as_ptr()) {
        parse_enum();
        return;
    }
    if is_kw(b"impl\0".as_ptr()) {
        parse_impl();
        return;
    }
    if is_kw(b"const\0".as_ptr()) && !is_kw_at(1, b"fn\0".as_ptr()) {
        parse_const();
        return;
    }
    accept_kw(b"const\0".as_ptr());
    if is_kw(b"static\0".as_ptr()) {
        TP += 1;
        accept_kw(b"mut\0".as_ptr());
        let name = qualify(ident());
        expect(58);
        let t = parse_type();
        let s = sym_new(name, G_STATIC);
        (*s).ty = t;
        if accept(61) {
            (*s).init = parse_expr();
        }
        expect(59);
        add_static(s);
        return;
    }
    accept_kw(b"unsafe\0".as_ptr());
    if is_kw(b"extern\0".as_ptr()) {
        TP += 1;
        if kind() == T_STR {
            TP += 1;
        }
        if kind() == 123 {
            TP += 1;
            while kind() != 125 {
                while kind() == 35 {
                    skip_attr();
                }
                accept_kw(b"pub\0".as_ptr());
                parse_fn(true);
            }
            expect(125);
            return;
        }
    }
    if is_kw(b"fn\0".as_ptr()) {
        parse_fn(false);
        return;
    }
    fail(b"expected an item\0".as_ptr(), line());
}

unsafe fn parse_program() {
    // names are known (load_modules); aliases next, since a struct may use one defined further down
    scan_items(0, 1);
    CUR_MOD = module(str_dup(b"\0".as_ptr()), str_dup(b"\0".as_ptr()));
    TP = 0;
    while kind() != T_EOF {
        parse_item();
    }
}
