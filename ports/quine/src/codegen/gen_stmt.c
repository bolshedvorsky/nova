void gen_stmt(struct Node *n) {
  int k = n->kind;
  int c;
  int ob;
  int oc;
  if (k == ND_BLOCK) {
    struct Node *s = n->body;
    while (s) {
      gen_stmt(s);
      s = s->next;
    }
  } else if (k == ND_EXPR_STMT) {
    gen_expr(n->lhs);
  } else if (k == ND_RETURN) {
    if (n->lhs) gen_expr(n->lhs);
    out1("\tb Lr%d\n", cur_fn_id);
  } else if (k == ND_IF) {
    c = label_count++;
    gen_expr(n->cond);
    out1("\tcbz x0, Le%d\n", c);
    gen_stmt(n->then);
    out1("\tb Ln%d\n", c);
    out1("Le%d:\n", c);
    if (n->els) gen_stmt(n->els);
    out1("Ln%d:\n", c);
  } else if (k == ND_WHILE) {
    c = label_count++;
    ob = brk_id;
    oc = cont_id;
    brk_id = c;
    cont_id = c;
    out1("Lc%d:\n", c);
    gen_expr(n->cond);
    out1("\tcbz x0, Lk%d\n", c);
    gen_stmt(n->then);
    out1("\tb Lc%d\n", c);
    out1("Lk%d:\n", c);
    brk_id = ob;
    cont_id = oc;
  } else if (k == ND_DO) {
    c = label_count++;
    ob = brk_id;
    oc = cont_id;
    brk_id = c;
    cont_id = c;
    out1("Lb%d:\n", c);
    gen_stmt(n->then);
    out1("Lc%d:\n", c);
    gen_expr(n->cond);
    out1("\tcbnz x0, Lb%d\n", c);
    out1("Lk%d:\n", c);
    brk_id = ob;
    cont_id = oc;
  } else if (k == ND_FOR) {
    c = label_count++;
    ob = brk_id;
    oc = cont_id;
    brk_id = c;
    cont_id = c;
    if (n->init) gen_stmt(n->init);
    out1("Lb%d:\n", c);
    if (n->cond) {
      gen_expr(n->cond);
      out1("\tcbz x0, Lk%d\n", c);
    }
    gen_stmt(n->then);
    out1("Lc%d:\n", c);
    if (n->inc) gen_expr(n->inc);
    out1("\tb Lb%d\n", c);
    out1("Lk%d:\n", c);
    brk_id = ob;
    cont_id = oc;
  } else if (k == ND_SWITCH) {
    struct Node *cs = n->cases;
    c = label_count++;
    ob = brk_id;
    brk_id = c;
    gen_expr(n->cond);
    while (cs) {
      mov_imm("x1", cs->val);
      emit("cmp x0, x1");
      out1("\tb.eq Lcase%d\n", cs->id);
      cs = cs->case_next;
    }
    if (n->default_case) out1("\tb Lcase%d\n", n->default_case->id);
    else out1("\tb Lk%d\n", c);
    gen_stmt(n->then);
    out1("Lk%d:\n", c);
    brk_id = ob;
  } else if (k == ND_CASE) {
    out1("Lcase%d:\n", n->id);
  } else if (k == ND_BREAK) {
    if (brk_id < 0) fail("break outside of loop");
    out1("\tb Lk%d\n", brk_id);
  } else if (k == ND_CONTINUE) {
    if (cont_id < 0) fail("continue outside of loop");
    out1("\tb Lc%d\n", cont_id);
  } else {
    fail("bad statement");
  }
}

void gen_function(char *name, struct Var **params, int np, struct Node *body) {
  int fid = label_count++;
  int frame = align_to(cur_offset, 16);
  int i;
  cur_fn_id = fid;
  brk_id = -1;
  cont_id = -1;
  if (str_eq(name, "main")) out0("\t.globl _main\n");
  out1("\t.p2align 2\n_%s:\n", (long)name);
  emit("stp x29, x30, [sp, #-16]!");
  emit("mov x29, sp");
  if (frame > 0) {
    if (frame <= 4095) {
      out1("\tsub sp, sp, #%d\n", frame);
    } else {
      mov_imm("x9", frame);
      emit("sub sp, sp, x9");
    }
  }
  i = 0;
  while (i < np) {
    struct Var *v = params[i];
    lvar_addr("x9", v->offset);
    if (v->ty->size == 1) out1("\tstrb w%d, [x9]\n", i);
    else if (v->ty->size == 4) out1("\tstr w%d, [x9]\n", i);
    else out1("\tstr x%d, [x9]\n", i);
    i++;
  }
  gen_stmt(body);
  emit("mov x0, #0");
  out1("Lr%d:\n", fid);
  emit("mov sp, x29");
  emit("ldp x29, x30, [sp], #16");
  emit("ret");
}

