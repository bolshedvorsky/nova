//! emu - a small ARM64 user-mode interpreter plus a fake UEFI environment, to run the .efi files that nrc produces on the
//! host (no VM needed). It loads a PE32+ image (applying DIR64 base relocations), builds a SystemTable / BootServices / ConOut /
//! ConIn / LoadedImage / simple file system, then calls efi_main(image, systab) exactly like the firmware would.
//!
//!   emu [-C dir] [-i stdin-file] prog.efi [args...]
//!
//! Implements only what nrc's code generator and the runtime use (see the decoder). Anything else stops with "unimplemented
//! instruction", so a silent mis-execution is not possible. Exit code = EFI status & 0xff; the full status is printed to
//! stderr as "[exit 0x..]". Host-only test tool (plain Rust with std; build: rustc -O emu.rs).
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::process::exit;

const BASE: u64 = 0x1000_0000;
const MEMSZ: u64 = 1 << 30;
const MAGIC: u64 = 0xF000_0000;
const RET_MAGIC: u64 = MAGIC;
const SVC_BASE: u64 = MAGIC + 0x1000;

const EFI_NOT_FOUND: u64 = 0x800000000000000E;
const EFI_NOT_READY: u64 = 0x8000000000000006;
const EFI_UNSUPPORTED: u64 = 0x8000000000000003;

const S_OUTSTR: u64 = 1;
const S_READKEY: u64 = 2;
const S_ALLOCPOOL: u64 = 3;
const S_FREEPOOL: u64 = 4;
const S_HANDLEPROT: u64 = 5;
const S_EXIT: u64 = 6;
const S_STALL: u64 = 7;
const S_LOCATEPROT: u64 = 8;
const S_OPENVOL: u64 = 9;
const S_FOPEN: u64 = 10;
const S_FCLOSE: u64 = 11;
const S_FDELETE: u64 = 12;
const S_FREAD: u64 = 13;
const S_FWRITE: u64 = 14;
const S_FGETPOS: u64 = 15;
const S_FSETPOS: u64 = 16;
const S_UNIMPL: u64 = 17;

fn die(msg: String) -> ! {
    eprintln!("emu: {}", msg);
    exit(125);
}

fn sext(v: u64, bits: u32) -> u64 {
    (((v << (64 - bits)) as i64) >> (64 - bits)) as u64
}

struct OpenFile { obj: u64, fp: Option<File>, path: String }

struct Emu {
    mem: Vec<u8>,
    heap_ptr: u64,
    x: [u64; 31],
    sp: u64,
    pc: u64,
    n: bool, z: bool, c: bool, v: bool,
    icount: u64,
    files: Vec<OpenFile>,
    rootdir: String,
    stdin_file: Option<File>,
    finished: bool,
    final_status: u64,
    systab: u64, bs_tab: u64, conout: u64, conin: u64, loaded_image: u64, sfs_obj: u64, root_obj: u64, image_handle: u64,
}

impl Emu {
    fn p(&self, a: u64, n: u64) -> usize {
        if a < BASE || a.wrapping_add(n) > BASE + MEMSZ || a.wrapping_add(n) < a {
            die(format!("bad memory access at 0x{:x} ({} bytes)", a, n));
        }
        (a - BASE) as usize
    }
    fn rdn(&self, a: u64, n: u64) -> u64 {
        let o = self.p(a, n);
        let mut v = 0u64;
        for i in 0..n as usize { v |= (self.mem[o + i] as u64) << (8 * i); }
        v
    }
    fn wrn(&mut self, a: u64, v: u64, n: u64) {
        let o = self.p(a, n);
        for i in 0..n as usize { self.mem[o + i] = (v >> (8 * i)) as u8; }
    }
    fn alloc(&mut self, n: u64) -> u64 {
        self.heap_ptr = (self.heap_ptr + 15) & !15;
        let r = self.heap_ptr;
        self.heap_ptr += n;
        if self.heap_ptr > BASE + MEMSZ - (64 << 20) { die("out of guest memory".into()); }
        r
    }

    // ---------------- CPU ----------------
    fn getr(&self, n: u32, sp: bool) -> u64 {
        if n == 31 { if sp { self.sp } else { 0 } } else { self.x[n as usize] }
    }
    fn setr(&mut self, n: u32, v: u64, sp: bool) {
        if n == 31 { if sp { self.sp = v; } } else { self.x[n as usize] = v; }
    }
    fn cond(&self, c: u32) -> bool {
        let r = match c >> 1 {
            0 => self.z,
            1 => self.c,
            2 => self.n,
            3 => self.v,
            4 => self.c && !self.z,
            5 => self.n == self.v,
            6 => self.n == self.v && !self.z,
            _ => true,
        };
        if (c & 1) != 0 && c != 15 { !r } else { r }
    }
    // a + b + carry_in (b already inverted for subtraction); sets NZCV
    fn addflags(&mut self, a: u64, b: u64, carry_in: u64, sf: bool) -> u64 {
        if sf {
            let u = a as u128 + b as u128 + carry_in as u128;
            let res = u as u64;
            self.c = (u >> 64) & 1 != 0;
            self.v = (((a ^ res) & (b ^ res)) >> 63) & 1 != 0;
            self.n = res >> 63 != 0;
            self.z = res == 0;
            res
        } else {
            let (a32, b32) = (a & 0xffff_ffff, b & 0xffff_ffff);
            let u = a32 + b32 + carry_in;
            let res = u & 0xffff_ffff;
            self.c = (u >> 32) & 1 != 0;
            self.v = (((a32 ^ res) & (b32 ^ res)) >> 31) & 1 != 0;
            self.n = res >> 31 != 0;
            self.z = res == 0;
            res
        }
    }
    fn step_die(&self, w: u32) -> ! {
        die(format!("unimplemented instruction {:08x} at pc 0x{:x}", w, self.pc - 4));
    }

    fn run(&mut self) {
        loop {
            if self.pc >= MAGIC {
                if self.pc == RET_MAGIC { return; }
                if self.pc >= SVC_BASE {
                    self.service((self.pc - SVC_BASE) / 8);
                    self.pc = self.x[30];
                    continue;
                }
                die(format!("jump to bad address 0x{:x}", self.pc));
            }
            let w = self.rdn(self.pc, 4) as u32;
            self.pc += 4;
            self.icount += 1;
            self.exec(w);
        }
    }

    fn shifted(&self, b: u64, sh: u32, amt: u32, sf: bool, mask: u64, w: u32) -> u64 {
        match sh {
            0 => (b << amt) & mask,
            1 => b >> amt,
            2 => if sf { ((b as i64) >> amt) as u64 } else { (((b as u32) as i32 >> amt) as u32) as u64 & mask },
            _ => self.step_die(w),
        }
    }

    fn exec(&mut self, w: u32) {
        let sf = w >> 31 != 0;
        let rd = w & 31;
        let rn = (w >> 5) & 31;
        let rm = (w >> 16) & 31;
        let mask: u64 = if sf { !0 } else { 0xffff_ffff };
        if (w & 0x1F80_0000) == 0x1280_0000 {                       // movn/movz/movk
            let opc = (w >> 29) & 3;
            let hw = (w >> 21) & 3;
            let imm = (((w >> 5) & 0xffff) as u64) << (16 * hw);
            match opc {
                0 => self.setr(rd, !imm & mask, false),
                2 => self.setr(rd, imm, false),
                3 => { let o = self.getr(rd, false); self.setr(rd, (o & !(0xffffu64 << (16 * hw))) | imm, false) }
                _ => self.step_die(w),
            }
        } else if (w & 0x1F00_0000) == 0x1100_0000 {                // add/sub immediate
            let sub = (w >> 30) & 1 != 0;
            let s = (w >> 29) & 1 != 0;
            let mut imm = ((w >> 10) & 0xfff) as u64;
            if (w >> 22) & 1 != 0 { imm <<= 12; }
            let a = self.getr(rn, true) & mask;
            if s {
                let res = if sub { self.addflags(a, !imm & mask, 1, sf) } else { self.addflags(a, imm, 0, sf) };
                self.setr(rd, res & mask, false);
            } else {
                let res = (if sub { a.wrapping_sub(imm) } else { a.wrapping_add(imm) }) & mask;
                self.setr(rd, res, true);
            }
        } else if (w & 0x1F20_0000) == 0x0B00_0000 {                // add/sub shifted register
            let sub = (w >> 30) & 1 != 0;
            let s = (w >> 29) & 1 != 0;
            let sh = (w >> 22) & 3;
            let amt = (w >> 10) & 63;
            let b0 = self.getr(rm, false) & mask;
            let b = self.shifted(b0, sh, amt, sf, mask, w);
            let a = self.getr(rn, false) & mask;
            let res = if s {
                if sub { self.addflags(a, !b & mask, 1, sf) } else { self.addflags(a, b, 0, sf) }
            } else {
                (if sub { a.wrapping_sub(b) } else { a.wrapping_add(b) }) & mask
            };
            self.setr(rd, res, false);
        } else if (w & 0x1F20_0000) == 0x0B20_0000 {                // add/sub extended register
            let sub = (w >> 30) & 1 != 0;
            let s = (w >> 29) & 1 != 0;
            let opt = (w >> 13) & 7;
            let amt = (w >> 10) & 7;
            let mut b = self.getr(rm, false);
            b = match opt {
                0 => b & 0xff, 1 => b & 0xffff, 2 => b & 0xffff_ffff, 3 => b,
                4 => sext(b, 8), 5 => sext(b, 16), 6 => sext(b, 32), _ => b,
            };
            b = (b << amt) & mask;
            let a = self.getr(rn, true) & mask;
            if s {
                let res = if sub { self.addflags(a, !b & mask, 1, sf) } else { self.addflags(a, b, 0, sf) };
                self.setr(rd, res, false);
            } else {
                let res = (if sub { a.wrapping_sub(b) } else { a.wrapping_add(b) }) & mask;
                self.setr(rd, res, true);
            }
        } else if (w & 0x1F00_0000) == 0x0A00_0000 {                // logical shifted register
            let opc = (w >> 29) & 3;
            let inv = (w >> 21) & 1 != 0;
            let sh = (w >> 22) & 3;
            let amt = (w >> 10) & 63;
            let b0 = self.getr(rm, false) & mask;
            let mut b = self.shifted(b0, sh, amt, sf, mask, w);
            if inv { b = !b & mask; }
            let a = self.getr(rn, false) & mask;
            let res = match opc { 1 => a | b, 2 => a ^ b, _ => a & b };
            if opc == 3 {
                self.n = if sf { res >> 63 != 0 } else { (res >> 31) & 1 != 0 };
                self.z = res == 0;
                self.c = false;
                self.v = false;
            }
            self.setr(rd, res & mask, false);
        } else if (w & 0x1F00_0000) == 0x1B00_0000 {                // madd / msub
            let ra = (w >> 10) & 31;
            let o0 = (w >> 15) & 1 != 0;
            if (w >> 21) & 7 != 0 { self.step_die(w); }
            let p = self.getr(rn, false).wrapping_mul(self.getr(rm, false));
            let acc = self.getr(ra, false);
            self.setr(rd, (if o0 { acc.wrapping_sub(p) } else { acc.wrapping_add(p) }) & mask, false);
        } else if (w & 0x5FE0_0000) == 0x1AC0_0000 {                // sdiv udiv lslv lsrv asrv
            let op = (w >> 10) & 63;
            let a = self.getr(rn, false) & mask;
            let b = self.getr(rm, false) & mask;
            let bits = if sf { 64 } else { 32 };
            let res = match op {
                3 => {
                    let (sa, sb) = if sf { (a as i64, b as i64) } else { (a as u32 as i32 as i64, b as u32 as i32 as i64) };
                    if sb == 0 { 0 } else if sb == -1 { sa.wrapping_neg() as u64 } else { (sa / sb) as u64 }
                }
                2 => if b == 0 { 0 } else { a / b },
                8 => a << (b % bits),
                9 => a >> (b % bits),
                10 => if sf { ((a as i64) >> (b % 64)) as u64 } else { ((a as u32 as i32) >> (b % 32)) as u64 },
                _ => self.step_die(w),
            };
            self.setr(rd, res & mask, false);
        } else if (w & 0x1FE0_0000) == 0x1A80_0000 {                // csel csinc csinv csneg
            let op = (w >> 30) & 1;
            let op2 = (w >> 10) & 3;
            let c = (w >> 12) & 15;
            let a = self.getr(rn, false);
            let b = self.getr(rm, false);
            let res = if self.cond(c) { a } else if op == 0 && op2 == 1 { b.wrapping_add(1) } else if op == 1 && op2 == 0 { !b } else if op == 1 && op2 == 1 { b.wrapping_neg() } else { b };
            self.setr(rd, res & mask, false);
        } else if (w & 0x1F80_0000) == 0x1300_0000 {                // sbfm / ubfm
            let opc = (w >> 29) & 3;
            let immr = (w >> 16) & 63;
            let imms = (w >> 10) & 63;
            let size = if sf { 64 } else { 32 };
            let src = self.getr(rn, false) & mask;
            if opc == 1 { self.step_die(w); }
            let res;
            if imms >= immr {
                let width = imms - immr + 1;
                let mut r = (src >> immr) & (if width == 64 { !0 } else { (1u64 << width) - 1 });
                if opc == 0 { r = sext(r, width); }
                res = r;
            } else {
                let width = imms + 1;
                let mut r = (src & ((1u64 << width) - 1)) << (size - immr);
                if opc == 0 { r = sext(r, width + size - immr); }
                res = r;
            }
            self.setr(rd, res & mask, false);
        } else if (w & 0x1F00_0000) == 0x1000_0000 {                // adr / adrp
            let imm = sext(((((w >> 5) & 0x7ffff) << 2) | ((w >> 29) & 3)) as u64, 21);
            if w >> 31 != 0 { self.setr(rd, ((self.pc - 4) & !0xfff).wrapping_add(imm << 12), false); }
            else { self.setr(rd, (self.pc - 4).wrapping_add(imm), false); }
        } else if (w & 0x7C00_0000) == 0x1400_0000 {                // b / bl
            let off = (sext((w & 0x3ff_ffff) as u64, 26) as i64) * 4;
            if w >> 31 != 0 { self.x[30] = self.pc; }
            self.pc = (self.pc - 4).wrapping_add(off as u64);
        } else if (w & 0xFF00_0010) == 0x5400_0000 {                // b.cond
            let off = (sext(((w >> 5) & 0x7ffff) as u64, 19) as i64) * 4;
            if self.cond(w & 15) { self.pc = (self.pc - 4).wrapping_add(off as u64); }
        } else if (w & 0x7E00_0000) == 0x3400_0000 {                // cbz / cbnz
            let off = (sext(((w >> 5) & 0x7ffff) as u64, 19) as i64) * 4;
            let nz = (w >> 24) & 1 != 0;
            let v = self.getr(rd, false) & mask;
            if (v == 0) != nz { self.pc = (self.pc - 4).wrapping_add(off as u64); }
        } else if (w & 0xFFFF_FC1F) == 0xD61F_0000 || (w & 0xFFFF_FC1F) == 0xD63F_0000 || (w & 0xFFFF_FC1F) == 0xD65F_0000 {
            let t = self.getr(rn, false);
            if (w & 0xFFFF_FC1F) == 0xD63F_0000 { self.x[30] = self.pc; }
            self.pc = t;
        } else if w == 0xD503_201F {
            // nop
        } else if (w & 0x3F00_0000) == 0x3900_0000 {                // load/store unsigned offset
            let size = w >> 30;
            let opc = (w >> 22) & 3;
            let off = (((w >> 10) & 0xfff) as u64) << size;
            let a = self.getr(rn, true).wrapping_add(off);
            let n = 1u64 << size;
            self.ldst(opc, rd, a, n);
        } else if (w & 0x3F20_0000) == 0x3800_0000 {                // load/store imm9: unscaled / post / pre
            let size = w >> 30;
            let opc = (w >> 22) & 3;
            let mode = (w >> 10) & 3;
            let imm = sext(((w >> 12) & 511) as u64, 9);
            let base = self.getr(rn, true);
            let a = if mode == 1 { base } else { base.wrapping_add(imm) };
            let n = 1u64 << size;
            self.ldst(opc, rd, a, n);
            if mode == 1 || mode == 3 { self.setr(rn, base.wrapping_add(imm), true); }
        } else if (w & 0x3E00_0000) == 0x2800_0000 {                // ldp / stp
            let opc = w >> 30;
            let typ = (w >> 23) & 3;
            let l = (w >> 22) & 1 != 0;
            let rt2 = (w >> 10) & 31;
            let imm = (sext(((w >> 15) & 127) as u64, 7) as i64) * if opc == 2 { 8 } else { 4 };
            if opc == 1 { self.step_die(w); }
            let base = self.getr(rn, true);
            let a = if typ == 1 { base } else { base.wrapping_add(imm as u64) };
            let n = if opc == 2 { 8 } else { 4 };
            if l {
                let v1 = self.rdn(a, n);
                let v2 = self.rdn(a + n, n);
                self.setr(rd, v1, false);
                self.setr(rt2, v2, false);
            } else {
                let v1 = self.getr(rd, false);
                let v2 = self.getr(rt2, false);
                self.wrn(a, v1, n);
                self.wrn(a + n, v2, n);
            }
            if typ == 1 || typ == 3 { self.setr(rn, base.wrapping_add(imm as u64), true); }
        } else {
            self.step_die(w);
        }
    }

    fn ldst(&mut self, opc: u32, rt: u32, a: u64, n: u64) {
        if opc == 0 {
            let v = self.getr(rt, false);
            self.wrn(a, v, n);
        } else {
            let mut v = self.rdn(a, n);
            if opc == 2 { v = sext(v, 8 * n as u32); } else if opc == 3 { v = sext(v, 8 * n as u32) & 0xffff_ffff; }
            self.setr(rt, v, false);
        }
    }

    // ---------------- fake UEFI ----------------
    fn svc_addr(i: u64) -> u64 { SVC_BASE + 8 * i }

    fn mkfile(&mut self, fp: Option<File>, path: &str) -> u64 {
        let o = self.alloc(96);
        let o_off = self.p(o, 96);
        for b in &mut self.mem[o_off..o_off + 96] { *b = 0; }
        self.wrn(o, 0x20000, 8);
        for (off, s) in [(8, S_FOPEN), (16, S_FCLOSE), (24, S_FDELETE), (32, S_FREAD), (40, S_FWRITE), (48, S_FGETPOS), (56, S_FSETPOS)] {
            self.wrn(o + off, Self::svc_addr(s), 8);
        }
        self.files.push(OpenFile { obj: o, fp, path: path.to_string() });
        o
    }
    fn findfile(&self, o: u64) -> usize {
        match self.files.iter().position(|f| f.obj == o) {
            Some(i) => i,
            None => die("bad file handle".into()),
        }
    }
    fn guid_is(&self, g: u64, lo: u64, hi: u64) -> bool { self.rdn(g, 8) == lo && self.rdn(g + 8, 8) == hi }

    fn service(&mut self, idx: u64) {
        let (a0, a1, a2, a3) = (self.x[0], self.x[1], self.x[2], self.x[3]);
        if self.sp & 15 != 0 { die(format!("unaligned stack at service call {} (sp=0x{:x})", idx, self.sp)); }
        match idx {
            S_OUTSTR => {
                let mut out = Vec::new();
                let mut p = a1;
                while self.rdn(p, 2) != 0 {
                    let c = self.rdn(p, 2) as u32;
                    if c != 13 { out.push(if c < 128 { c as u8 } else { b'?' }); }
                    p += 2;
                }
                let so = std::io::stdout();
                let mut so = so.lock();
                let _ = so.write_all(&out);
                let _ = so.flush();
                self.x[0] = 0;
            }
            S_READKEY => {
                let mut b = [0u8; 1];
                let got = match self.stdin_file.as_mut() { Some(f) => f.read(&mut b).unwrap_or(0), None => 0 };
                if got == 0 { self.x[0] = EFI_NOT_READY; return; }
                self.wrn(a1, 0, 2);
                self.wrn(a1 + 2, if b[0] == b'\n' { 13 } else { b[0] as u64 }, 2);
                self.x[0] = 0;
            }
            S_ALLOCPOOL => { let p = self.alloc(a1 + 8); self.wrn(a2, p, 8); self.x[0] = 0; }
            S_FREEPOOL => self.x[0] = 0,
            S_HANDLEPROT => {
                if self.guid_is(a1, 0x11D295625B1B31A1, 0x3B7269C9A0003F8E) { let li = self.loaded_image; self.wrn(a2, li, 8); self.x[0] = 0; }
                else { self.x[0] = EFI_UNSUPPORTED; }
            }
            S_LOCATEPROT => {
                if self.guid_is(a0, 0x11D26459964E5B22, 0x3B7269C9A000398E) { let s = self.sfs_obj; self.wrn(a2, s, 8); self.x[0] = 0; }
                else { self.x[0] = EFI_NOT_FOUND; }
            }
            S_EXIT => { self.finished = true; self.final_status = a1; self.pc = RET_MAGIC; self.x[30] = RET_MAGIC; self.x[0] = a1; }
            S_STALL => self.x[0] = 0,
            S_OPENVOL => { let r = self.root_obj; self.wrn(a1, r, 8); self.x[0] = 0; }
            S_FOPEN => {
                let mut name = String::new();
                let mut p = a2;
                while self.rdn(p, 2) != 0 && name.len() < 500 {
                    let c = self.rdn(p, 2) as u8;
                    name.push(if c == b'\\' { '/' } else { c as char });
                    p += 2;
                }
                let full = format!("{}/{}", self.rootdir, name);
                let fp = if a3 & (1 << 63) != 0 {
                    OpenOptions::new().read(true).write(true).open(&full).or_else(|_| OpenOptions::new().read(true).write(true).create(true).open(&full))
                } else if a3 & 2 != 0 {
                    OpenOptions::new().read(true).write(true).open(&full)
                } else {
                    File::open(&full)
                };
                match fp {
                    Err(_) => self.x[0] = EFI_NOT_FOUND,
                    Ok(f) => { let o = self.mkfile(Some(f), &full); self.wrn(a1, o, 8); self.x[0] = 0; }
                }
            }
            S_FCLOSE => { let i = self.findfile(a0); self.files.remove(i); self.x[0] = 0; }
            S_FDELETE => { let i = self.findfile(a0); let f = self.files.remove(i); drop(f.fp); let _ = std::fs::remove_file(&f.path); self.x[0] = 0; }
            S_FREAD => {
                let i = self.findfile(a0);
                let n = self.rdn(a1, 8) as usize;
                let off = self.p(a2, n as u64);
                let mut got = 0;
                if let Some(f) = self.files[i].fp.as_mut() {
                    while got < n {
                        match f.read(&mut self.mem[off + got..off + n]) { Ok(0) | Err(_) => break, Ok(k) => got += k }
                    }
                }
                self.wrn(a1, got as u64, 8);
                self.x[0] = 0;
            }
            S_FWRITE => {
                let i = self.findfile(a0);
                let n = self.rdn(a1, 8) as usize;
                let off = self.p(a2, n as u64);
                let mut put = 0;
                if let Some(f) = self.files[i].fp.as_mut() { if f.write_all(&self.mem[off..off + n]).is_ok() { put = n; } }
                self.wrn(a1, put as u64, 8);
                self.x[0] = 0;
            }
            S_FGETPOS => {
                let i = self.findfile(a0);
                let pos = self.files[i].fp.as_mut().and_then(|f| f.stream_position().ok()).unwrap_or(0);
                self.wrn(a1, pos, 8);
                self.x[0] = 0;
            }
            S_FSETPOS => {
                let i = self.findfile(a0);
                if let Some(f) = self.files[i].fp.as_mut() {
                    let _ = if a1 == !0 { f.seek(SeekFrom::End(0)) } else { f.seek(SeekFrom::Start(a1)) };
                }
                self.x[0] = 0;
            }
            _ => die(format!("call to unimplemented UEFI service {} (a0=0x{:x})", idx, a0)),
        }
    }

    // ---------------- PE loader ----------------
    fn load_pe(&mut self, path: &str) -> u64 {
        let b = std::fs::read(path).unwrap_or_else(|_| die(format!("cannot open {}", path)));
        if b.len() < 64 || b[0] != b'M' || b[1] != b'Z' { die("not an MZ file".into()); }
        let u16at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]) as u64;
        let u32at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as u64;
        let u64at = |o: usize| u32at(o) | (u32at(o + 4) << 32);
        let pe = u32at(60) as usize;
        if &b[pe..pe + 4] != b"PE\0\0" { die("no PE signature".into()); }
        let c = pe + 4;
        if u16at(c) != 0xAA64 { die(format!("not an ARM64 image (machine {:04x})", u16at(c))); }
        let nsec = u16at(c + 2) as usize;
        let optsz = u16at(c + 16) as usize;
        let o = c + 20;
        if u16at(o) != 0x20B { die("not PE32+".into()); }
        if u16at(o + 68) != 10 { die("subsystem is not EFI application".into()); }
        let entry = u32at(o + 16);
        let imgbase = u64at(o + 24);
        let imgsz = u32at(o + 56);
        let load = BASE + 0x100000;
        if load + imgsz > BASE + MEMSZ { die("image too large".into()); }
        let mut s = o + optsz;
        for i in 0..nsec {
            let (vs, va, rs, ro) = (u32at(s + 8), u32at(s + 12), u32at(s + 16), u32at(s + 20));
            let n = rs.min(vs);
            if (ro + n) as usize > b.len() { die(format!("section {} outside the file", i)); }
            let d = self.p(load + va, n);
            self.mem[d..d + n as usize].copy_from_slice(&b[ro as usize..(ro + n) as usize]);
            s += 40;
        }
        let rrva = u32at(o + 112 + 5 * 8);
        let rsz = u32at(o + 112 + 5 * 8 + 4);
        let mut nrel = 0;
        let mut p = 0;
        while p < rsz {
            let page = self.rdn(load + rrva + p, 4);
            let blk = self.rdn(load + rrva + p + 4, 4);
            if blk < 8 { die("bad reloc block".into()); }
            let mut e = 8;
            while e < blk {
                let ent = self.rdn(load + rrva + p + e, 2);
                let (typ, off) = (ent >> 12, ent & 0xfff);
                if typ != 0 {
                    if typ != 10 { die(format!("unsupported relocation type {}", typ)); }
                    let loc = load + page + off;
                    let v = self.rdn(loc, 8).wrapping_add(load.wrapping_sub(imgbase));
                    self.wrn(loc, v, 8);
                    nrel += 1;
                }
                e += 2;
            }
            p += blk;
        }
        self.heap_ptr = load + ((imgsz + 0xffff) & !0xffff) + 0x100000;
        eprintln!("[emu] image {} bytes, {} sections, {} relocations applied, entry rva 0x{:x}", imgsz, nsec, nrel, entry);
        load + entry
    }
}

fn usage() -> ! { die("usage: emu [-C dir] [-i stdin] prog.efi [args]".into()) }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut ai = 1;
    let mut rootdir = std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| ".".into());
    let mut stdin_file = None;
    while ai < args.len() && args[ai].starts_with('-') {
        if args[ai] == "-C" && ai + 1 < args.len() { rootdir = args[ai + 1].clone(); ai += 2; }
        else if args[ai] == "-i" && ai + 1 < args.len() { stdin_file = File::open(&args[ai + 1]).ok(); ai += 2; }
        else { usage(); }
    }
    if ai >= args.len() { usage(); }
    let mut e = Emu {
        mem: vec![0u8; MEMSZ as usize], heap_ptr: 0, x: [0; 31], sp: 0, pc: 0, n: false, z: false, c: false, v: false, icount: 0,
        files: Vec::new(), rootdir: rootdir.clone(), stdin_file, finished: false, final_status: 0,
        systab: 0, bs_tab: 0, conout: 0, conin: 0, loaded_image: 0, sfs_obj: 0, root_obj: 0, image_handle: 0,
    };
    let entry = e.load_pe(&args[ai]);

    // system table and friends
    e.systab = e.alloc(256); e.bs_tab = e.alloc(512); e.conout = e.alloc(64); e.conin = e.alloc(64); e.loaded_image = e.alloc(128);
    e.sfs_obj = e.alloc(32); e.image_handle = e.alloc(16);
    let (systab, bs_tab, conout, conin) = (e.systab, e.bs_tab, e.conout, e.conin);
    for (a, n) in [(systab, 256u64), (bs_tab, 512)] { let o = e.p(a, n); for b in &mut e.mem[o..o + n as usize] { *b = 0; } }
    for i in 0..64 { e.wrn(bs_tab + 24 + 8 * i, Emu::svc_addr(S_UNIMPL), 8); }
    for (slot, s) in [(5, S_ALLOCPOOL), (6, S_FREEPOOL), (16, S_HANDLEPROT), (24, S_EXIT), (28, S_STALL), (37, S_LOCATEPROT)] {
        e.wrn(bs_tab + 24 + 8 * slot, Emu::svc_addr(s), 8);
    }
    e.wrn(conout + 8, Emu::svc_addr(S_OUTSTR), 8);
    e.wrn(conin + 8, Emu::svc_addr(S_READKEY), 8);
    e.wrn(systab + 0x30, conin, 8); e.wrn(systab + 0x40, conout, 8); e.wrn(systab + 0x60, bs_tab, 8);
    let sfs = e.sfs_obj;
    e.wrn(sfs + 8, Emu::svc_addr(S_OPENVOL), 8);
    e.root_obj = e.mkfile(None, &rootdir);
    // load options: "name arg1 arg2" as UCS-2
    {
        let base = args[ai].rsplit('/').next().unwrap();
        let mut cmd = match base.rfind('.') { Some(d) => base[..d].to_string(), None => base.to_string() };
        for a in &args[ai + 1..] { cmd.push(' '); cmd.push_str(a); }
        let bytes = cmd.as_bytes();
        let opt = e.alloc(2 * (bytes.len() as u64 + 1));
        for i in 0..=bytes.len() { e.wrn(opt + 2 * i as u64, if i < bytes.len() { bytes[i] as u64 } else { 0 }, 2); }
        let li = e.loaded_image;
        e.wrn(li + 48, 2 * (bytes.len() as u64 + 1), 4);
        e.wrn(li + 56, opt, 8);
    }
    e.sp = BASE + MEMSZ - 0x1000;
    e.x[0] = e.image_handle; e.x[1] = e.systab; e.x[30] = RET_MAGIC;
    e.pc = entry;
    e.run();
    eprintln!("[emu] {} instructions executed", e.icount);
    let status = if e.finished { e.final_status } else { e.x[0] };
    eprintln!("[exit 0x{:x}]", status);
    exit((status & 0xff) as i32);
}
