/* ---- assembler ----
   Assembles exactly the arm64 Apple-syntax subset that the code generator emits (plus a few
   neighbours) straight into machine code. One pass over the text collects code, data and
   fixups; asm_link() then lays the sections out, allocates GOT slots and patches fixups.
   Written in Quine's own C subset. */

enum { SEC_TEXT, SEC_RDATA, SEC_DATA, SEC_BSS };
enum { FX_B26 = 1, FX_B19, FX_PAGE, FX_LO12, FX_GOTPAGE, FX_GOTLO12, FX_ABS64 };

struct Sym {
  char *name;
  int sec;
  long off;
  int defined;
  long got;          /* data offset of the GOT slot + 1, 0 if none */
  struct Sym *next;
};

struct Fix {
  int sec;
  long off;
  int kind;
  int sh;            /* log2 of the access size for FX_LO12 */
  long addend;
  struct Sym *sym;
  int line;
  struct Fix *next;
};

char *sbuf[4];
long slen[4];
long scap[4];
long sec_rva[4];
int cursec;
struct Sym *symtab[16384];
struct Fix *fix_head;
struct Fix *fix_tail;
long *reloc_rva;
long nreloc;
int asm_line;
char *asm_cur;
long ninsns;
int allow_undef;   /* tests: references to undefined (libc) symbols resolve to 0 */

char *ops[8];
int nops;
int reg_w;
int dst_w;       /* width of the destination (first) register of the current instruction */

void asm_fail(char *msg) {
  fprintf(__stderrp, "asm error: line %d: %s\n    %s\n", asm_line, msg, asm_cur);
  exit(1);
}

void asm_fail_s(char *msg, char *s) {
  fprintf(__stderrp, "asm error: line %d: %s '%s'\n    %s\n", asm_line, msg, s, asm_cur);
  exit(1);
}

/* ---- sections ---- */

void sput(int sec, long b) {
  if (sec == SEC_BSS) asm_fail("data in the bss section");
  if (slen[sec] + 1 > scap[sec]) {
    long ncap = scap[sec] * 2;
    char *nb;
    if (ncap < 65536) ncap = 65536;
    nb = calloc(1, ncap);
    if (slen[sec] > 0) memcpy(nb, sbuf[sec], slen[sec]);
    sbuf[sec] = nb;
    scap[sec] = ncap;
  }
  sbuf[sec][slen[sec]] = b & 255;
  slen[sec]++;
}

void put32(long w) {
  sput(cursec, w);
  sput(cursec, w >> 8);
  sput(cursec, w >> 16);
  sput(cursec, w >> 24);
}

void put_n(long v, int n) {
  int i = 0;
  while (i < n) {
    sput(cursec, v >> (8 * i));
    i++;
  }
}

long cur_off() {
  if (cursec == SEC_BSS) return slen[SEC_BSS];
  return slen[cursec];
}

void align_cur(long a) {
  if (cursec == SEC_BSS) {
    while (slen[SEC_BSS] % a) slen[SEC_BSS]++;
    return;
  }
  while (slen[cursec] % a) {
    if (cursec == SEC_TEXT && a >= 4 && slen[cursec] % 4 == 0) put32(0xD503201F);
    else sput(cursec, 0);
  }
}

/* ---- symbols and fixups ---- */

struct Sym *sym_get(char *name) {
  long h = 0;
  char *p = name;
  struct Sym *s;
  while (*p) {
    h = h * 31 + *p;
    p++;
  }
  h = h & 16383;
  s = symtab[h];
  while (s) {
    if (str_eq(s->name, name)) return s;
    s = s->next;
  }
  s = calloc(1, sizeof(struct Sym));
  s->name = copy_str(name, strlen(name));
  s->next = symtab[h];
  symtab[h] = s;
  return s;
}

void define_label(char *name) {
  struct Sym *s = sym_get(name);
  if (s->defined) asm_fail_s("duplicate symbol", name);
  s->defined = 1;
  s->sec = cursec;
  s->off = cur_off();
}

void add_fix_at(int sec, long off, int kind, int sh, char *name, long addend) {
  struct Fix *f = calloc(1, sizeof(struct Fix));
  f->sec = sec;
  f->off = off;
  f->kind = kind;
  f->sh = sh;
  f->sym = sym_get(name);
  f->addend = addend;
  f->line = asm_line;
  if (fix_tail) fix_tail->next = f;
  else fix_head = f;
  fix_tail = f;
}

/* fixup for the word about to be emitted at the current position */
void add_fix(int kind, int sh, char *name, long addend) {
  add_fix_at(cursec, cur_off(), kind, sh, name, addend);
}

/* ---- operand parsing ---- */

char *skipws(char *p) {
  while (*p == ' ' || *p == '\t') p++;
  return p;
}

void trim_end(char *p) {
  long n = strlen(p);
  while (n > 0 && (p[n - 1] == ' ' || p[n - 1] == '\t' || p[n - 1] == '\r')) {
    p[n - 1] = 0;
    n--;
  }
}

/* splits "a, [b, c], d" in place into ops[] */
void split_ops(char *p) {
  int depth = 0;
  nops = 0;
  p = skipws(p);
  if (!*p) return;
  ops[0] = p;
  nops = 1;
  while (*p) {
    if (*p == '[') depth++;
    else if (*p == ']') depth--;
    else if (*p == ',' && depth == 0) {
      *p = 0;
      if (nops >= 8) asm_fail("too many operands");
      ops[nops] = skipws(p + 1);
      nops++;
    }
    p++;
  }
  {
    int i = 0;
    while (i < nops) {
      trim_end(ops[i]);
      i++;
    }
  }
}

/* register number: x0-x30 / w0-w30 -> 0..30, sp -> 31, xzr/wzr -> 32, else -1. Sets reg_w. */
int regnum(char *s) {
  int n = 0;
  reg_w = 0;
  if (str_eq(s, "sp")) return 31;
  if (str_eq(s, "wsp")) {
    reg_w = 1;
    return 31;
  }
  if (str_eq(s, "xzr")) return 32;
  if (str_eq(s, "wzr")) {
    reg_w = 1;
    return 32;
  }
  if (str_eq(s, "fp")) return 29;
  if (str_eq(s, "lr")) return 30;
  if (*s != 'x' && *s != 'w') return -1;
  if (*s == 'w') reg_w = 1;
  s++;
  if (*s < '0' || *s > '9') return -1;
  while (*s >= '0' && *s <= '9') {
    n = n * 10 + (*s - '0');
    s++;
  }
  if (*s || n > 30) return -1;
  return n;
}

int R(char *s) {
  int r = regnum(s);
  if (r < 0) asm_fail_s("register expected, got", s);
  return r;
}

/* the destination register: remembers its width for sfbit() */
int RD(char *s) {
  int r = R(s);
  dst_w = reg_w;
  return r;
}

/* register number as encoded (zero register is 31) */
int rz(int r) {
  if (r == 32) return 31;
  return r;
}

int is_imm(char *s) {
  return *s == '#' || *s == '-' || (*s >= '0' && *s <= '9');
}

long parse_imm(char *s) {
  long v = 0;
  int neg = 0;
  int any = 0;
  if (*s == '#') s++;
  if (*s == '-') {
    neg = 1;
    s++;
  }
  if (s[0] == '0' && (s[1] == 'x' || s[1] == 'X')) {
    s += 2;
    while (hex_val(*s) >= 0) {
      v = v * 16 + hex_val(*s);
      s++;
      any = 1;
    }
  } else {
    while (*s >= '0' && *s <= '9') {
      v = v * 10 + (*s - '0');
      s++;
      any = 1;
    }
  }
  if (!any || *s) asm_fail("bad immediate");
  if (neg) v = -v;
  return v;
}

void need(int n) {
  if (nops != n) asm_fail("wrong number of operands");
}

/* splits "name@KIND" in place: returns KIND (or 0 if there is no '@') */
char *split_at(char *s) {
  while (*s) {
    if (*s == '@') {
      *s = 0;
      return s + 1;
    }
    s++;
  }
  return 0;
}

int cond_code(char *s) {
  char *names = "eq ne cs cc mi pl vs vc hi ls ge lt gt le al nv ";
  int i = 0;
  int idx = 0;
  if (str_eq(s, "hs")) return 2;
  if (str_eq(s, "lo")) return 3;
  while (names[i]) {
    int j = 0;
    while (names[i + j] != ' ' && s[j] && names[i + j] == s[j]) j++;
    if (names[i + j] == ' ' && !s[j]) return idx;
    while (names[i] != ' ') i++;
    i++;
    idx++;
  }
  asm_fail_s("bad condition", s);
  return 0;
}

/* ---- instruction encoders ---- */

void emit_insn(long w) {
  put32(w);
  ninsns++;
}

long sfbit() {
  if (dst_w) return 0;
  return 0x80000000;
}

void do_mov() {
  int rd;
  need(2);
  rd = RD(ops[0]);
  if (is_imm(ops[1])) {
    long v = parse_imm(ops[1]);
    long sf = sfbit();
    if (v >= 0 && v < 65536) emit_insn(0x52800000 | sf | (v << 5) | rz(rd));
    else if (v < 0 && v >= -65536 && !dst_w) emit_insn(0x12800000 | sf | (((~v) & 65535) << 5) | rz(rd));
    else asm_fail("mov immediate out of range (use movz/movk)");
    return;
  }
  {
    int rm = R(ops[1]);
    long sf = sfbit();
    if (rd == 31 || rm == 31) emit_insn(0x11000000 | sf | (rm << 5) | rd);
    else emit_insn(0x2A0003E0 | sf | (rz(rm) << 16) | rz(rd));
  }
}

void do_movwide(long base) {
  int rd;
  long v;
  long sh = 0;
  rd = RD(ops[0]);
  if (nops < 2 || nops > 3) asm_fail("wrong number of operands");
  v = parse_imm(ops[1]);
  if (v < 0 || v > 65535) asm_fail("movz/movk immediate out of range");
  if (nops == 3) {
    char *q = ops[2];
    if (strncmp(q, "lsl", 3) != 0) asm_fail("lsl expected");
    sh = parse_imm(skipws(q + 3));
    if (sh % 16 != 0 || sh > 48) asm_fail("bad shift");
  }
  emit_insn(base | sfbit() | ((sh / 16) << 21) | (v << 5) | rz(rd));
}

void do_addsub(int is_sub) {
  int rd;
  int rn;
  long sf;
  if (nops != 3) asm_fail("wrong number of operands");
  rd = RD(ops[0]);
  sf = sfbit();
  rn = R(ops[1]);
  if (is_imm(ops[2])) {
    long v = parse_imm(ops[2]);
    if (v < 0) {
      v = -v;
      is_sub = !is_sub;
    }
    if (v > 4095) asm_fail("add/sub immediate out of range");
    if (is_sub) emit_insn(0x51000000 | sf | (v << 10) | (rn << 5) | rd);
    else emit_insn(0x11000000 | sf | (v << 10) | (rn << 5) | rd);
    return;
  }
  if (regnum(ops[2]) < 0) {
    char *kind = split_at(ops[2]);
    if (!kind || !str_eq(kind, "PAGEOFF")) asm_fail("bad add/sub operand");
    add_fix(FX_LO12, 0, ops[2], 0);
    if (is_sub) asm_fail("sub with a symbol");
    emit_insn(0x11000000 | sf | (rn << 5) | rd);
    return;
  }
  {
    int rm = R(ops[2]);
    if (rd == 31 || rn == 31) {
      /* extended register form (the only one that can address sp) */
      if (is_sub) emit_insn(0x4B206000 | sf | (rm << 16) | (rn << 5) | rd);
      else emit_insn(0x0B206000 | sf | (rm << 16) | (rn << 5) | rd);
    } else {
      if (is_sub) emit_insn(0x4B000000 | sf | (rz(rm) << 16) | (rz(rn) << 5) | rz(rd));
      else emit_insn(0x0B000000 | sf | (rz(rm) << 16) | (rz(rn) << 5) | rz(rd));
    }
  }
}

/* 3-register ops: mul sdiv lslv lsrv asrv and orr eor */
void do_reg3(long base) {
  int rd;
  int rn;
  int rm;
  need(3);
  rd = RD(ops[0]);
  rn = R(ops[1]);
  rm = R(ops[2]);
  emit_insn(base | sfbit() | (rz(rm) << 16) | (rz(rn) << 5) | rz(rd));
}

void do_cmp() {
  int rn;
  need(2);
  rn = RD(ops[0]);
  if (is_imm(ops[1])) {
    long v = parse_imm(ops[1]);
    if (v < 0 || v > 4095) asm_fail("cmp immediate out of range");
    emit_insn(0x7100001F | sfbit() | (v << 10) | (rn << 5));
  } else {
    int rm = R(ops[1]);
    emit_insn(0x6B00001F | sfbit() | (rz(rm) << 16) | (rz(rn) << 5));
  }
}

/* load / store with base opcode U (unsigned-offset form) and access size scale */
void do_ldst(long U, int scale) {
  int rt;
  int rn;
  char *m;
  char *close;
  char *after;
  char *off = 0;
  char *c;
  long imm = 0;
  int sh = 0;
  if (nops < 2 || nops > 3) asm_fail("wrong number of operands");
  rt = RD(ops[0]);
  m = ops[1];
  if (*m != '[') asm_fail("memory operand expected");
  m++;
  close = m;
  while (*close && *close != ']') close++;
  if (*close != ']') asm_fail("missing ]");
  after = close + 1;
  *close = 0;
  c = m;
  while (*c && *c != ',') c++;
  if (*c == ',') {
    *c = 0;
    off = skipws(c + 1);
  }
  trim_end(m);
  rn = R(m);
  while ((1 << sh) < scale) sh++;
  if (nops == 3) {
    /* post-index: [rn], #imm */
    if (off || *after) asm_fail("bad post-index operand");
    imm = parse_imm(ops[2]);
    if (imm < -256 || imm > 255) asm_fail("post-index offset out of range");
    emit_insn(((U & 0xFEFFFFFF) | 0x400) | ((imm & 511) << 12) | (rn << 5) | rz(rt));
    return;
  }
  if (!off) {
    emit_insn(U | (rn << 5) | rz(rt));
    return;
  }
  if (is_imm(off)) {
    imm = parse_imm(off);
    if (*after == '!') {
      if (imm < -256 || imm > 255) asm_fail("pre-index offset out of range");
      emit_insn(((U & 0xFEFFFFFF) | 0xC00) | ((imm & 511) << 12) | (rn << 5) | rz(rt));
      return;
    }
    if (imm >= 0 && imm % scale == 0 && imm / scale < 4096) {
      emit_insn(U | ((imm / scale) << 10) | (rn << 5) | rz(rt));
      return;
    }
    if (imm >= -256 && imm <= 255) {
      emit_insn((U & 0xFEFFFFFF) | ((imm & 511) << 12) | (rn << 5) | rz(rt));
      return;
    }
    asm_fail("load/store offset out of range");
  }
  {
    char *kind = split_at(off);
    if (!kind) asm_fail("bad memory offset");
    if (str_eq(kind, "PAGEOFF")) add_fix(FX_LO12, sh, off, 0);
    else if (str_eq(kind, "GOTPAGEOFF")) add_fix(FX_GOTLO12, sh, off, 0);
    else asm_fail_s("unknown relocation", kind);
    emit_insn(U | (rn << 5) | rz(rt));
  }
}

void do_pair(int is_load) {
  int rt;
  int rt2;
  int rn;
  char *m;
  char *close;
  char *after;
  char *c;
  long imm = 0;
  long base;
  int mode = 0;   /* 0 offset, 1 pre, 2 post */
  if (nops < 3 || nops > 4) asm_fail("wrong number of operands");
  rt = RD(ops[0]);
  rt2 = R(ops[1]);
  m = ops[2];
  if (*m != '[') asm_fail("memory operand expected");
  m++;
  close = m;
  while (*close && *close != ']') close++;
  if (*close != ']') asm_fail("missing ]");
  after = close + 1;
  *close = 0;
  c = m;
  while (*c && *c != ',') c++;
  if (*c == ',') {
    *c = 0;
    imm = parse_imm(skipws(c + 1));
  }
  trim_end(m);
  rn = R(m);
  if (nops == 4) {
    mode = 2;
    imm = parse_imm(ops[3]);
  } else if (*after == '!') mode = 1;
  if (imm % 8 != 0 || imm < -512 || imm > 504) asm_fail("pair offset out of range");
  if (is_load) {
    if (mode == 0) base = 0xA9400000;
    else if (mode == 1) base = 0xA9C00000;
    else base = 0xA8C00000;
  } else {
    if (mode == 0) base = 0xA9000000;
    else if (mode == 1) base = 0xA9800000;
    else base = 0xA8800000;
  }
  emit_insn(base | (((imm / 8) & 127) << 15) | (rz(rt2) << 10) | (rn << 5) | rz(rt));
}

void do_branch(long base, int kind) {
  char *name;
  need(1);
  name = ops[0];
  if (split_at(name)) asm_fail("bad branch target");
  add_fix(kind, 0, name, 0);
  emit_insn(base);
}

void do_insn(char *mn) {
  if (str_eq(mn, "mov")) do_mov();
  else if (str_eq(mn, "movz")) do_movwide(0x52800000);
  else if (str_eq(mn, "movk")) do_movwide(0x72800000);
  else if (str_eq(mn, "movn")) do_movwide(0x12800000);
  else if (str_eq(mn, "add")) do_addsub(0);
  else if (str_eq(mn, "sub")) do_addsub(1);
  else if (str_eq(mn, "mul")) do_reg3(0x1B007C00);
  else if (str_eq(mn, "sdiv")) do_reg3(0x1AC00C00);
  else if (str_eq(mn, "udiv")) do_reg3(0x1AC00800);
  else if (str_eq(mn, "lsl")) do_reg3(0x1AC02000);
  else if (str_eq(mn, "lsr")) do_reg3(0x1AC02400);
  else if (str_eq(mn, "asr")) do_reg3(0x1AC02800);
  else if (str_eq(mn, "and")) do_reg3(0x0A000000);
  else if (str_eq(mn, "orr")) do_reg3(0x2A000000);
  else if (str_eq(mn, "eor")) do_reg3(0x4A000000);
  else if (str_eq(mn, "msub")) {
    int rd;
    int rn;
    int rm;
    int ra;
    need(4);
    rd = RD(ops[0]);
    rn = R(ops[1]);
    rm = R(ops[2]);
    ra = R(ops[3]);
    emit_insn(0x1B008000 | sfbit() | (rz(rm) << 16) | (rz(ra) << 10) | (rz(rn) << 5) | rz(rd));
  }
  else if (str_eq(mn, "cmp")) do_cmp();
  else if (str_eq(mn, "cset")) {
    int rd;
    long cc;
    need(2);
    rd = RD(ops[0]);
    cc = cond_code(ops[1]);
    emit_insn(0x1A9F07E0 | sfbit() | ((cc ^ 1) << 12) | rz(rd));
  }
  else if (str_eq(mn, "mvn")) {
    int rd;
    int rm;
    need(2);
    rd = RD(ops[0]);
    rm = R(ops[1]);
    emit_insn(0x2A2003E0 | sfbit() | (rz(rm) << 16) | rz(rd));
  }
  else if (str_eq(mn, "neg")) {
    int rd;
    int rm;
    need(2);
    rd = RD(ops[0]);
    rm = R(ops[1]);
    emit_insn(0x4B0003E0 | sfbit() | (rz(rm) << 16) | rz(rd));
  }
  else if (str_eq(mn, "sxtb") || str_eq(mn, "sxth") || str_eq(mn, "sxtw")) {
    int rd;
    int rn;
    long imms = 7;
    need(2);
    rd = RD(ops[0]);
    rn = R(ops[1]);
    if (mn[3] == 'h') imms = 15;
    if (mn[3] == 'w') imms = 31;
    emit_insn(0x13000000 | sfbit() | (sfbit() >> 9) | (imms << 10) | (rz(rn) << 5) | rz(rd));
  }
  else if (str_eq(mn, "ldr")) {
    int rt;
    if (nops < 2) asm_fail("wrong number of operands");
    rt = RD(ops[0]);
    if (dst_w) do_ldst(0xB9400000, 4);
    else do_ldst(0xF9400000, 8);
  }
  else if (str_eq(mn, "str")) {
    int rt;
    if (nops < 2) asm_fail("wrong number of operands");
    rt = RD(ops[0]);
    if (dst_w) do_ldst(0xB9000000, 4);
    else do_ldst(0xF9000000, 8);
  }
  else if (str_eq(mn, "ldrb")) do_ldst(0x39400000, 1);
  else if (str_eq(mn, "strb")) do_ldst(0x39000000, 1);
  else if (str_eq(mn, "ldrh")) do_ldst(0x79400000, 2);
  else if (str_eq(mn, "strh")) do_ldst(0x79000000, 2);
  else if (str_eq(mn, "ldrsb")) {
    int rt;
    if (nops < 2) asm_fail("wrong number of operands");
    rt = RD(ops[0]);
    if (dst_w) do_ldst(0x39C00000, 1);
    else do_ldst(0x39800000, 1);
  }
  else if (str_eq(mn, "ldrsh")) {
    int rt;
    if (nops < 2) asm_fail("wrong number of operands");
    rt = RD(ops[0]);
    if (dst_w) do_ldst(0x79C00000, 2);
    else do_ldst(0x79800000, 2);
  }
  else if (str_eq(mn, "ldrsw")) do_ldst(0xB9800000, 4);
  else if (str_eq(mn, "stp")) do_pair(0);
  else if (str_eq(mn, "ldp")) do_pair(1);
  else if (str_eq(mn, "adrp")) {
    int rd;
    char *kind;
    need(2);
    rd = RD(ops[0]);
    kind = split_at(ops[1]);
    if (kind && str_eq(kind, "PAGE")) add_fix(FX_PAGE, 0, ops[1], 0);
    else if (kind && str_eq(kind, "GOTPAGE")) add_fix(FX_GOTPAGE, 0, ops[1], 0);
    else asm_fail("adrp needs @PAGE or @GOTPAGE");
    emit_insn(0x90000000 | rd);
  }
  else if (str_eq(mn, "b")) do_branch(0x14000000, FX_B26);
  else if (str_eq(mn, "bl")) do_branch(0x94000000, FX_B26);
  else if (mn[0] == 'b' && mn[1] == '.') {
    long cc = cond_code(mn + 2);
    do_branch(0x54000000 | cc, FX_B19);
  }
  else if (str_eq(mn, "cbz") || str_eq(mn, "cbnz")) {
    int rt;
    char *name;
    long base;
    need(2);
    rt = RD(ops[0]);
    name = ops[1];
    base = 0x34000000;
    if (mn[2] == 'n') base = 0x35000000;
    add_fix(FX_B19, 0, name, 0);
    emit_insn(base | sfbit() | rz(rt));
  }
  else if (str_eq(mn, "blr")) {
    need(1);
    emit_insn(0xD63F0000 | (R(ops[0]) << 5));
  }
  else if (str_eq(mn, "br")) {
    need(1);
    emit_insn(0xD61F0000 | (R(ops[0]) << 5));
  }
  else if (str_eq(mn, "ret")) emit_insn(0xD65F03C0);
  else if (str_eq(mn, "nop")) emit_insn(0xD503201F);
  else asm_fail_s("unknown instruction", mn);
}

/* ---- directives ---- */

void do_ascii(char *p, int zero) {
  p = skipws(p);
  if (*p != '"') asm_fail("string expected");
  p++;
  while (*p && *p != '"') {
    int c = *p;
    p++;
    if (c == '\\') {
      c = *p;
      p++;
      if (c >= '0' && c <= '7') {
        int v = c - '0';
        int k = 1;
        while (k < 3 && *p >= '0' && *p <= '7') {
          v = v * 8 + (*p - '0');
          p++;
          k++;
        }
        c = v;
      } else if (c == 'n') c = 10;
      else if (c == 't') c = 9;
      else if (c == 'r') c = 13;
    }
    sput(cursec, c);
  }
  if (*p != '"') asm_fail("unterminated string");
  if (zero) sput(cursec, 0);
}

/* .quad/.long/.short/.byte list */
void do_data(char *rest, int size) {
  split_ops(rest);
  if (nops == 0) asm_fail("value expected");
  {
    int i = 0;
    while (i < nops) {
      char *o = ops[i];
      if (is_imm(o)) {
        put_n(parse_imm(o), size);
      } else {
        long addend = 0;
        char *q = o;
        while (*q && *q != '+' && *q != '-') q++;
        if (*q) {
          addend = parse_imm(q + (*q == '+'));
          *q = 0;
        }
        if (size != 8) asm_fail("symbol references must be .quad");
        add_fix(FX_ABS64, 0, o, addend);
        put_n(0, 8);
      }
      i++;
    }
  }
}

void do_directive(char *d, char *rest) {
  if (str_eq(d, ".text")) cursec = SEC_TEXT;
  else if (str_eq(d, ".data")) cursec = SEC_DATA;
  else if (str_eq(d, ".const") || str_eq(d, ".rodata")) cursec = SEC_RDATA;
  else if (str_eq(d, ".section")) {
    split_ops(rest);
    if (nops < 1) asm_fail("section name expected");
    if (str_eq(ops[0], "__TEXT") && nops >= 2 && str_eq(ops[1], "__text")) cursec = SEC_TEXT;
    else if (str_eq(ops[0], "__TEXT")) cursec = SEC_RDATA;
    else cursec = SEC_DATA;
  }
  else if (str_eq(d, ".globl") || str_eq(d, ".global") || str_eq(d, ".private_extern")) {}
  else if (str_eq(d, ".p2align") || str_eq(d, ".align")) {
    long n;
    split_ops(rest);
    if (nops < 1) asm_fail("alignment expected");
    n = parse_imm(ops[0]);
    if (n < 0 || n > 12) asm_fail("bad alignment");
    align_cur(1 << n);
  }
  else if (str_eq(d, ".balign")) {
    split_ops(rest);
    if (nops < 1) asm_fail("alignment expected");
    align_cur(parse_imm(ops[0]));
  }
  else if (str_eq(d, ".quad")) do_data(rest, 8);
  else if (str_eq(d, ".long") || str_eq(d, ".int") || str_eq(d, ".word")) do_data(rest, 4);
  else if (str_eq(d, ".short") || str_eq(d, ".hword")) do_data(rest, 2);
  else if (str_eq(d, ".byte")) do_data(rest, 1);
  else if (str_eq(d, ".ascii")) do_ascii(rest, 0);
  else if (str_eq(d, ".asciz") || str_eq(d, ".string")) do_ascii(rest, 1);
  else if (str_eq(d, ".space") || str_eq(d, ".zero") || str_eq(d, ".skip")) {
    long n;
    split_ops(rest);
    if (nops < 1) asm_fail("size expected");
    n = parse_imm(ops[0]);
    if (cursec == SEC_BSS) slen[SEC_BSS] += n;
    else {
      while (n > 0) {
        sput(cursec, 0);
        n--;
      }
    }
  }
  else if (str_eq(d, ".zerofill")) {
    /* .zerofill __DATA,__bss,_name,size,align */
    long size;
    long al = 1;
    int saved = cursec;
    split_ops(rest);
    if (nops < 4) asm_fail("bad .zerofill");
    size = parse_imm(ops[3]);
    if (nops >= 5) al = 1 << parse_imm(ops[4]);
    cursec = SEC_BSS;
    align_cur(al);
    define_label(ops[2]);
    slen[SEC_BSS] += size;
    cursec = saved;
  }
  else asm_fail_s("unknown directive", d);
}

int is_lbl(int c) {
  return is_alnum(c) || c == '.' || c == '$';
}

void asm_one(char *line) {
  char *p = skipws(line);
  char *q;
  char *mn;
  if (!*p || *p == ';' || *p == '#' || (p[0] == '/' && p[1] == '/')) return;
  q = p;
  while (is_lbl(*q)) q++;
  if (q > p && *q == ':') {
    *q = 0;
    define_label(p);
    p = skipws(q + 1);
    if (!*p) return;
  }
  q = p;
  while (*q && *q != ' ' && *q != '\t') q++;
  mn = p;
  if (*q) {
    *q = 0;
    q++;
  }
  if (mn[0] == '.') {
    do_directive(mn, q);
  } else {
    split_ops(q);
    do_insn(mn);
  }
}

void asm_run(char *text) {
  char *p = text;
  asm_line = 0;
  cursec = SEC_TEXT;
  while (*p) {
    char *e = p;
    while (*e && *e != '\n') e++;
    asm_line++;
    asm_cur = copy_str(p, e - p);
    asm_one(asm_cur);
    p = e;
    if (*p == '\n') p++;
  }
  asm_cur = "";
}

/* ---- linking: layout, GOT, fixups ---- */

long page_align(long n) {
  return (n + 4095) / 4096 * 4096;
}

long sym_addr(struct Sym *s) {
  if (!s->defined && allow_undef) return 0;
  if (!s->defined) {
    fprintf(__stderrp, "error: undefined symbol '%s'\n", s->name);
    exit(1);
  }
  return sec_rva[s->sec] + s->off;
}

void patch32(int sec, long off, long bits) {
  char *b = sbuf[sec] + off;
  long w = (b[0] & 255) | ((b[1] & 255) << 8) | ((b[2] & 255) << 16) | ((b[3] & 255) << 24);
  w = w | bits;
  b[0] = w;
  b[1] = w >> 8;
  b[2] = w >> 16;
  b[3] = w >> 24;
}

void add_reloc(long rva) {
  if (nreloc > 0 && rva < reloc_rva[nreloc - 1]) fail("internal: relocations out of order");
  reloc_rva[nreloc] = rva;
  nreloc++;
}

void asm_link() {
  struct Fix *f;
  long nabs = 0;
  /* GOT slots for @GOTPAGE references: one 8-byte absolute slot per symbol, in .data */
  f = fix_head;
  while (f) {
    if (f->kind == FX_GOTPAGE || f->kind == FX_GOTLO12) {
      struct Sym *s = f->sym;
      if (!s->got) {
        int saved = cursec;
        cursec = SEC_DATA;
        align_cur(8);
        s->got = slen[SEC_DATA] + 1;
        add_fix_at(SEC_DATA, slen[SEC_DATA], FX_ABS64, 0, s->name, 0);
        put_n(0, 8);
        cursec = saved;
      }
    }
    f = f->next;
  }
  sec_rva[SEC_TEXT] = 4096;
  sec_rva[SEC_RDATA] = sec_rva[SEC_TEXT] + page_align(slen[SEC_TEXT]);
  sec_rva[SEC_DATA] = sec_rva[SEC_RDATA] + page_align(slen[SEC_RDATA]);
  sec_rva[SEC_BSS] = sec_rva[SEC_DATA] + (slen[SEC_DATA] + 15) / 16 * 16;
  f = fix_head;
  while (f) {
    if (f->kind == FX_ABS64) nabs++;
    f = f->next;
  }
  reloc_rva = calloc(nabs + 1, 8);
  nreloc = 0;
  f = fix_head;
  while (f) {
    long target;
    long pc = sec_rva[f->sec] + f->off;
    asm_line = f->line;
    if (f->kind == FX_GOTPAGE || f->kind == FX_GOTLO12) target = sec_rva[SEC_DATA] + f->sym->got - 1;
    else target = sym_addr(f->sym) + f->addend;
    if (f->kind == FX_B26) {
      long d = target - pc;
      if (d % 4 != 0 || d < -134217728 || d > 134217724) fail_s("branch out of range to", f->sym->name);
      patch32(f->sec, f->off, (d >> 2) & 67108863);
    } else if (f->kind == FX_B19) {
      long d = target - pc;
      if (d % 4 != 0 || d < -1048576 || d > 1048572) fail_s("conditional branch out of range to", f->sym->name);
      patch32(f->sec, f->off, (((d >> 2) & 524287) << 5));
    } else if (f->kind == FX_PAGE || f->kind == FX_GOTPAGE) {
      long d = (target >> 12) - (pc >> 12);
      patch32(f->sec, f->off, ((d & 3) << 29) | (((d >> 2) & 524287) << 5));
    } else if (f->kind == FX_LO12) {
      long lo = target & 4095;
      if (lo % (1 << f->sh) != 0) fail_s("misaligned symbol offset for", f->sym->name);
      patch32(f->sec, f->off, (lo >> f->sh) << 10);
    } else if (f->kind == FX_GOTLO12) {
      patch32(f->sec, f->off, ((target & 4095) >> 3) << 10);
    } else if (f->kind == FX_ABS64) {
      /* image base is 0, so the stored value is the RVA; the loader adds the load address */
      int i = 0;
      while (i < 8) {
        sbuf[f->sec][f->off + i] = target >> (8 * i);
        i++;
      }
      add_reloc(sec_rva[f->sec] + f->off);
    }
    f = f->next;
  }
}
