// generics.rs - generic structs, enums and functions. A generic item is not parsed where it stands: its place in the
// token stream is remembered and it is parsed again for every set of types it is used with, the parameter names
// standing for those types. The code generator only ever sees concrete items, named like "Option<i32>".

const G_STRUCT: i32 = 1;
const G_ENUM: i32 = 2;
const G_FN: i32 = 3;

struct Template {
    name: *mut u8,
    kind: i32,
    at: i64, // the token `struct`, `enum` or `fn`
    module: *mut Module,
    impls: *mut GenImpl,
    next: *mut Template,
}

// a trait: only its provided methods matter, which each implementing type gets
struct Trait {
    name: *mut u8,
    at: i64, // the token `trait`
    module: *mut Module,
    next: *mut Trait,
}

static mut TRAITS: *mut Trait = 0 as *mut Trait;

unsafe fn add_trait(name: *mut u8, at: i64, m: *mut Module) {
    let t = zalloc(core::mem::size_of::<Trait>()) as *mut Trait;
    (*t).name = name;
    (*t).at = at;
    (*t).module = m;
    (*t).next = TRAITS;
    TRAITS = t;
}

// what the methods of a type are filed under: "m::Name", "Option<u8>", "i64", "str"
unsafe fn impl_name(t: *mut Type) -> *mut u8 {
    type_key(t) as *mut u8
}

// `impl Trait for Type`: parses the provided methods of the trait that the impl block did not define
unsafe fn provided_methods(name: *mut u8, target: *mut Type) {
    let mut tr = TRAITS;
    while tr as usize != 0 && !streq((*tr).name, name) {
        tr = (*tr).next;
    }
    if tr as usize == 0 {
        return; // a trait of core: Default, PartialEq, Clone..
    }
    let save = save_parser();
    CUR_MOD = (*tr).module;
    CUR_IMPL = target;
    TP = (*tr).at;
    while kind() != 123 {
        TP += 1;
    }
    TP += 1;
    while kind() != 125 && kind() != T_EOF {
        while kind() == 35 {
            skip_attr();
        }
        accept_kw(b"unsafe\0".as_ptr());
        let end = item_end(TP);
        // a method with a body, not defined by the impl
        if is_kw(b"fn\0".as_ptr()) && tok_kind(end - 1) == 125 && sym_find(join(impl_name(target), (*tok_at(TP + 1)).s)) as usize == 0 {
            let before = NFUNCS;
            parse_fn(false);
            if NFUNCS > before {
                (**FUNCS.add(before as usize)).lazy = 1;
            }
        }
        TP = end;
    }
    restore_parser(save);
}

// the token that names the type of the impl block at `from` (after `for`, when there is one)
unsafe fn impl_target(from: i64) -> i64 {
    let mut i = from + 1;
    if tok_kind(i) == 60 {
        i = angle_end(i);
    }
    let mut j = i;
    while j < NTOKS && tok_kind(j) != 123 {
        if tok_is(j, b"for\0".as_ptr()) {
            return j + 1;
        }
        j += 1;
    }
    i
}

struct GenImpl {
    at: i64, // the token `impl`
    module: *mut Module,
    next: *mut GenImpl,
}

// the type a parameter name stands for
struct Binding {
    name: *mut u8,
    ty: *mut Type, // null while a function's arguments have not told yet
    next: *mut Binding,
}

static mut TEMPLATES: *mut Template = 0 as *mut Template;
static mut GENV: *mut Binding = 0 as *mut Binding;
static mut INSTANCE: *mut u8 = 0 as *mut u8; // the name of the item being parsed for one set of types
static mut HALF_GT: bool = false; // the first half of a `>>` has closed a list

// the parser state put aside while an item is parsed for one set of types
struct Saved {
    tp: i64,
    module: *mut Module,
    imp: *mut Type,
    env: *mut Binding,
    name: *mut u8,
    no_struct: i32,
    repr: *mut Type,
    packed: bool,
    half: bool,
}

unsafe fn save_parser() -> *mut Saved {
    let s = zalloc(core::mem::size_of::<Saved>()) as *mut Saved;
    (*s).tp = TP;
    (*s).module = CUR_MOD;
    (*s).imp = CUR_IMPL;
    (*s).env = GENV;
    (*s).name = INSTANCE;
    (*s).no_struct = NO_STRUCT;
    (*s).repr = LAST_REPR;
    (*s).packed = LAST_PACKED;
    (*s).half = HALF_GT;
    CUR_IMPL = 0 as *mut Type;
    NO_STRUCT = 0;
    LAST_REPR = 0 as *mut Type;
    LAST_PACKED = false;
    HALF_GT = false;
    s
}

unsafe fn restore_parser(s: *mut Saved) {
    TP = (*s).tp;
    CUR_MOD = (*s).module;
    CUR_IMPL = (*s).imp;
    GENV = (*s).env;
    INSTANCE = (*s).name;
    NO_STRUCT = (*s).no_struct;
    LAST_REPR = (*s).repr;
    LAST_PACKED = (*s).packed;
    HALF_GT = (*s).half;
}

unsafe fn find_template(name: *const u8) -> *mut Template {
    let mut t = TEMPLATES;
    while t as usize != 0 {
        if streq((*t).name, name) {
            return t;
        }
        t = (*t).next;
    }
    0 as *mut Template
}

unsafe fn find_binding(env: *mut Binding, name: *const u8) -> *mut Binding {
    let mut b = env;
    while b as usize != 0 {
        if streq((*b).name, name) {
            return b;
        }
        b = (*b).next;
    }
    0 as *mut Binding
}

// consumes the `>` that closes a list of types
unsafe fn close_angle() {
    if HALF_GT {
        HALF_GT = false;
        TP += 1;
    } else if kind() == T_SHR {
        HALF_GT = true;
    } else {
        expect(62);
    }
}

// the index after the `<..>` that starts at i
unsafe fn angle_end(from: i64) -> i64 {
    let mut i = from;
    let mut depth = 0;
    while i < NTOKS {
        let k = tok_kind(i);
        if k == 60 {
            depth += 1;
        } else if k == 62 {
            depth -= 1;
        } else if k == T_SHR {
            depth -= 2;
        }
        i += 1;
        if depth <= 0 {
            break;
        }
    }
    i
}

// the parameter names of the `<..>` at i, in order, as unbound bindings (bounds are skipped; rustc checks them)
unsafe fn param_list(from: i64) -> *mut Binding {
    let mut first = 0 as *mut Binding;
    let mut last = 0 as *mut Binding;
    if tok_kind(from) != 60 {
        return first;
    }
    let end = angle_end(from);
    let mut i = from + 1;
    let mut depth = 0;
    let mut at_name = true;
    while i < end - 1 {
        let k = tok_kind(i);
        if k == 60 || k == 40 || k == 91 {
            depth += 1;
        } else if k == 62 || k == 41 || k == 93 {
            depth -= 1;
        } else if k == T_SHR {
            depth -= 2;
        } else if k == 44 && depth == 0 {
            at_name = true;
        } else if k == T_ID && at_name {
            let b = zalloc(core::mem::size_of::<Binding>()) as *mut Binding;
            (*b).name = (*tok_at(i)).s;
            if last as usize == 0 {
                first = b;
            } else {
                (*last).next = b;
            }
            last = b;
            at_name = false;
        }
        i += 1;
    }
    first
}

// is the item whose keyword is at i generic? (`<'a>` alone is not: the lexer drops lifetimes)
unsafe fn is_generic_at(i: i64) -> bool {
    param_list(i + 2) as usize != 0
}

unsafe fn add_template(name: *mut u8, kind: i32, at: i64, m: *mut Module) {
    let t = zalloc(core::mem::size_of::<Template>()) as *mut Template;
    (*t).name = name;
    (*t).kind = kind;
    (*t).at = at;
    (*t).module = m;
    (*t).next = TEMPLATES;
    TEMPLATES = t;
}

// `impl<..> Name<..> {` at token i belongs to the generic type Name
unsafe fn add_generic_impl(at: i64, m: *mut Module) {
    let i = impl_target(at);
    if tok_kind(i) != T_ID {
        return;
    }
    let t = find_template(resolve_in(m, (*tok_at(i)).s, 0));
    if t as usize == 0 {
        return;
    }
    let g = zalloc(core::mem::size_of::<GenImpl>()) as *mut GenImpl;
    (*g).at = at;
    (*g).module = m;
    (*g).next = (*t).impls;
    (*t).impls = g;
}

// a name that tells two types apart
unsafe fn type_key(t: *mut Type) -> *const u8 {
    if (*t).kind == K_VOID {
        return b"()\0".as_ptr();
    }
    if (*t).kind == K_BOOL {
        return b"bool\0".as_ptr();
    }
    if (*t).is_str != 0 {
        return b"str\0".as_ptr();
    }
    if (*t).is_enum == 4 {
        return str_cat(str_cat(b"&[\0".as_ptr(), type_key((*t).elem)), b"]\0".as_ptr());
    }
    if (*t).is_enum == 5 {
        let mut s = b"(\0".as_ptr();
        let mut f = (*t).fields;
        while f as usize != 0 {
            s = str_cat(str_cat(s, type_key((*f).ty)), b",\0".as_ptr());
            f = (*f).next;
        }
        return str_cat(s, b")\0".as_ptr());
    }
    if (*t).is_enum == 6 {
        let mut s = b"fn(\0".as_ptr();
        let mut p = (*t).params;
        while p as usize != 0 {
            s = str_cat(str_cat(s, type_key((*p).ty)), b",\0".as_ptr());
            p = (*p).next;
        }
        return str_cat(str_cat(s, b")\0".as_ptr()), type_key((*t).elem));
    }
    if ((*t).kind == K_STRUCT || (*t).is_enum != 0) && (*t).name as usize != 0 {
        return (*t).name;
    }
    if (*t).kind == K_PTR {
        return str_cat(b"*\0".as_ptr(), type_key((*t).elem));
    }
    if (*t).kind == K_ARRAY {
        let mut s = str_cat(str_cat(b"[\0".as_ptr(), type_key((*t).elem)), b";\0".as_ptr());
        let mut n = (*t).len;
        loop {
            let d = zalloc(2);
            *d = 48 + (n % 10) as u8;
            s = str_cat(s, d);
            n = n / 10;
            if n == 0 {
                break;
            }
        }
        return str_cat(s, b"]\0".as_ptr());
    }
    type_name(t)
}

// what a type inferred from a value is: a bare literal is an i32, as in rustc
unsafe fn settled(t: *mut Type) -> *mut Type {
    if (*t).kind == K_LIT {
        return TY_I32;
    }
    if t == TY_INFER {
        return TY_I64;
    }
    t
}

unsafe fn instance_name(name: *mut u8, env: *mut Binding, line: i32) -> *mut u8 {
    let mut s = str_cat(name, b"<\0".as_ptr());
    let mut b = env;
    while b as usize != 0 {
        if (*b).ty as usize == 0 {
            fail2(b"cannot tell which type is meant (write the type) for\0".as_ptr(), (*b).name, line);
        }
        s = str_cat(s, type_key((*b).ty));
        if (*b).next as usize != 0 {
            s = str_cat(s, b",\0".as_ptr());
        }
        b = (*b).next;
    }
    str_cat(s, b">\0".as_ptr())
}

// the struct or enum a template gives for the types bound in env (in parameter order)
unsafe fn instantiate_type(g: *mut Template, env: *mut Binding, ln: i32) -> *mut Type {
    let name = instance_name((*g).name, env, ln);
    let mut t = find_type_name(name);
    if t as usize != 0 {
        return t;
    }
    declare_type(name, (*g).kind == G_ENUM);
    t = find_type_name(name);
    (*t).tmpl = g;
    (*t).targs = env;
    let save = save_parser();
    CUR_MOD = (*g).module;
    GENV = env;
    INSTANCE = name;
    TP = (*g).at;
    if (*g).kind == G_STRUCT {
        parse_struct();
    } else {
        parse_enum();
    }
    let mut im = (*g).impls;
    while im as usize != 0 {
        // the impl block may call the parameters something else
        let own = param_list((*im).at + 1);
        let mut a = own;
        let mut b = env;
        while a as usize != 0 && b as usize != 0 {
            (*a).ty = (*b).ty;
            a = (*a).next;
            b = (*b).next;
        }
        CUR_MOD = (*im).module;
        GENV = own;
        CUR_IMPL = t;
        let target = impl_target((*im).at);
        TP = target;
        while kind() != 123 {
            TP += 1;
        }
        parse_impl_body(true);
        CUR_IMPL = 0 as *mut Type;
        let first = angle_end((*im).at + 1);
        if target != first && streq((*tok_at(first)).s, b"Drop\0".as_ptr()) {
            (*t).has_drop = 1;
        }
        if target != first {
            provided_methods(resolve((*tok_at(first)).s), t);
        }
        im = (*im).next;
    }
    restore_parser(save);
    t
}

// the function a generic fn gives for the types bound in env
unsafe fn instantiate_fn(g: *mut Template, env: *mut Binding, ln: i32) -> *mut Sym {
    let name = instance_name((*g).name, env, ln);
    let s = sym_find(name);
    if s as usize != 0 {
        return s;
    }
    let save = save_parser();
    CUR_MOD = (*g).module;
    GENV = env;
    INSTANCE = name;
    TP = (*g).at;
    parse_fn(false);
    restore_parser(save);
    sym_find(name)
}

// parses the type at token `at` with env bound; `end` receives the token after it
unsafe fn type_at(g: *mut Template, env: *mut Binding, at: i64, end: *mut i64) -> *mut Type {
    let save = save_parser();
    CUR_MOD = (*g).module;
    GENV = env;
    TP = at;
    let t = parse_type();
    *end = TP;
    restore_parser(save);
    t
}

// the token after the type written at i
unsafe fn skip_type(from: i64) -> i64 {
    let mut i = from;
    let mut depth = 0;
    while i < NTOKS {
        let k = tok_kind(i);
        if depth == 0 && (k == 44 || k == 41 || k == 93 || k == 125 || k == 123 || k == 59 || k == 62) {
            break;
        }
        if k == 40 || k == 91 || k == 60 {
            depth += 1;
        }
        if k == 41 || k == 93 || k == 62 {
            depth -= 1;
        }
        if k == T_SHR {
            if depth < 2 {
                break;
            }
            depth -= 2;
        }
        i += 1;
    }
    i
}

// do all the parameters named in the type at `at` have their types?
unsafe fn known(env: *mut Binding, at: i64) -> bool {
    let end = skip_type(at);
    let mut i = at;
    while i < end {
        if tok_kind(i) == T_ID {
            let b = find_binding(env, (*tok_at(i)).s);
            if b as usize != 0 && (*b).ty as usize == 0 {
                return false;
            }
        }
        i += 1;
    }
    true
}

// learns the parameters from a value of type t where the type written at token i is expected
unsafe fn unify(m: *mut Module, env: *mut Binding, from: i64, t: *mut Type) {
    let mut i = from;
    let k = tok_kind(i);
    if k == 42 {
        if (*t).kind == K_PTR {
            unify(m, env, i + 2, (*t).elem); // *mut T, *const T
        }
        return;
    }
    if k == 38 {
        i += 1;
        if tok_is(i, b"mut\0".as_ptr()) {
            i += 1;
        }
        if tok_kind(i) == 91 {
            if is_slice(t) || (*t).kind == K_ARRAY {
                unify(m, env, i + 1, (*t).elem);
            } else if (*t).kind == K_PTR && (*(*t).elem).kind == K_ARRAY {
                unify(m, env, i + 1, (*(*t).elem).elem);
            }
        } else if (*t).kind == K_PTR {
            unify(m, env, i, (*t).elem);
        } else {
            unify(m, env, i, t); // a struct value is its address
        }
        return;
    }
    if k == 91 {
        if (*t).kind == K_ARRAY {
            unify(m, env, i + 1, (*t).elem);
        }
        return;
    }
    if k != T_ID {
        return;
    }
    let b = find_binding(env, (*tok_at(i)).s);
    if b as usize != 0 {
        if (*b).ty as usize == 0 {
            (*b).ty = settled(t);
        }
        return;
    }
    while tok_kind(i + 1) == T_COL2 {
        i += 2;
    }
    if tok_kind(i + 1) == 60 && (*t).tmpl as usize != 0 && (*(*t).tmpl).name as usize != 0 {
        let mut a = (*t).targs;
        let mut j = i + 2;
        while a as usize != 0 {
            unify(m, env, j, (*a).ty);
            j = skip_type(j) + 1;
            a = (*a).next;
        }
    }
}

// a copy of a template's parameter list, to be bound
unsafe fn fresh_env(g: *mut Template) -> *mut Binding {
    param_list((*g).at + 2)
}

// the token of the variant `name` inside a generic enum (just after its name), or -1
unsafe fn variant_at(g: *mut Template, name: *const u8) -> i64 {
    let mut i = angle_end((*g).at + 2) + 1;
    let mut depth = 0;
    let mut at_name = true;
    while i < NTOKS {
        let k = tok_kind(i);
        if k == 40 || k == 123 || k == 91 {
            depth += 1;
        } else if k == 41 || k == 93 {
            depth -= 1;
        } else if k == 125 {
            if depth == 0 {
                break;
            }
            depth -= 1;
        } else if depth == 0 && k == 44 {
            at_name = true;
        } else if depth == 0 && k == T_ID && at_name {
            if streq((*tok_at(i)).s, name) {
                return i + 1;
            }
            at_name = false;
        }
        i += 1;
    }
    -1
}

// the part of a path after its last `::`
unsafe fn last_segment(path: *mut u8) -> *mut u8 {
    let mut i = strlen(path);
    while i > 0 && *path.add(i - 1) != 58 {
        i -= 1;
    }
    path.add(i)
}

// the generic enum that `path` names a variant of: Some, None, Ok, Err, or Enum::Variant
unsafe fn variant_template(path: *mut u8) -> *mut Template {
    let mut g = 0 as *mut Template;
    if streq(path, b"Some\0".as_ptr()) || streq(path, b"None\0".as_ptr()) {
        g = find_template(b"Option\0".as_ptr());
    } else if streq(path, b"Ok\0".as_ptr()) || streq(path, b"Err\0".as_ptr()) {
        g = find_template(b"Result\0".as_ptr());
    } else if last_segment(path) != path {
        g = find_template(parent_of(path));
    }
    if g as usize != 0 && (*g).kind == G_ENUM && variant_at(g, last_segment(path)) >= 0 {
        return g;
    }
    0 as *mut Template
}

// the variant of the concrete enum t that a path of its template means
unsafe fn variant_of(t: *mut Type, path: *mut u8) -> *mut Sym {
    sym_find(str_cat(str_cat((*t).name, b"::\0".as_ptr()), last_segment(path)))
}
