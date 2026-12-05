// modules.rs - modules, `use` and the names they give. Items of the root module (the runtime, a one-file program) keep
// their bare names; an item of module a::b is known as "a::b::name". Paths are turned into those names while parsing,
// so two passes over the tokens come first: one declares every item and import, one defines the `type` aliases.

struct Use {
    alias: *mut u8, // null for a glob import
    path: *mut u8,
    next: *mut Use,
}

struct Module {
    name: *mut u8,
    root: *mut u8, // the module `crate::` means here
    uses: *mut Use,
    next: *mut Module,
}

// `mod name;`: the file is read only when a path names the module
struct Pending {
    name: *mut u8,
    short: *mut u8,
    root: *mut u8,
    file: *mut u8,
    loaded: i32,
    next: *mut Pending,
}

struct Decl {
    name: *mut u8,
    next: *mut Decl,
}

static mut MODULES: *mut Module = 0 as *mut Module;
static mut PENDING: *mut Pending = 0 as *mut Pending;
static mut DECLS: *mut *mut Decl = 0 as *mut *mut Decl;
static mut CUR_MOD: *mut Module = 0 as *mut Module;

unsafe fn join(a: *mut u8, b: *mut u8) -> *mut u8 {
    if *a == 0 {
        return b;
    }
    if *b == 0 {
        return a;
    }
    str_cat(str_cat(a, b"::\0".as_ptr()), b)
}

unsafe fn declare(name: *mut u8) {
    if !declared(name) {
        let d = zalloc(core::mem::size_of::<Decl>()) as *mut Decl;
        let h = hash_str(name) % 1024;
        (*d).name = name;
        (*d).next = *DECLS.add(h);
        *DECLS.add(h) = d;
    }
}

unsafe fn declared(name: *const u8) -> bool {
    let mut d = *DECLS.add(hash_str(name) % 1024);
    while d as usize != 0 {
        if streq((*d).name, name) {
            return true;
        }
        d = (*d).next;
    }
    false
}

unsafe fn module(name: *mut u8, root: *mut u8) -> *mut Module {
    let mut m = MODULES;
    while m as usize != 0 {
        if streq((*m).name, name) {
            return m;
        }
        m = (*m).next;
    }
    m = zalloc(core::mem::size_of::<Module>()) as *mut Module;
    (*m).name = name;
    (*m).root = root;
    (*m).next = MODULES;
    MODULES = m;
    m
}

unsafe fn init_modules() {
    DECLS = zalloc(8 * 1024) as *mut *mut Decl;
    CUR_MOD = module(str_dup(b"\0".as_ptr()), str_dup(b"\0".as_ptr()));
}

// the name of a new item of the current module
unsafe fn qualify(name: *mut u8) -> *mut u8 {
    join((*CUR_MOD).name, name)
}

unsafe fn parent_of(name: *mut u8) -> *mut u8 {
    let mut i = strlen(name);
    while i > 0 && *name.add(i - 1) != 58 {
        i -= 1;
    }
    str_dup_n(name, if i >= 2 { i - 2 } else { 0 })
}

// the full name that `path` means inside module m
unsafe fn resolve_in(m: *mut Module, path: *mut u8, depth: i32) -> *mut u8 {
    let n = strlen(path);
    let mut i: usize = 0;
    while i < n && *path.add(i) != 58 {
        i += 1;
    }
    let first = str_dup_n(path, i);
    let rest = str_dup(if i < n { path.add(i + 2) as *const u8 } else { b"\0".as_ptr() });
    if streq(first, b"crate\0".as_ptr()) {
        return join((*m).root, rest);
    }
    if streq(first, b"self\0".as_ptr()) && i < n {
        return join((*m).name, rest);
    }
    if streq(first, b"super\0".as_ptr()) {
        return resolve_in(module(parent_of((*m).name), (*m).root), rest, depth + 1);
    }
    if streq(first, b"core\0".as_ptr()) || streq(first, b"std\0".as_ptr()) {
        // the few things of core that nrc knows go by their last name
        let mut k = n;
        while k > 0 && *path.add(k - 1) != 58 {
            k -= 1;
        }
        return str_dup(path.add(k));
    }
    let local = join((*m).name, first);
    if declared(local) {
        return join(local, rest);
    }
    if depth < 8 {
        let mut u = (*m).uses;
        while u as usize != 0 {
            if (*u).alias as usize != 0 && streq((*u).alias, first) && !streq((*u).path, first) {
                return join(resolve_in(m, (*u).path, depth + 1), rest);
            }
            u = (*u).next;
        }
        u = (*m).uses;
        while u as usize != 0 {
            if (*u).alias as usize == 0 {
                let there = join(resolve_in(m, (*u).path, depth + 1), first);
                if declared(there) {
                    return join(there, rest);
                }
            }
            u = (*u).next;
        }
    }
    path
}

unsafe fn resolve(path: *mut u8) -> *mut u8 {
    resolve_in(CUR_MOD, path, 0)
}

unsafe fn tok_at(i: i64) -> *mut Token {
    TOKS.add(i as usize)
}
unsafe fn tok_is(i: i64, w: *const u8) -> bool {
    i < NTOKS && (*tok_at(i)).kind == T_ID && streq((*tok_at(i)).s, w)
}
unsafe fn tok_kind(i: i64) -> i32 {
    if i < 0 || i >= NTOKS {
        return T_EOF;
    }
    (*tok_at(i)).kind
}

// the index after the item that starts at i: past its `;` or its closing brace
unsafe fn item_end(from: i64) -> i64 {
    let mut i = from;
    let mut depth = 0;
    while i < NTOKS {
        let k = tok_kind(i);
        if k == 123 || k == 40 || k == 91 {
            depth += 1;
        }
        if k == 125 || k == 41 || k == 93 {
            depth -= 1;
            if depth == 0 && k == 125 {
                // `use a::{b, c};` and `const X: T = T { .. };` go on to the semicolon
                return if tok_kind(i + 1) == 59 { i + 2 } else { i + 1 };
            }
        }
        if depth == 0 && k == 59 {
            return i + 1;
        }
        i += 1;
    }
    i
}

// removes every `#[cfg(test)]` item
unsafe fn strip_tests() {
    let mut i: i64 = 0;
    let mut out: i64 = 0;
    while i < NTOKS {
        if tok_kind(i) == 35 && tok_kind(i + 1) == 91 && tok_is(i + 2, b"cfg\0".as_ptr()) && tok_kind(i + 3) == 40 && tok_is(i + 4, b"test\0".as_ptr()) && tok_kind(i + 5) == 41 {
            i = item_end(i + 7);
            continue;
        }
        if out != i {
            memcpy(tok_at(out) as *mut u8, tok_at(i) as *const u8, core::mem::size_of::<Token>());
        }
        out += 1;
        i += 1;
    }
    NTOKS = out;
}

unsafe fn add_use(m: *mut Module, alias: *mut u8, path: *mut u8) {
    // `Vec`, `String`, `format!` and `vec!` are built in: importing them from `alloc` or `std` changes nothing
    if streq(path, b"alloc::vec::Vec\0".as_ptr()) || streq(path, b"alloc::string::String\0".as_ptr()) || streq(path, b"alloc::format\0".as_ptr()) || streq(path, b"alloc::vec\0".as_ptr()) {
        return;
    }
    let u = zalloc(core::mem::size_of::<Use>()) as *mut Use;
    (*u).alias = alias;
    (*u).path = path;
    (*u).next = (*m).uses;
    (*m).uses = u;
}

// one branch of a use tree starting at token i; returns the index after it
unsafe fn scan_use(m: *mut Module, from: i64, prefix: *mut u8) -> i64 {
    let mut i = from;
    let mut path = prefix;
    let mut last = 0 as *mut u8;
    while i < NTOKS {
        let k = tok_kind(i);
        if k == 123 {
            i += 1;
            while i < NTOKS && tok_kind(i) != 125 {
                i = scan_use(m, i, path);
                if tok_kind(i) == 44 {
                    i += 1;
                }
            }
            return i + 1;
        }
        if k == 42 {
            add_use(m, 0 as *mut u8, path);
            return i + 1;
        }
        if k != T_ID {
            break;
        }
        last = (*tok_at(i)).s;
        if streq(last, b"self\0".as_ptr()) && *prefix != 0 && tok_kind(i + 1) != T_COL2 {
            // a::b::{self}
            let mut e = strlen(path);
            while e > 0 && *path.add(e - 1) != 58 {
                e -= 1;
            }
            last = str_dup(path.add(e));
        } else {
            path = join(path, last);
        }
        i += 1;
        if tok_kind(i) != T_COL2 {
            break;
        }
        i += 1;
    }
    if tok_is(i, b"as\0".as_ptr()) {
        last = (*tok_at(i + 1)).s;
        i += 2;
    }
    if last as usize != 0 {
        add_use(m, last, path);
    }
    i
}

unsafe fn declare_type(name: *mut u8, is_enum: bool) {
    if find_type_name(name) as usize == 0 {
        let t = new_type(K_STRUCT, 0, 0);
        if is_enum {
            (*t).kind = K_INT;
            (*t).size = 4;
            (*t).align = 4;
            (*t).signed = 1;
            (*t).is_enum = 1;
        }
        (*t).name = name;
        (*t).next = TYPES;
        TYPES = t;
    }
}

// Walks the item level of every module from token `from`. phase 0 declares items, imports and `mod x;` files;
// phase 1 parses the `type` aliases (they may be used before the line that defines them).
unsafe fn scan_items(from: i64, phase: i32) {
    let stack = zalloc(8 * 32) as *mut *mut Module;
    let depths = zalloc(8 * 32) as *mut i64;
    let mut top: usize = 0;
    let mut depth: i64 = 0;
    *stack = module(str_dup(b"\0".as_ptr()), str_dup(b"\0".as_ptr()));
    let mut i = from;
    while i < NTOKS {
        let k = tok_kind(i);
        let m = *stack.add(top);
        if k == 123 {
            depth += 1;
        } else if k == 125 {
            if top > 0 && *depths.add(top) == depth {
                top -= 1;
            }
            depth -= 1;
        } else if k == T_ID && depth == *depths.add(top) {
            let w = (*tok_at(i)).s;
            let named = tok_kind(i + 1) == T_ID;
            let outer = streq(w, b"@mod\0".as_ptr()) || streq(w, b"@crate\0".as_ptr());
            if outer || (streq(w, b"mod\0".as_ptr()) && named && tok_kind(i + 2) == 123) {
                let short = (*tok_at(i + 1)).s;
                let full = if outer { short } else { join((*m).name, short) };
                // a crate given with --extern, and a file module of it, say what `crate::` means
                let root = if streq(w, b"@crate\0".as_ptr()) {
                    full
                } else if streq(w, b"@mod\0".as_ptr()) {
                    (*tok_at(i + 2)).s
                } else {
                    (*m).root
                };
                declare(full);
                i += if streq(w, b"@mod\0".as_ptr()) { 3 } else { 2 };
                depth += 1;
                top += 1;
                if top >= 32 {
                    fail(b"modules nested too deeply\0".as_ptr(), (*tok_at(i)).line);
                }
                *stack.add(top) = module(full, root);
                *depths.add(top) = depth;
            } else if streq(w, b"mod\0".as_ptr()) && named && tok_kind(i + 2) == 59 && phase == 0 {
                let p = zalloc(core::mem::size_of::<Pending>()) as *mut Pending;
                (*p).short = (*tok_at(i + 1)).s;
                (*p).name = join((*m).name, (*p).short);
                (*p).root = (*m).root;
                (*p).file = str_cat(str_cat((*tok_at(i)).val as usize as *const u8, (*p).short), b".rs\0".as_ptr());
                (*p).next = PENDING;
                PENDING = p;
                declare((*p).name);
            } else if streq(w, b"use\0".as_ptr()) {
                if phase == 0 {
                    scan_use(m, i + 1, str_dup(b"\0".as_ptr()));
                }
                i = item_end(i);
                continue;
            } else if (streq(w, b"struct\0".as_ptr()) || streq(w, b"enum\0".as_ptr()) || streq(w, b"fn\0".as_ptr())) && named && is_generic_at(i) {
                if phase == 0 {
                    let full = join((*m).name, (*tok_at(i + 1)).s);
                    declare(full);
                    let g = if streq(w, b"struct\0".as_ptr()) { G_STRUCT } else if streq(w, b"enum\0".as_ptr()) { G_ENUM } else { G_FN };
                    add_template(full, g, i, m);
                }
            } else if streq(w, b"trait\0".as_ptr()) && named && phase == 0 {
                let full = join((*m).name, (*tok_at(i + 1)).s);
                declare(full);
                add_trait(full, i, m);
            } else if streq(w, b"impl\0".as_ptr()) && tok_kind(i + 1) == 60 {
                if phase == 1 {
                    add_generic_impl(i, m);
                }
            } else if (streq(w, b"struct\0".as_ptr()) || streq(w, b"enum\0".as_ptr())) && named && phase == 0 {
                let full = join((*m).name, (*tok_at(i + 1)).s);
                declare(full);
                declare_type(full, streq(w, b"enum\0".as_ptr()));
            } else if streq(w, b"type\0".as_ptr()) && named {
                if phase == 0 {
                    declare(join((*m).name, (*tok_at(i + 1)).s));
                    i = item_end(i); // `*const u8` in it is no constant
                    continue;
                } else {
                    TP = i;
                    CUR_MOD = m;
                    parse_alias();
                    i = TP;
                    continue;
                }
            } else if (streq(w, b"fn\0".as_ptr()) || streq(w, b"const\0".as_ptr())) && named && !tok_is(i + 1, b"fn\0".as_ptr()) && phase == 0 {
                declare(join((*m).name, (*tok_at(i + 1)).s));
            } else if streq(w, b"static\0".as_ptr()) && named && phase == 0 {
                let at = if tok_is(i + 1, b"mut\0".as_ptr()) { i + 2 } else { i + 1 };
                declare(join((*m).name, (*tok_at(at)).s));
            }
        }
        i += 1;
    }
}

// is the module named by some path (`x::..` or `..::x`)?
unsafe fn mentioned(name: *mut u8) -> bool {
    let mut i: i64 = 0;
    while i < NTOKS {
        if tok_is(i, name) {
            let after = tok_kind(i + 1);
            if after == T_COL2 || (tok_kind(i - 1) == T_COL2 && (after == 59 || after == 44 || after == 125)) {
                return true;
            }
        }
        i += 1;
    }
    false
}

unsafe fn add_word(s: *const u8) {
    let t = add_token(T_ID, 0);
    (*t).s = str_dup(s);
}

// reads a source file as the body of a module: `@crate name {..}` or `@mod full::name root {..}`
unsafe fn tokenize_module(name: *mut u8, root: *mut u8, path: *mut u8) {
    if root as usize == 0 {
        add_word(b"@crate\0".as_ptr());
        add_word(name);
    } else {
        add_word(b"@mod\0".as_ptr());
        add_word(name);
        add_word(root);
    }
    add_token(123, 0);
    let save = CUR_FILE;
    CUR_FILE = path;
    tokenize(read_file(path), dir_of(path));
    CUR_FILE = save;
    add_token(125, 0);
}

// `nova_main!(f);`: the program's f(args: &[String]) -> usize gets the entry point the runtime calls
unsafe fn nova_entry() {
    let mut i: i64 = 0;
    while i + 3 < NTOKS && !(tok_is(i, b"nova_main\0".as_ptr()) && tok_kind(i + 1) == 33) {
        i += 1;
    }
    if i + 3 >= NTOKS {
        return;
    }
    let target = (*tok_at(i + 3)).s;
    // the program's own `main` makes way
    let mut j: i64 = 0;
    while j + 1 < NTOKS {
        if streq(target, b"main\0".as_ptr()) && tok_is(j, b"fn\0".as_ptr()) && tok_is(j + 1, b"main\0".as_ptr()) {
            (*tok_at(j + 1)).s = str_dup(b"nova_app_main\0".as_ptr());
        }
        j += 1;
    }
    if streq(target, b"main\0".as_ptr()) {
        (*tok_at(i + 3)).s = str_dup(b"nova_app_main\0".as_ptr());
    }
    // nova_main ! ( f ) ;
    let name = (*tok_at(i + 3)).s;
    let gone: i64 = if tok_kind(i + 5) == 59 { 6 } else { 5 };
    let mut k = i;
    while k + gone < NTOKS {
        memcpy(tok_at(k) as *mut u8, tok_at(k + gone) as *const u8, core::mem::size_of::<Token>());
        k += 1;
    }
    NTOKS -= gone;
    let a = str_cat(b"pub unsafe fn main(argc: i32, argv: *mut *mut u8) -> i32 { let args = rt_args(argc, argv); let a: &[String] = &args; \0".as_ptr(), name);
    tokenize(str_cat(a, b"(a) as i32 }\0".as_ptr()), b"\0".as_ptr());
}

// declares everything, reading the module files that are named, until nothing new appears
unsafe fn load_modules() {
    strip_tests();
    nova_entry();
    scan_items(0, 0);
    loop {
        let mut p = PENDING;
        while p as usize != 0 && ((*p).loaded != 0 || !mentioned((*p).short)) {
            p = (*p).next;
        }
        if p as usize == 0 {
            break;
        }
        (*p).loaded = 1;
        let from = NTOKS;
        tokenize_module((*p).name, (*p).root, (*p).file);
        strip_tests();
        scan_items(from, 0);
    }
}
