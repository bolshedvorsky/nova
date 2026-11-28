/* ---- data structures ---- */

enum { TK_EOF, TK_NUM, TK_STR, TK_IDENT, TK_PUNCT };

enum { TY_VOID, TY_CHAR, TY_INT, TY_LONG, TY_PTR, TY_ARRAY, TY_STRUCT };

enum {
  ND_NUM, ND_STR, ND_VAR,
  ND_ADD, ND_SUB, ND_MUL, ND_DIV, ND_MOD,
  ND_BAND, ND_BOR, ND_BXOR, ND_SHL, ND_SHR,
  ND_EQ, ND_NE, ND_LT, ND_LE, ND_LAND, ND_LOR,
  ND_NOT, ND_BNOT, ND_NEG,
  ND_ASSIGN, ND_COND, ND_COMMA, ND_ADDR, ND_DEREF, ND_MEMBER, ND_CALL, ND_CAST,
  ND_IF, ND_WHILE, ND_DO, ND_FOR, ND_RETURN, ND_BREAK, ND_CONTINUE,
  ND_BLOCK, ND_EXPR_STMT, ND_SWITCH, ND_CASE,
  ND_CALLI, ND_VARGS   /* intrinsics: __call(fn, a0..a5), __vargs() */
};

struct Token {
  int kind;
  char *str;
  long val;
  int len;
  int line;
  struct Token *next;
};

struct Type {
  int kind;
  int size;
  int align;
  struct Type *base;
  int len;
  struct Member *members;
};

struct Member {
  char *name;
  struct Type *ty;
  int offset;
  struct Member *next;
};

struct Var {
  char *name;
  struct Type *ty;
  int offset;
  int is_local;
  int is_extern;
  struct Var *next;
};

struct Func {
  char *name;
  struct Type *ret;
  int nparams;
  int variadic;
  struct Func *next;
};

struct Tag {
  char *name;
  struct Type *ty;
  struct Tag *next;
};

struct EnumConst {
  char *name;
  int val;
  struct EnumConst *next;
};

struct StrLit {
  int id;
  char *s;
  int len;
  struct StrLit *next;
};

struct Node {
  int kind;
  struct Type *ty;
  struct Node *lhs;
  struct Node *rhs;
  struct Node *cond;
  struct Node *then;
  struct Node *els;
  struct Node *init;
  struct Node *inc;
  struct Node *body;
  struct Node *args;
  struct Node *next;
  long val;
  struct Var *var;
  struct Member *member;
  char *name;
  int len;
  int id;
  struct Func *func;
  struct Node *cases;        /* switch: list of case labels, linked by case_next */
  struct Node *case_next;
  struct Node *default_case; /* switch: the default label, if any */
};

/* ---- globals ---- */

struct Token *tok;
struct Type *ty_void;
struct Type *ty_char;
struct Type *ty_int;
struct Type *ty_long;
struct Var *locals;
struct Var *globals;
struct Func *funcs;
struct Tag *tags;
struct EnumConst *enums;
struct StrLit *strs;
int cur_offset;
int label_count;
int cur_fn_id;
int brk_id;
int cont_id;
struct Node *cur_switch;   /* innermost switch being parsed */

