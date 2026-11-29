/* ---- types ---- */

struct Type *new_type(int kind, int size, int align) {
  struct Type *t = calloc(1, sizeof(struct Type));
  t->kind = kind;
  t->size = size;
  t->align = align;
  return t;
}

void init_types() {
  ty_void = new_type(TY_VOID, 1, 1);
  ty_char = new_type(TY_CHAR, 1, 1);
  ty_int = new_type(TY_INT, 4, 4);
  ty_long = new_type(TY_LONG, 8, 8);
}

struct Type *ptr_to(struct Type *base) {
  struct Type *t = new_type(TY_PTR, 8, 8);
  t->base = base;
  return t;
}

struct Type *array_of(struct Type *base, int len) {
  struct Type *t = new_type(TY_ARRAY, base->size * len, base->align);
  t->base = base;
  t->len = len;
  return t;
}

int is_ptr(struct Type *t) {
  return t->kind == TY_PTR || t->kind == TY_ARRAY;
}

int is_integer(struct Type *t) {
  return t->kind == TY_CHAR || t->kind == TY_INT || t->kind == TY_LONG;
}

struct Type *decay(struct Type *t) {
  if (t->kind == TY_ARRAY) return ptr_to(t->base);
  return t;
}

struct Type *common_type(struct Type *a, struct Type *b) {
  if (a->kind == TY_LONG || b->kind == TY_LONG) return ty_long;
  return ty_int;
}

