/* ---- AST construction ---- */

struct Node *new_node(int kind) {
  struct Node *n = calloc(1, sizeof(struct Node));
  n->kind = kind;
  return n;
}

struct Node *new_num_ty(long v, struct Type *ty) {
  struct Node *n = new_node(ND_NUM);
  n->val = v;
  n->ty = ty;
  return n;
}

struct Node *new_num(long v) {
  if (v == (int)v) return new_num_ty(v, ty_int);
  return new_num_ty(v, ty_long);
}

struct Node *new_var(struct Var *v) {
  struct Node *n = new_node(ND_VAR);
  n->var = v;
  n->ty = v->ty;
  return n;
}

struct Node *new_cast(struct Node *e, struct Type *ty) {
  struct Node *n = new_node(ND_CAST);
  n->lhs = e;
  n->ty = ty;
  return n;
}

struct Node *new_binary(int kind, struct Node *l, struct Node *r) {
  struct Node *n = new_node(kind);
  n->lhs = l;
  n->rhs = r;
  if (kind == ND_EQ || kind == ND_NE || kind == ND_LT || kind == ND_LE ||
      kind == ND_LAND || kind == ND_LOR) {
    n->ty = ty_int;
  } else if (kind == ND_SHL || kind == ND_SHR) {
    n->ty = common_type(l->ty, ty_int);
  } else {
    n->ty = common_type(l->ty, r->ty);
  }
  return n;
}

struct Node *new_add(struct Node *l, struct Node *r) {
  struct Node *t;
  struct Node *n;
  if (is_ptr(l->ty) && is_ptr(r->ty)) fail("pointer + pointer");
  if (!is_ptr(l->ty) && is_ptr(r->ty)) {
    t = l;
    l = r;
    r = t;
  }
  if (is_ptr(l->ty)) {
    int sz = l->ty->base->size;
    if (sz != 1) r = new_binary(ND_MUL, new_cast(r, ty_long), new_num(sz));
    n = new_binary(ND_ADD, l, r);
    n->ty = ptr_to(l->ty->base);
    return n;
  }
  return new_binary(ND_ADD, l, r);
}

struct Node *new_sub(struct Node *l, struct Node *r) {
  struct Node *n;
  if (is_ptr(l->ty) && is_ptr(r->ty)) {
    int sz = l->ty->base->size;
    n = new_binary(ND_SUB, l, r);
    n->ty = ty_long;
    if (sz != 1) n = new_binary(ND_DIV, n, new_num(sz));
    n->ty = ty_long;
    return n;
  }
  if (is_ptr(l->ty)) {
    int sz = l->ty->base->size;
    if (sz != 1) r = new_binary(ND_MUL, new_cast(r, ty_long), new_num(sz));
    n = new_binary(ND_SUB, l, r);
    n->ty = ptr_to(l->ty->base);
    return n;
  }
  return new_binary(ND_SUB, l, r);
}

struct Node *new_unary(int kind, struct Node *e) {
  struct Node *n = new_node(kind);
  n->lhs = e;
  if (kind == ND_NOT) n->ty = ty_int;
  else n->ty = common_type(e->ty, ty_int);
  return n;
}

struct Node *new_deref(struct Node *e) {
  struct Node *n;
  if (!is_ptr(e->ty)) fail("invalid pointer dereference");
  if (e->ty->base->kind == TY_VOID) fail("dereferencing void pointer");
  n = new_node(ND_DEREF);
  n->lhs = e;
  n->ty = e->ty->base;
  return n;
}

struct Node *new_addr(struct Node *e) {
  struct Node *n = new_node(ND_ADDR);
  n->lhs = e;
  n->ty = ptr_to(e->ty);
  return n;
}

struct Node *new_assign(struct Node *l, struct Node *r) {
  struct Node *n;
  if (l->ty->kind == TY_ARRAY || l->ty->kind == TY_STRUCT) fail("cannot assign to array or struct");
  n = new_node(ND_ASSIGN);
  n->lhs = l;
  n->rhs = r;
  n->ty = l->ty;
  return n;
}

struct Node *new_comma(struct Node *a, struct Node *b) {
  struct Node *n = new_node(ND_COMMA);
  n->lhs = a;
  n->rhs = b;
  n->ty = b->ty;
  return n;
}

struct Node *new_member(struct Node *e, char *name) {
  struct Member *m;
  struct Node *n;
  if (e->ty->kind != TY_STRUCT) fail("member access on non-struct");
  m = e->ty->members;
  while (m) {
    if (str_eq(m->name, name)) break;
    m = m->next;
  }
  if (!m) fail_s("no such member", name);
  n = new_node(ND_MEMBER);
  n->lhs = e;
  n->member = m;
  n->ty = m->ty;
  return n;
}

struct Node *binop(int kind, struct Node *l, struct Node *r) {
  if (kind == ND_ADD) return new_add(l, r);
  if (kind == ND_SUB) return new_sub(l, r);
  return new_binary(kind, l, r);
}

/* a op= b */
struct Node *opassign(int kind, struct Node *l, struct Node *r) {
  struct Var *tmp;
  struct Node *a;
  struct Node *b;
  if (l->kind == ND_VAR) return new_assign(l, binop(kind, l, r));
  tmp = new_lvar("", ptr_to(l->ty));
  a = new_assign(new_var(tmp), new_addr(l));
  b = new_assign(new_deref(new_var(tmp)), binop(kind, new_deref(new_var(tmp)), r));
  return new_comma(a, b);
}

