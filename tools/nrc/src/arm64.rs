// arm64.rs - machine code buffer and instruction encoders (only what the code generator needs).
// Registers: x0 = expression result, x1/x2/x3 = scratch, x16/x17 = large immediates, x29 = frame (locals), x30 = lr.

static mut CODE: *mut u8 = 0 as *mut u8;
static mut CODE_LEN: i64 = 0;

unsafe fn e(w: u32) {
    if CODE_LEN + 8 > 8 * 1024 * 1024 {
        fail(b"program too large\0".as_ptr(), 0);
    }
    *(CODE.add(CODE_LEN as usize) as *mut u32) = w;
    CODE_LEN += 4;
}

unsafe fn get32(at: i64) -> u32 {
    *(CODE.add(at as usize) as *mut u32)
}
unsafe fn put32(at: i64, w: u32) {
    *(CODE.add(at as usize) as *mut u32) = w;
}

const C_EQ: u32 = 0;
const C_NE: u32 = 1;
const C_HS: u32 = 2;
const C_LO: u32 = 3;
const C_HI: u32 = 8;
const C_LS: u32 = 9;
const C_GE: u32 = 10;
const C_LT: u32 = 11;
const C_GT: u32 = 12;
const C_LE: u32 = 13;

unsafe fn mov_imm(rd: u32, v: i64) {
    if v >= 0 && v < 65536 {
        e(0xD2800000 | ((v as u32) << 5) | rd);
        return;
    }
    if v < 0 && v >= -65536 {
        e(0x92800000 | (((!v) as u32) << 5) | rd);
        return;
    }
    let mut first = true;
    let mut hw: u32 = 0;
    while hw < 4 {
        let chunk = ((v >> (hw * 16)) & 0xffff) as u32;
        if chunk != 0 {
            if first {
                e(0xD2800000 | (hw << 21) | (chunk << 5) | rd);
                first = false;
            } else {
                e(0xF2800000 | (hw << 21) | (chunk << 5) | rd);
            }
        }
        hw += 1;
    }
}

unsafe fn mov_reg(rd: u32, rm: u32) {
    e(0xAA0003E0 | (rm << 16) | rd);
}

// rd = rn + imm (rn may be sp = 31)
unsafe fn add_imm(rd: u32, rn: u32, imm: i64) {
    if imm >= 0 && imm < 4096 {
        e(0x91000000 | ((imm as u32) << 10) | (rn << 5) | rd);
    } else if imm < 0 && imm > -4096 {
        e(0xD1000000 | (((0 - imm) as u32) << 10) | (rn << 5) | rd);
    } else {
        mov_imm(17, imm);
        e(0x8B200000 | (17 << 16) | (3 << 13) | (rn << 5) | rd);
    }
}

// load/store, sz = log2 of the size; opc 0 store, 1 load (zero extend), 2 load (sign extend to 64 bits)
unsafe fn ldst(sz: u32, opc: u32, rt: u32, rn: u32, off: i64) {
    let scale: i64 = 1 << sz;
    if off >= 0 && off % scale == 0 && off / scale < 4096 {
        e(0x39000000 | (sz << 30) | (opc << 22) | (((off / scale) as u32) << 10) | (rn << 5) | rt);
    } else if off >= -256 && off < 256 {
        e(0x38000000 | (sz << 30) | (opc << 22) | (((off as u32) & 511) << 12) | (rn << 5) | rt);
    } else {
        mov_imm(17, off);
        e(0x8B200000 | (17 << 16) | (3 << 13) | (rn << 5) | 17);
        e(0x39000000 | (sz << 30) | (opc << 22) | (17 << 5) | rt);
    }
}

unsafe fn log2_size(size: i64) -> u32 {
    if size == 1 {
        return 0;
    }
    if size == 2 {
        return 1;
    }
    if size == 4 {
        return 2;
    }
    3
}

unsafe fn load_ty(t: *mut Type, rt: u32, rn: u32, off: i64) {
    let sz = log2_size((*t).size);
    let mut opc: u32 = 1;
    if (*t).kind == K_INT && (*t).signed != 0 && sz < 3 {
        opc = 2;
    }
    ldst(sz, opc, rt, rn, off);
}

unsafe fn store_ty(t: *mut Type, rt: u32, rn: u32, off: i64) {
    ldst(log2_size((*t).size), 0, rt, rn, off);
}

// normalise x0 to the width and signedness of t
unsafe fn extend(t: *mut Type) {
    if (*t).kind == K_BOOL {
        e(0xD3401C00); // uxtb x0, x0
        return;
    }
    if (*t).kind != K_INT || (*t).size >= 8 {
        return;
    }
    if (*t).signed != 0 {
        if (*t).size == 1 {
            e(0x93401C00);
        } else if (*t).size == 2 {
            e(0x93403C00);
        } else {
            e(0x93407C00);
        }
    } else {
        if (*t).size == 1 {
            e(0xD3401C00);
        } else if (*t).size == 2 {
            e(0xD3403C00);
        } else {
            e(0xD3407C00);
        }
    }
}

unsafe fn push0() {
    e(0xF81F0FE0); // str x0, [sp, #-16]!
}
unsafe fn pop_to(r: u32) {
    e(0xF84107E0 | r); // ldr xr, [sp], #16
}

// three-register ops: rd = rn op rm
unsafe fn alu(op: u32, rd: u32, rn: u32, rm: u32) {
    e(op | (rm << 16) | (rn << 5) | rd);
}
const A_ADD: u32 = 0x8B000000;
const A_SUB: u32 = 0xCB000000;
const A_AND: u32 = 0x8A000000;
const A_ORR: u32 = 0xAA000000;
const A_EOR: u32 = 0xCA000000;
const A_MUL: u32 = 0x9B007C00;
const A_SDIV: u32 = 0x9AC00C00;
const A_UDIV: u32 = 0x9AC00800;
const A_LSL: u32 = 0x9AC02000;
const A_LSR: u32 = 0x9AC02400;
const A_ASR: u32 = 0x9AC02800;

unsafe fn cmp_reg(rn: u32, rm: u32) {
    e(0xEB00001F | (rm << 16) | (rn << 5));
}
unsafe fn cset(rd: u32, cond: u32) {
    e(0x9A9F07E0 | ((cond ^ 1) << 12) | rd);
}
unsafe fn neg(rd: u32, rm: u32) {
    e(0xCB0003E0 | (rm << 16) | rd);
}
unsafe fn mvn(rd: u32, rm: u32) {
    e(0xAA2003E0 | (rm << 16) | rd);
}

// branches: each returns the code offset of the placeholder instruction for patch_br
unsafe fn br() -> i64 {
    let at = CODE_LEN;
    e(0x14000000);
    at
}
unsafe fn bl() -> i64 {
    let at = CODE_LEN;
    e(0x94000000);
    at
}
unsafe fn bcond(cond: u32) -> i64 {
    let at = CODE_LEN;
    e(0x54000000 | cond);
    at
}
unsafe fn cbz(rt: u32) -> i64 {
    let at = CODE_LEN;
    e(0xB4000000 | rt);
    at
}
unsafe fn cbnz(rt: u32) -> i64 {
    let at = CODE_LEN;
    e(0xB5000000 | rt);
    at
}

unsafe fn patch_br(at: i64, target: i64) {
    let w = get32(at);
    let d = ((target - at) / 4) as u32;
    if (w & 0xFC000000) == 0x14000000 || (w & 0xFC000000) == 0x94000000 {
        put32(at, (w & 0xFC000000) | (d & 0x3FFFFFF));
    } else {
        put32(at, (w & 0xFF00001F) | ((d & 0x7FFFF) << 5));
    }
}

unsafe fn br_to(target: i64) {
    let at = br();
    patch_br(at, target);
}
