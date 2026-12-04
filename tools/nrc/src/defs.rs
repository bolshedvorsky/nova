// defs.rs - token kinds, node kinds, type and symbol structures, global state.

// token kinds: single-character punctuation is its ASCII code (< 128)
const T_EOF: i32 = 0;
const T_ID: i32 = 128;
const T_INT: i32 = 129;
const T_STR: i32 = 130;
const T_EQ2: i32 = 131;
const T_NE: i32 = 132;
const T_LE: i32 = 133;
const T_GE: i32 = 134;
const T_AND2: i32 = 135;
const T_OR2: i32 = 136;
const T_SHL: i32 = 137;
const T_SHR: i32 = 138;
const T_ARROW: i32 = 139;
const T_FAT: i32 = 140;
const T_COL2: i32 = 141;
const T_DOT2: i32 = 142;
const T_DOTEQ: i32 = 143;
const T_PLUSEQ: i32 = 144;
const T_MINUSEQ: i32 = 145;
const T_STAREQ: i32 = 146;
const T_SLASHEQ: i32 = 147;
const T_PERCEQ: i32 = 148;
const T_ANDEQ: i32 = 149;
const T_OREQ: i32 = 150;
const T_XOREQ: i32 = 151;
const T_SHLEQ: i32 = 152;
const T_SHREQ: i32 = 153;

struct Token {
    kind: i32,
    line: i32,
    val: i64,
    len: i64,
    s: *mut u8,
    ty: *mut Type,
}

// type kinds
const K_VOID: i32 = 1;
const K_BOOL: i32 = 2;
const K_INT: i32 = 3;
const K_PTR: i32 = 4;
const K_ARRAY: i32 = 5;
const K_STRUCT: i32 = 6;
const K_LIT: i32 = 7;

struct Type {
    kind: i32,
    size: i64,
    align: i64,
    signed: i32,
    len: i64,
    elem: *mut Type,
    fields: *mut Field,
    name: *mut u8,
    done: i32,
    is_str: i32, // a slice that is a &str
    has_drop: i32, // implements Drop
    is_ref: i32, // a pointer that is a reference: `==` looks at what it refers to
    is_enum: i32,
    tmpl: *mut Template, // the generic item this type is an instance of, with its types
    targs: *mut Binding,
    params: *mut Node, // of a function pointer type (is_enum 6; elem is what it returns)
    next: *mut Type,
}

struct Field {
    name: *mut u8,
    ty: *mut Type,
    off: i64,
    next: *mut Field,
}

// node kinds
const N_INT: i32 = 1;
const N_STR: i32 = 2;
const N_ID: i32 = 3;
const N_BIN: i32 = 4;
const N_UN: i32 = 5;
const N_ASSIGN: i32 = 6;
const N_CALL: i32 = 7;
const N_MCALL: i32 = 8;
const N_FIELD: i32 = 9;
const N_INDEX: i32 = 10;
const N_CAST: i32 = 11;
const N_AND: i32 = 12;
const N_OR: i32 = 13;
const N_IF: i32 = 14;
const N_BLOCK: i32 = 15;
const N_SLIT: i32 = 16;
const N_FINIT: i32 = 17;
const N_MATCH: i32 = 18;
const N_ARM: i32 = 19;
const N_PAT: i32 = 20;
const N_LET: i32 = 21;
const N_EXPR: i32 = 22;
const N_WHILE: i32 = 23;
const N_LOOP: i32 = 24;
const N_FOR: i32 = 25;
const N_BREAK: i32 = 26;
const N_CONT: i32 = 27;
const N_RETURN: i32 = 28;
const N_SIZEOF: i32 = 29;
const N_PARAM: i32 = 30;
const N_ALIT: i32 = 31;
const N_REPEAT: i32 = 32;
const N_UNIT: i32 = 33;
const N_TUPLE: i32 = 34; // (a, b, c)
const N_RANGE: i32 = 35; // lo..hi, ..hi, lo.., .., lo..=hi inside an index: a = lo, b = hi, val = 1 when inclusive
const N_ICALL: i32 = 37; // a call through a function pointer: a = the pointer, b = arguments
const N_TRY: i32 = 38; // e?
const N_FORMAT: i32 = 39; // println! and friends: op = which, name/val = the format string, a = arguments
const N_VEC: i32 = 40; // vec![..]: a = items, or op = 1 with a = item and b = count
const N_CLOSURE: i32 = 41; // |a, b| e: a = the parameters (N_PARAM), b = the body, ty = the declared result
const N_LETT: i32 = 36; // let (a, b) = e;   a = names (N_ID chain), c = the value

// operators (node.op)
const O_ADD: i32 = 1;
const O_SUB: i32 = 2;
const O_MUL: i32 = 3;
const O_DIV: i32 = 4;
const O_REM: i32 = 5;
const O_AND: i32 = 6;
const O_OR: i32 = 7;
const O_XOR: i32 = 8;
const O_SHL: i32 = 9;
const O_SHR: i32 = 10;
const O_EQ: i32 = 11;
const O_NE: i32 = 12;
const O_LT: i32 = 13;
const O_LE: i32 = 14;
const O_GT: i32 = 15;
const O_GE: i32 = 16;
const O_NEG: i32 = 17;
const O_NOT: i32 = 18;
const O_DEREF: i32 = 19;
const O_ADDR: i32 = 20;

// pattern kinds (node.op of N_PAT)
const P_VAL: i32 = 1;
const P_RANGE: i32 = 2;
const P_WILD: i32 = 3;
const P_NAME: i32 = 4;
const P_STR: i32 = 6; // a string literal: name = bytes, val = length
const P_VARIANT: i32 = 5; // E::V(p, ..) or E::V { f, g: p }: name = "E::V", a = sub-patterns

struct Node {
    kind: i32,
    op: i32,
    line: i32,
    val: i64,
    val2: i64,
    name: *mut u8,
    full: *mut u8, // the item a name refers to, when `name` may also be a local
    ty: *mut Type,
    a: *mut Node,
    b: *mut Node,
    c: *mut Node,
    next: *mut Node,
}

// global symbols
const G_FUNC: i32 = 1;
const G_STATIC: i32 = 2;
const G_CONST: i32 = 3;
const G_STRCONST: i32 = 5; // a &str constant: init = the literal
const G_VARIANT: i32 = 4; // a variant of an enum that carries data: val = tag, fields = its payload

struct Sym {
    name: *mut u8,
    kind: i32,
    ty: *mut Type,
    val: i64,
    node: *mut Node,
    params: *mut Node,
    ret: *mut Type,
    defined: i32,
    extern_fn: i32,
    code_off: i64,
    patches: *mut Patch,
    init: *mut Node,
    fields: *mut Field,
    nfields: i64,
    lazy: i32, // a method of a generic type: compiled only if called
    next: *mut Sym,
}

struct Patch {
    at: i64,
    next: *mut Patch,
}

struct Local {
    name: *mut u8,
    ty: *mut Type,
    off: i64,
    frozen: i32, // declared without `mut`
    unset: i32,  // declared without a value and not yet assigned
    closure: *mut Node, // a local that names a closure
    visible: i64,       // and how many locals there were when it was defined
    flag: i64,   // frame offset of "still owns its value", -1 when there is nothing to drop
}

static mut TOKS: *mut Token = 0 as *mut Token;
static mut NTOKS: i64 = 0;
static mut TP: i64 = 0;
