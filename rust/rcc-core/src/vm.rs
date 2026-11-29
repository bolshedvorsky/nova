//! The MiniC virtual machine (port of the VM half of apps/cc/cc.c): 64-bit slots, one memory array for globals, strings and
//! the stack, NULL at address 0, runtime errors with a message. Every memory access is checked (the C version could be
//! crashed by a program that overwrote its own return addresses; here that is a "bad memory access"/"corrupt bytecode" fault).
use crate::compiler::{Op, Program, MAXCODE, MEMSZ};
use crate::host::{Host, ERROR_ATTR};
use alloc::format;

type R<T> = Result<T, &'static str>;

fn at(i: i64) -> R<usize> { if i >= 0 && (i as usize) < MEMSZ { Ok(i as usize) } else { Err("bad memory access") } }

/// Output one printf field: `ch` characters (one per slot), optional '-' sign, padded to `width`. Returns characters written.
fn out_field(h: &mut dyn Host, ch: &[i64], neg: bool, width: i64, left: bool, zero: bool) -> i64 {
    let n = ch.len() as i64;
    let mut cnt = 0;
    let pad = if width > n + neg as i64 { width - n - neg as i64 } else { 0 };
    if !left && !zero { for _ in 0..pad { h.putc(b' '); cnt += 1; } }
    if neg { h.putc(b'-'); cnt += 1; }
    if !left && zero { for _ in 0..pad { h.putc(b'0'); cnt += 1; } }
    for &c in ch { h.putc(c as u8); }
    cnt += n;
    if left { for _ in 0..pad { h.putc(b' '); cnt += 1; } }
    cnt
}

/// One numeric conversion (%d %i %u %x %X): the digits as slots.
fn digits(conv: u8, v: i64) -> (alloc::vec::Vec<i64>, bool) {
    let neg = (conv == b'd' || conv == b'i') && v < 0;
    let mut u = if neg { (v as u64).wrapping_neg() } else { v as u64 };
    let base: u64 = if conv == b'x' || conv == b'X' { 16 } else { 10 };
    let mut rev = alloc::vec::Vec::new();
    loop {
        let dg = (u % base) as u8;
        rev.push(if dg < 10 { b'0' + dg } else { (if conv == b'X' { b'A' } else { b'a' }) + dg - 10 } as i64);
        u /= base;
        if u == 0 { break; }
    }
    rev.reverse();
    (rev, neg)
}

/// printf(fmt, ...): `fmt` is an address in VM memory, `args` are values. Supports %d %i %u %x %X %c %s %%, flags '-' and
/// '0', a field width and an ignored 'l'. Returns the characters written.
fn vm_printf(h: &mut dyn Host, mem: &[i64], fmt: i64, args: &[i64]) -> i64 {
    let mut count = 0; let mut ai = 0;
    let m = |a: i64| -> i64 { if a >= 0 && (a as usize) < MEMSZ { mem[a as usize] } else { 0 } };
    let mut a = fmt;
    while a >= 0 && (a as usize) < MEMSZ && mem[a as usize] != 0 {
        'one: {
            if m(a) != b'%' as i64 { h.putc(m(a) as u8); count += 1; break 'one; }
            a += 1;
            if a as usize >= MEMSZ || m(a) == 0 { return count; }
            let (mut left, mut zero, mut width) = (false, false, 0i64);
            while m(a) == b'-' as i64 || m(a) == b'0' as i64 { if m(a) == b'-' as i64 { left = true; } else { zero = true; } a += 1; }
            while m(a) >= b'0' as i64 && m(a) <= b'9' as i64 { width = width.wrapping_mul(10).wrapping_add(m(a) - b'0' as i64); a += 1; }
            while m(a) == b'l' as i64 { a += 1; }
            let conv = m(a) as u8;
            let mut v = 0;
            if matches!(conv, b'd' | b'i' | b'u' | b'x' | b'X' | b'c' | b's') { v = if ai < args.len() { ai += 1; args[ai - 1] } else { 0 }; }
            match conv {
                b'd' | b'i' | b'u' | b'x' | b'X' => { let (d, neg) = digits(conv, v); count += out_field(h, &d, neg, width, left, zero); }
                b'c' => count += out_field(h, &[v], false, width, left, false),
                b's' => {
                    let mut len = 0;
                    while v >= 0 && v + len < MEMSZ as i64 && mem[(v + len) as usize] != 0 { len += 1; }
                    let s: &[i64] = if v >= 0 && (v as usize) < MEMSZ { &mem[v as usize..(v + len) as usize] } else { &[] };
                    count += out_field(h, s, false, width, left, false);
                }
                b'%' => { h.putc(b'%'); count += 1; }
                _ => { h.putc(b'%'); h.putc(conv); count += 2; }
            }
        }
        a += 1;
    }
    count
}

/// Decimal text of an unsigned number through the host.
fn put_num(h: &mut dyn Host, n: u64) { h.puts(&format!("{}", n)); }

impl Program {
    pub fn code_size(&self) -> usize { self.ncode }

    /// Run the program: main()'s result, or -1 after a runtime error (printed in red through the host).
    pub fn run(&mut self, h: &mut dyn Host) -> i64 {
        match self.exec(h) {
            Ok(v) => v,
            Err(fault) => {
                h.color(ERROR_ATTR); h.puts("runtime error: "); h.puts(fault); h.putc(b'\n'); h.color(-1);
                -1
            }
        }
    }

    fn load(&self, a: i64) -> R<i64> {
        if a == 0 { return Err("null pointer access"); }
        Ok(self.mem[at(a)?])
    }

    fn exec(&mut self, h: &mut dyn Host) -> R<i64> {
        let mut sp = self.nglobals; let mut fp = self.nglobals; let mut pc: i64 = 0; let mut steps: u64 = 0;
        loop {
            steps += 1;
            if steps & 0xFFFF == 0 && h.interrupted() { return Err("interrupted"); }
            if sp + 8 >= MEMSZ as i64 { return Err("stack overflow"); }
            if pc < 0 || pc as usize >= MAXCODE { return Err("corrupt bytecode"); }
            let i = self.code[pc as usize]; pc += 1;
            match i.op {
                Op::Push => { let s = at(sp)?; self.mem[s] = i.a; sp += 1; }
                Op::LAddr => { let s = at(sp)?; self.mem[s] = fp.wrapping_add(i.a); sp += 1; }
                Op::Load => { let t = at(sp - 1)?; let a = self.mem[t]; self.mem[t] = self.load(a)?; }
                Op::Store => {
                    sp -= 1; let v = self.mem[at(sp)?]; let t = at(sp - 1)?; let a = self.mem[t];
                    if a == 0 { return Err("null pointer access"); }
                    let d = at(a)?; self.mem[d] = v; self.mem[t] = v;
                }
                Op::Pop => sp -= 1,
                Op::Dup => { let v = self.mem[at(sp - 1)?]; let s = at(sp)?; self.mem[s] = v; sp += 1; }
                Op::Add | Op::Sub | Op::Mul | Op::Lt | Op::Gt | Op::Le | Op::Ge | Op::Eq | Op::Ne => {
                    sp -= 1; let b = self.mem[at(sp)?]; let t = at(sp - 1)?; let a = self.mem[t];
                    self.mem[t] = match i.op {
                        Op::Add => a.wrapping_add(b), Op::Sub => a.wrapping_sub(b), Op::Mul => a.wrapping_mul(b),
                        Op::Lt => (a < b) as i64, Op::Gt => (a > b) as i64, Op::Le => (a <= b) as i64, Op::Ge => (a >= b) as i64,
                        Op::Eq => (a == b) as i64, _ => (a != b) as i64,
                    };
                }
                Op::Div | Op::Mod => {
                    sp -= 1; let b = self.mem[at(sp)?]; let t = at(sp - 1)?; let a = self.mem[t];
                    if b == 0 { return Err("division by zero"); }
                    self.mem[t] = if b == -1 { if i.op == Op::Div { a.wrapping_neg() } else { 0 } } else if i.op == Op::Div { a / b } else { a % b };
                }
                Op::Neg => { let t = at(sp - 1)?; self.mem[t] = self.mem[t].wrapping_neg(); }
                Op::Not => { let t = at(sp - 1)?; self.mem[t] = (self.mem[t] == 0) as i64; }
                Op::Jmp => pc = i.a,
                Op::Jz => { sp -= 1; if self.mem[at(sp)?] == 0 { pc = i.a; } }
                Op::Jnz => { sp -= 1; if self.mem[at(sp)?] != 0 { pc = i.a; } }
                Op::Call => { let s = at(sp + 1)?; self.mem[s - 1] = pc; self.mem[s] = fp; sp += 2; fp = sp; pc = i.a; }
                Op::Enter => {
                    if sp + i.a + 8 >= MEMSZ as i64 { return Err("stack overflow"); }
                    for k in 0..i.a { self.mem[at(sp + k)?] = 0; }
                    sp += i.a;
                }
                Op::Ret => {
                    let rv = self.mem[at(sp - 1)?];
                    sp = fp; fp = self.mem[at(sp - 1)?]; pc = self.mem[at(sp - 2)?] as i32 as i64;
                    sp -= 2 + i.a; let s = at(sp)?; self.mem[s] = rv; sp += 1;
                }
                Op::Print => {
                    let t = at(sp - 1)?; let v = self.mem[t];
                    if v < 0 { h.putc(b'-'); put_num(h, (v as u64).wrapping_neg()); } else { put_num(h, v as u64); }
                    h.putc(b'\n'); self.mem[t] = 0;
                }
                Op::Putc => { let t = at(sp - 1)?; h.putc(self.mem[t] as u8); self.mem[t] = 0; }
                Op::Prints => {                                    // pop address, print the NUL-terminated string from VM memory
                    let t = at(sp - 1)?; let mut a = self.mem[t];
                    while a >= 0 && (a as usize) < MEMSZ && self.mem[a as usize] != 0 { h.putc(self.mem[a as usize] as u8); a += 1; }
                    self.mem[t] = 0;
                }
                Op::Printf => {                                    // operands on the stack: fmt, arg1 .. argN-1
                    let n = i.a; let base = sp - n; let b = at(base)?; at(sp - 1)?;
                    let fmt = self.mem[b];
                    let cnt = vm_printf(h, &self.mem, fmt, &self.mem[b + 1..sp as usize]);
                    sp = base; let s = at(sp)?; self.mem[s] = cnt; sp += 1;
                }
                Op::Getc => { let c = h.getchar(); h.putc(c as u8); let s = at(sp)?; self.mem[s] = c; sp += 1; }
                Op::Halt => return Ok(self.mem[at(sp - 1)?]),
            }
        }
    }
}
