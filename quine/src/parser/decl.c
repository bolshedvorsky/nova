/* ---- parser: types & declarators ---- */

struct Node *assign();
struct Node *expr();
struct Node *conditional();
struct Node *cast();
struct Node *stmt();
struct Node *block();
struct Type *declarator(struct Type *ty, char **namep);

struct Type *basetype(int *is_extern);

struct Type *struct_decl() {
  char *name = 0;
  struct Type *ty = 0;
  tok = tok->next;
  if (tok->kind == TK_IDENT) {
    name = tok->str;
    tok = tok->next;
  }
  if (name) ty = find_tag(name);
  if (!ty) {
    ty = new_type(TY_STRUCT, 0, 1);
    if (name) {
      struct Tag *t = calloc(1, sizeof(struct Tag));
      t->name = name;
      t->ty = ty;
      t->next = tags;
      tags = t;
    }
  }
  if (consume("{")) {
    struct Member head;
    struct Member *cur = &head;
    int offset = 0;
    int align = 1;
    head.next = 0;
    while (!consume("}")) {
      struct Type *base = basetype(0);
      while (1) {
        char *mname;
        struct Type *mty = declarator(base, &mname);
        struct Member *m = calloc(1, sizeof(struct Member));
        if (!mname) fail("expected member name");
        offset = align_to(offset, mty->align);
        m->name = mname;
        m->ty = mty;
        m->offset = offset;
        offset += mty->size;
        if (mty->align > align) align = mty->align;
        cur->next = m;
        cur = m;
        if (!consume(",")) break;
      }
      expect(";");
    }
    ty->members = head.next;
    ty->align = align;
    ty->size = align_to(offset, align);
  }
  return ty;
}

struct Type *enum_decl() {
  tok = tok->next;
  if (tok->kind == TK_IDENT) tok = tok->next;
  if (consume("{")) {
    int val = 0;
    while (!consume("}")) {
      char *name = expect_ident();
      struct EnumConst *e;
      if (consume("=")) val = const_eval(conditional());
      e = calloc(1, sizeof(struct EnumConst));
      e->name = name;
      e->val = val;
      e->next = enums;
      enums = e;
      val++;
      if (!consume(",")) {
        expect("}");
        break;
      }
    }
  }
  return ty_int;
}

/* Parses declaration specifiers. Sets *is_extern if 'extern' was seen. */
struct Type *basetype(int *is_extern) {
  struct Type *ty = 0;
  while (1) {
    if (consume_kw("static") || consume_kw("const")) continue;
    if (consume_kw("extern")) {
      if (is_extern) *is_extern = 1;
      continue;
    }
    break;
  }
  if (consume_kw("void")) ty = ty_void;
  else if (consume_kw("char")) ty = ty_char;
  else if (consume_kw("int")) ty = ty_int;
  else if (consume_kw("long")) {
    while (consume_kw("long") || consume_kw("int")) {}
    ty = ty_long;
  }
  else if (is_kw("struct")) ty = struct_decl();
  else if (is_kw("enum")) ty = enum_decl();
  else fail("expected a type");
  while (consume_kw("const")) {}
  return ty;
}

struct Type *type_suffix(struct Type *ty) {
  if (consume("[")) {
    int len = 0;
    if (!is_punct("]")) len = const_eval(conditional());
    expect("]");
    ty = type_suffix(ty);
    return array_of(ty, len);
  }
  return ty;
}

struct Type *declarator(struct Type *ty, char **namep) {
  while (consume("*")) {
    ty = ptr_to(ty);
    while (consume_kw("const")) {}
  }
  *namep = 0;
  if (tok->kind == TK_IDENT) {
    *namep = tok->str;
    tok = tok->next;
  }
  return type_suffix(ty);
}

struct Type *typename() {
  struct Type *ty = basetype(0);
  while (consume("*")) ty = ptr_to(ty);
  return ty;
}

