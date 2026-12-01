/* ---- parser: statements ---- */

struct Node *expr_stmt() {
  struct Node *n = new_node(ND_EXPR_STMT);
  n->lhs = expr();
  expect(";");
  return n;
}

struct Node *declaration() {
  int is_extern = 0;
  struct Type *base = basetype(&is_extern);
  struct Node head;
  struct Node *cur = &head;
  struct Node *n;
  head.next = 0;
  if (!consume(";")) {
    while (1) {
      char *name;
      struct Type *ty = declarator(base, &name);
      struct Var *v;
      if (!name) fail("expected variable name");
      if (ty->kind == TY_VOID) fail("variable declared void");
      v = new_lvar(name, ty);
      if (consume("=")) {
        struct Node *e = new_node(ND_EXPR_STMT);
        if (is_punct("{")) fail_s("initializer lists are not supported", name);
        e->lhs = new_assign(new_var(v), assign());
        cur->next = e;
        cur = e;
      }
      if (!consume(",")) break;
    }
    expect(";");
  }
  n = new_node(ND_BLOCK);
  n->body = head.next;
  return n;
}

struct Node *block() {
  struct Var *saved = locals;
  struct Node head;
  struct Node *cur = &head;
  struct Node *n;
  head.next = 0;
  while (!consume("}")) {
    if (tok->kind == TK_EOF) fail("unexpected end of file in block");
    if (is_typename(tok)) cur->next = declaration();
    else cur->next = stmt();
    cur = cur->next;
  }
  locals = saved;
  n = new_node(ND_BLOCK);
  n->body = head.next;
  return n;
}

struct Node *stmt() {
  struct Node *n;
  if (consume_kw("return")) {
    n = new_node(ND_RETURN);
    if (!consume(";")) {
      n->lhs = expr();
      expect(";");
    }
    return n;
  }
  if (consume_kw("if")) {
    n = new_node(ND_IF);
    expect("(");
    n->cond = expr();
    expect(")");
    n->then = stmt();
    if (consume_kw("else")) n->els = stmt();
    return n;
  }
  if (consume_kw("while")) {
    n = new_node(ND_WHILE);
    expect("(");
    n->cond = expr();
    expect(")");
    n->then = stmt();
    return n;
  }
  if (consume_kw("do")) {
    n = new_node(ND_DO);
    n->then = stmt();
    if (!consume_kw("while")) fail("expected 'while'");
    expect("(");
    n->cond = expr();
    expect(")");
    expect(";");
    return n;
  }
  if (consume_kw("for")) {
    struct Var *saved = locals;
    n = new_node(ND_FOR);
    expect("(");
    if (consume(";")) n->init = 0;
    else if (is_typename(tok)) n->init = declaration();
    else n->init = expr_stmt();
    if (!is_punct(";")) n->cond = expr();
    expect(";");
    if (!is_punct(")")) n->inc = expr();
    expect(")");
    n->then = stmt();
    locals = saved;
    return n;
  }
  if (consume_kw("switch")) {
    struct Node *saved = cur_switch;
    n = new_node(ND_SWITCH);
    expect("(");
    n->cond = expr();
    expect(")");
    cur_switch = n;
    n->then = stmt();
    cur_switch = saved;
    return n;
  }
  if (consume_kw("case")) {
    if (!cur_switch) fail("case outside of switch");
    n = new_node(ND_CASE);
    n->val = const_eval(conditional());
    n->id = label_count++;
    expect(":");
    n->case_next = cur_switch->cases;
    cur_switch->cases = n;
    return n;
  }
  if (consume_kw("default")) {
    if (!cur_switch) fail("default outside of switch");
    n = new_node(ND_CASE);
    n->id = label_count++;
    expect(":");
    cur_switch->default_case = n;
    return n;
  }
  if (consume_kw("break")) {
    expect(";");
    return new_node(ND_BREAK);
  }
  if (consume_kw("continue")) {
    expect(";");
    return new_node(ND_CONTINUE);
  }
  if (consume("{")) return block();
  if (consume(";")) return new_node(ND_BLOCK);
  return expr_stmt();
}

