void gen_expr(struct Node *n);
void gen_stmt(struct Node *n);

/* leaves the address of an lvalue in x0 */
void gen_addr(struct Node *n) {
  if (n->kind == ND_VAR) {
    struct Var *v = n->var;
    if (v->is_local) {
      lvar_addr("x0", v->offset);
    } else if (v->is_extern) {
      out1("\tadrp x0, _%s@GOTPAGE\n", (long)v->name);
      out1("\tldr x0, [x0, _%s@GOTPAGEOFF]\n", (long)v->name);
    } else {
      out1("\tadrp x0, _%s@PAGE\n", (long)v->name);
      out1("\tadd x0, x0, _%s@PAGEOFF\n", (long)v->name);
    }
    return;
  }
  if (n->kind == ND_DEREF) {
    gen_expr(n->lhs);
    return;
  }
  if (n->kind == ND_MEMBER) {
    gen_addr(n->lhs);
    if (n->member->offset != 0) out1("\tadd x0, x0, #%d\n", n->member->offset);
    return;
  }
  fail("not an lvalue");
}

void gen_call(struct Node *n) {
  struct Func *f = n->func;
  int nargs = n->len;
  int nfixed = nargs;
  int nvar = 0;
  int total;
  int i;
  struct Node *a;
  if (f->variadic) {
    nfixed = f->nparams;
    if (nargs < nfixed) fail_s("too few arguments to", n->name);
    nvar = nargs - nfixed;
  }
  if (nfixed > 8) fail_s("too many arguments to", n->name);
  total = align_to(nargs * 8, 16);
  if (total > 4000) fail("too many arguments");
  if (total > 0) out1("\tsub sp, sp, #%d\n", total);
  a = n->args;
  i = 0;
  while (a) {
    int slot;
    gen_expr(a);
    if (i < nfixed) slot = nvar + i;
    else slot = i - nfixed;
    out1("\tstr x0, [sp, #%d]\n", slot * 8);
    a = a->next;
    i++;
  }
  i = 0;
  while (i < nfixed) {
    out2("\tldr x%d, [sp, #%d]\n", i, (nvar + i) * 8);
    i++;
  }
  out1("\tbl _%s\n", (long)n->name);
  if (total > 0) out1("\tadd sp, sp, #%d\n", total);
  trunc_to(f->ret);
}

/* __call(fn, a0, ..., a5): indirect call, AAPCS64 registers x0..x5, result in x0 */
void gen_calli(struct Node *n) {
  struct Node *a = n->args;
  int i;
  while (a) {
    gen_expr(a);
    push();
    a = a->next;
  }
  i = n->len - 2;
  while (i >= 0) {
    out1("\tldr x%d, [sp], #16\n", i);
    i--;
  }
  emit("ldr x16, [sp], #16");
  emit("blr x16");
}

void gen_binary(struct Node *n) {
  int k = n->kind;
  gen_expr(n->lhs);
  push();
  gen_expr(n->rhs);
  emit("mov x1, x0");
  pop("x0");
  if (k == ND_ADD) emit("add x0, x0, x1");
  else if (k == ND_SUB) emit("sub x0, x0, x1");
  else if (k == ND_MUL) emit("mul x0, x0, x1");
  else if (k == ND_DIV) emit("sdiv x0, x0, x1");
  else if (k == ND_MOD) {
    emit("sdiv x2, x0, x1");
    emit("msub x0, x2, x1, x0");
  }
  else if (k == ND_BAND) emit("and x0, x0, x1");
  else if (k == ND_BOR) emit("orr x0, x0, x1");
  else if (k == ND_BXOR) emit("eor x0, x0, x1");
  else if (k == ND_SHL) emit("lsl x0, x0, x1");
  else if (k == ND_SHR) emit("asr x0, x0, x1");
  else {
    emit("cmp x0, x1");
    if (k == ND_EQ) emit("cset x0, eq");
    else if (k == ND_NE) emit("cset x0, ne");
    else if (k == ND_LT) emit("cset x0, lt");
    else emit("cset x0, le");
  }
  if (n->ty->kind == TY_INT && (k == ND_ADD || k == ND_SUB || k == ND_MUL ||
                                k == ND_DIV || k == ND_SHL)) {
    emit("sxtw x0, w0");
  }
}

void gen_expr(struct Node *n) {
  int k = n->kind;
  int c;
  if (k == ND_NUM) {
    mov_imm("x0", n->val);
  } else if (k == ND_STR) {
    out1("\tadrp x0, Ls%d@PAGE\n", n->id);
    out1("\tadd x0, x0, Ls%d@PAGEOFF\n", n->id);
  } else if (k == ND_VAR || k == ND_DEREF || k == ND_MEMBER) {
    gen_addr(n);
    load(n->ty);
  } else if (k == ND_ADDR) {
    gen_addr(n->lhs);
  } else if (k == ND_ASSIGN) {
    gen_addr(n->lhs);
    push();
    gen_expr(n->rhs);
    pop("x1");
    store(n->lhs->ty);
    trunc_to(n->ty);
  } else if (k == ND_COMMA) {
    gen_expr(n->lhs);
    gen_expr(n->rhs);
  } else if (k == ND_COND) {
    c = label_count++;
    gen_expr(n->cond);
    out1("\tcbz x0, Le%d\n", c);
    gen_expr(n->lhs);
    out1("\tb Ln%d\n", c);
    out1("Le%d:\n", c);
    gen_expr(n->rhs);
    out1("Ln%d:\n", c);
  } else if (k == ND_LAND) {
    c = label_count++;
    gen_expr(n->lhs);
    out1("\tcbz x0, Le%d\n", c);
    gen_expr(n->rhs);
    out1("\tcbz x0, Le%d\n", c);
    emit("mov x0, #1");
    out1("\tb Ln%d\n", c);
    out1("Le%d:\n", c);
    emit("mov x0, #0");
    out1("Ln%d:\n", c);
  } else if (k == ND_LOR) {
    c = label_count++;
    gen_expr(n->lhs);
    out1("\tcbnz x0, Le%d\n", c);
    gen_expr(n->rhs);
    out1("\tcbnz x0, Le%d\n", c);
    emit("mov x0, #0");
    out1("\tb Ln%d\n", c);
    out1("Le%d:\n", c);
    emit("mov x0, #1");
    out1("Ln%d:\n", c);
  } else if (k == ND_NOT) {
    gen_expr(n->lhs);
    emit("cmp x0, #0");
    emit("cset x0, eq");
  } else if (k == ND_BNOT) {
    gen_expr(n->lhs);
    emit("mvn x0, x0");
  } else if (k == ND_NEG) {
    gen_expr(n->lhs);
    emit("neg x0, x0");
    trunc_to(n->ty);
  } else if (k == ND_CAST) {
    gen_expr(n->lhs);
    trunc_to(n->ty);
  } else if (k == ND_CALL) {
    gen_call(n);
  } else if (k == ND_CALLI) {
    gen_calli(n);
  } else if (k == ND_VARGS) {
    /* the caller's stack-passed variadic arguments start right above our saved x29/x30 */
    emit("add x0, x29, #16");
  } else {
    gen_binary(n);
  }
}

