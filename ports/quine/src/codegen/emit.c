/* ---- code generation (arm64, Apple assembler syntax) ---- */

void emit(char *s) {
  out1("\t%s\n", (long)s);
}

void mov_imm(char *reg, long v) {
  int sh;
  if (v >= -65536 && v < 65536) {
    out2("\tmov %s, #%ld\n", (long)reg, v);
    return;
  }
  out2("\tmovz %s, #%ld\n", (long)reg, v & 65535);
  sh = 16;
  while (sh < 64) {
    long part = (v >> sh) & 65535;
    if (part != 0) out3("\tmovk %s, #%ld, lsl #%d\n", (long)reg, part, sh);
    sh += 16;
  }
}

void lvar_addr(char *reg, int off) {
  if (off <= 4095) {
    out2("\tsub %s, x29, #%d\n", (long)reg, off);
  } else {
    mov_imm(reg, off);
    out2("\tsub %s, x29, %s\n", (long)reg, (long)reg);
  }
}

void push() {
  emit("str x0, [sp, #-16]!");
}

void pop(char *reg) {
  out1("\tldr %s, [sp], #16\n", (long)reg);
}

void load(struct Type *ty) {
  if (ty->kind == TY_ARRAY || ty->kind == TY_STRUCT) return;
  if (ty->kind == TY_CHAR) emit("ldrsb x0, [x0]");
  else if (ty->kind == TY_INT) emit("ldrsw x0, [x0]");
  else emit("ldr x0, [x0]");
}

/* store x0 to the address in x1 */
void store(struct Type *ty) {
  if (ty->size == 1) emit("strb w0, [x1]");
  else if (ty->size == 4) emit("str w0, [x1]");
  else emit("str x0, [x1]");
}

void trunc_to(struct Type *ty) {
  if (ty->kind == TY_CHAR) emit("sxtb x0, w0");
  else if (ty->kind == TY_INT) emit("sxtw x0, w0");
}

