/*
 * Quine - a small, self-hosting C compiler for arm64 macOS.
 *
 * Usage:  quine file.c > file.s && clang file.s -o file
 *
 * It accepts a practical subset of C and is itself written in that subset,
 * so it can compile its own source code.
 *
 * Supported: char/int/long/void, pointers, arrays (multi-dim), structs, enums,
 *   globals (constant initializers), all operators except floating point,
 *   if/while/do/for/break/continue/return, calls (incl. variadic libc calls).
 * Not supported: typedef, switch, goto, unsigned, float, function pointers,
 *   struct by-value copies/passing, initializer lists, preprocessor (lines
 *   starting with '#' are skipped).
 */


/* Translation unit: every component is textually included, in dependency order. */
#include "common/libc.h"
#include "common/defs.h"
#include "common/util.c"
#include "codegen/out.c"
#include "lexer/lexer.c"
#include "sema/types.c"
#include "sema/symbols.c"
#include "parser/tokens.c"
#include "parser/ast.c"
#include "parser/consteval.c"
#include "parser/decl.c"
#include "parser/expr.c"
#include "parser/stmt.c"
#include "codegen/emit.c"
#include "codegen/gen_expr.c"
#include "codegen/gen_stmt.c"
#include "codegen/strings.c"
#include "parser/toplevel.c"

int main(int argc, char **argv) {
  if (argc < 2) {
    fprintf(__stderrp, "usage: quine file.c > file.s\n");
    return 1;
  }
  init_types();
  tok = tokenize_file(argv[1]);
  emit(".text");
  program();
  dump_strings();
  printf("%s", obuf);
  return 0;
}
