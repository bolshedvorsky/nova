/* ---- constant evaluation ---- */

long const_eval(struct Node *n) {
  int k = n->kind;
  long l;
  long r;
  if (k == ND_NUM) return n->val;
  if (k == ND_CAST) return const_eval(n->lhs);
  if (k == ND_NEG) return -const_eval(n->lhs);
  if (k == ND_BNOT) return ~const_eval(n->lhs);
  if (k == ND_NOT) return !const_eval(n->lhs);
  if (k == ND_COND) {
    if (const_eval(n->cond)) return const_eval(n->lhs);
    return const_eval(n->rhs);
  }
  if (k == ND_ADD || k == ND_SUB || k == ND_MUL || k == ND_DIV || k == ND_MOD ||
      k == ND_BAND || k == ND_BOR || k == ND_BXOR || k == ND_SHL || k == ND_SHR ||
      k == ND_EQ || k == ND_NE || k == ND_LT || k == ND_LE || k == ND_LAND || k == ND_LOR) {
    l = const_eval(n->lhs);
    r = const_eval(n->rhs);
    if (k == ND_ADD) return l + r;
    if (k == ND_SUB) return l - r;
    if (k == ND_MUL) return l * r;
    if (k == ND_DIV) return l / r;
    if (k == ND_MOD) return l % r;
    if (k == ND_BAND) return l & r;
    if (k == ND_BOR) return l | r;
    if (k == ND_BXOR) return l ^ r;
    if (k == ND_SHL) return l << r;
    if (k == ND_SHR) return l >> r;
    if (k == ND_EQ) return l == r;
    if (k == ND_NE) return l != r;
    if (k == ND_LT) return l < r;
    if (k == ND_LE) return l <= r;
    if (k == ND_LAND) return l && r;
    return l || r;
  }
  fail("not a constant expression");
  return 0;
}

