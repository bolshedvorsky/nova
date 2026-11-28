/* ---- parser: expressions ---- */

struct Node *primary() {
  struct Node *n;
  if (consume("(")) {
    n = expr();
    expect(")");
    return n;
  }
  if (tok->kind == TK_NUM) {
    n = new_num(tok->val);
    tok = tok->next;
    return n;
  }
  if (tok->kind == TK_STR) {
    struct StrLit *s = calloc(1, sizeof(struct StrLit));
    s->id = label_count++;
    s->s = tok->str;
    s->len = tok->len;
    s->next = strs;
    strs = s;
    n = new_node(ND_STR);
    n->id = s->id;
    n->ty = array_of(ty_char, tok->len + 1);
    tok = tok->next;
    return n;
  }
  if (tok->kind == TK_IDENT) {
    char *name = tok->str;
    tok = tok->next;
    if (consume("(")) {
      struct Node head;
      struct Node *cur = &head;
      struct Func *f;
      int nargs = 0;
      head.next = 0;
      if (!consume(")")) {
        while (1) {
          cur->next = assign();
          cur = cur->next;
          nargs++;
          if (!consume(",")) break;
        }
        expect(")");
      }
      if (str_eq(name, "__call")) {
        if (nargs < 1 || nargs > 7) fail("__call takes a function and up to 6 arguments");
        n = new_node(ND_CALLI);
        n->args = head.next;
        n->len = nargs;
        n->ty = ty_long;
        return n;
      }
      if (str_eq(name, "__vargs")) {
        if (nargs != 0) fail("__vargs takes no arguments");
        n = new_node(ND_VARGS);
        n->ty = ptr_to(ty_long);
        return n;
      }
      f = find_func(name);
      if (!f) f = new_func(name, ty_int, nargs, 0);
      n = new_node(ND_CALL);
      n->name = name;
      n->args = head.next;
      n->len = nargs;
      n->func = f;
      n->ty = f->ret;
      return n;
    }
    {
      struct Var *v = find_var(name);
      struct EnumConst *e;
      if (v) return new_var(v);
      e = find_enum(name);
      if (e) return new_num(e->val);
    }
    fail_s("undefined identifier", name);
  }
  fail("expected an expression");
  return 0;
}

struct Node *postfix() {
  struct Node *n = primary();
  while (1) {
    if (consume("[")) {
      struct Node *idx = expr();
      expect("]");
      n = new_deref(new_add(n, idx));
    } else if (consume(".")) {
      n = new_member(n, expect_ident());
    } else if (consume("->")) {
      n = new_member(new_deref(n), expect_ident());
    } else if (consume("++")) {
      n = new_sub(opassign(ND_ADD, n, new_num(1)), new_num(1));
    } else if (consume("--")) {
      n = new_add(opassign(ND_SUB, n, new_num(1)), new_num(1));
    } else {
      return n;
    }
  }
}

struct Node *unary() {
  struct Node *n;
  if (consume("+")) return cast();
  if (consume("-")) {
    n = cast();
    if (n->kind == ND_NUM) return new_num(-n->val);
    return new_unary(ND_NEG, n);
  }
  if (consume("!")) return new_unary(ND_NOT, cast());
  if (consume("~")) return new_unary(ND_BNOT, cast());
  if (consume("*")) return new_deref(cast());
  if (consume("&")) return new_addr(cast());
  if (consume("++")) return opassign(ND_ADD, unary(), new_num(1));
  if (consume("--")) return opassign(ND_SUB, unary(), new_num(1));
  if (consume_kw("sizeof")) {
    if (is_punct("(") && is_typename(tok->next)) {
      struct Type *t;
      tok = tok->next;
      t = typename();
      expect(")");
      return new_num_ty(t->size, ty_long);
    }
    n = unary();
    return new_num_ty(n->ty->size, ty_long);
  }
  return postfix();
}

struct Node *cast() {
  if (is_punct("(") && is_typename(tok->next)) {
    struct Type *t;
    tok = tok->next;
    t = typename();
    expect(")");
    return new_cast(cast(), t);
  }
  return unary();
}

struct Node *mul() {
  struct Node *n = cast();
  while (1) {
    if (consume("*")) n = new_binary(ND_MUL, n, cast());
    else if (consume("/")) n = new_binary(ND_DIV, n, cast());
    else if (consume("%")) n = new_binary(ND_MOD, n, cast());
    else return n;
  }
}

struct Node *add() {
  struct Node *n = mul();
  while (1) {
    if (consume("+")) n = new_add(n, mul());
    else if (consume("-")) n = new_sub(n, mul());
    else return n;
  }
}

struct Node *shift() {
  struct Node *n = add();
  while (1) {
    if (consume("<<")) n = new_binary(ND_SHL, n, add());
    else if (consume(">>")) n = new_binary(ND_SHR, n, add());
    else return n;
  }
}

struct Node *relational() {
  struct Node *n = shift();
  while (1) {
    if (consume("<")) n = new_binary(ND_LT, n, shift());
    else if (consume("<=")) n = new_binary(ND_LE, n, shift());
    else if (consume(">")) n = new_binary(ND_LT, shift(), n);
    else if (consume(">=")) n = new_binary(ND_LE, shift(), n);
    else return n;
  }
}

struct Node *equality() {
  struct Node *n = relational();
  while (1) {
    if (consume("==")) n = new_binary(ND_EQ, n, relational());
    else if (consume("!=")) n = new_binary(ND_NE, n, relational());
    else return n;
  }
}

struct Node *band() {
  struct Node *n = equality();
  while (consume("&")) n = new_binary(ND_BAND, n, equality());
  return n;
}

struct Node *bxor() {
  struct Node *n = band();
  while (consume("^")) n = new_binary(ND_BXOR, n, band());
  return n;
}

struct Node *bor() {
  struct Node *n = bxor();
  while (consume("|")) n = new_binary(ND_BOR, n, bxor());
  return n;
}

struct Node *land() {
  struct Node *n = bor();
  while (consume("&&")) n = new_binary(ND_LAND, n, bor());
  return n;
}

struct Node *lor() {
  struct Node *n = land();
  while (consume("||")) n = new_binary(ND_LOR, n, land());
  return n;
}

struct Node *conditional() {
  struct Node *c = lor();
  struct Node *a;
  struct Node *b;
  struct Node *n;
  if (!consume("?")) return c;
  a = expr();
  expect(":");
  b = conditional();
  n = new_node(ND_COND);
  n->cond = c;
  n->lhs = a;
  n->rhs = b;
  if (is_ptr(a->ty)) n->ty = decay(a->ty);
  else if (is_ptr(b->ty)) n->ty = decay(b->ty);
  else n->ty = common_type(a->ty, b->ty);
  return n;
}

struct Node *assign() {
  struct Node *n = conditional();
  if (consume("=")) return new_assign(n, assign());
  if (consume("+=")) return opassign(ND_ADD, n, assign());
  if (consume("-=")) return opassign(ND_SUB, n, assign());
  if (consume("*=")) return opassign(ND_MUL, n, assign());
  if (consume("/=")) return opassign(ND_DIV, n, assign());
  if (consume("%=")) return opassign(ND_MOD, n, assign());
  if (consume("&=")) return opassign(ND_BAND, n, assign());
  if (consume("|=")) return opassign(ND_BOR, n, assign());
  if (consume("^=")) return opassign(ND_BXOR, n, assign());
  if (consume("<<=")) return opassign(ND_SHL, n, assign());
  if (consume(">>=")) return opassign(ND_SHR, n, assign());
  return n;
}

struct Node *expr() {
  struct Node *n = assign();
  while (consume(",")) n = new_comma(n, assign());
  return n;
}

