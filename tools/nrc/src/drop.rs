// drop.rs - ownership at run time: which values have something to drop, when a local gives its value away, and the
// code that drops what is still owned at the end of a scope. The rule: what nrc cannot drop correctly it refuses.

static mut MOVING: bool = false; // the next expression's value is taken over by its consumer

unsafe fn needs_drop(t: *mut Type) -> bool {
    if (*t).kind == K_ARRAY {
        return needs_drop((*t).elem);
    }
    if (*t).kind != K_STRUCT || (*t).is_enum == 4 {
        return false;
    }
    if (*t).has_drop != 0 {
        return true;
    }
    if (*t).is_enum == 2 {
        let mut i: usize = 0;
        while i < SYM_BUCKETS {
            let mut v = *SYMTAB.add(i);
            while v as usize != 0 {
                if (*v).ty == t && (*v).kind == G_VARIANT {
                    let mut f = (*v).fields;
                    while f as usize != 0 {
                        if needs_drop((*f).ty) {
                            return true;
                        }
                        f = (*f).next;
                    }
                }
                v = (*v).next;
            }
            i += 1;
        }
        return false;
    }
    let mut f = (*t).fields;
    while f as usize != 0 {
        if needs_drop((*f).ty) {
            return true;
        }
        f = (*f).next;
    }
    false
}

// drops the value of type t at *slot + off: its own `drop`, then its parts in order
unsafe fn drop_at(t: *mut Type, slot: i64, off: i64, line: i32) {
    if !needs_drop(t) {
        return;
    }
    if (*t).kind == K_ARRAY {
        if (*t).len > 64 {
            fail(b"dropping an array of more than 64 elements is not supported\0".as_ptr(), line);
        }
        let mut i: i64 = 0;
        while i < (*t).len {
            drop_at((*t).elem, slot, off + i * (*(*t).elem).size, line);
            i += 1;
        }
        return;
    }
    if (*t).has_drop != 0 {
        ldst(3, 1, 0, 29, slot);
        add_imm(0, 0, off);
        call_runtime(join(impl_name(t), b"drop\0".as_ptr() as *mut u8), line);
    }
    if (*t).is_enum == 2 {
        let mut i: usize = 0;
        while i < SYM_BUCKETS {
            let mut v = *SYMTAB.add(i);
            while v as usize != 0 {
                if (*v).ty == t && (*v).kind == G_VARIANT && (*v).fields as usize != 0 {
                    ldst(3, 1, 1, 29, slot);
                    add_imm(1, 1, off);
                    ldst(2, 1, 0, 1, 0); // the tag
                    mov_imm(1, (*v).val);
                    cmp_reg(0, 1);
                    let other = bcond(C_NE);
                    let mut f = (*v).fields;
                    while f as usize != 0 {
                        drop_at((*f).ty, slot, off + (*t).len + (*f).off, line);
                        f = (*f).next;
                    }
                    patch_br(other, CODE_LEN);
                }
                v = (*v).next;
            }
            i += 1;
        }
        return;
    }
    let mut f = (*t).fields;
    while f as usize != 0 {
        drop_at((*f).ty, slot, off + (*f).off, line);
        f = (*f).next;
    }
}

unsafe fn set_flag(l: *mut Local, v: i64) {
    mov_imm(9, v);
    store_ty(TY_U8, 9, 29, (*l).flag);
}

// a local that now owns a value (or, with owns = 0, will after an assignment)
unsafe fn own_local(l: *mut Local, owns: i64) {
    if !needs_drop((*l).ty) {
        return;
    }
    let f = alloc_local(b"\0".as_ptr(), TY_U64);
    (*l).flag = (*f).off;
    set_flag(l, owns);
}

unsafe fn drop_local(l: *mut Local) {
    if (*l).flag < 0 {
        return;
    }
    load_ty(TY_U8, 9, 29, (*l).flag);
    let gone = cbz(9);
    let save_locals = NLOCALS;
    let save_off = FRAME_OFF;
    let slot = alloc_local(b"\0".as_ptr(), TY_U64);
    add_imm(0, 29, (*l).off);
    store_ty(TY_U64, 0, 29, (*slot).off);
    drop_at((*l).ty, (*slot).off, 0, 0);
    set_flag(l, 0);
    NLOCALS = save_locals;
    FRAME_OFF = save_off;
    patch_br(gone, CODE_LEN);
}

unsafe fn owns_from(from: i64) -> bool {
    let mut i = from;
    while i < NLOCALS {
        if (*LOCALS.add(i as usize)).flag >= 0 {
            return true;
        }
        i += 1;
    }
    false
}

// leaving a scope: drops what the locals from `from` on still own, newest first, keeping x0
unsafe fn drop_scope(from: i64) {
    if !owns_from(from) {
        return;
    }
    push0();
    let n = NLOCALS;
    let mut i = n - 1;
    while i >= from {
        drop_local(LOCALS.add(i as usize));
        i -= 1;
    }
    pop_to(0);
}

// the value of expression n, of type t, was produced; mv: its consumer takes it over
unsafe fn take(n: *mut Node, t: *mut Type, mv: bool) {
    let k = (*n).kind;
    if k == N_BLOCK || k == N_IF || k == N_MATCH || k == N_EXPR || k == N_RETURN || !needs_drop(t) {
        return; // blocks hand the question on to their last expression
    }
    if k == N_ID {
        let l = find_local((*n).name);
        if l as usize != 0 {
            if mv {
                if (*l).flag < 0 {
                    fail2(b"cannot move out of a borrowed value\0".as_ptr(), (*n).name, (*n).line);
                }
                set_flag(l, 0);
            }
            return;
        }
        let s = sym_find(global_name(n));
        if s as usize != 0 && (*s).kind == G_STATIC {
            if mv {
                fail2(b"cannot move out of a static\0".as_ptr(), (*n).name, (*n).line);
            }
            return;
        }
    }
    if k == N_FIELD || k == N_INDEX || k == N_UN && (*n).op == O_DEREF {
        if mv {
            fail(b"moving out of a field, an element or a reference is not supported (borrow it, or clone it)\0".as_ptr(), (*n).line);
        }
        return;
    }
    if k == N_UN || k == N_ASSIGN {
        return;
    }
    if !mv {
        fail(b"this value would never be dropped: bind it with `let` first\0".as_ptr(), (*n).line);
    }
}

// an expression whose value is taken over
unsafe fn gen_move(n: *mut Node) -> *mut Type {
    MOVING = true;
    gen_expr(n)
}

// does a pattern for a value of type t give a name to something that has to be dropped?
unsafe fn binds_owned(p: *mut Node, t: *mut Type) -> bool {
    let vs = pat_variant(p);
    if vs as usize != 0 {
        let mut sp = (*p).a;
        let mut idx: i64 = 0;
        while sp as usize != 0 {
            if binds_owned(sp, (*pat_field(vs, sp, idx)).ty) {
                return true;
            }
            sp = (*sp).next;
            idx += 1;
        }
        return false;
    }
    (*p).op == P_NAME && pat_const(p) as usize == 0 && needs_drop(t)
}

// moving parts out of a value gives up the whole: every part that needs dropping must be taken
unsafe fn check_takes_all(p: *mut Node) {
    let vs = pat_variant(p);
    if vs as usize == 0 {
        return;
    }
    let mut f = (*vs).fields;
    let mut idx: i64 = 0;
    while f as usize != 0 {
        if needs_drop((*f).ty) {
            let mut sp = (*p).a;
            let mut j: i64 = 0;
            let mut taken = false;
            while sp as usize != 0 {
                if pat_field(vs, sp, j) == f && (*sp).op != P_WILD {
                    taken = true;
                }
                sp = (*sp).next;
                j += 1;
            }
            if !taken {
                fail(b"this pattern would leave an owned part behind: name every part that owns something\0".as_ptr(), (*p).line);
            }
        }
        f = (*f).next;
        idx += 1;
    }
}

// ---- borrowed temporaries ----
// `f(&format!(..))`: the unnamed value lives until its statement ends. Only a String, or a Vec whose elements say nothing
// when dropped, so that the moment of freeing cannot be observed.
static mut TMPS: *mut Local = 0 as *mut Local; // those of the statements being generated
static mut NTMPS: i64 = 0;

unsafe fn silent_drop(t: *mut Type) -> bool {
    if is_string(t) {
        return true;
    }
    if !is_vec(t) {
        return false;
    }
    let elem = (*(*t).targs).ty;
    !needs_drop(elem) || silent_drop(elem)
}

// x0 = the address of the value: it moves into a temporary, whose address is left in x0
unsafe fn keep_temp(t: *mut Type, line: i32) {
    if !silent_drop(t) {
        fail(b"this value would never be dropped: bind it with `let` first\0".as_ptr(), line);
    }
    if TMPS as usize == 0 {
        TMPS = zalloc(64 * core::mem::size_of::<Local>()) as *mut Local;
    }
    if NTMPS >= 64 {
        fail(b"too many temporaries in one statement\0".as_ptr(), line);
    }
    push0();
    // above everything: no block inside the statement may hand the slot out again (see alloc_local)
    let save_locals = NLOCALS;
    FRAME_OFF = FRAME_MAX;
    let value = alloc_local(b"\0".as_ptr(), t);
    let flag = alloc_local(b"\0".as_ptr(), TY_U64);
    let l = TMPS.add(NTMPS as usize);
    memcpy(l as *mut u8, value as *const u8, core::mem::size_of::<Local>());
    (*l).flag = (*flag).off;
    NLOCALS = save_locals;
    drop_local(l); // what an earlier turn of a loop left here
    pop_to(0);
    add_imm(1, 29, (*l).off);
    copy_agg((*t).size);
    set_flag(l, 1);
    NTMPS += 1;
    add_imm(0, 29, (*l).off);
}

// drops the temporaries from `from` on, newest first, keeping x0 (they stay listed: this may be an early exit)
unsafe fn drop_temps(from: i64) {
    if NTMPS <= from {
        return;
    }
    push0();
    let mut i = NTMPS - 1;
    while i >= from {
        drop_local(TMPS.add(i as usize));
        i -= 1;
    }
    pop_to(0);
}

// after a statement that began with the branch at `start`: if it made temporaries, drop them, and send the branch
// through a piece of code that marks their places empty
unsafe fn end_temps(mark: i64, start: i64) {
    if NTMPS <= mark {
        return;
    }
    drop_temps(mark);
    let over = br();
    patch_br(start, CODE_LEN);
    let mut i = mark;
    while i < NTMPS {
        set_flag(TMPS.add(i as usize), 0);
        i += 1;
    }
    br_to(start + 4);
    patch_br(over, CODE_LEN);
    NTMPS = mark;
}
