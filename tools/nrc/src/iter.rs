// iter.rs - closures and iterator chains. Neither exists at run time: a closure's body is generated where it is called
// (so what it captures is simply in scope), and a chain like `v.iter().filter(..).map(..).sum()` becomes one loop.

static mut IN_CLOSURE: i32 = 0;
static mut HIDE_FROM: i64 = 0; // locals made after a closure was defined are not visible in its body
static mut HIDE_TO: i64 = 0;

// one closure parameter or `for` pattern: x, mut x, _, &x, (a, b), each with an optional type
unsafe fn parse_binding() -> *mut Node {
    let p = new_node(N_PARAM);
    loop {
        if accept(38) {
            (*p).val += 1;
        } else if accept(T_AND2) {
            (*p).val += 2;
        } else {
            break;
        }
    }
    if accept(40) {
        let mut last = 0 as *mut Node;
        while kind() != 41 {
            let s = parse_binding();
            if last as usize == 0 {
                (*p).a = s;
            } else {
                (*last).next = s;
            }
            last = s;
            if !accept(44) {
                break;
            }
        }
        expect(41);
        (*p).name = str_dup(b"\0".as_ptr());
    } else {
        if accept_kw(b"mut\0".as_ptr()) {
            (*p).op = 1;
        }
        (*p).name = ident();
    }
    if accept(58) {
        (*p).ty = parse_type();
    }
    p
}

// after `move`, at `|` or `||`
unsafe fn parse_closure() -> *mut Node {
    let n = new_node(N_CLOSURE);
    if !accept(T_OR2) {
        expect(124);
        let mut last = 0 as *mut Node;
        while kind() != 124 {
            let p = parse_binding();
            if last as usize == 0 {
                (*n).a = p;
            } else {
                (*last).next = p;
            }
            last = p;
            if !accept(44) {
                break;
            }
        }
        expect(124);
    }
    let save = NO_STRUCT;
    NO_STRUCT = 0;
    if accept(T_ARROW) {
        (*n).ty = parse_type();
        (*n).b = parse_block();
    } else {
        (*n).b = parse_expr();
    }
    NO_STRUCT = save;
    n
}

// a new local holding x0 (a scalar, or the address of an aggregate to copy)
unsafe fn local_from_x0(name: *const u8, t: *mut Type) -> *mut Local {
    if is_aggr(t) {
        push0();
        let l = alloc_local(name, t);
        pop_to(0);
        add_imm(1, 29, (*l).off);
        copy_agg((*t).size);
        return l;
    }
    let l = alloc_local(name, t);
    store_ty(t, 0, 29, (*l).off);
    l
}

// x0 = the value of a local
unsafe fn local_value(l: *mut Local) {
    if is_aggr((*l).ty) {
        add_imm(0, 29, (*l).off);
    } else {
        load_ty((*l).ty, 0, 29, (*l).off);
    }
}

// gives the names of pattern p to the value in local v (through_ref: the parameter's type is a reference to v's)
unsafe fn bind(p: *mut Node, v: *mut Local, through_ref: bool, line: i32) {
    let mut t = (*v).ty;
    let mut refs = (*p).val;
    if through_ref {
        add_imm(0, 29, (*v).off);
        t = ref_to(t);
    } else {
        local_value(v);
    }
    while refs > 0 {
        if (*t).is_ref == 0 {
            fail(b"this `&` pattern needs a reference\0".as_ptr(), line);
        }
        t = (*t).elem;
        if !is_aggr(t) {
            load_ty(t, 0, 0, 0);
        }
        refs -= 1;
    }
    if (*p).a as usize == 0 {
        if (*p).ty as usize != 0 {
            check_type((*p).ty, t, line);
            t = (*p).ty;
        }
        let l = local_from_x0((*p).name, t);
        (*l).frozen = ((*p).op == 0) as i32;
        return;
    }
    // a tuple pattern, on the tuple or on a reference to it
    while (*t).is_ref != 0 {
        t = (*t).elem;
        if !is_aggr(t) {
            load_ty(t, 0, 0, 0);
        }
    }
    if !is_tuple(t) {
        fail(b"this pattern needs a tuple\0".as_ptr(), line);
    }
    let base = alloc_local(b"\0".as_ptr(), TY_U64);
    store_ty(TY_U64, 0, 29, (*base).off);
    let mut f = (*t).fields;
    let mut s = (*p).a;
    while s as usize != 0 && f as usize != 0 {
        ldst(3, 1, 0, 29, (*base).off);
        add_imm(0, 0, (*f).off);
        if !is_aggr((*f).ty) {
            load_ty((*f).ty, 0, 0, 0);
        }
        let part = local_from_x0(b"\0".as_ptr(), (*f).ty);
        bind(s, part, false, line);
        s = (*s).next;
        f = (*f).next;
    }
    if s as usize != 0 || f as usize != 0 {
        fail(b"the pattern and the tuple have different lengths\0".as_ptr(), line);
    }
}

// generates the body of closure c with its parameters bound to the given locals; the result is in x0
unsafe fn apply(c: *mut Node, first: *mut Local, second: *mut Local, through_ref: bool, want: *mut Type, line: i32) -> *mut Type {
    if c as usize == 0 || (*c).kind != N_CLOSURE {
        fail(b"a closure is expected here\0".as_ptr(), line);
    }
    let given = if second as usize != 0 { 2 } else if first as usize != 0 { 1 } else { 0 };
    if count_args((*c).a) != given {
        fail(b"the closure takes a different number of arguments\0".as_ptr(), line);
    }
    let save = NLOCALS;
    let mut p = (*c).a;
    if given > 0 {
        bind(p, first, through_ref, line);
        p = (*p).next;
    }
    if given > 1 {
        bind(p, second, false, line);
    }
    let t = closure_body(c, want, line);
    NLOCALS = save;
    t
}

unsafe fn closure_body(c: *mut Node, want: *mut Type, line: i32) -> *mut Type {
    EXPECT = want;
    if (*c).ty as usize != 0 {
        EXPECT = (*c).ty;
    }
    IN_CLOSURE += 1;
    let t = gen_value((*c).b);
    take((*c).b, t, false);
    IN_CLOSURE -= 1;
    if needs_drop(t) {
        fail(b"a closure that returns an owned value is not supported\0".as_ptr(), line);
    }
    if (*c).ty as usize != 0 {
        check_type((*c).ty, t, line);
        return (*c).ty;
    }
    t
}

// a call of a closure kept in a local: f(a, b)
unsafe fn gen_closure_call(l: *mut Local, args: *mut Node, line: i32) -> *mut Type {
    let c = (*l).closure;
    if count_args((*c).a) != count_args(args) {
        fail(b"wrong number of arguments to a closure\0".as_ptr(), line);
    }
    let save = NLOCALS;
    let values = zalloc(8 * 16) as *mut *mut Local;
    let mut a = args;
    let mut p = (*c).a;
    let mut k: usize = 0;
    while a as usize != 0 {
        EXPECT = (*p).ty;
        let t = gen_value(a);
        take(a, t, false);
        let mut vt = settled(t);
        if (*p).ty as usize != 0 && (*p).val == 0 {
            check_type((*p).ty, t, line);
            check_lit((*p).ty, a);
            vt = (*p).ty;
        }
        *values.add(k) = local_from_x0(b"\0".as_ptr(), vt);
        a = (*a).next;
        p = (*p).next;
        k += 1;
    }
    p = (*c).a;
    k = 0;
    // the body sees what was there when the closure was defined, and its parameters
    let from = HIDE_FROM;
    let to = HIDE_TO;
    HIDE_FROM = (*l).visible;
    HIDE_TO = NLOCALS;
    while p as usize != 0 {
        bind(p, *values.add(k), false, line);
        p = (*p).next;
        k += 1;
    }
    let t = closure_body(c, 0 as *mut Type, line);
    HIDE_FROM = from;
    HIDE_TO = to;
    NLOCALS = save;
    t
}

// ---- iterator chains ----
unsafe fn is_adaptor(m: *const u8) -> bool {
    streq(m, b"map\0".as_ptr()) || streq(m, b"filter\0".as_ptr()) || streq(m, b"enumerate\0".as_ptr()) || streq(m, b"take\0".as_ptr()) || streq(m, b"skip\0".as_ptr()) || streq(m, b"copied\0".as_ptr()) || streq(m, b"cloned\0".as_ptr()) || streq(m, b"rev\0".as_ptr())
}

unsafe fn is_terminal(m: *const u8) -> bool {
    streq(m, b"sum\0".as_ptr()) || streq(m, b"count\0".as_ptr()) || streq(m, b"any\0".as_ptr()) || streq(m, b"all\0".as_ptr()) || streq(m, b"find\0".as_ptr()) || streq(m, b"position\0".as_ptr()) || streq(m, b"max\0".as_ptr()) || streq(m, b"min\0".as_ptr()) || streq(m, b"fold\0".as_ptr()) || streq(m, b"collect\0".as_ptr()) || streq(m, b"for_each\0".as_ptr())
}

// the node the chain starts from (a range, or x.iter() / x.bytes()), or null when e is not an iterator
unsafe fn chain_source(e: *mut Node) -> *mut Node {
    let mut n = e;
    while (*n).kind == N_MCALL && is_adaptor((*n).name) {
        n = (*n).a;
    }
    if (*n).kind == N_RANGE {
        return n;
    }
    if (*n).kind == N_MCALL && (*n).b as usize == 0 && (streq((*n).name, b"iter\0".as_ptr()) || streq((*n).name, b"bytes\0".as_ptr()) || streq((*n).name, b"into_iter\0".as_ptr())) {
        if (*(*n).a).kind == N_RANGE {
            return (*n).a;
        }
        return n;
    }
    0 as *mut Node
}

struct Chain {
    item: *mut Local, // the element on its way through the stages
    left: *mut Local, // how many the source still has
    cur: *mut Local, // the next one: a value of a range, or an address
    step: i64,
    indirect: bool, // cur is an address and the item is the value there (bytes)
    by_ref: bool, // cur is an address and the item is that address
    top: i64,
    skips: *mut Patch, // branches to the next element
    stops: *mut Patch, // branches out of the loop
}

// sets up the loop state for the source; reverse: from the back
unsafe fn chain_open(src: *mut Node, reverse: bool, line: i32) -> *mut Chain {
    let c = zalloc(core::mem::size_of::<Chain>()) as *mut Chain;
    if (*src).kind == N_RANGE {
        if (*src).a as usize == 0 || (*src).b as usize == 0 {
            fail(b"an iterator needs a range with both ends\0".as_ptr(), line);
        }
        let ta = gen_expr((*src).a);
        need_scalar(ta, line);
        push0();
        let tb = gen_expr((*src).b);
        need_scalar(tb, line);
        let mut t = ta;
        if (*t).kind == K_LIT {
            t = tb;
        }
        if (*t).kind == K_LIT {
            t = TY_INFER;
        }
        if (*src).val == 1 {
            add_imm(0, 0, 1);
        }
        let hi = local_from_x0(b"\0".as_ptr(), t);
        pop_to(0);
        let lo = local_from_x0(b"\0".as_ptr(), t);
        // how many: hi - lo, or none
        (*c).left = alloc_local(b"\0".as_ptr(), TY_U64);
        mov_imm(0, 0);
        store_ty(TY_U64, 0, 29, (*(*c).left).off);
        load_ty(t, 0, 29, (*lo).off);
        load_ty(t, 1, 29, (*hi).off);
        cmp_reg(0, 1);
        let none = bcond(if is_unsigned(t) { C_HS } else { C_GE });
        alu(A_SUB, 0, 1, 0);
        store_ty(TY_U64, 0, 29, (*(*c).left).off);
        patch_br(none, CODE_LEN);
        if reverse {
            load_ty(t, 0, 29, (*hi).off);
            add_imm(0, 0, -1);
        } else {
            load_ty(t, 0, 29, (*lo).off);
        }
        (*c).cur = local_from_x0(b"\0".as_ptr(), t);
        (*c).step = if reverse { -1 } else { 1 };
        (*c).item = alloc_local(b"\0".as_ptr(), t);
        return c;
    }
    let mut t = gen_value((*src).a);
    if (*t).is_ref != 0 && (is_vec((*t).elem) || is_slice((*t).elem) || (*(*t).elem).kind == K_ARRAY) {
        t = (*t).elem;
    }
    take((*src).a, t, false);
    t = view(t);
    let mut et = TY_U8;
    if is_slice(t) {
        et = (*t).elem;
        ldst(3, 1, 1, 0, 8);
        (*c).left = alloc_local(b"\0".as_ptr(), TY_U64);
        store_ty(TY_U64, 1, 29, (*(*c).left).off);
        ldst(3, 1, 0, 0, 0);
    } else if (*t).kind == K_ARRAY {
        et = (*t).elem;
        mov_imm(1, (*t).len);
        (*c).left = alloc_local(b"\0".as_ptr(), TY_U64);
        store_ty(TY_U64, 1, 29, (*(*c).left).off);
    } else {
        fail(b"this value cannot be iterated\0".as_ptr(), line);
    }
    if reverse {
        // start at the last element
        load_ty(TY_U64, 1, 29, (*(*c).left).off);
        add_imm(1, 1, -1);
        mov_imm(2, (*et).size);
        alu(A_MUL, 1, 1, 2);
        alu(A_ADD, 0, 0, 1);
    }
    (*c).cur = local_from_x0(b"\0".as_ptr(), TY_U64);
    (*c).step = if reverse { 0 - (*et).size } else { (*et).size };
    if (*t).is_str != 0 || streq((*src).name, b"bytes\0".as_ptr()) {
        (*c).indirect = true;
        (*c).item = alloc_local(b"\0".as_ptr(), et);
    } else {
        if streq((*src).name, b"into_iter\0".as_ptr()) {
            fail(b"into_iter() of a collection is not supported: use iter()\0".as_ptr(), line);
        }
        (*c).by_ref = true;
        (*c).item = alloc_local(b"\0".as_ptr(), ref_to(et));
    }
    c
}

// the top of the loop: leave when the source is empty, else fetch the next element and step on
unsafe fn chain_next(c: *mut Chain) {
    (*c).top = CODE_LEN;
    load_ty(TY_U64, 0, 29, (*(*c).left).off);
    (*c).stops = add_patch((*c).stops, cbz(0));
    add_imm(0, 0, -1);
    store_ty(TY_U64, 0, 29, (*(*c).left).off);
    let it = (*(*c).item).ty;
    if (*c).by_ref {
        load_ty(TY_U64, 0, 29, (*(*c).cur).off);
        store_ty(TY_U64, 0, 29, (*(*c).item).off);
    } else if (*c).indirect {
        load_ty(TY_U64, 0, 29, (*(*c).cur).off);
        load_ty(it, 0, 0, 0);
        store_ty(it, 0, 29, (*(*c).item).off);
    } else {
        load_ty(it, 0, 29, (*(*c).cur).off);
        store_ty(it, 0, 29, (*(*c).item).off);
    }
    let ct = (*(*c).cur).ty;
    load_ty(ct, 0, 29, (*(*c).cur).off);
    add_imm(0, 0, (*c).step);
    store_ty(ct, 0, 29, (*(*c).cur).off);
}

// one adaptor (those that need no counter)
unsafe fn chain_stage(c: *mut Chain, e: *mut Node, src: *mut Node) {
    let m = (*e).name;
    let line = (*e).line;
    let item = (*c).item;
    if streq(m, b"map\0".as_ptr()) {
        let t = apply((*e).b, item, 0 as *mut Local, false, 0 as *mut Type, line);
        // a number whose type nothing has said yet stays open
        (*c).item = local_from_x0(b"\0".as_ptr(), if t == TY_INFER { t } else { settled(t) });
    } else if streq(m, b"filter\0".as_ptr()) {
        let t = apply((*e).b, item, 0 as *mut Local, true, TY_BOOL, line);
        check_type(TY_BOOL, t, line);
        let keep = cbnz(0);
        br_to((*c).top);
        patch_br(keep, CODE_LEN);
    } else if streq(m, b"copied\0".as_ptr()) || streq(m, b"cloned\0".as_ptr()) {
        let t = (*item).ty;
        if (*t).is_ref == 0 || needs_drop((*t).elem) {
            fail(b"copied() and cloned() are for references to plain values\0".as_ptr(), line);
        }
        local_value(item);
        if !is_aggr((*t).elem) {
            load_ty((*t).elem, 0, 0, 0);
        }
        (*c).item = local_from_x0(b"\0".as_ptr(), (*t).elem);
    } else if streq(m, b"rev\0".as_ptr()) {
        if (*e).a != src {
            fail(b"rev() is only supported right after the source\0".as_ptr(), line);
        }
    } else {
        fail(b"this adaptor is handled when the chain is opened\0".as_ptr(), line);
    }
}

// enumerate, take and skip need a counter set up before the loop
unsafe fn chain_counted(c: *mut Chain, e: *mut Node, counter: *mut Local) {
    let m = (*e).name;
    if streq(m, b"enumerate\0".as_ptr()) {
        let ts = zalloc(16) as *mut *mut Type;
        *ts = TY_U64;
        *ts.add(1) = (*(*c).item).ty;
        let tt = tuple_type(ts, 2);
        let pair = alloc_local(b"\0".as_ptr(), tt);
        load_ty(TY_U64, 0, 29, (*counter).off);
        store_ty(TY_U64, 0, 29, (*pair).off);
        add_imm(0, 0, 1);
        store_ty(TY_U64, 0, 29, (*counter).off);
        let f = (*(*tt).fields).next;
        let it = (*c).item;
        local_value(it);
        if is_aggr((*f).ty) {
            add_imm(1, 29, (*pair).off + (*f).off);
            copy_agg((*(*f).ty).size);
        } else {
            store_ty((*f).ty, 0, 29, (*pair).off + (*f).off);
        }
        (*c).item = pair;
        return;
    }
    // take(n): the counter holds what may still pass; skip(n): what is still to be dropped
    load_ty(TY_U64, 0, 29, (*counter).off);
    if streq(m, b"take\0".as_ptr()) {
        (*c).stops = add_patch((*c).stops, cbz(0));
        add_imm(0, 0, -1);
        store_ty(TY_U64, 0, 29, (*counter).off);
        return;
    }
    let pass = cbz(0);
    add_imm(0, 0, -1);
    store_ty(TY_U64, 0, 29, (*counter).off);
    br_to((*c).top);
    patch_br(pass, CODE_LEN);
}

// opens the loop and runs every stage: on return the chain's item is the element for the consumer
unsafe fn chain_begin(e: *mut Node, src: *mut Node) -> *mut Chain {
    let line = (*e).line;
    let list = zalloc(8 * 16) as *mut *mut Node;
    let mut count: usize = 0;
    let mut n = e;
    while n != src && (*n).kind == N_MCALL && is_adaptor((*n).name) {
        if count >= 16 {
            fail(b"iterator chain too long\0".as_ptr(), line);
        }
        *list.add(count) = n;
        count += 1;
        n = (*n).a;
    }
    let reverse = count > 0 && streq((**list.add(count - 1)).name, b"rev\0".as_ptr());
    // counters for the stages that need one
    let counters = zalloc(8 * 16) as *mut *mut Local;
    let mut i = count;
    while i > 0 {
        i -= 1;
        let a = *list.add(i);
        let takes = streq((*a).name, b"take\0".as_ptr()) || streq((*a).name, b"skip\0".as_ptr());
        if takes {
            let t = gen_expr((*a).b);
            need_scalar(t, line);
            *counters.add(i) = local_from_x0(b"\0".as_ptr(), TY_U64);
        } else if streq((*a).name, b"enumerate\0".as_ptr()) {
            mov_imm(0, 0);
            *counters.add(i) = local_from_x0(b"\0".as_ptr(), TY_U64);
        }
    }
    let c = chain_open(src, reverse, line);
    chain_next(c);
    i = count;
    while i > 0 {
        i -= 1;
        let a = *list.add(i);
        if *counters.add(i) as usize != 0 {
            chain_counted(c, a, *counters.add(i));
        } else {
            chain_stage(c, a, src);
        }
    }
    if needs_drop((*(*c).item).ty) {
        fail(b"iterating over owned values is not supported: iterate over references\0".as_ptr(), line);
    }
    c
}

// closes the loop; the stops are patched by the caller
unsafe fn chain_end_here(c: *mut Chain) {
    br_to((*c).top);
}

unsafe fn option_of(t: *mut Type, line: i32) -> *mut Type {
    let g = find_template(b"Option\0".as_ptr());
    let env = fresh_env(g);
    (*env).ty = t;
    instantiate_type(g, env, line)
}

// writes None, or Some(the value of local v), into the Option local
unsafe fn set_option(o: *mut Local, v: *mut Local) {
    let ot = (*o).ty;
    let some = variant_of(ot, b"Some\0".as_ptr() as *mut u8);
    if v as usize == 0 {
        let none = variant_of(ot, b"None\0".as_ptr() as *mut u8);
        mov_imm(0, (*none).val);
        store_ty(TY_U32, 0, 29, (*o).off);
        return;
    }
    mov_imm(0, (*some).val);
    store_ty(TY_U32, 0, 29, (*o).off);
    let at = (*o).off + (*ot).len;
    local_value(v);
    if is_aggr((*v).ty) {
        add_imm(1, 29, at);
        copy_agg((*(*v).ty).size);
    } else {
        store_ty((*v).ty, 0, 29, at);
    }
}

// x0 = the number in the item, looking through a reference
unsafe fn item_number(item: *mut Local, line: i32) -> *mut Type {
    let mut t = (*item).ty;
    local_value(item);
    while (*t).is_ref != 0 {
        t = (*t).elem;
        load_ty(t, 0, 0, 0);
    }
    need_scalar(t, line);
    t
}

// a chain ending in sum, count, any, ...
unsafe fn gen_chain(n: *mut Node, src: *mut Node, ex: *mut Type) -> *mut Type {
    let m = (*n).name;
    let line = (*n).line;
    let arg = (*n).b;
    let save = NLOCALS;
    // the result comes first, so that it outlives the loop's own locals
    let mut acc = 0 as *mut Local;
    let mut flag = 0 as *mut Local;
    let sum = streq(m, b"sum\0".as_ptr());
    let counts = streq(m, b"count\0".as_ptr());
    let any = streq(m, b"any\0".as_ptr());
    let all = streq(m, b"all\0".as_ptr());
    let fold = streq(m, b"fold\0".as_ptr());
    let max = streq(m, b"max\0".as_ptr());
    let min = streq(m, b"min\0".as_ptr());
    if counts || any || all {
        mov_imm(0, all as i64);
        acc = local_from_x0(b"\0".as_ptr(), if counts { TY_U64 } else { TY_BOOL });
    }
    if fold {
        if count_args(arg) != 2 {
            fail(b"fold takes a start value and a closure\0".as_ptr(), line);
        }
        EXPECT = ex;
        let t = gen_expr(arg);
        acc = local_from_x0(b"\0".as_ptr(), if ex as usize != 0 { ex } else if (*t).kind == K_LIT { TY_INFER } else { t });
    }
    // some results need the element's type, known only once the stages are made: their setup is placed after the loop
    // and jumped to on the way in
    let before_loop = br();
    let entry = CODE_LEN;
    let c = chain_begin((*n).a, src);
    let item = (*c).item;
    let it = (*item).ty;
    // results whose type needs the item's
    let find = streq(m, b"find\0".as_ptr());
    let position = streq(m, b"position\0".as_ptr());
    let collect = streq(m, b"collect\0".as_ptr());
    let for_each = streq(m, b"for_each\0".as_ptr());
    // what is allocated from here lives across iterations: it must not share a slot with the loop body's locals
    FRAME_OFF = FRAME_MAX;
    if sum {
        let mut t = it;
        while (*t).is_ref != 0 {
            t = (*t).elem;
        }
        if ex as usize != 0 && (*ex).kind == K_INT {
            t = ex;
        }
        acc = alloc_local(b"\0".as_ptr(), t);
    }
    let mut vt = 0 as *mut Type;
    if collect {
        if ex as usize != 0 && is_vec(ex) {
            vt = ex;
            check_type((*(*vt).targs).ty, it, line);
        } else {
            let g = find_template(b"Vec\0".as_ptr());
            let env = fresh_env(g);
            (*env).ty = it;
            vt = instantiate_type(g, env, line);
        }
    }
    if find || position || max || min {
        acc = alloc_local(b"\0".as_ptr(), option_of(if position { TY_U64 } else { it }, line));
    }
    if position {
        flag = alloc_local(b"\0".as_ptr(), TY_U64);
    }
    if max || min {
        flag = alloc_local(b"\0".as_ptr(), TY_BOOL); // is there one yet
    }
    if collect {
        acc = alloc_local(b"\0".as_ptr(), vt);
    }
    if sum {
        let t = item_number(item, line);
        check_type((*acc).ty, t, line);
        load_ty((*acc).ty, 1, 29, (*acc).off);
        alu(A_ADD, 0, 1, 0);
        store_ty((*acc).ty, 0, 29, (*acc).off);
    } else if counts {
        load_ty(TY_U64, 0, 29, (*acc).off);
        add_imm(0, 0, 1);
        store_ty(TY_U64, 0, 29, (*acc).off);
    } else if any || all {
        let t = apply(arg, item, 0 as *mut Local, false, TY_BOOL, line);
        check_type(TY_BOOL, t, line);
        let go_on = if any { cbz(0) } else { cbnz(0) };
        mov_imm(0, any as i64);
        store_ty(TY_BOOL, 0, 29, (*acc).off);
        (*c).stops = add_patch((*c).stops, br());
        patch_br(go_on, CODE_LEN);
    } else if find {
        let t = apply(arg, item, 0 as *mut Local, true, TY_BOOL, line);
        check_type(TY_BOOL, t, line);
        let go_on = cbz(0);
        set_option(acc, item);
        (*c).stops = add_patch((*c).stops, br());
        patch_br(go_on, CODE_LEN);
    } else if position {
        let t = apply(arg, item, 0 as *mut Local, false, TY_BOOL, line);
        check_type(TY_BOOL, t, line);
        let go_on = cbz(0);
        set_option(acc, flag);
        (*c).stops = add_patch((*c).stops, br());
        patch_br(go_on, CODE_LEN);
        load_ty(TY_U64, 0, 29, (*flag).off);
        add_imm(0, 0, 1);
        store_ty(TY_U64, 0, 29, (*flag).off);
    } else if max || min {
        let t = item_number(item, line);
        let best = local_from_x0(b"\0".as_ptr(), t);
        load_ty(TY_BOOL, 0, 29, (*flag).off);
        let first = cbz(0);
        // x0 = the best so far, through the Option
        let at = (*acc).off + (*(*acc).ty).len;
        if (*it).is_ref != 0 {
            load_ty(TY_U64, 0, 29, at);
            load_ty(t, 0, 0, 0);
        } else {
            load_ty(t, 0, 29, at);
        }
        load_ty(t, 1, 29, (*best).off);
        cmp_reg(1, 0);
        // the last of equal maxima and the first of equal minima, as in core
        let uns = is_unsigned(t);
        let worse = if max {
            bcond(if uns { C_LO } else { C_LT })
        } else {
            bcond(if uns { C_HS } else { C_GE })
        };
        patch_br(first, CODE_LEN);
        set_option(acc, item);
        mov_imm(0, 1);
        store_ty(TY_BOOL, 0, 29, (*flag).off);
        patch_br(worse, CODE_LEN);
    } else if fold {
        let c2 = (*arg).next;
        let t = apply(c2, acc, item, false, (*acc).ty, line);
        check_type((*acc).ty, t, line);
        if is_aggr((*acc).ty) {
            add_imm(1, 29, (*acc).off);
            copy_agg((*(*acc).ty).size);
        } else {
            store_ty((*acc).ty, 0, 29, (*acc).off);
        }
    } else if collect {
        local_value(item);
        mov_reg(1, 0);
        add_imm(0, 29, (*acc).off);
        call_runtime(join((*vt).name, b"push\0".as_ptr() as *mut u8), line);
    } else if for_each {
        apply(arg, item, 0 as *mut Local, false, 0 as *mut Type, line);
    }
    chain_end_here(c);
    // the setup, run once before the loop
    patch_br(before_loop, CODE_LEN);
    if sum {
        mov_imm(0, 0);
        store_ty((*acc).ty, 0, 29, (*acc).off);
    }
    if find || position || max || min {
        set_option(acc, 0 as *mut Local);
    }
    if position || max || min {
        mov_imm(0, 0);
        store_ty((*flag).ty, 0, 29, (*flag).off);
    }
    if collect {
        let mut at: i64 = 0;
        mov_imm(0, 0);
        while at < (*vt).size {
            store_ty(TY_U64, 0, 29, (*acc).off + at);
            at += 8;
        }
    }
    br_to(entry);
    patch_all((*c).stops, CODE_LEN);
    NLOCALS = save;
    if for_each {
        return TY_VOID;
    }
    let rt = (*acc).ty;
    local_value(acc);
    if is_aggr(rt) {
        LAST_TMP = acc;
    }
    rt
}

// o.map(..), o.and_then(..), o.unwrap_or_else(..), o.is_some_and(..), o.map_or(d, ..); x0 = the Option
unsafe fn gen_option_method(n: *mut Node, t: *mut Type, ex: *mut Type) -> *mut Type {
    let m = (*n).name;
    let line = (*n).line;
    let arg = (*n).b;
    let inner = (*(*t).targs).ty;
    if needs_drop(inner) {
        fail(b"this method of an Option that owns something is not supported: use match\0".as_ptr(), line);
    }
    let save = NLOCALS;
    let src = local_from_x0(b"\0".as_ptr(), t);
    let map = streq(m, b"map\0".as_ptr());
    let then = streq(m, b"and_then\0".as_ptr());
    let or_else = streq(m, b"unwrap_or_else\0".as_ptr());
    let is_and = streq(m, b"is_some_and\0".as_ptr());
    let map_or = streq(m, b"map_or\0".as_ptr());
    // map_or's default is evaluated first, as an argument
    let mut fallback = 0 as *mut Local;
    let mut func = arg;
    if map_or {
        if count_args(arg) != 2 {
            fail(b"map_or takes a default and a closure\0".as_ptr(), line);
        }
        EXPECT = ex;
        let td = gen_expr(arg);
        fallback = local_from_x0(b"\0".as_ptr(), if ex as usize != 0 { ex } else { settled(td) });
        func = (*arg).next;
    }
    let value = alloc_local(b"\0".as_ptr(), inner);
    let some = variant_of(t, b"Some\0".as_ptr() as *mut u8);
    ldst(2, 1, 0, 29, (*src).off);
    mov_imm(1, (*some).val);
    cmp_reg(0, 1);
    let absent = bcond(C_NE);
    let at = (*src).off + (*t).len;
    if is_aggr(inner) {
        add_imm(0, 29, at);
        add_imm(1, 29, (*value).off);
        copy_agg((*inner).size);
    } else {
        load_ty(inner, 0, 29, at);
        store_ty(inner, 0, 29, (*value).off);
    }
    let mut out = 0 as *mut Local;
    let mut rt = TY_VOID;
    if map {
        let want = if ex as usize != 0 && (*ex).tmpl == (*t).tmpl { (*(*ex).targs).ty } else { 0 as *mut Type };
        let r = apply(func, value, 0 as *mut Local, false, want, line);
        rt = option_of(if want as usize != 0 { want } else { settled(r) }, line);
        let result = local_from_x0(b"\0".as_ptr(), (*(*rt).targs).ty);
        out = alloc_local(b"\0".as_ptr(), rt);
        set_option(out, result);
    } else if then {
        let r = apply(func, value, 0 as *mut Local, false, ex, line);
        if (*r).tmpl != (*t).tmpl {
            fail(b"and_then needs a closure that returns an Option\0".as_ptr(), line);
        }
        rt = r;
        out = local_from_x0(b"\0".as_ptr(), rt);
    } else if is_and {
        let r = apply(func, value, 0 as *mut Local, false, TY_BOOL, line);
        check_type(TY_BOOL, r, line);
        rt = TY_BOOL;
        out = local_from_x0(b"\0".as_ptr(), rt);
    } else if map_or {
        rt = (*fallback).ty;
        let r = apply(func, value, 0 as *mut Local, false, rt, line);
        check_type(rt, r, line);
        out = local_from_x0(b"\0".as_ptr(), rt);
    } else {
        rt = inner;
        out = alloc_local(b"\0".as_ptr(), rt);
        local_value(value);
        keep_in(out);
    }
    let done = br();
    patch_br(absent, CODE_LEN);
    if map {
        set_option(out, 0 as *mut Local);
    } else if then {
        let none = variant_of(rt, b"None\0".as_ptr() as *mut u8);
        mov_imm(0, (*none).val);
        store_ty(TY_U32, 0, 29, (*out).off);
    } else if is_and {
        mov_imm(0, 0);
        keep_in(out);
    } else if map_or {
        local_value(fallback);
        keep_in(out);
    } else if or_else {
        let r = apply(func, 0 as *mut Local, 0 as *mut Local, false, rt, line);
        check_type(rt, r, line);
        keep_in(out);
    }
    patch_br(done, CODE_LEN);
    NLOCALS = save;
    local_value(out);
    if is_aggr(rt) {
        LAST_TMP = out;
    }
    rt
}

// stores x0 (a value, or the address of an aggregate) into a local
unsafe fn keep_in(l: *mut Local) {
    if is_aggr((*l).ty) {
        add_imm(1, 29, (*l).off);
        copy_agg((*(*l).ty).size);
    } else {
        store_ty((*l).ty, 0, 29, (*l).off);
    }
}
