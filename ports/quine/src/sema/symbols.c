/* ---- symbol tables ---- */

struct Var *find_var(char *name) {
  struct Var *v = locals;
  while (v) {
    if (str_eq(v->name, name)) return v;
    v = v->next;
  }
  v = globals;
  while (v) {
    if (str_eq(v->name, name)) return v;
    v = v->next;
  }
  return 0;
}

struct Var *new_lvar(char *name, struct Type *ty) {
  struct Var *v = calloc(1, sizeof(struct Var));
  v->name = name;
  v->ty = ty;
  v->is_local = 1;
  cur_offset = align_to(cur_offset + ty->size, ty->align);
  v->offset = cur_offset;
  v->next = locals;
  locals = v;
  return v;
}

struct Func *find_func(char *name) {
  struct Func *f = funcs;
  while (f) {
    if (str_eq(f->name, name)) return f;
    f = f->next;
  }
  return 0;
}

struct Func *new_func(char *name, struct Type *ret, int nparams, int variadic) {
  struct Func *f = calloc(1, sizeof(struct Func));
  f->name = name;
  f->ret = ret;
  f->nparams = nparams;
  f->variadic = variadic;
  f->next = funcs;
  funcs = f;
  return f;
}

struct Type *find_tag(char *name) {
  struct Tag *t = tags;
  while (t) {
    if (str_eq(t->name, name)) return t->ty;
    t = t->next;
  }
  return 0;
}

struct EnumConst *find_enum(char *name) {
  struct EnumConst *e = enums;
  while (e) {
    if (str_eq(e->name, name)) return e;
    e = e->next;
  }
  return 0;
}

