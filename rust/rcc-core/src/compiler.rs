//! MiniC compiler: single pass recursive descent that emits bytecode directly (port of the compiler half of apps/cc/cc.c;
//! same language, same code generation, same error messages and line numbers).
//!
//! Language: int/char (64-bit slots), pointers, arrays, `struct` (by pointer to functions), globals/locals, functions with up
//! to 8 parameters, if/else, while, for, break, continue, return; operators + - * / % < > <= >= == != && || ! unary- & * = += -=
//! *= /= ++ --, `->` and `.`; builtins print putchar prints getchar printf; a library written in MiniC (`PRELUDE`).
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub const MAXCODE: usize = 32768;
pub const MEMSZ: usize = 262144;
const MAXSYM: usize = 1024;
const MAXFN: usize = 256;
const MAXFIX: usize = 4096;
const STRPOOL: usize = 16384;
const MAXLOOP: usize = 32;
const MAXBRK: usize = 64;
const MAXSTRUCT: usize = 64;
const MAXMEM: usize = 32;
const MAXARR: i64 = 65536;
/// Nesting limit of expressions and statements (the Rust port has a small firmware stack; the C one just crashed).
const MAXDEPTH: u32 = 150;

const T_EOF: i32 = 256;
const T_NUM: i32 = 257;
const T_ID: i32 = 258;
const T_STR: i32 = 259;
const T_EQ: i32 = 260;
const T_NE: i32 = 261;
const T_LE: i32 = 262;
const T_GE: i32 = 263;
const T_AND: i32 = 264;
const T_OR: i32 = 265;
const T_INC: i32 = 266;
const T_DEC: i32 = 267;
const T_ADDEQ: i32 = 268;
const T_SUBEQ: i32 = 269;
const T_MULEQ: i32 = 270;
const T_DIVEQ: i32 = 271;
const T_INT: i32 = 272;
const T_VOID: i32 = 273;
const T_IF: i32 = 274;
const T_ELSE: i32 = 275;
const T_WHILE: i32 = 276;
const T_FOR: i32 = 277;
const T_RET: i32 = 278;
const T_BREAK: i32 = 279;
const T_CONT: i32 = 280;
const T_CHAR: i32 = 281;
const T_STRUCT: i32 = 282;
const T_SIZEOF: i32 = 283;
const T_ARROW: i32 = 284;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Push, LAddr, Load, Store, Pop, Dup, Add, Sub, Mul, Div, Mod, Lt, Gt, Le, Ge, Eq, Ne,
    Neg, Not, Jmp, Jz, Jnz, Call, Ret, Enter, Print, Putc, Prints, Getc, Halt, Printf,
}

#[derive(Clone, Copy)]
pub struct Ins { pub op: Op, pub a: i64 }

/// A compile error: the line it was found on and the message (`error: line N: msg`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError { pub line: i64, pub msg: String }

/// A compiled program: bytecode plus the initial VM memory (globals and string literals; address 0 is NULL).
pub struct Program { pub code: Vec<Ins>, pub ncode: usize, pub mem: Vec<i64>, pub nglobals: i64 }

#[derive(Clone)]
struct Sym { name: String, global: bool, isarr: bool, off: i64, sidx: i32, ptr: bool, slots: i64 }
#[derive(Clone, Copy)]
struct SymInfo { sidx: i32, ptr: bool, isarr: bool }
#[derive(Clone)]
struct Mem { name: String, off: i64, sidx: i32, ptr: bool, isarr: bool }
struct StructDef { name: String, size: i64, defined: bool, mem: Vec<Mem> }
struct Fn { name: String, addr: isize, nparams: i32, defined: bool, prel: bool }
struct Fix { pos: isize, fn_: usize, nargs: i32, line: i64 }
struct Loop { cont: isize, brk: Vec<isize> }

fn trunc(s: &str, max: usize) -> String { s.chars().take(max - 1).collect() }

struct Cc {
    code: Vec<Ins>, ncode: isize, mem: Vec<i64>, nglobals: i64,
    strpool: Vec<u8>, syms: Vec<Sym>, fns: Vec<Fn>, fixes: Vec<Fix>, loops: Vec<Loop>, structs: Vec<StructDef>,
    sv_start: isize, sv_end: isize, lv_start: isize, lv_end: isize,
    cur_nparams: i64, nlocals: i64, prelude_mode: bool,
    text: Vec<u8>, p: usize, line: i64, err: bool, errline: i64, errmsg: String,
    tok: i32, tokval: i64, tokname: String, depth: u32,
}

fn is_id0(c: u8) -> bool { c.is_ascii_alphabetic() || c == b'_' }
fn esc(c: u8) -> u8 { match c { b'n' => 10, b't' => 9, b'r' => 13, b'0' => 0, c => c } }

impl Cc {
    fn new() -> Cc {
        Cc {
            code: vec![Ins { op: Op::Push, a: 0 }; MAXCODE], ncode: 0, mem: vec![0; MEMSZ], nglobals: 1,   // address 0 stays unused: NULL
            strpool: Vec::new(), syms: Vec::new(), fns: Vec::new(), fixes: Vec::new(), loops: Vec::new(), structs: Vec::new(),
            sv_start: -1, sv_end: -1, lv_start: -1, lv_end: -1, cur_nparams: 0, nlocals: 0, prelude_mode: false,
            text: Vec::new(), p: 0, line: 1, err: false, errline: 0, errmsg: String::new(), tok: 0, tokval: 0, tokname: String::new(), depth: 0,
        }
    }

    // ---------- helpers ----------
    fn error(&mut self, m: &str) {
        if self.err { return; }
        self.err = true; self.errline = self.line; self.errmsg = trunc(m, 64); self.tok = T_EOF;
    }
    fn expect(&mut self, c: i32) {
        if self.tok == c { self.next(); return; }
        let m = alloc::format!("expected '{}'", (c as u8) as char);
        self.error(&m);
    }
    fn emit(&mut self, op: Op, a: i64) -> isize {
        if self.ncode as usize >= MAXCODE { self.error("program too large"); return 0; }
        self.code[self.ncode as usize] = Ins { op, a };
        self.ncode += 1;
        self.ncode - 1
    }
    fn patch(&mut self, at: isize, a: i64) { self.code[at as usize].a = a; }
    /// Enter one nesting level of the recursive descent; false (and an error) when too deep.
    fn enter(&mut self) -> bool {
        if self.depth >= MAXDEPTH { self.error("nested too deeply"); return false; }
        self.depth += 1; true
    }

    // ---------- lexer ----------
    fn ch(&self, i: usize) -> u8 { self.text.get(self.p + i).copied().unwrap_or(0) }

    fn skip_space(&mut self) -> bool {
        loop {
            while matches!(self.ch(0), b' ' | b'\t' | b'\r' | b'\n') { if self.ch(0) == b'\n' { self.line += 1; } self.p += 1; }
            if self.ch(0) == b'/' && self.ch(1) == b'/' { while self.ch(0) != 0 && self.ch(0) != b'\n' { self.p += 1; } continue; }
            if self.ch(0) == b'/' && self.ch(1) == b'*' {
                self.p += 2;
                while self.ch(0) != 0 && !(self.ch(0) == b'*' && self.ch(1) == b'/') { if self.ch(0) == b'\n' { self.line += 1; } self.p += 1; }
                if self.ch(0) == 0 { self.error("unterminated comment"); return false; }
                self.p += 2; continue;
            }
            return true;
        }
    }

    fn lex_number(&mut self) {
        let mut v: i64 = 0;
        if self.ch(0) == b'0' && (self.ch(1) == b'x' || self.ch(1) == b'X') {
            self.p += 2;
            loop {
                let c = self.ch(0);
                let d = match c { b'0'..=b'9' => c - b'0', b'a'..=b'f' => c - b'a' + 10, b'A'..=b'F' => c - b'A' + 10, _ => break };
                v = v.wrapping_mul(16).wrapping_add(d as i64);
                self.p += 1;
            }
        } else {
            while self.ch(0).is_ascii_digit() { v = v.wrapping_mul(10).wrapping_add((self.ch(0) - b'0') as i64); self.p += 1; }
        }
        self.tok = T_NUM; self.tokval = v;
    }

    fn lex_word(&mut self) {
        let mut name = String::new();
        while is_id0(self.ch(0)) || self.ch(0).is_ascii_digit() { if name.len() < 31 { name.push(self.ch(0) as char); } self.p += 1; }
        self.tok = match name.as_str() {
            "int" => T_INT, "void" => T_VOID, "char" => T_CHAR, "struct" => T_STRUCT, "sizeof" => T_SIZEOF, "if" => T_IF,
            "else" => T_ELSE, "while" => T_WHILE, "for" => T_FOR, "return" => T_RET, "break" => T_BREAK, "continue" => T_CONT,
            _ => T_ID,
        };
        self.tokname = name;
    }

    fn lex_string(&mut self) {
        self.p += 1; self.tokval = self.strpool.len() as i64;
        while self.ch(0) != b'"' {
            if self.ch(0) == 0 || self.ch(0) == b'\n' { self.error("unterminated string"); return; }
            let mut c = self.ch(0); self.p += 1;
            if c == b'\\' { c = esc(self.ch(0)); self.p += 1; }
            if self.strpool.len() >= STRPOOL - 1 { self.error("too many strings"); return; }
            self.strpool.push(c);
        }
        self.p += 1; self.strpool.push(0); self.tok = T_STR;
    }

    fn lex_punct(&mut self) {
        let c = self.ch(0); let d = self.ch(1); self.p += 1;
        let two = |s: &mut Cc, t: i32| { s.p += 1; s.tok = t; };
        match c {
            b'=' => if d == b'=' { two(self, T_EQ) } else { self.tok = c as i32 },
            b'!' => if d == b'=' { two(self, T_NE) } else { self.tok = c as i32 },
            b'<' => if d == b'=' { two(self, T_LE) } else { self.tok = c as i32 },
            b'>' => if d == b'=' { two(self, T_GE) } else { self.tok = c as i32 },
            b'&' => if d == b'&' { two(self, T_AND) } else { self.tok = c as i32 },
            b'|' => if d == b'|' { two(self, T_OR) } else { self.error("unexpected '|'") },
            b'+' => if d == b'+' { two(self, T_INC) } else if d == b'=' { two(self, T_ADDEQ) } else { self.tok = c as i32 },
            b'-' => if d == b'-' { two(self, T_DEC) } else if d == b'=' { two(self, T_SUBEQ) } else if d == b'>' { two(self, T_ARROW) } else { self.tok = c as i32 },
            b'*' => if d == b'=' { two(self, T_MULEQ) } else { self.tok = c as i32 },
            b'/' => if d == b'=' { two(self, T_DIVEQ) } else { self.tok = c as i32 },
            b'%' | b'(' | b')' | b'{' | b'}' | b'[' | b']' | b';' | b',' | b'.' => self.tok = c as i32,
            _ => self.error("unexpected character"),
        }
    }

    fn next(&mut self) {
        if self.err { self.tok = T_EOF; return; }
        if !self.skip_space() { return; }
        let c = self.ch(0);
        if c == 0 { self.tok = T_EOF; return; }
        if c.is_ascii_digit() { self.lex_number(); return; }
        if is_id0(c) { self.lex_word(); return; }
        if c == b'\'' {
            self.p += 1; let mut c = self.ch(0); self.p += 1;
            if c == b'\\' { c = esc(self.ch(0)); self.p += 1; }
            if self.ch(0) != b'\'' { self.error("bad character literal"); return; }
            self.p += 1; self.tok = T_NUM; self.tokval = c as i64; return;
        }
        if c == b'"' { self.lex_string(); return; }
        self.lex_punct();
    }

    // ---------- symbols, types, structs ----------
    fn lookup(&self, n: &str) -> Option<usize> { self.syms.iter().rposition(|s| s.name == n) }

    fn addsym(&mut self, n: &str, global: bool, isarr: bool, off: i64, sidx: i32, ptr: bool, slots: i64) {
        if self.syms.len() >= MAXSYM { self.error("too many symbols"); return; }
        self.syms.push(Sym { name: trunc(n, 32), global, isarr, off, sidx, ptr, slots });
    }

    fn struct_find(&self, n: &str) -> Option<usize> { self.structs.iter().position(|s| s.name == n) }

    fn struct_declare(&mut self, n: &str) -> i32 {
        if let Some(i) = self.struct_find(n) { return i as i32; }
        if self.structs.len() >= MAXSTRUCT { self.error("too many struct types"); return 0; }
        self.structs.push(StructDef { name: trunc(n, 32), size: 0, defined: false, mem: Vec::new() });
        self.structs.len() as i32 - 1
    }

    fn member_find(&self, si: i32, n: &str) -> Option<Mem> { self.structs[si as usize].mem.iter().find(|m| m.name == n).cloned() }

    /// "int" / "char" / "void" / "struct Name": the struct index (-1 for the scalar types), None if tok is not a type.
    fn parse_type(&mut self) -> Option<i32> {
        if self.tok == T_INT || self.tok == T_CHAR || self.tok == T_VOID { self.next(); return Some(-1); }
        if self.tok == T_STRUCT {
            self.next();
            if self.tok != T_ID { self.error("expected a struct name"); return None; }
            let name = self.tokname.clone();
            let si = self.struct_declare(&name); self.next(); return Some(si);
        }
        None
    }

    /// Slots one value of this type occupies.
    fn type_slots(&mut self, sidx: i32, ptr: bool) -> i64 {
        if sidx < 0 || ptr { return 1; }
        if self.structs[sidx as usize].size == 0 { self.error("struct is not defined (or contains itself)"); return 1; }
        self.structs[sidx as usize].size
    }

    fn parse_array_size(&mut self, limit: bool) -> Option<i64> {
        if self.tok != T_NUM || self.tokval <= 0 || (limit && self.tokval > MAXARR) { self.error("bad array size"); return None; }
        let n = self.tokval; self.next(); self.expect(b']' as i32); Some(n)
    }

    fn parse_struct_def(&mut self, si: i32) {                       // tok == '{'
        self.next();
        let u = si as usize;
        if self.structs[u].defined { self.error("struct defined twice"); return; }
        self.structs[u].defined = true;
        let mut off: i64 = 0;
        while self.tok != b'}' as i32 && self.tok != T_EOF && !self.err {
            let msi = match self.parse_type() { Some(s) => s, None => { self.error("expected a member type"); return; } };
            loop {
                let mut ptr = false; let mut isarr = false; let mut count = 1;
                while self.tok == b'*' as i32 { ptr = true; self.next(); }
                if self.tok != T_ID { self.error("expected a member name"); return; }
                let mn = self.tokname.clone(); self.next();
                if self.tok == b'[' as i32 {
                    self.next();
                    count = match self.parse_array_size(true) { Some(n) => n, None => return };
                    isarr = true;
                }
                if self.structs[u].mem.len() >= MAXMEM { self.error("too many members"); return; }
                if msi == si && !ptr { self.error("a struct cannot contain itself (use a pointer)"); return; }
                self.structs[u].mem.push(Mem { name: trunc(&mn, 32), off, sidx: msi, ptr, isarr });
                off += self.type_slots(msi, ptr) * count;
                if self.tok == b',' as i32 { self.next(); continue; }
                break;
            }
            self.expect(b';' as i32);
        }
        self.expect(b'}' as i32);
        self.structs[u].size = if off != 0 { off } else { 1 };
    }

    fn fn_find(&mut self, n: &str) -> usize {
        if let Some(i) = self.fns.iter().position(|f| f.name == n) { return i; }
        if self.fns.len() >= MAXFN { self.error("too many functions"); return 0; }
        self.fns.push(Fn { name: trunc(n, 32), addr: 0, nparams: -1, defined: false, prel: false });
        self.fns.len() - 1
    }

    // ---------- expressions ----------
    /// Copy a string literal into VM memory (global area, one slot per char); returns its address.
    fn alloc_string(&mut self, start: usize) -> i64 {
        let a = self.nglobals;
        let mut i = start;
        loop {
            if self.nglobals >= (MEMSZ / 2) as i64 { self.error("globals too large"); return 0; }
            let c = self.strpool[i];
            self.mem[self.nglobals as usize] = c as i64; self.nglobals += 1;
            if c == 0 { break; }
            i += 1;
        }
        a
    }

    fn is_lvalue(&self, start: isize) -> bool { self.lv_start == start && self.lv_end == self.ncode }

    fn incdec(&mut self, start: isize, d: i32, post: bool) {
        if !self.is_lvalue(start) { self.error("++/-- needs a variable"); return; }
        self.ncode -= 1;                                           // drop the LOAD, keep the address
        self.emit(Op::Dup, 0); self.emit(Op::Load, 0); self.emit(Op::Push, 1);
        self.emit(if d > 0 { Op::Add } else { Op::Sub }, 0); self.emit(Op::Store, 0);
        if post { self.emit(Op::Push, 1); self.emit(if d > 0 { Op::Sub } else { Op::Add }, 0); }
    }

    fn parse_args(&mut self) -> i32 {
        let mut n = 0;
        if self.tok != b')' as i32 {
            loop { self.parse_assign(); n += 1; if self.tok == b',' as i32 { self.next(); continue; } break; }
        }
        n
    }

    fn parse_call(&mut self, name: &str) {
        self.next();                                               // '('
        let rp = b')' as i32;
        match name {
            "print" | "putchar" => { self.parse_assign(); self.expect(rp); self.emit(if name == "print" { Op::Print } else { Op::Putc }, 0); return; }
            "getchar" => { self.expect(rp); self.emit(Op::Getc, 0); return; }
            "prints" => { self.parse_assign(); self.expect(rp); self.emit(Op::Prints, 0); return; }
            "printf" => {
                let n = self.parse_args(); self.expect(rp);
                if n < 1 { self.error("printf needs a format string"); return; }
                self.emit(Op::Printf, n as i64); return;
            }
            _ => {}
        }
        let nargs = self.parse_args();
        self.expect(rp);
        let fi = self.fn_find(name);
        let pos = self.emit(Op::Call, 0);
        if self.fixes.len() >= MAXFIX { self.error("too many calls"); return; }
        self.fixes.push(Fix { pos, fn_: fi, nargs, line: self.line });
    }

    /// `[expr]` scaled by `size` and added to the address on the stack.
    fn index_scaled(&mut self, size: i64) {
        self.next(); self.parse_assign(); self.expect(b']' as i32);
        self.emit(Op::Push, size); self.emit(Op::Mul, 0); self.emit(Op::Add, 0);
    }

    /// Variables of struct type (or pointer to struct, or array of structs), with member chains:
    ///   p.x   pp->x   a[i].x   r.tl.y   n->next->val   p->arr[3]
    /// On entry the variable's address is on the stack. A struct is addressed by its first slot.
    fn parse_struct_expr(&mut self, s: SymInfo, start: isize) {
        let mut si = s.sidx; let mut isptr = false;
        let ssz = self.structs[si as usize].size;
        if !s.isarr && ssz == 0 && !s.ptr { self.error("struct is not defined"); return; }
        if s.ptr && !s.isarr {                                     // pointer variable: its value is the struct address
            self.emit(Op::Load, 0); isptr = true;
            self.lv_start = start; self.lv_end = self.ncode;       // still assignable: p = q
            if self.tok == b'[' as i32 { self.index_scaled(ssz); isptr = false; }
        } else if s.isarr && self.tok == b'[' as i32 {
            self.index_scaled(ssz);
        }
        while self.tok == b'.' as i32 || self.tok == T_ARROW {
            let arrow = self.tok == T_ARROW;
            if arrow != isptr {
                self.error(if arrow { "-> needs a pointer to a struct" } else { ". needs a struct (use -> on a pointer)" }); return;
            }
            self.next();
            if self.tok != T_ID { self.error("expected a member name"); return; }
            let name = self.tokname.clone();
            let m = match self.member_find(si, &name) { Some(m) => m, None => { self.error("no such member"); return; } };
            self.next();
            if m.off != 0 { self.emit(Op::Push, m.off); self.emit(Op::Add, 0); }      // address of the member
            if m.sidx >= 0 && !m.ptr {                                                  // nested struct (or array of them)
                if m.isarr && self.tok == b'[' as i32 { let sz = self.structs[m.sidx as usize].size; self.index_scaled(sz); }
                si = m.sidx; isptr = false; continue;
            }
            if m.isarr {
                if self.tok != b'[' as i32 { self.sv_start = -1; self.sv_end = -1; return; }   // array member decays to its address
                self.next(); self.parse_assign(); self.expect(b']' as i32); self.emit(Op::Add, 0);
            }
            self.emit(Op::Load, 0);
            self.lv_start = start; self.lv_end = self.ncode;
            if m.sidx >= 0 && m.ptr && !m.isarr { si = m.sidx; isptr = true; continue; }      // pointer to struct: keep chaining
            if self.tok == T_INC || self.tok == T_DEC { let d = if self.tok == T_INC { 1 } else { -1 }; self.incdec(start, d, true); self.next(); }
            return;
        }
        if !isptr { self.sv_start = start; self.sv_end = self.ncode; }                 // a struct value: its address, no LOAD
    }

    fn parse_primary(&mut self) {
        if self.tok == T_NUM { let v = self.tokval; self.emit(Op::Push, v); self.next(); return; }
        if self.tok == b'(' as i32 { self.next(); self.parse_assign(); self.expect(b')' as i32); return; }
        if self.tok == T_STR { let a = self.alloc_string(self.tokval as usize); self.emit(Op::Push, a); self.next(); return; }
        if self.tok != T_ID { self.error("expected expression"); return; }
        let name = self.tokname.clone(); self.next();
        if self.tok == b'(' as i32 { self.parse_call(&name); return; }
        let start = self.ncode;
        let si = match self.lookup(&name) { Some(i) => i, None => { self.error("undeclared variable"); return; } };
        let s = self.syms[si].clone();
        self.emit(if s.global { Op::Push } else { Op::LAddr }, s.off);
        if s.sidx >= 0 { self.parse_struct_expr(SymInfo { sidx: s.sidx, ptr: s.ptr, isarr: s.isarr }, start); return; }
        if s.isarr && self.tok != b'[' as i32 { return; }          // array name decays to its address
        if self.tok == b'[' as i32 {
            if !s.isarr { self.emit(Op::Load, 0); }                // pointer variable: index from its value
            self.next(); self.parse_assign(); self.expect(b']' as i32); self.emit(Op::Add, 0);
        }
        self.emit(Op::Load, 0);
        self.lv_start = start; self.lv_end = self.ncode;
        if self.tok == T_INC || self.tok == T_DEC { let d = if self.tok == T_INC { 1 } else { -1 }; self.incdec(start, d, true); self.next(); }
    }

    fn parse_sizeof(&mut self) {
        self.next(); self.expect(b'(' as i32);
        let sz: i64;
        if let Some(sidx) = self.parse_type() {
            let mut ptr = false;
            while self.tok == b'*' as i32 { ptr = true; self.next(); }
            sz = self.type_slots(sidx, ptr);
        } else if self.tok == T_ID {
            let name = self.tokname.clone();
            match self.lookup(&name) { Some(i) => sz = self.syms[i].slots, None => { self.error("undeclared variable"); return; } }
            self.next();
        } else { self.error("sizeof needs a type or a variable"); return; }
        self.expect(b')' as i32); self.emit(Op::Push, sz);
    }

    fn parse_unary(&mut self) {
        if !self.enter() { return; }
        self.parse_unary_inner();
        self.depth -= 1;
    }

    fn parse_unary_inner(&mut self) {
        let t = self.tok;
        if t == b'-' as i32 { self.next(); self.parse_unary(); self.emit(Op::Neg, 0); return; }
        if t == b'!' as i32 { self.next(); self.parse_unary(); self.emit(Op::Not, 0); return; }
        if t == b'+' as i32 { self.next(); self.parse_unary(); return; }
        if t == T_SIZEOF { self.parse_sizeof(); return; }
        if t == b'*' as i32 {                                      // dereference: *p (assignable)
            let start = self.ncode; self.next(); self.parse_unary(); self.emit(Op::Load, 0);
            self.lv_start = start; self.lv_end = self.ncode; return;
        }
        if t == b'&' as i32 {                                      // address-of: &x, &a[i]
            let start = self.ncode; self.next(); self.parse_unary();
            if self.sv_start == start && self.sv_end == self.ncode { self.sv_start = -1; self.sv_end = -1; return; }   // &structvar
            if !self.is_lvalue(start) { self.error("& needs a variable"); return; }
            self.ncode -= 1; self.lv_start = -1; self.lv_end = -1; return;
        }
        if t == T_INC || t == T_DEC {
            let d = if t == T_INC { 1 } else { -1 }; let start = self.ncode;
            self.next(); self.parse_unary(); self.incdec(start, d, false); return;
        }
        self.parse_primary();
    }

    fn prec(t: i32) -> i32 {
        match t {
            T_OR => 1, T_AND => 2, T_EQ | T_NE => 3,
            x if x == b'<' as i32 || x == b'>' as i32 || x == T_LE || x == T_GE => 4,
            x if x == b'+' as i32 || x == b'-' as i32 => 5,
            x if x == b'*' as i32 || x == b'/' as i32 || x == b'%' as i32 => 6,
            _ => 0,
        }
    }

    /// `a && b` / `a || b` with short circuit: `jump_op` leaves early (JZ for &&, JNZ for ||), `early` is the result then.
    fn parse_logical(&mut self, pr: i32, jump_op: Op, early: i64) {
        let j1 = self.emit(jump_op, 0); self.parse_bin(pr + 1); let j2 = self.emit(jump_op, 0);
        self.emit(Op::Push, 1 - early); let j3 = self.emit(Op::Jmp, 0);
        let here = self.ncode as i64;
        self.patch(j1, here); self.patch(j2, here);
        self.emit(Op::Push, early);
        let end = self.ncode as i64; self.patch(j3, end);
    }

    fn parse_bin(&mut self, minp: i32) {
        self.parse_unary();
        loop {
            let op = self.tok; let pr = Cc::prec(op);
            if self.err || pr == 0 || pr < minp { return; }
            self.next();
            if op == T_AND { self.parse_logical(pr, Op::Jz, 0); }
            else if op == T_OR { self.parse_logical(pr, Op::Jnz, 1); }
            else {
                self.parse_bin(pr + 1);
                let o = match op {
                    x if x == b'+' as i32 => Op::Add, x if x == b'-' as i32 => Op::Sub, x if x == b'*' as i32 => Op::Mul,
                    x if x == b'/' as i32 => Op::Div, x if x == b'%' as i32 => Op::Mod, x if x == b'<' as i32 => Op::Lt,
                    x if x == b'>' as i32 => Op::Gt, T_LE => Op::Le, T_GE => Op::Ge, T_EQ => Op::Eq, _ => Op::Ne,
                };
                self.emit(o, 0);
            }
        }
    }

    fn parse_assign(&mut self) {
        if !self.enter() { return; }
        self.parse_assign_inner();
        self.depth -= 1;
    }

    fn parse_assign_inner(&mut self) {
        let start = self.ncode;
        self.parse_bin(1);
        let t = self.tok;
        if t == b'=' as i32 || t == T_ADDEQ || t == T_SUBEQ || t == T_MULEQ || t == T_DIVEQ {
            if !self.is_lvalue(start) { self.error("left side is not assignable"); return; }
            self.next(); self.ncode -= 1;                          // drop LOAD, keep address
            if t != b'=' as i32 { self.emit(Op::Dup, 0); self.emit(Op::Load, 0); }
            self.parse_assign();
            match t { T_ADDEQ => { self.emit(Op::Add, 0); } T_SUBEQ => { self.emit(Op::Sub, 0); }
                      T_MULEQ => { self.emit(Op::Mul, 0); } T_DIVEQ => { self.emit(Op::Div, 0); } _ => {} }
            self.emit(Op::Store, 0);
        }
    }

    // ---------- statements ----------
    fn parse_block(&mut self) {
        self.expect(b'{' as i32);
        let mark = self.syms.len();
        while self.tok != b'}' as i32 && self.tok != T_EOF { self.parse_stmt(); }
        self.expect(b'}' as i32);
        self.syms.truncate(mark);
    }

    fn parse_local_decl(&mut self) {
        let sidx = match self.parse_type() { Some(s) => s, None => { self.error("expected a type"); return; } };
        loop {
            let mut ptr = false;
            while self.tok == b'*' as i32 { ptr = true; self.next(); }
            if self.tok != T_ID { self.error("expected variable name"); return; }
            let n = self.tokname.clone(); self.next();
            let each = self.type_slots(sidx, ptr);
            if self.tok == b'[' as i32 {
                self.next();
                let cnt = match self.parse_array_size(true) { Some(c) => c, None => return };
                let off = self.nlocals;
                self.addsym(&n, false, true, off, sidx, ptr, cnt * each); self.nlocals += cnt * each;
            } else {
                let off = self.nlocals; self.nlocals += each; self.addsym(&n, false, false, off, sidx, ptr, each);
                if self.tok == b'=' as i32 {
                    if sidx >= 0 && !ptr { self.error("struct variables cannot be initialised (assign the members)"); return; }
                    self.next(); self.emit(Op::LAddr, off); self.parse_assign(); self.emit(Op::Store, 0); self.emit(Op::Pop, 0);
                }
            }
            if self.tok == b',' as i32 { self.next(); continue; }
            break;
        }
    }

    fn patch_breaks(&mut self) {
        let here = self.ncode as i64;
        let brks = self.loops.last().map(|l| l.brk.clone()).unwrap_or_default();
        for b in brks { self.patch(b, here); }
    }

    fn parse_if(&mut self) {
        self.next(); self.expect(b'(' as i32); self.parse_assign(); self.expect(b')' as i32);
        let jz = self.emit(Op::Jz, 0); self.parse_stmt();
        if self.tok == T_ELSE {
            let jmp = self.emit(Op::Jmp, 0); let h = self.ncode as i64; self.patch(jz, h); self.next(); self.parse_stmt();
            let h = self.ncode as i64; self.patch(jmp, h);
        } else { let h = self.ncode as i64; self.patch(jz, h); }
    }

    fn parse_while(&mut self) {
        if self.loops.len() >= MAXLOOP { self.error("loops nested too deeply"); return; }
        self.next(); let top = self.ncode;
        self.expect(b'(' as i32); self.parse_assign(); self.expect(b')' as i32);
        let jz = self.emit(Op::Jz, 0);
        self.loops.push(Loop { cont: top, brk: Vec::new() });
        self.parse_stmt(); self.emit(Op::Jmp, top as i64);
        let h = self.ncode as i64; self.patch(jz, h); self.patch_breaks(); self.loops.pop();
    }

    fn parse_for(&mut self) {
        if self.loops.len() >= MAXLOOP { self.error("loops nested too deeply"); return; }
        self.next(); self.expect(b'(' as i32);
        let mark = self.syms.len();
        if self.tok == T_INT || self.tok == T_CHAR || self.tok == T_STRUCT { self.parse_local_decl(); }
        else if self.tok != b';' as i32 { self.parse_assign(); self.emit(Op::Pop, 0); }
        self.expect(b';' as i32);
        let top = self.ncode; let mut jz: isize = -1;
        if self.tok != b';' as i32 { self.parse_assign(); jz = self.emit(Op::Jz, 0); }
        self.expect(b';' as i32);
        let jb = self.emit(Op::Jmp, 0); let step = self.ncode;
        if self.tok != b')' as i32 { self.parse_assign(); self.emit(Op::Pop, 0); }
        self.expect(b')' as i32); self.emit(Op::Jmp, top as i64);
        let h = self.ncode as i64; self.patch(jb, h);
        self.loops.push(Loop { cont: step, brk: Vec::new() });
        self.parse_stmt(); self.emit(Op::Jmp, step as i64);
        if jz >= 0 { let h = self.ncode as i64; self.patch(jz, h); }
        self.patch_breaks(); self.loops.pop(); self.syms.truncate(mark);
    }

    fn parse_stmt(&mut self) {
        if self.err { return; }
        if !self.enter() { return; }
        self.parse_stmt_inner();
        self.depth -= 1;
    }

    fn parse_stmt_inner(&mut self) {
        let semi = b';' as i32;
        match self.tok {
            x if x == b'{' as i32 => self.parse_block(),
            x if x == semi => self.next(),
            T_INT | T_CHAR | T_STRUCT => { self.parse_local_decl(); self.expect(semi); }
            T_IF => self.parse_if(),
            T_WHILE => self.parse_while(),
            T_FOR => self.parse_for(),
            T_RET => {
                self.next();
                if self.tok == semi { self.emit(Op::Push, 0); } else { self.parse_assign(); }
                self.expect(semi); let n = self.cur_nparams; self.emit(Op::Ret, n);
            }
            T_BREAK => {
                self.next(); self.expect(semi);
                if self.loops.is_empty() { self.error("break outside loop"); return; }
                if self.loops.last().unwrap().brk.len() >= MAXBRK { self.error("too many breaks"); return; }
                let j = self.emit(Op::Jmp, 0); self.loops.last_mut().unwrap().brk.push(j);
            }
            T_CONT => {
                self.next(); self.expect(semi);
                if self.loops.is_empty() { self.error("continue outside loop"); return; }
                let c = self.loops.last().unwrap().cont; self.emit(Op::Jmp, c as i64);
            }
            _ => { self.parse_assign(); self.emit(Op::Pop, 0); self.expect(semi); }
        }
    }

    // ---------- top level ----------
    fn parse_params(&mut self) -> Option<Vec<(String, i32, bool)>> {
        let mut ps: Vec<(String, i32, bool)> = Vec::new();
        if self.tok == T_VOID { self.next(); }
        else if self.tok != b')' as i32 {
            loop {
                let sidx = match self.parse_type() { Some(s) => s, None => { self.error("expected a parameter type"); return None; } };
                let mut ptr = false;
                while self.tok == b'*' as i32 { ptr = true; self.next(); }
                if sidx >= 0 && !ptr { self.error("structs are passed by pointer (struct S *p)"); return None; }
                if self.tok != T_ID { self.error("expected parameter name"); return None; }
                if ps.len() >= 8 { self.error("too many parameters"); return None; }
                ps.push((trunc(&self.tokname, 32), sidx, ptr)); self.next();
                if self.tok == b'[' as i32 { self.next(); self.expect(b']' as i32); ps.last_mut().unwrap().2 = true; }   // int a[] == pointer
                if self.tok == b',' as i32 { self.next(); continue; }
                break;
            }
        }
        Some(ps)
    }

    fn parse_function(&mut self, name: &str) {
        self.next();                                               // '('
        let ps = match self.parse_params() { Some(p) => p, None => return };
        let np = ps.len();
        self.expect(b')' as i32);
        let fi = self.fn_find(name);
        if self.err { return; }
        if self.tok == b';' as i32 { self.next(); if !self.fns[fi].defined { self.fns[fi].nparams = np as i32; } return; }
        if self.fns[fi].defined && !(self.fns[fi].prel && !self.prelude_mode) { self.error("function defined twice"); return; }
        self.fns[fi].prel = self.prelude_mode;                     // library functions may be overridden by the program
        self.fns[fi].defined = true; self.fns[fi].nparams = np as i32; self.fns[fi].addr = self.ncode;
        self.cur_nparams = np as i64; self.nlocals = 0; self.loops.clear();
        let mark = self.syms.len();
        for (i, (n, sidx, ptr)) in ps.iter().enumerate() { self.addsym(n, false, false, -2 - (np - i) as i64, *sidx, *ptr, 1); }
        let en = self.emit(Op::Enter, 0);
        if self.tok != b'{' as i32 { self.error("expected '{'"); return; }
        self.parse_block();
        self.emit(Op::Push, 0); self.emit(Op::Ret, np as i64);
        let nl = self.nlocals; self.patch(en, nl);
        self.syms.truncate(mark);
    }

    fn parse_global(&mut self, first: &str, sidx: i32, mut ptr: bool) {
        let mut n = trunc(first, 32);
        loop {
            let each = self.type_slots(sidx, ptr);
            if self.tok == b'[' as i32 {
                self.next();
                let cnt = match self.parse_array_size(false) { Some(c) => c, None => return };
                let sz = cnt * each;
                if self.nglobals + sz > (MEMSZ / 2) as i64 { self.error("globals too large"); return; }
                let off = self.nglobals; self.addsym(&n, true, true, off, sidx, ptr, sz); self.nglobals += sz;
            } else {
                if self.nglobals + each > (MEMSZ / 2) as i64 { self.error("globals too large"); return; }
                let off = self.nglobals; self.nglobals += each; self.addsym(&n, true, false, off, sidx, ptr, each);
                if self.tok == b'=' as i32 {
                    if sidx >= 0 && !ptr { self.error("struct variables cannot be initialised (assign the members)"); return; }
                    self.next(); let mut neg = false;
                    if self.tok == T_STR { let a = self.alloc_string(self.tokval as usize); self.mem[off as usize] = a; self.next(); }
                    else {
                        if self.tok == b'-' as i32 { neg = true; self.next(); }
                        if self.tok != T_NUM { self.error("global initializer must be a number or string"); return; }
                        self.mem[off as usize] = if neg { self.tokval.wrapping_neg() } else { self.tokval }; self.next();
                    }
                }
            }
            if self.tok == b',' as i32 {
                self.next(); ptr = false;
                while self.tok == b'*' as i32 { ptr = true; self.next(); }
                if self.tok != T_ID { self.error("expected variable name"); return; }
                n = trunc(&self.tokname, 32); self.next(); continue;
            }
            break;
        }
        self.expect(b';' as i32);
    }

    fn parse_unit(&mut self, text: &[u8]) {
        self.text = text.to_vec(); self.p = 0; self.line = 1; self.next();
        while self.tok != T_EOF && !self.err {
            let mut sidx = -1;
            if self.tok == T_STRUCT {
                self.next();
                if self.tok != T_ID { self.error("expected a struct name"); break; }
                let name = self.tokname.clone();
                sidx = self.struct_declare(&name); self.next();
                if self.tok == b'{' as i32 { self.parse_struct_def(sidx); self.expect(b';' as i32); continue; }   // struct Name { ... };
            } else if self.tok == T_INT || self.tok == T_VOID || self.tok == T_CHAR { self.next(); }
            else { self.error("expected function or variable declaration"); break; }
            let mut ptr = false;
            while self.tok == b'*' as i32 { ptr = true; self.next(); }
            if self.tok != T_ID { self.error("expected a name"); break; }
            let name = self.tokname.clone(); self.next();
            if self.tok == b'(' as i32 { self.parse_function(&name); } else { self.parse_global(&name, sidx, ptr); }
        }
    }

    /// Resolve calls to function addresses and point the start-up call at main().
    fn link(&mut self) {
        for i in 0..self.fixes.len() {
            let (fi, pos, nargs, line) = { let f = &self.fixes[i]; (f.fn_, f.pos, f.nargs, f.line) };
            if !self.fns[fi].defined { self.line = line; self.error("call to undefined function"); return; }
            if self.fns[fi].nparams != nargs { self.line = line; self.error("wrong number of arguments"); return; }
            let a = self.fns[fi].addr as i64; self.patch(pos, a);
        }
        let mi = self.fns.iter().rposition(|f| f.name == "main");
        match mi {
            Some(i) if self.fns[i].defined => {
                if self.fns[i].nparams != 0 { self.line = 1; self.error("main() must take no parameters"); }
                else { let a = self.fns[i].addr as i64; self.patch(0, a); }
            }
            _ => { self.line = 1; self.error("no main() function"); }
        }
    }
}

/// Library written in MiniC itself; compiled before every program. Programs may redefine any of it.
pub const PRELUDE: &str = concat!(
    "int strlen(char *s) { int n = 0; while (s[n]) n++; return n; }\n",
    "int strcmp(char *a, char *b) { int i = 0; while (a[i] && a[i] == b[i]) i++; return a[i] - b[i]; }\n",
    "int strcpy(char *d, char *s) { int i = 0; while (s[i]) { d[i] = s[i]; i++; } d[i] = 0; return i; }\n",
    "int strcat(char *d, char *s) { int n = strlen(d); return n + strcpy(d + n, s); }\n",
    "int atoi(char *s) { int n = 0; int i = 0; int neg = 0; if (s[0] == '-') { neg = 1; i = 1; }\n",
    "  while (s[i] >= '0' && s[i] <= '9') { n = n * 10 + s[i] - '0'; i++; } if (neg) return -n; return n; }\n",
    "int abs(int x) { if (x < 0) return -x; return x; }\n",
    "int min(int a, int b) { if (a < b) return a; return b; }\n",
    "int max(int a, int b) { if (a > b) return a; return b; }\n",
    "int puts(char *s) { prints(s); putchar(10); return 0; }\n",
    "int isdigit(int c) { return c >= '0' && c <= '9'; }\n",
    "int isalpha(int c) { return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z'); }\n",
    "int toupper(int c) { if (c >= 'a' && c <= 'z') return c - 32; return c; }\n",
    "int tolower(int c) { if (c >= 'A' && c <= 'Z') return c + 32; return c; }\n",
    "int readline(char *buf, int max) { int n = 0; int c = getchar();\n",
    "  while (c != 10 && n < max - 1) { if (c == 8) { if (n > 0) n--; } else { buf[n] = c; n++; } c = getchar(); }\n",
    "  buf[n] = 0; return n; }\n",
);

/// Compile NUL-terminated (or plain) C-subset source. The prelude is compiled first.
pub fn compile(src: &[u8]) -> Result<Program, CompileError> {
    let end = src.iter().position(|&b| b == 0).unwrap_or(src.len());
    let mut cc = Cc::new();
    cc.emit(Op::Call, 0); cc.emit(Op::Halt, 0);                    // start-up: call main, then halt
    cc.prelude_mode = true; cc.parse_unit(PRELUDE.as_bytes());
    cc.prelude_mode = false; if !cc.err { cc.parse_unit(&src[..end]); }
    if !cc.err { cc.link(); }
    if cc.err { return Err(CompileError { line: cc.errline, msg: cc.errmsg }); }
    Ok(Program { code: cc.code, ncode: cc.ncode as usize, mem: cc.mem, nglobals: cc.nglobals })
}
