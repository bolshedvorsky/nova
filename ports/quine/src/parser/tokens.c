/* ---- token helpers ---- */

int is_punct(char *s) {
  return tok->kind == TK_PUNCT && str_eq(tok->str, s);
}

int is_kw(char *s) {
  return tok->kind == TK_IDENT && str_eq(tok->str, s);
}

int consume(char *s) {
  if (is_punct(s)) {
    tok = tok->next;
    return 1;
  }
  return 0;
}

int consume_kw(char *s) {
  if (is_kw(s)) {
    tok = tok->next;
    return 1;
  }
  return 0;
}

void expect(char *s) {
  if (!consume(s)) fail_s("expected", s);
}

char *expect_ident() {
  char *s;
  if (tok->kind != TK_IDENT) fail("expected identifier");
  s = tok->str;
  tok = tok->next;
  return s;
}

int is_typename(struct Token *t) {
  char *s;
  if (t->kind != TK_IDENT) return 0;
  s = t->str;
  return str_eq(s, "int") || str_eq(s, "char") || str_eq(s, "long") ||
         str_eq(s, "void") || str_eq(s, "struct") || str_eq(s, "enum") ||
         str_eq(s, "static") || str_eq(s, "const") || str_eq(s, "extern");
}

