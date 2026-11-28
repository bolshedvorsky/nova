/* ---- top level ---- */

/* Parses the rest of a function declarator. Returns 1 if a body was parsed. */
int function(struct Type *ret, char *name) {
  struct Func *f;
  char *pnames[8];
  struct Type *ptypes[8];
  struct Var *params[8];
  int np = 0;
  int variadic = 0;
  int i;
  expect("(");
  if (is_kw("void") && tok->next->kind == TK_PUNCT && str_eq(tok->next->str, ")")) {
    tok = tok->next->next;
  } else if (!consume(")")) {
    while (1) {
      struct Type *base;
      struct Type *pty;
      char *pname;
      if (consume("...")) {
        variadic = 1;
        break;
      }
      base = basetype(0);
      pty = declarator(base, &pname);
      if (pty->kind == TY_ARRAY) pty = ptr_to(pty->base);
      if (np >= 8) fail("too many parameters");
      pnames[np] = pname;
      ptypes[np] = pty;
      np++;
      if (!consume(",")) break;
    }
    expect(")");
  }
  f = find_func(name);
  if (!f) f = new_func(name, ret, np, variadic);
  f->ret = ret;
  f->nparams = np;
  f->variadic = variadic;
  if (!is_punct("{")) return 0;
  if (variadic) fail("defining variadic functions is not supported");
  tok = tok->next;
  locals = 0;
  cur_offset = 0;
  i = 0;
  while (i < np) {
    char *pn = pnames[i];
    if (!pn) pn = "";
    params[i] = new_lvar(pn, ptypes[i]);
    i++;
  }
  {
    struct Node *body = block();
    gen_function(name, params, np, body);
  }
  locals = 0;
  return 1;
}

void global_var(struct Type *ty, char *name, int is_extern) {
  struct Var *v = globals;
  while (v) {
    if (str_eq(v->name, name)) break;
    v = v->next;
  }
  if (!v) {
    v = calloc(1, sizeof(struct Var));
    v->name = name;
    v->ty = ty;
    v->is_extern = is_extern;
    v->next = globals;
    globals = v;
  }
  if (is_extern) return;
  v->is_extern = 0;
  v->ty = ty;
  if (consume("=")) {
    struct Node *init = assign();
    printf("\t.data\n\t.p2align 3\n_%s:\n", name);
    if (init->kind == ND_STR) {
      if (ty->kind != TY_PTR) fail_s("string initializer needs a pointer", name);
      printf("\t.quad Ls%d\n", init->id);
    } else {
      long val = const_eval(init);
      if (ty->size == 1) printf("\t.byte %ld\n", val);
      else if (ty->size == 4) printf("\t.long %ld\n", val);
      else printf("\t.quad %ld\n", val);
    }
    emit(".text");
  } else {
    printf("\t.zerofill __DATA,__bss,_%s,%d,3\n", name, ty->size);
  }
}

void program() {
  while (tok->kind != TK_EOF) {
    int is_extern = 0;
    struct Type *base = basetype(&is_extern);
    if (consume(";")) continue;
    while (1) {
      char *name;
      struct Type *ty = declarator(base, &name);
      if (!name) fail("expected a name");
      if (is_punct("(")) {
        if (function(ty, name)) break;
      } else {
        global_var(ty, name, is_extern);
      }
      if (consume(";")) break;
      expect(",");
    }
  }
}

