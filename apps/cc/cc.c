/*
 * MiniC: a tiny C-subset compiler + stack VM.
 *
 * Language: int only (64-bit). Global/local variables and int arrays,
 * functions with int params, if/else, while, for, break, continue, return,
 * operators + - * / % < > <= >= == != && || ! unary-, = += -= *= /= ++ --.
 * Builtins: print(n) putchar(c) prints("str") getchar()
 *
 * Single pass recursive descent, emitting bytecode directly.
 */
#include "cc.h"

/* The compiler core is freestanding: no OS headers, all console I/O goes through the hooks declared in cc.h. */
typedef long long i64;
typedef unsigned long long u64;
typedef unsigned char u8;

#define MAXCODE 32768
#define MEMSZ   262144
#define MAXSYM  1024
#define MAXFN   256
#define MAXFIX  4096
#define STRPOOL 16384
#define MAXLOOP 32
#define MAXBRK  64
#define MAXSTRUCT 64
#define MAXMEM  32
#define MAXARR  65536

enum { T_EOF = 256, T_NUM, T_ID, T_STR, T_EQ, T_NE, T_LE, T_GE, T_AND, T_OR,
       T_INC, T_DEC, T_ADDEQ, T_SUBEQ, T_MULEQ, T_DIVEQ,
       T_INT, T_VOID, T_IF, T_ELSE, T_WHILE, T_FOR, T_RET, T_BREAK, T_CONT, T_CHAR,
       T_STRUCT, T_SIZEOF, T_ARROW };

enum { O_PUSH, O_LADDR, O_LOAD, O_STORE, O_POP, O_DUP,
       O_ADD, O_SUB, O_MUL, O_DIV, O_MOD, O_LT, O_GT, O_LE, O_GE, O_EQ, O_NE,
       O_NEG, O_NOT, O_JMP, O_JZ, O_JNZ, O_CALL, O_RET, O_ENTER,
       O_PRINT, O_PUTC, O_PRINTS, O_GETC, O_HALT, O_PRINTF };

typedef struct { int op; i64 a; } Ins;
typedef struct { char name[32]; int global; int isarr; i64 off; int sidx; int ptr; i64 slots; } Sym;   /* sidx: struct type or -1 */
typedef struct { char name[32]; int off, sidx, ptr, isarr; i64 count; } Mem;                      /* a struct member */
typedef struct { char name[32]; int size, nmem, defined; Mem mem[MAXMEM]; } StructDef;
typedef struct { char name[32]; int addr; int nparams; int defined; int prel; } Fn;
typedef struct { int pos; int fn; int nargs; int line; } Fix;
typedef struct { int cont; int nbrk; int brk[MAXBRK]; } Loop;

static Ins   code[MAXCODE];  static int ncode;
static i64   mem[MEMSZ];     static int nglobals;
static char  strpool[STRPOOL]; static int nstr;
static Sym   syms[MAXSYM];   static int nsyms;
static Fn    fns[MAXFN];     static int nfns;
static Fix   fixes[MAXFIX];  static int nfix;
static Loop  loops[MAXLOOP]; static int nloops;
static StructDef structs[MAXSTRUCT]; static int nstructs;
static int   sv_start, sv_end;        /* code range of an expression that is exactly a struct address */
static int   cur_nparams, nlocals;
static int   lv_start, lv_end;
static int   prelude_mode;

static const char *p;
static int  line, err, errline;
static char errmsg[64];
static int  tok;
static i64  tokval;
static char tokname[32];

int cc_code_size(void) { return ncode; }

/* ---------- helpers ---------- */
static int str_eq(const char *a, const char *b) { while (*a && *a == *b) a++, b++; return *a == *b; }
static void str_cpy(char *d, const char *s, int max) { int i = 0; while (s[i] && i < max - 1) { d[i] = s[i]; i++; } d[i] = 0; }

static void next(void);
static void error(const char *m) {
    if (err) return;
    err = 1; errline = line; str_cpy(errmsg, m, sizeof errmsg); tok = T_EOF;
}
static void expect(int c) {
    if (tok == c) { next(); return; }
    char m[16] = "expected 'x'"; m[10] = (char)c; error(m);
}
static int emit(int op, i64 a) {
    if (ncode >= MAXCODE) { error("program too large"); return 0; }
    code[ncode].op = op; code[ncode].a = a; return ncode++;
}

/* ---------- lexer ---------- */
static int esc(char c) { return c == 'n' ? 10 : c == 't' ? 9 : c == 'r' ? 13 : c == '0' ? 0 : c; }
static int is_id0(char c) { return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_'; }
static int is_dig(char c) { return c >= '0' && c <= '9'; }

static void next(void) {
    if (err) { tok = T_EOF; return; }
    for (;;) {
        while (*p == ' ' || *p == '\t' || *p == '\r' || *p == '\n') { if (*p == '\n') line++; p++; }
        if (p[0] == '/' && p[1] == '/') { while (*p && *p != '\n') p++; continue; }
        if (p[0] == '/' && p[1] == '*') {
            p += 2;
            while (*p && !(p[0] == '*' && p[1] == '/')) { if (*p == '\n') line++; p++; }
            if (!*p) { error("unterminated comment"); return; }
            p += 2; continue;
        }
        break;
    }
    if (!*p) { tok = T_EOF; return; }
    if (is_dig(*p)) {
        i64 v = 0;
        if (p[0] == '0' && (p[1] == 'x' || p[1] == 'X')) {
            p += 2;
            for (;; p++) {
                if (is_dig(*p)) v = v * 16 + (*p - '0');
                else if (*p >= 'a' && *p <= 'f') v = v * 16 + (*p - 'a' + 10);
                else if (*p >= 'A' && *p <= 'F') v = v * 16 + (*p - 'A' + 10);
                else break;
            }
        } else while (is_dig(*p)) v = v * 10 + (*p++ - '0');
        tok = T_NUM; tokval = v; return;
    }
    if (is_id0(*p)) {
        int n = 0;
        while (is_id0(*p) || is_dig(*p)) { if (n < 31) tokname[n++] = *p; p++; }
        tokname[n] = 0; tok = T_ID;
        if (str_eq(tokname, "int")) tok = T_INT;
        else if (str_eq(tokname, "void")) tok = T_VOID;
        else if (str_eq(tokname, "char")) tok = T_CHAR;
        else if (str_eq(tokname, "struct")) tok = T_STRUCT;
        else if (str_eq(tokname, "sizeof")) tok = T_SIZEOF;
        else if (str_eq(tokname, "if")) tok = T_IF;
        else if (str_eq(tokname, "else")) tok = T_ELSE;
        else if (str_eq(tokname, "while")) tok = T_WHILE;
        else if (str_eq(tokname, "for")) tok = T_FOR;
        else if (str_eq(tokname, "return")) tok = T_RET;
        else if (str_eq(tokname, "break")) tok = T_BREAK;
        else if (str_eq(tokname, "continue")) tok = T_CONT;
        return;
    }
    if (*p == '\'') {
        p++; char c = *p++;
        if (c == '\\') c = (char)esc(*p++);
        if (*p != '\'') { error("bad character literal"); return; }
        p++; tok = T_NUM; tokval = (u8)c; return;
    }
    if (*p == '"') {
        p++; tokval = nstr;
        while (*p != '"') {
            if (!*p || *p == '\n') { error("unterminated string"); return; }
            char c = *p++;
            if (c == '\\') c = (char)esc(*p++);
            if (nstr >= STRPOOL - 1) { error("too many strings"); return; }
            strpool[nstr++] = c;
        }
        p++; strpool[nstr++] = 0; tok = T_STR; return;
    }
    char c = *p, d = p[1]; p++;
    switch (c) {
    case '=': if (d == '=') { p++; tok = T_EQ; } else tok = '='; return;
    case '!': if (d == '=') { p++; tok = T_NE; } else tok = '!'; return;
    case '<': if (d == '=') { p++; tok = T_LE; } else tok = '<'; return;
    case '>': if (d == '=') { p++; tok = T_GE; } else tok = '>'; return;
    case '&': if (d == '&') { p++; tok = T_AND; } else tok = '&'; return;
    case '|': if (d == '|') { p++; tok = T_OR; return; } error("unexpected '|'"); return;
    case '+': if (d == '+') { p++; tok = T_INC; } else if (d == '=') { p++; tok = T_ADDEQ; } else tok = '+'; return;
    case '-': if (d == '-') { p++; tok = T_DEC; } else if (d == '=') { p++; tok = T_SUBEQ; } else if (d == '>') { p++; tok = T_ARROW; } else tok = '-'; return;
    case '*': if (d == '=') { p++; tok = T_MULEQ; } else tok = '*'; return;
    case '/': if (d == '=') { p++; tok = T_DIVEQ; } else tok = '/'; return;
    case '%': case '(': case ')': case '{': case '}': case '[': case ']': case ';': case ',': case '.':
        tok = c; return;
    default: error("unexpected character");
    }
}

/* ---------- symbols & functions ---------- */
static Sym *lookup(const char *n) {
    for (int i = nsyms - 1; i >= 0; i--) if (str_eq(syms[i].name, n)) return &syms[i];
    return 0;
}
static void addsym_t(const char *n, int global, int isarr, i64 off, int sidx, int ptr, i64 slots) {
    if (nsyms >= MAXSYM) { error("too many symbols"); return; }
    str_cpy(syms[nsyms].name, n, 32);
    syms[nsyms].global = global; syms[nsyms].isarr = isarr; syms[nsyms].off = off;
    syms[nsyms].sidx = sidx; syms[nsyms].ptr = ptr; syms[nsyms].slots = slots; nsyms++;
}

/* ---- struct types ---- */
static int struct_find(const char *n) {
    for (int i = 0; i < nstructs; i++) if (str_eq(structs[i].name, n)) return i;
    return -1;
}
static int struct_declare(const char *n) {
    int i = struct_find(n);
    if (i >= 0) return i;
    if (nstructs >= MAXSTRUCT) { error("too many struct types"); return 0; }
    str_cpy(structs[nstructs].name, n, 32); structs[nstructs].size = 0; structs[nstructs].nmem = 0; structs[nstructs].defined = 0;
    return nstructs++;
}
static Mem *member_find(int si, const char *n) {
    for (int i = 0; i < structs[si].nmem; i++) if (str_eq(structs[si].mem[i].name, n)) return &structs[si].mem[i];
    return 0;
}
/* parse "int" / "char" / "void" / "struct Name"; *sidx = struct index or -1. Returns 0 if tok is not a type. */
static int parse_type(int *sidx) {
    if (tok == T_INT || tok == T_CHAR || tok == T_VOID) { *sidx = -1; next(); return 1; }
    if (tok == T_STRUCT) {
        next();
        if (tok != T_ID) { error("expected a struct name"); return 0; }
        *sidx = struct_declare(tokname); next(); return 1;
    }
    return 0;
}
static i64 type_slots(int sidx, int ptr) {                      /* slots one value of this type occupies */
    if (sidx < 0 || ptr) return 1;
    if (structs[sidx].size == 0) { error("struct is not defined (or contains itself)"); return 1; }
    return structs[sidx].size;
}
static void parse_struct_def(int si) {                          /* tok == '{' */
    next();
    StructDef *sd = &structs[si];
    if (sd->defined) { error("struct defined twice"); return; }
    sd->defined = 1;
    int off = 0;
    while (tok != '}' && tok != T_EOF && !err) {
        int msi;
        if (!parse_type(&msi)) { error("expected a member type"); return; }
        for (;;) {
            int ptr = 0, isarr = 0; i64 count = 1;
            while (tok == '*') { ptr = 1; next(); }
            if (tok != T_ID) { error("expected a member name"); return; }
            char mn[32]; str_cpy(mn, tokname, 32); next();
            if (tok == '[') {
                next();
                if (tok != T_NUM || tokval <= 0 || tokval > MAXARR) { error("bad array size"); return; }
                count = tokval; isarr = 1; next(); expect(']');
            }
            if (sd->nmem >= MAXMEM) { error("too many members"); return; }
            if (msi == si && !ptr) { error("a struct cannot contain itself (use a pointer)"); return; }
            Mem *m = &sd->mem[sd->nmem++];
            str_cpy(m->name, mn, 32); m->off = off; m->sidx = msi; m->ptr = ptr; m->isarr = isarr; m->count = count;
            off += (int)(type_slots(msi, ptr) * count);
            if (tok == ',') { next(); continue; }
            break;
        }
        expect(';');
    }
    expect('}');
    sd->size = off ? off : 1;
}
static int fn_find(const char *n) {
    for (int i = 0; i < nfns; i++) if (str_eq(fns[i].name, n)) return i;
    if (nfns >= MAXFN) { error("too many functions"); return 0; }
    str_cpy(fns[nfns].name, n, 32); fns[nfns].defined = 0; fns[nfns].nparams = -1;
    return nfns++;
}

/* ---------- expressions ---------- */
/* Copy a string literal into VM memory (global area, one slot per char); returns its address. */
static i64 alloc_string(const char *str) {
    i64 a = nglobals;
    for (;;) {
        if (nglobals >= MEMSZ / 2) { error("globals too large"); return 0; }
        mem[nglobals++] = (u8)*str;
        if (!*str) break;
        str++;
    }
    return a;
}

static void parse_assign(void);

static void incdec(int start, int d, int post) {
    if (!(lv_start == start && lv_end == ncode)) { error("++/-- needs a variable"); return; }
    ncode--;                                   /* drop the LOAD, keep the address */
    emit(O_DUP, 0); emit(O_LOAD, 0); emit(O_PUSH, 1);
    emit(d > 0 ? O_ADD : O_SUB, 0); emit(O_STORE, 0);
    if (post) { emit(O_PUSH, 1); emit(d > 0 ? O_SUB : O_ADD, 0); }
}

static void parse_call(const char *name) {
    next();  /* '(' */
    if (str_eq(name, "print") || str_eq(name, "putchar")) {
        parse_assign(); expect(')');
        emit(name[1] == 'r' ? O_PRINT : O_PUTC, 0); return;
    }
    if (str_eq(name, "getchar")) { expect(')'); emit(O_GETC, 0); return; }
    if (str_eq(name, "prints")) { parse_assign(); expect(')'); emit(O_PRINTS, 0); return; }
    if (str_eq(name, "printf")) {
        int n = 0;
        if (tok != ')') for (;;) { parse_assign(); n++; if (tok == ',') { next(); continue; } break; }
        expect(')');
        if (n < 1) { error("printf needs a format string"); return; }
        emit(O_PRINTF, n); return;
    }
    int nargs = 0;
    if (tok != ')') for (;;) { parse_assign(); nargs++; if (tok == ',') { next(); continue; } break; }
    expect(')');
    int fi = fn_find(name);
    int pos = emit(O_CALL, 0);
    if (nfix >= MAXFIX) { error("too many calls"); return; }
    fixes[nfix].pos = pos; fixes[nfix].fn = fi; fixes[nfix].nargs = nargs; fixes[nfix].line = line; nfix++;
}

/* Variables of struct type (or pointer to struct, or array of structs), with member chains:
 *   p.x   pp->x   a[i].x   r.tl.y   n->next->val   p->arr[3]
 * On entry the variable's address is on the stack. A struct is addressed by its first slot. */
static void parse_struct_expr(Sym *s, int start) {
    int si = s->sidx, isptr = 0, ssz = structs[si].size;
    if (!s->isarr && structs[si].size == 0 && !s->ptr) { error("struct is not defined"); return; }
    if (s->ptr && !s->isarr) {                             /* pointer variable: its value is the struct address */
        emit(O_LOAD, 0); isptr = 1;
        lv_start = start; lv_end = ncode;                   /* still assignable: p = q */
        if (tok == '[') {                                   /* p[i] == element i (scaled by the struct size) */
            next(); parse_assign(); expect(']');
            emit(O_PUSH, ssz); emit(O_MUL, 0); emit(O_ADD, 0); isptr = 0;
        }
    } else if (s->isarr && tok == '[') {
        next(); parse_assign(); expect(']');
        emit(O_PUSH, ssz); emit(O_MUL, 0); emit(O_ADD, 0);
    }
    while (tok == '.' || tok == T_ARROW) {
        int arrow = tok == T_ARROW;
        if (arrow != isptr) { error(arrow ? "-> needs a pointer to a struct" : ". needs a struct (use -> on a pointer)"); return; }
        next();
        if (tok != T_ID) { error("expected a member name"); return; }
        Mem *m = member_find(si, tokname);
        if (!m) { error("no such member"); return; }
        next();
        if (m->off) { emit(O_PUSH, m->off); emit(O_ADD, 0); }       /* address of the member */
        if (m->sidx >= 0 && !m->ptr) {                              /* nested struct (or array of them) */
            if (m->isarr && tok == '[') {
                next(); parse_assign(); expect(']');
                emit(O_PUSH, structs[m->sidx].size); emit(O_MUL, 0); emit(O_ADD, 0);
            }
            si = m->sidx; isptr = 0; continue;
        }
        if (m->isarr) {
            if (tok != '[') { sv_start = sv_end = -1; return; }     /* array member decays to its address */
            next(); parse_assign(); expect(']'); emit(O_ADD, 0);
        }
        emit(O_LOAD, 0);
        lv_start = start; lv_end = ncode;
        if (m->sidx >= 0 && m->ptr && !m->isarr) { si = m->sidx; isptr = 1; continue; }   /* pointer to struct: keep chaining */
        if (tok == T_INC || tok == T_DEC) { incdec(start, tok == T_INC ? 1 : -1, 1); next(); }
        return;
    }
    if (!isptr) { sv_start = start; sv_end = ncode; }              /* a struct value: its address, no LOAD */
}

static void parse_primary(void) {
    if (tok == T_NUM) { emit(O_PUSH, tokval); next(); return; }
    if (tok == '(') { next(); parse_assign(); expect(')'); return; }
    if (tok == T_STR) { emit(O_PUSH, alloc_string(strpool + tokval)); next(); return; }
    if (tok != T_ID) { error("expected expression"); return; }
    char name[32]; str_cpy(name, tokname, 32); next();
    if (tok == '(') { parse_call(name); return; }
    int start = ncode;
    Sym *s = lookup(name);
    if (!s) { error("undeclared variable"); return; }
    emit(s->global ? O_PUSH : O_LADDR, s->off);
    if (s->sidx >= 0) { parse_struct_expr(s, start); return; }
    if (s->isarr && tok != '[') return;           /* array name decays to its address */
    if (tok == '[') {
        if (!s->isarr) emit(O_LOAD, 0);            /* pointer variable: index from its value */
        next(); parse_assign(); expect(']'); emit(O_ADD, 0);
    }
    emit(O_LOAD, 0);
    lv_start = start; lv_end = ncode;
    if (tok == T_INC || tok == T_DEC) { incdec(start, tok == T_INC ? 1 : -1, 1); next(); }
}

static void parse_unary(void) {
    if (tok == '-') { next(); parse_unary(); emit(O_NEG, 0); return; }
    if (tok == '!') { next(); parse_unary(); emit(O_NOT, 0); return; }
    if (tok == '+') { next(); parse_unary(); return; }
    if (tok == T_SIZEOF) {                         /* sizeof(type) / sizeof(variable), in 64-bit slots */
        next(); expect('(');
        i64 sz = 1; int sidx;
        if (parse_type(&sidx)) { int ptr = 0; while (tok == '*') { ptr = 1; next(); } sz = type_slots(sidx, ptr); }
        else if (tok == T_ID) {
            Sym *v = lookup(tokname);
            if (!v) { error("undeclared variable"); return; }
            sz = v->slots; next();
        } else { error("sizeof needs a type or a variable"); return; }
        expect(')'); emit(O_PUSH, sz); return;
    }
    if (tok == '*') {                              /* dereference: *p  (assignable) */
        int start = ncode; next(); parse_unary(); emit(O_LOAD, 0);
        lv_start = start; lv_end = ncode; return;
    }
    if (tok == '&') {                              /* address-of: &x, &a[i] */
        int start = ncode; next(); parse_unary();
        if (sv_start == start && sv_end == ncode) { sv_start = sv_end = -1; return; }     /* &structvar: already an address */
        if (!(lv_start == start && lv_end == ncode)) { error("& needs a variable"); return; }
        ncode--; lv_start = lv_end = -1; return;
    }
    if (tok == T_INC || tok == T_DEC) {
        int d = tok == T_INC ? 1 : -1, start = ncode;
        next(); parse_unary(); incdec(start, d, 0); return;
    }
    parse_primary();
}

static int prec(int t) {
    switch (t) {
    case T_OR: return 1;
    case T_AND: return 2;
    case T_EQ: case T_NE: return 3;
    case '<': case '>': case T_LE: case T_GE: return 4;
    case '+': case '-': return 5;
    case '*': case '/': case '%': return 6;
    }
    return 0;
}

static void parse_bin(int minp) {
    parse_unary();
    for (;;) {
        int op = tok, pr = prec(op);
        if (err || pr == 0 || pr < minp) return;
        next();
        if (op == T_AND) {
            int j1 = emit(O_JZ, 0); parse_bin(pr + 1); int j2 = emit(O_JZ, 0);
            emit(O_PUSH, 1); int j3 = emit(O_JMP, 0);
            code[j1].a = code[j2].a = ncode; emit(O_PUSH, 0); code[j3].a = ncode;
        } else if (op == T_OR) {
            int j1 = emit(O_JNZ, 0); parse_bin(pr + 1); int j2 = emit(O_JNZ, 0);
            emit(O_PUSH, 0); int j3 = emit(O_JMP, 0);
            code[j1].a = code[j2].a = ncode; emit(O_PUSH, 1); code[j3].a = ncode;
        } else {
            parse_bin(pr + 1);
            switch (op) {
            case '+': emit(O_ADD, 0); break;  case '-': emit(O_SUB, 0); break;
            case '*': emit(O_MUL, 0); break;  case '/': emit(O_DIV, 0); break;
            case '%': emit(O_MOD, 0); break;  case '<': emit(O_LT, 0); break;
            case '>': emit(O_GT, 0); break;   case T_LE: emit(O_LE, 0); break;
            case T_GE: emit(O_GE, 0); break;  case T_EQ: emit(O_EQ, 0); break;
            case T_NE: emit(O_NE, 0); break;
            }
        }
    }
}

static void parse_assign(void) {
    int start = ncode;
    parse_bin(1);
    int t = tok;
    if (t == '=' || t == T_ADDEQ || t == T_SUBEQ || t == T_MULEQ || t == T_DIVEQ) {
        if (!(lv_start == start && lv_end == ncode)) { error("left side is not assignable"); return; }
        next(); ncode--;                       /* drop LOAD, keep address */
        if (t != '=') { emit(O_DUP, 0); emit(O_LOAD, 0); }
        parse_assign();
        if (t == T_ADDEQ) emit(O_ADD, 0);
        else if (t == T_SUBEQ) emit(O_SUB, 0);
        else if (t == T_MULEQ) emit(O_MUL, 0);
        else if (t == T_DIVEQ) emit(O_DIV, 0);
        emit(O_STORE, 0);
    }
}

/* ---------- statements ---------- */
static void parse_stmt(void);

static void parse_block(void) {
    expect('{');
    int mark = nsyms;
    while (tok != '}' && tok != T_EOF) parse_stmt();
    expect('}');
    nsyms = mark;
}

static void parse_local_decl(void) {
    int sidx;
    if (!parse_type(&sidx)) { error("expected a type"); return; }
    for (;;) {
        int ptr = 0;
        while (tok == '*') { ptr = 1; next(); }
        if (tok != T_ID) { error("expected variable name"); return; }
        char n[32]; str_cpy(n, tokname, 32); next();
        i64 each = type_slots(sidx, ptr);
        if (tok == '[') {
            next();
            if (tok != T_NUM || tokval <= 0 || tokval > MAXARR) { error("bad array size"); return; }
            i64 cnt = tokval; next(); expect(']');
            addsym_t(n, 0, 1, nlocals, sidx, ptr, cnt * each); nlocals += (int)(cnt * each);
        } else {
            int off = nlocals; nlocals += (int)each; addsym_t(n, 0, 0, off, sidx, ptr, each);
            if (tok == '=') {
                if (sidx >= 0 && !ptr) { error("struct variables cannot be initialised (assign the members)"); return; }
                next(); emit(O_LADDR, off); parse_assign(); emit(O_STORE, 0); emit(O_POP, 0);
            }
        }
        if (tok == ',') { next(); continue; }
        break;
    }
}

static void patch_breaks(void) {
    for (int i = 0; i < loops[nloops - 1].nbrk; i++) code[loops[nloops - 1].brk[i]].a = ncode;
}

static void parse_stmt(void) {
    if (err) return;
    switch (tok) {
    case '{': parse_block(); return;
    case ';': next(); return;
    case T_INT: case T_CHAR: case T_STRUCT: parse_local_decl(); expect(';'); return;
    case T_IF: {
        next(); expect('('); parse_assign(); expect(')');
        int jz = emit(O_JZ, 0); parse_stmt();
        if (tok == T_ELSE) {
            int jmp = emit(O_JMP, 0); code[jz].a = ncode; next(); parse_stmt(); code[jmp].a = ncode;
        } else code[jz].a = ncode;
        return;
    }
    case T_WHILE: {
        if (nloops >= MAXLOOP) { error("loops nested too deeply"); return; }
        next(); int top = ncode;
        expect('('); parse_assign(); expect(')');
        int jz = emit(O_JZ, 0);
        loops[nloops].cont = top; loops[nloops].nbrk = 0; nloops++;
        parse_stmt(); emit(O_JMP, top);
        code[jz].a = ncode; patch_breaks(); nloops--;
        return;
    }
    case T_FOR: {
        if (nloops >= MAXLOOP) { error("loops nested too deeply"); return; }
        next(); expect('(');
        int mark = nsyms;
        if (tok == T_INT || tok == T_CHAR || tok == T_STRUCT) parse_local_decl();
        else if (tok != ';') { parse_assign(); emit(O_POP, 0); }
        expect(';');
        int top = ncode, jz = -1;
        if (tok != ';') { parse_assign(); jz = emit(O_JZ, 0); }
        expect(';');
        int jb = emit(O_JMP, 0), step = ncode;
        if (tok != ')') { parse_assign(); emit(O_POP, 0); }
        expect(')'); emit(O_JMP, top);
        code[jb].a = ncode;
        loops[nloops].cont = step; loops[nloops].nbrk = 0; nloops++;
        parse_stmt(); emit(O_JMP, step);
        if (jz >= 0) code[jz].a = ncode;
        patch_breaks(); nloops--; nsyms = mark;
        return;
    }
    case T_RET:
        next();
        if (tok == ';') emit(O_PUSH, 0); else parse_assign();
        expect(';'); emit(O_RET, cur_nparams); return;
    case T_BREAK:
        next(); expect(';');
        if (!nloops) { error("break outside loop"); return; }
        if (loops[nloops - 1].nbrk >= MAXBRK) { error("too many breaks"); return; }
        loops[nloops - 1].brk[loops[nloops - 1].nbrk++] = emit(O_JMP, 0); return;
    case T_CONT:
        next(); expect(';');
        if (!nloops) { error("continue outside loop"); return; }
        emit(O_JMP, loops[nloops - 1].cont); return;
    default:
        parse_assign(); emit(O_POP, 0); expect(';');
    }
}

/* ---------- top level ---------- */
static void parse_function(const char *name) {
    next();  /* '(' */
    char pn[8][32]; int psi[8], pptr[8], np = 0;
    if (tok == T_VOID) next();
    else if (tok != ')') for (;;) {
        int sidx;
        if (!parse_type(&sidx)) { error("expected a parameter type"); return; }
        int ptr = 0;
        while (tok == '*') { ptr = 1; next(); }
        if (sidx >= 0 && !ptr) { error("structs are passed by pointer (struct S *p)"); return; }
        if (tok != T_ID) { error("expected parameter name"); return; }
        if (np >= 8) { error("too many parameters"); return; }
        str_cpy(pn[np], tokname, 32); psi[np] = sidx; pptr[np] = ptr; np++; next();
        if (tok == '[') { next(); expect(']'); pptr[np - 1] = 1; }       /* int a[] == pointer */
        if (tok == ',') { next(); continue; }
        break;
    }
    expect(')');
    int fi = fn_find(name);
    if (err) return;
    if (tok == ';') { next(); if (!fns[fi].defined) fns[fi].nparams = np; return; }
    if (fns[fi].defined && !(fns[fi].prel && !prelude_mode)) { error("function defined twice"); return; }
    fns[fi].prel = prelude_mode;                  /* library functions may be overridden by the program */
    fns[fi].defined = 1; fns[fi].nparams = np; fns[fi].addr = ncode;
    cur_nparams = np; nlocals = 0; nloops = 0;
    int mark = nsyms;
    for (int i = 0; i < np; i++) addsym_t(pn[i], 0, 0, -2 - (np - i), psi[i], pptr[i], 1);
    int en = emit(O_ENTER, 0);
    if (tok != '{') { error("expected '{'"); return; }
    parse_block();
    emit(O_PUSH, 0); emit(O_RET, np);
    code[en].a = nlocals;
    nsyms = mark;
}

static void parse_global(const char *first, int sidx, int ptr) {
    char n[32]; str_cpy(n, first, 32);
    for (;;) {
        i64 each = type_slots(sidx, ptr);
        if (tok == '[') {
            next();
            if (tok != T_NUM || tokval <= 0) { error("bad array size"); return; }
            i64 sz = tokval * each; next(); expect(']');
            if (nglobals + sz > MEMSZ / 2) { error("globals too large"); return; }
            addsym_t(n, 1, 1, nglobals, sidx, ptr, sz); nglobals += (int)sz;
        } else {
            if (nglobals + each > MEMSZ / 2) { error("globals too large"); return; }
            int off = nglobals; nglobals += (int)each; addsym_t(n, 1, 0, off, sidx, ptr, each);
            if (tok == '=') {
                if (sidx >= 0 && !ptr) { error("struct variables cannot be initialised (assign the members)"); return; }
                next(); int neg = 0;
                if (tok == T_STR) { mem[off] = alloc_string(strpool + tokval); next(); }
                else {
                    if (tok == '-') { neg = 1; next(); }
                    if (tok != T_NUM) { error("global initializer must be a number or string"); return; }
                    mem[off] = neg ? -tokval : tokval; next();
                }
            }
        }
        if (tok == ',') {
            next(); ptr = 0;
            while (tok == '*') { ptr = 1; next(); }
            if (tok != T_ID) { error("expected variable name"); return; }
            str_cpy(n, tokname, 32); next(); continue;
        }
        break;
    }
    expect(';');
}

/* Library written in MiniC itself; compiled before every program. Programs may redefine any of it. */
static const char prelude[] =
    "int strlen(char *s) { int n = 0; while (s[n]) n++; return n; }\n"
    "int strcmp(char *a, char *b) { int i = 0; while (a[i] && a[i] == b[i]) i++; return a[i] - b[i]; }\n"
    "int strcpy(char *d, char *s) { int i = 0; while (s[i]) { d[i] = s[i]; i++; } d[i] = 0; return i; }\n"
    "int strcat(char *d, char *s) { int n = strlen(d); return n + strcpy(d + n, s); }\n"
    "int atoi(char *s) { int n = 0; int i = 0; int neg = 0; if (s[0] == '-') { neg = 1; i = 1; }\n"
    "  while (s[i] >= '0' && s[i] <= '9') { n = n * 10 + s[i] - '0'; i++; } if (neg) return -n; return n; }\n"
    "int abs(int x) { if (x < 0) return -x; return x; }\n"
    "int min(int a, int b) { if (a < b) return a; return b; }\n"
    "int max(int a, int b) { if (a > b) return a; return b; }\n"
    "int puts(char *s) { prints(s); putchar(10); return 0; }\n"
    "int isdigit(int c) { return c >= '0' && c <= '9'; }\n"
    "int isalpha(int c) { return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z'); }\n"
    "int toupper(int c) { if (c >= 'a' && c <= 'z') return c - 32; return c; }\n"
    "int tolower(int c) { if (c >= 'A' && c <= 'Z') return c + 32; return c; }\n"
    "int readline(char *buf, int max) { int n = 0; int c = getchar();\n"
    "  while (c != 10 && n < max - 1) { if (c == 8) { if (n > 0) n--; } else { buf[n] = c; n++; } c = getchar(); }\n"
    "  buf[n] = 0; return n; }\n";

static void parse_unit(const char *text) {
    p = text; line = 1; next();
    while (tok != T_EOF && !err) {
        int sidx = -1;
        if (tok == T_STRUCT) {
            next();
            if (tok != T_ID) { error("expected a struct name"); break; }
            sidx = struct_declare(tokname); next();
            if (tok == '{') { parse_struct_def(sidx); expect(';'); continue; }     /* struct Name { ... }; */
        } else if (tok == T_INT || tok == T_VOID || tok == T_CHAR) next();
        else { error("expected function or variable declaration"); break; }
        int ptr = 0;
        while (tok == '*') { ptr = 1; next(); }
        if (tok != T_ID) { error("expected a name"); break; }
        char name[32]; str_cpy(name, tokname, 32); next();
        if (tok == '(') parse_function(name); else parse_global(name, sidx, ptr);
    }
}

int cc_compile(const char *src) {
    for (int i = 0; i < MEMSZ; i++) mem[i] = 0;
    ncode = nsyms = nfns = nfix = nstr = nloops = nstructs = 0;
    nglobals = 1;                              /* address 0 stays unused: it is NULL */
    err = 0; lv_start = lv_end = sv_start = sv_end = -1;
    emit(O_CALL, 0); emit(O_HALT, 0);          /* prelude: call main, then halt */
    prelude_mode = 1; parse_unit(prelude);
    prelude_mode = 0; if (!err) parse_unit(src);
    if (!err) {
        for (int i = 0; i < nfix; i++) {
            Fn *f = &fns[fixes[i].fn];
            if (!f->defined) { line = fixes[i].line; error("call to undefined function"); break; }
            if (f->nparams != fixes[i].nargs) { line = fixes[i].line; error("wrong number of arguments"); break; }
            code[fixes[i].pos].a = f->addr;
        }
    }
    if (!err) {
        int mi = -1;
        for (int i = 0; i < nfns; i++) if (str_eq(fns[i].name, "main")) mi = i;
        if (mi < 0 || !fns[mi].defined) { line = 1; error("no main() function"); }
        else if (fns[mi].nparams != 0) { line = 1; error("main() must take no parameters"); }
        else code[0].a = fns[mi].addr;
    }
    if (err) {
        cc_color(0x0C);
        cc_puts("error: line "); cc_putnum(errline); cc_puts(": "); cc_puts(errmsg); cc_putc('\n');
        cc_color(-1);
        return 1;
    }
    return 0;
}

/* ---------- virtual machine ---------- */
/* Output one printf field: `n` characters from `ch` (each in its own slot), optional '-' sign, padded to `width`. */
static i64 out_field(const i64 *ch, i64 n, int neg, i64 width, int left, int zero) {
    i64 cnt = 0, pad = width > n + neg ? width - n - neg : 0;
    if (!left && !zero) for (i64 i = 0; i < pad; i++) { cc_putc(' '); cnt++; }
    if (neg) { cc_putc('-'); cnt++; }
    if (!left && zero) for (i64 i = 0; i < pad; i++) { cc_putc('0'); cnt++; }
    for (i64 i = 0; i < n; i++) cc_putc((int)ch[i]);
    cnt += n;
    if (left) for (i64 i = 0; i < pad; i++) { cc_putc(' '); cnt++; }
    return cnt;
}

/* printf(fmt, ...): fmt is an address in VM memory, args are values. Supports %d %i %u %x %X %c %s %%,
 * flags '-' and '0', a field width, and an ignored 'l' length modifier. Returns characters written. */
static i64 vm_printf(i64 fmt, const i64 *args, int nargs) {
    i64 count = 0; int ai = 0;
    for (i64 a = fmt; a >= 0 && a < MEMSZ && mem[a]; a++) {
        if (mem[a] != '%') { cc_putc((int)mem[a]); count++; continue; }
        a++;
        if (a >= MEMSZ || !mem[a]) break;
        int left = 0, zero = 0; i64 width = 0;
        while (mem[a] == '-' || mem[a] == '0') { if (mem[a] == '-') left = 1; else zero = 1; a++; }
        while (mem[a] >= '0' && mem[a] <= '9') { width = width * 10 + (mem[a] - '0'); a++; }
        while (mem[a] == 'l') a++;
        int conv = (int)mem[a];
        i64 v = 0;
        if (conv == 'd' || conv == 'i' || conv == 'u' || conv == 'x' || conv == 'X' || conv == 'c' || conv == 's') v = ai < nargs ? args[ai++] : 0;
        i64 digs[72]; i64 n = 0;
        if (conv == 'd' || conv == 'i' || conv == 'u' || conv == 'x' || conv == 'X') {
            int neg = (conv == 'd' || conv == 'i') && v < 0;
            u64 u = neg ? (u64)0 - (u64)v : (u64)v; u64 base = (conv == 'x' || conv == 'X') ? 16 : 10;
            i64 rev[72]; int k = 0;
            do { int dg = (int)(u % base); rev[k++] = dg < 10 ? '0' + dg : (conv == 'X' ? 'A' : 'a') + dg - 10; u /= base; } while (u);
            while (k) digs[n++] = rev[--k];
            count += out_field(digs, n, neg, width, left, zero);
        } else if (conv == 'c') { digs[0] = v; count += out_field(digs, 1, 0, width, left, 0); }
        else if (conv == 's') {
            i64 len = 0;
            while (v >= 0 && v + len < MEMSZ && mem[v + len]) len++;
            count += out_field(v >= 0 && v < MEMSZ ? &mem[v] : digs, v >= 0 && v < MEMSZ ? len : 0, 0, width, left, 0);
        } else if (conv == '%') { cc_putc('%'); count++; }
        else { cc_putc('%'); cc_putc((int)conv); count += 2; }
    }
    return count;
}

long long cc_run(void) {
    i64 sp = nglobals, fp = nglobals; int pc = 0; u64 steps = 0;
    const char *fault = 0;
    for (;;) {
        if ((++steps & 0xFFFF) == 0 && cc_interrupted()) { fault = "interrupted"; break; }
        if (sp + 8 >= MEMSZ) { fault = "stack overflow"; break; }
        const Ins *i = &code[pc++];
        switch (i->op) {
        case O_PUSH:  mem[sp++] = i->a; break;
        case O_LADDR: mem[sp++] = fp + i->a; break;
        case O_LOAD: {
            i64 a = mem[sp - 1];
            if (a == 0) { fault = "null pointer access"; goto done; }
            if (a < 0 || a >= MEMSZ) { fault = "bad memory access"; goto done; }
            mem[sp - 1] = mem[a]; break;
        }
        case O_STORE: {
            i64 v = mem[--sp], a = mem[sp - 1];
            if (a == 0) { fault = "null pointer access"; goto done; }
            if (a < 0 || a >= MEMSZ) { fault = "bad memory access"; goto done; }
            mem[a] = v; mem[sp - 1] = v; break;
        }
        case O_POP: sp--; break;
        case O_DUP: mem[sp] = mem[sp - 1]; sp++; break;
#define BIN(OPC, EXPR) case OPC: { i64 b = mem[--sp], a = mem[sp - 1]; mem[sp - 1] = (EXPR); break; }
        BIN(O_ADD, a + b) BIN(O_SUB, a - b) BIN(O_MUL, a * b)
        BIN(O_LT, a < b) BIN(O_GT, a > b) BIN(O_LE, a <= b) BIN(O_GE, a >= b)
        BIN(O_EQ, a == b) BIN(O_NE, a != b)
        case O_DIV: case O_MOD: {
            i64 b = mem[--sp], a = mem[sp - 1];
            if (b == 0) { fault = "division by zero"; goto done; }
            if (b == -1) mem[sp - 1] = i->op == O_DIV ? -a : 0;
            else mem[sp - 1] = i->op == O_DIV ? a / b : a % b;
            break;
        }
        case O_NEG: mem[sp - 1] = -mem[sp - 1]; break;
        case O_NOT: mem[sp - 1] = !mem[sp - 1]; break;
        case O_JMP: pc = (int)i->a; break;
        case O_JZ:  if (!mem[--sp]) pc = (int)i->a; break;
        case O_JNZ: if (mem[--sp]) pc = (int)i->a; break;
        case O_CALL: mem[sp++] = pc; mem[sp++] = fp; fp = sp; pc = (int)i->a; break;
        case O_ENTER:
            if (sp + i->a + 8 >= MEMSZ) { fault = "stack overflow"; goto done; }
            for (i64 k = 0; k < i->a; k++) mem[sp + k] = 0;
            sp += i->a; break;
        case O_RET: {
            i64 rv = mem[sp - 1];
            sp = fp; fp = mem[sp - 1]; pc = (int)mem[sp - 2];
            sp -= 2 + i->a; mem[sp++] = rv; break;
        }
        case O_PRINT: {
            i64 v = mem[sp - 1];
            if (v < 0) { cc_putc('-'); cc_putnum((u64)0 - (u64)v); } else cc_putnum((u64)v);
            cc_putc('\n'); mem[sp - 1] = 0; break;
        }
        case O_PUTC:   cc_putc((int)mem[sp - 1]); mem[sp - 1] = 0; break;
        case O_PRINTS: {                       /* pop address, print NUL-terminated string from VM memory */
            i64 a = mem[sp - 1];
            while (a >= 0 && a < MEMSZ && mem[a]) { cc_putc((int)mem[a]); a++; }
            mem[sp - 1] = 0; break;
        }
        case O_PRINTF: {                         /* operands on the stack: fmt, arg1 .. argN-1 */
            int n = (int)i->a; i64 base = sp - n;
            i64 cnt = vm_printf(mem[base], &mem[base + 1], n - 1);
            sp = base; mem[sp++] = cnt; break;
        }
        case O_GETC: { i64 c = cc_getchar(); cc_putc((int)c); mem[sp++] = c; break; }
        case O_HALT: return mem[sp - 1];
        default: fault = "corrupt bytecode"; goto done;
        }
    }
done:
    cc_color(0x0C); cc_puts("runtime error: "); cc_puts(fault); cc_putc('\n'); cc_color(-1);
    return -1;
}
