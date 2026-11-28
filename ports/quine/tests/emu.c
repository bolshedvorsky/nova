/*
 * emu - a small ARM64 user-mode interpreter plus a fake UEFI environment, to run the .efi files
 * that qcc produces on the host (no VM needed). It loads a PE32+ image (applying DIR64 base
 * relocations), builds a SystemTable / BootServices / ConOut / ConIn / LoadedImage / simple file
 * system, then calls efi_main(image, systab) exactly like the firmware would.
 *
 *   emu [-C dir] [-i stdin-file] prog.efi [args...]
 *
 * Implements only what Quine's code generator and the runtime use (see the decoder). Anything
 * else stops with "unimplemented instruction", so a silent mis-execution is not possible.
 * Exit code = EFI status & 0xff; the full status is printed to stderr as "[exit 0x..]".
 * Host-only test tool: this file is ordinary C compiled with clang.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <unistd.h>
#include <sys/stat.h>

typedef uint64_t u64;
typedef int64_t s64;
typedef uint32_t u32;

#define BASE 0x10000000ULL
#define MEMSZ (1ULL << 30)
#define MAGIC 0xF0000000ULL
#define RET_MAGIC (MAGIC + 0)
#define SVC_BASE (MAGIC + 0x1000)
static unsigned char *mem;
static u64 heap_ptr;

static void die(const char *fmt, ...) __attribute__((noreturn));
#include <stdarg.h>
static void die(const char *fmt, ...) {
    va_list ap; va_start(ap, fmt); fprintf(stderr, "emu: "); vfprintf(stderr, fmt, ap); fprintf(stderr, "\n"); va_end(ap); exit(125);
}
static unsigned char *P(u64 a, u64 n) {
    if (a < BASE || a + n > BASE + MEMSZ || a + n < a) die("bad memory access at 0x%llx (%llu bytes)", (unsigned long long)a, (unsigned long long)n);
    return mem + (a - BASE);
}
static u64 rdn(u64 a, int n) { u64 v = 0; memcpy(&v, P(a, n), n); return v; }
static void wrn(u64 a, u64 v, int n) { memcpy(P(a, n), &v, n); }

static u64 alloc(u64 n) { heap_ptr = (heap_ptr + 15) & ~15ULL; u64 r = heap_ptr; heap_ptr += n; if (heap_ptr > BASE + MEMSZ - (64ULL << 20)) die("out of guest memory"); return r; }

/* ---------------- CPU ---------------- */
static u64 X[31], SP, PC;
static int fN, fZ, fC, fV;
static unsigned long long icount;

static u64 getr(int n, int sp) { if (n == 31) return sp ? SP : 0; return X[n]; }
static void setr(int n, u64 v, int sp) { if (n == 31) { if (sp) SP = v; } else X[n] = v; }

static int cond(int c) {
    int r;
    switch (c >> 1) {
    case 0: r = fZ; break;
    case 1: r = fC; break;
    case 2: r = fN; break;
    case 3: r = fV; break;
    case 4: r = fC && !fZ; break;
    case 5: r = fN == fV; break;
    case 6: r = fN == fV && !fZ; break;
    default: r = 1;
    }
    if ((c & 1) && c != 15) r = !r;
    return r;
}

static u64 addflags(u64 a, u64 b, int carry_in, int sf, int sub) {
    /* computes a + b + carry_in (b already inverted for sub) and sets NZCV */
    u64 res;
    if (sf) {
        unsigned __int128 u = (unsigned __int128)a + b + carry_in;
        res = (u64)u;
        fC = (u >> 64) & 1;
        fV = (((a ^ res) & (b ^ res)) >> 63) & 1;
        fN = res >> 63; fZ = res == 0;
    } else {
        u64 a32 = a & 0xffffffff, b32 = b & 0xffffffff;
        u64 u = a32 + b32 + carry_in;
        res = u & 0xffffffff;
        fC = (u >> 32) & 1;
        fV = (((a32 ^ res) & (b32 ^ res)) >> 31) & 1;
        fN = res >> 31; fZ = res == 0;
    }
    (void)sub;
    return res;
}

static u64 sext(u64 v, int bits) { return (u64)((s64)(v << (64 - bits)) >> (64 - bits)); }

typedef void (*svc_fn)(void);
static void service(u64 idx);

static void step_die(u32 w) { die("unimplemented instruction %08x at pc 0x%llx", w, (unsigned long long)(PC - 4)); }

static void run(void) {
    for (;;) {
        if (PC >= MAGIC) {
            if (PC == RET_MAGIC) return;
            if (PC >= SVC_BASE) { service((PC - SVC_BASE) / 8); PC = X[30]; continue; }
            die("jump to bad address 0x%llx", (unsigned long long)PC);
        }
        u32 w = (u32)rdn(PC, 4);
        PC += 4;
        icount++;
        int sf = w >> 31;
        int rd = w & 31, rn = (w >> 5) & 31, rm = (w >> 16) & 31;
        u64 mask = sf ? ~0ULL : 0xffffffffULL;
        if ((w & 0x1F800000) == 0x12800000) {                 /* movn/movz/movk */
            int opc = (w >> 29) & 3, hw = (w >> 21) & 3; u64 imm = (u64)((w >> 5) & 0xffff) << (16 * hw);
            if (opc == 0) setr(rd, ~imm & mask, 0);
            else if (opc == 2) setr(rd, imm, 0);
            else if (opc == 3) setr(rd, (getr(rd, 0) & ~(0xffffULL << (16 * hw))) | imm, 0);
            else step_die(w);
        } else if ((w & 0x1F000000) == 0x11000000) {          /* add/sub immediate */
            int sub = (w >> 30) & 1, S = (w >> 29) & 1; u64 imm = (w >> 10) & 0xfff; if ((w >> 22) & 1) imm <<= 12;
            u64 a = getr(rn, 1) & mask, res;
            if (S) { res = sub ? addflags(a, ~imm & mask, 1, sf, 1) : addflags(a, imm, 0, sf, 0); setr(rd, res & mask, 0); }
            else { res = (sub ? a - imm : a + imm) & mask; setr(rd, res, 1); }
        } else if ((w & 0x1F200000) == 0x0B000000) {          /* add/sub shifted register */
            int sub = (w >> 30) & 1, S = (w >> 29) & 1, sh = (w >> 22) & 3, amt = (w >> 10) & 63;
            u64 b = getr(rm, 0) & mask;
            if (sh == 0) b = (b << amt) & mask; else if (sh == 1) b >>= amt;
            else if (sh == 2) b = sf ? (u64)((s64)b >> amt) : (u64)((int32_t)b >> amt) & mask; else step_die(w);
            u64 a = getr(rn, 0) & mask, res;
            if (S) res = sub ? addflags(a, ~b & mask, 1, sf, 1) : addflags(a, b, 0, sf, 0);
            else res = (sub ? a - b : a + b) & mask;
            setr(rd, res, 0);
        } else if ((w & 0x1F200000) == 0x0B200000) {          /* add/sub extended register */
            int sub = (w >> 30) & 1, S = (w >> 29) & 1, opt = (w >> 13) & 7, amt = (w >> 10) & 7;
            u64 b = getr(rm, 0);
            switch (opt) {
            case 0: b &= 0xff; break; case 1: b &= 0xffff; break; case 2: b &= 0xffffffff; break;
            case 3: break; case 4: b = sext(b, 8); break; case 5: b = sext(b, 16); break; case 6: b = sext(b, 32); break;
            default: break;
            }
            b = (b << amt) & mask;
            u64 a = getr(rn, 1) & mask, res;
            if (S) { res = sub ? addflags(a, ~b & mask, 1, sf, 1) : addflags(a, b, 0, sf, 0); setr(rd, res, 0); }
            else { res = (sub ? a - b : a + b) & mask; setr(rd, res, 1); }
        } else if ((w & 0x1F000000) == 0x0A000000) {          /* logical shifted register */
            int opc = (w >> 29) & 3, N = (w >> 21) & 1, sh = (w >> 22) & 3, amt = (w >> 10) & 63;
            u64 b = getr(rm, 0) & mask;
            if (sh == 0) b = (b << amt) & mask; else if (sh == 1) b >>= amt; else if (sh == 2) b = sf ? (u64)((s64)b >> amt) : (u64)((int32_t)b >> amt) & mask; else step_die(w);
            if (N) b = ~b & mask;
            u64 a = getr(rn, 0) & mask, res = opc == 1 ? (a | b) : opc == 2 ? (a ^ b) : (a & b);
            if (opc == 3) { fN = sf ? res >> 63 : (res >> 31) & 1; fZ = res == 0; fC = fV = 0; }
            setr(rd, res & mask, 0);
        } else if ((w & 0x1F000000) == 0x1B000000) {          /* madd / msub */
            int ra = (w >> 10) & 31, o0 = (w >> 15) & 1;
            if ((w >> 21) & 7) step_die(w);
            u64 p = getr(rn, 0) * getr(rm, 0);
            setr(rd, (o0 ? getr(ra, 0) - p : getr(ra, 0) + p) & mask, 0);
        } else if ((w & 0x5FE00000) == 0x1AC00000) {          /* sdiv udiv lslv lsrv asrv */
            int op = (w >> 10) & 63; u64 a = getr(rn, 0) & mask, b = getr(rm, 0) & mask, res;
            int bits = sf ? 64 : 32;
            if (op == 3) { s64 sa = sf ? (s64)a : (int32_t)a, sb = sf ? (s64)b : (int32_t)b; res = sb == 0 ? 0 : (sb == -1 ? (u64)(-sa) : (u64)(sa / sb)); }
            else if (op == 2) res = b == 0 ? 0 : a / b;
            else if (op == 8) res = a << (b % bits);
            else if (op == 9) res = a >> (b % bits);
            else if (op == 10) res = sf ? (u64)((s64)a >> (b % 64)) : (u64)((int32_t)a >> (b % 32));
            else { step_die(w); res = 0; }
            setr(rd, res & mask, 0);
        } else if ((w & 0x1FE00000) == 0x1A800000) {          /* csel csinc csinv csneg */
            int op = (w >> 30) & 1, op2 = (w >> 10) & 3, c = (w >> 12) & 15;
            u64 a = getr(rn, 0), b = getr(rm, 0), res;
            if (cond(c)) res = a;
            else { res = b; if (op == 0 && op2 == 1) res = b + 1; else if (op == 1 && op2 == 0) res = ~b; else if (op == 1 && op2 == 1) res = -b; }
            setr(rd, res & mask, 0);
        } else if ((w & 0x1F800000) == 0x13000000) {          /* sbfm / ubfm */
            int opc = (w >> 29) & 3, immr = (w >> 16) & 63, imms = (w >> 10) & 63, size = sf ? 64 : 32;
            u64 src = getr(rn, 0) & mask, res;
            if (opc == 1) step_die(w);
            if (imms >= immr) {
                int width = imms - immr + 1;
                res = (src >> immr) & (width == 64 ? ~0ULL : ((1ULL << width) - 1));
                if (opc == 0) res = sext(res, width);
            } else {
                int width = imms + 1;
                res = (src & ((1ULL << width) - 1)) << (size - immr);
                if (opc == 0) res = sext(res, width + size - immr);
            }
            setr(rd, res & mask, 0);
        } else if ((w & 0x1F000000) == 0x10000000) {          /* adr / adrp */
            u64 imm = ((w >> 5) & 0x7ffff) << 2 | ((w >> 29) & 3);
            imm = sext(imm, 21);
            if (w >> 31) setr(rd, ((PC - 4) & ~0xfffULL) + (imm << 12), 0);
            else setr(rd, (PC - 4) + imm, 0);
        } else if ((w & 0x7C000000) == 0x14000000) {          /* b / bl */
            s64 off = (s64)sext(w & 0x3ffffff, 26) * 4;
            if (w >> 31) X[30] = PC;
            PC = PC - 4 + off;
        } else if ((w & 0xFF000010) == 0x54000000) {          /* b.cond */
            s64 off = (s64)sext((w >> 5) & 0x7ffff, 19) * 4;
            if (cond(w & 15)) PC = PC - 4 + off;
        } else if ((w & 0x7E000000) == 0x34000000) {          /* cbz / cbnz */
            s64 off = (s64)sext((w >> 5) & 0x7ffff, 19) * 4;
            int nz = (w >> 24) & 1; u64 v = getr(rd, 0) & mask;
            if ((v == 0) != nz) PC = PC - 4 + off;
        } else if ((w & 0xFFFFFC1F) == 0xD61F0000 || (w & 0xFFFFFC1F) == 0xD63F0000 || (w & 0xFFFFFC1F) == 0xD65F0000) {
            u64 t = getr(rn, 0);
            if ((w & 0xFFFFFC1F) == 0xD63F0000) X[30] = PC;
            PC = t;
        } else if (w == 0xD503201F) {
            /* nop */
        } else if ((w & 0x3F000000) == 0x39000000) {          /* load/store unsigned offset */
            int size = w >> 30, opc = (w >> 22) & 3; u64 off = (u64)((w >> 10) & 0xfff) << size;
            u64 a = getr(rn, 1) + off; int n = 1 << size;
            if (opc == 0) wrn(a, getr(rd, 0), n);
            else {
                u64 v = rdn(a, n);
                if (opc == 2) v = sext(v, 8 * n); else if (opc == 3) v = sext(v, 8 * n) & 0xffffffffULL;
                setr(rd, v, 0);
            }
        } else if ((w & 0x3F200000) == 0x38000000) {          /* load/store imm9: unscaled / post / pre */
            int size = w >> 30, opc = (w >> 22) & 3, mode = (w >> 10) & 3; s64 imm = (s64)sext((w >> 12) & 511, 9);
            u64 base = getr(rn, 1), a = mode == 1 ? base : base + imm; int n = 1 << size;
            if (opc == 0) wrn(a, getr(rd, 0), n);
            else {
                u64 v = rdn(a, n);
                if (opc == 2) v = sext(v, 8 * n); else if (opc == 3) v = sext(v, 8 * n) & 0xffffffffULL;
                setr(rd, v, 0);
            }
            if (mode == 1) setr(rn, base + imm, 1); else if (mode == 3) setr(rn, base + imm, 1);
        } else if ((w & 0x3E000000) == 0x28000000) {          /* ldp / stp */
            int opc = w >> 30, type = (w >> 23) & 3, L = (w >> 22) & 1, rt2 = (w >> 10) & 31;
            s64 imm = (s64)sext((w >> 15) & 127, 7) * (opc == 2 ? 8 : 4);
            if (opc == 1) step_die(w);
            u64 base = getr(rn, 1), a = type == 1 ? base : base + imm; int n = opc == 2 ? 8 : 4;
            if (L) { setr(rd, rdn(a, n), 0); setr(rt2, rdn(a + n, n), 0); }
            else { u64 v1 = getr(rd, 0), v2 = getr(rt2, 0); wrn(a, v1, n); wrn(a + n, v2, n); }
            if (type == 1 || type == 3) setr(rn, base + imm, 1);
        } else step_die(w);
    }
}

/* ---------------- fake UEFI ---------------- */
static u64 systab, bs_tab, conout, conin, loaded_image, sfs_obj, root_obj, image_handle;
static FILE *stdin_file;

#define EFI_SUCCESS 0ULL
#define EFI_NOT_FOUND 0x800000000000000EULL
#define EFI_NOT_READY 0x8000000000000006ULL
#define EFI_UNSUPPORTED 0x8000000000000003ULL
#define EFI_INVALID 0x8000000000000002ULL

enum { S_OUTSTR = 1, S_READKEY, S_ALLOCPOOL, S_FREEPOOL, S_HANDLEPROT, S_EXIT, S_STALL, S_LOCATEPROT, S_OPENVOL,
       S_FOPEN, S_FCLOSE, S_FDELETE, S_FREAD, S_FWRITE, S_FGETPOS, S_FSETPOS, S_UNIMPL };

static u64 svc_addr(int i) { return SVC_BASE + 8ULL * i; }

#define MAXF 64
static struct { u64 obj; FILE *fp; char path[512]; int used; } files[MAXF];
static int finished; static u64 final_status;
static char rootdir[512];

static u64 mkfile(FILE *fp, const char *path) {
    int i;
    for (i = 0; i < MAXF; i++) if (!files[i].used) break;
    if (i == MAXF) die("too many open files");
    u64 o = alloc(96);
    memset(P(o, 96), 0, 96);
    wrn(o + 0, 0x20000, 8);
    wrn(o + 8, svc_addr(S_FOPEN), 8); wrn(o + 16, svc_addr(S_FCLOSE), 8); wrn(o + 24, svc_addr(S_FDELETE), 8);
    wrn(o + 32, svc_addr(S_FREAD), 8); wrn(o + 40, svc_addr(S_FWRITE), 8); wrn(o + 48, svc_addr(S_FGETPOS), 8);
    wrn(o + 56, svc_addr(S_FSETPOS), 8);
    files[i].obj = o; files[i].fp = fp; files[i].used = 1; snprintf(files[i].path, sizeof files[i].path, "%s", path);
    return o;
}
static int findfile(u64 o) { for (int i = 0; i < MAXF; i++) if (files[i].used && files[i].obj == o) return i; die("bad file handle"); return -1; }

static int guid_is(u64 g, u64 lo, u64 hi) { return rdn(g, 8) == lo && rdn(g + 8, 8) == hi; }

static void service(u64 idx) {
    u64 a0 = X[0], a1 = X[1], a2 = X[2], a3 = X[3];
    if (SP & 15) die("unaligned stack at service call %llu (sp=0x%llx)", (unsigned long long)idx, (unsigned long long)SP);
    switch (idx) {
    case S_OUTSTR:
        for (u64 p = a1; rdn(p, 2); p += 2) { unsigned c = (unsigned)rdn(p, 2); if (c != '\r') { if (c < 128) putchar((int)c); else putchar('?'); } }
        fflush(stdout); X[0] = 0; break;
    case S_READKEY: {
        int c = stdin_file ? fgetc(stdin_file) : EOF;
        if (c == EOF) { X[0] = EFI_NOT_READY; break; }
        wrn(a1, 0, 2); wrn(a1 + 2, c == '\n' ? '\r' : c, 2); X[0] = 0; break; }
    case S_ALLOCPOOL: { u64 p = alloc(a1 + 8); wrn(a2, p, 8); X[0] = 0; break; }
    case S_FREEPOOL: X[0] = 0; break;
    case S_HANDLEPROT:
        if (guid_is(a1, 0x11D295625B1B31A1ULL, 0x3B7269C9A0003F8EULL)) { wrn(a2, loaded_image, 8); X[0] = 0; }
        else X[0] = EFI_UNSUPPORTED;
        break;
    case S_LOCATEPROT:
        if (guid_is(a0, 0x11D26459964E5B22ULL, 0x3B7269C9A000398EULL)) { wrn(a2, sfs_obj, 8); X[0] = 0; }
        else X[0] = EFI_NOT_FOUND;
        break;
    case S_EXIT: finished = 1; final_status = a1; PC = RET_MAGIC; X[30] = RET_MAGIC; X[0] = a1; return;
    case S_STALL: X[0] = 0; break;
    case S_OPENVOL: wrn(a1, root_obj, 8); X[0] = 0; break;
    case S_FOPEN: {
        char name[512]; int n = 0;
        for (u64 p = a2; rdn(p, 2) && n < 500; p += 2) { int c = (int)rdn(p, 2); name[n++] = c == '\\' ? '/' : (char)c; }
        name[n] = 0;
        char full[1100]; snprintf(full, sizeof full, "%s/%s", rootdir, name);
        FILE *fp; u64 mode = a3;
        if (mode & (1ULL << 63)) { fp = fopen(full, "r+b"); if (!fp) fp = fopen(full, "w+b"); }
        else if (mode & 2) fp = fopen(full, "r+b");
        else fp = fopen(full, "rb");
        if (!fp) { X[0] = EFI_NOT_FOUND; break; }
        wrn(a1, mkfile(fp, full), 8); X[0] = 0; break; }
    case S_FCLOSE: { int i = findfile(a0); if (files[i].fp) fclose(files[i].fp); files[i].used = 0; X[0] = 0; break; }
    case S_FDELETE: { int i = findfile(a0); fclose(files[i].fp); remove(files[i].path); files[i].used = 0; X[0] = 0; break; }
    case S_FREAD: { int i = findfile(a0); u64 n = rdn(a1, 8); size_t got = fread(P(a2, n), 1, n, files[i].fp); wrn(a1, got, 8); X[0] = 0; break; }
    case S_FWRITE: { int i = findfile(a0); u64 n = rdn(a1, 8); size_t got = fwrite(P(a2, n), 1, n, files[i].fp); wrn(a1, got, 8); X[0] = 0; break; }
    case S_FGETPOS: { int i = findfile(a0); wrn(a1, (u64)ftell(files[i].fp), 8); X[0] = 0; break; }
    case S_FSETPOS: { int i = findfile(a0); if (a1 == ~0ULL) fseek(files[i].fp, 0, SEEK_END); else fseek(files[i].fp, (long)a1, SEEK_SET); X[0] = 0; break; }
    default: die("call to unimplemented UEFI service %llu (a0=0x%llx)", (unsigned long long)idx, (unsigned long long)a0);
    }
}

/* ---------------- PE loader ---------------- */
static u64 load_pe(const char *path) {
    FILE *f = fopen(path, "rb");
    if (!f) die("cannot open %s", path);
    fseek(f, 0, SEEK_END); long sz = ftell(f); fseek(f, 0, SEEK_SET);
    unsigned char *b = malloc(sz); if (fread(b, 1, sz, f) != (size_t)sz) die("read error"); fclose(f);
    if (b[0] != 'M' || b[1] != 'Z') die("not an MZ file");
    u32 pe = *(u32 *)(b + 60);
    if (memcmp(b + pe, "PE\0\0", 4)) die("no PE signature");
    unsigned char *c = b + pe + 4;
    if (*(uint16_t *)c != 0xAA64) die("not an ARM64 image (machine %04x)", *(uint16_t *)c);
    int nsec = *(uint16_t *)(c + 2); int optsz = *(uint16_t *)(c + 16);
    unsigned char *o = c + 20;
    if (*(uint16_t *)o != 0x20B) die("not PE32+");
    if (*(uint16_t *)(o + 68) != 10) die("subsystem is not EFI application");
    u32 entry = *(u32 *)(o + 16); u64 imgbase = *(u64 *)(o + 24); u32 imgsz = *(u32 *)(o + 56);
    u32 secalign = *(u32 *)(o + 32); (void)secalign;
    u64 load = BASE + 0x100000;
    if (load + imgsz > BASE + MEMSZ) die("image too large");
    unsigned char *s = o + optsz;
    for (int i = 0; i < nsec; i++, s += 40) {
        u32 vs = *(u32 *)(s + 8), va = *(u32 *)(s + 12), rs = *(u32 *)(s + 16), ro = *(u32 *)(s + 20);
        u32 n = rs < vs ? rs : vs;
        if (ro + n > (u32)sz) die("section %d outside the file", i);
        memcpy(P(load + va, n), b + ro, n);
    }
    u32 rrva = *(u32 *)(o + 112 + 5 * 8), rsz = *(u32 *)(o + 112 + 5 * 8 + 4);
    int nrel = 0;
    for (u32 p = 0; p < rsz;) {
        u32 page = *(u32 *)P(load + rrva + p, 4), blk = *(u32 *)P(load + rrva + p + 4, 4);
        if (blk < 8) die("bad reloc block");
        for (u32 e = 8; e < blk; e += 2) {
            unsigned ent = *(uint16_t *)P(load + rrva + p + e, 2); int type = ent >> 12, off = ent & 0xfff;
            if (type == 0) continue;
            if (type != 10) die("unsupported relocation type %d", type);
            u64 loc = load + page + off; wrn(loc, rdn(loc, 8) + (load - imgbase), 8); nrel++;
        }
        p += blk;
    }
    heap_ptr = load + ((imgsz + 0xffff) & ~0xffffULL) + 0x100000;
    fprintf(stderr, "[emu] image %u bytes, %d sections, %d relocations applied, entry rva 0x%x\n", imgsz, nsec, nrel, entry);
    free(b);
    return load + entry;
}

int main(int argc, char **argv) {
    int ai = 1;
    getcwd(rootdir, sizeof rootdir);
    while (ai < argc && argv[ai][0] == '-') {
        if (!strcmp(argv[ai], "-C") && ai + 1 < argc) { snprintf(rootdir, sizeof rootdir, "%s", argv[ai + 1]); ai += 2; }
        else if (!strcmp(argv[ai], "-i") && ai + 1 < argc) { stdin_file = fopen(argv[ai + 1], "rb"); ai += 2; }
        else die("usage: emu [-C dir] [-i stdin] prog.efi [args]");
    }
    if (ai >= argc) die("usage: emu [-C dir] [-i stdin] prog.efi [args]");
    mem = calloc(1, MEMSZ);
    if (!mem) die("cannot allocate guest memory");
    u64 entry = load_pe(argv[ai]);

    /* system table and friends */
    systab = alloc(256); bs_tab = alloc(512); conout = alloc(64); conin = alloc(64); loaded_image = alloc(128);
    sfs_obj = alloc(32); image_handle = alloc(16);
    memset(P(systab, 256), 0, 256); memset(P(bs_tab, 512), 0, 512);
    for (int i = 0; i < 64; i++) wrn(bs_tab + 24 + 8 * i, svc_addr(S_UNIMPL), 8);
    wrn(bs_tab + 24 + 8 * 5, svc_addr(S_ALLOCPOOL), 8);
    wrn(bs_tab + 24 + 8 * 6, svc_addr(S_FREEPOOL), 8);
    wrn(bs_tab + 24 + 8 * 16, svc_addr(S_HANDLEPROT), 8);
    wrn(bs_tab + 24 + 8 * 24, svc_addr(S_EXIT), 8);
    wrn(bs_tab + 24 + 8 * 28, svc_addr(S_STALL), 8);
    wrn(bs_tab + 24 + 8 * 37, svc_addr(S_LOCATEPROT), 8);
    wrn(conout + 8, svc_addr(S_OUTSTR), 8);
    wrn(conin + 8, svc_addr(S_READKEY), 8);
    wrn(systab + 0x30, conin, 8); wrn(systab + 0x40, conout, 8); wrn(systab + 0x60, bs_tab, 8);
    wrn(sfs_obj + 8, svc_addr(S_OPENVOL), 8);
    root_obj = mkfile(NULL, rootdir);
    /* load options: "name arg1 arg2" as UCS-2 */
    {
        char cmd[1024]; const char *base = strrchr(argv[ai], '/'); base = base ? base + 1 : argv[ai];
        snprintf(cmd, sizeof cmd, "%s", base);
        char *dot = strrchr(cmd, '.'); if (dot) *dot = 0;
        for (int i = ai + 1; i < argc; i++) { strncat(cmd, " ", sizeof cmd - strlen(cmd) - 1); strncat(cmd, argv[i], sizeof cmd - strlen(cmd) - 1); }
        size_t n = strlen(cmd); u64 opt = alloc(2 * (n + 1));
        for (size_t i = 0; i <= n; i++) wrn(opt + 2 * i, (unsigned char)cmd[i], 2);
        wrn(loaded_image + 48, 2 * (n + 1), 4); wrn(loaded_image + 56, opt, 8);
    }
    /* stack */
    u64 stack_top = BASE + MEMSZ - 0x1000;
    SP = stack_top;
    X[0] = image_handle; X[1] = systab; X[30] = RET_MAGIC;
    PC = entry;
    run();
    fprintf(stderr, "[emu] %llu instructions executed\n", icount);
    u64 status = finished ? final_status : X[0];
    fprintf(stderr, "[exit 0x%llx]\n", (unsigned long long)status);
    return (int)(status & 0xff);
}
