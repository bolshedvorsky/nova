/*
 * qcc - Quine with a native backend: compiles C straight to a Nova / UEFI ARM64 program.
 *
 *   qcc prog.c -o prog.efi        compile (runtime + prog.c) -> assemble -> PE32+ .efi
 *   qcc -S prog.c [-o prog.s]     print the assembly instead (what `quine` would emit)
 *
 * Pipeline: the Quine front end and code generator emit arm64 assembly text into memory;
 * the built-in assembler turns it into machine code; the PE writer wraps it into an EFI
 * application. The runtime (rt/rt.c, embedded in rt_embed.c) is compiled with every program.
 *
 * Developer options:  -r file     use that runtime source instead of the embedded one
 *                     --no-rt     do not add a runtime
 *                     --asm       the input is an assembly file (assemble only)
 *                     --allow-undefined   unresolved symbols become 0 (testing assembler output only)
 *                     --raw pfx   write pfx.text / pfx.rdata / pfx.data / pfx.map instead of a PE
 *                     -e sym      entry symbol (default _efi_main)
 * qcc is written in Quine's own C subset, so it can be compiled by Quine (and by itself).
 */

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
#include "asm/asm.c"
#include "pe/pe.c"
#include "rt_embed.c"

void write_bytes(char *path, char *p, long n) {
  void *f = fopen(path, "wb");
  if (!f) fail_s("cannot create", path);
  if (n > 0 && fwrite(p, 1, n, f) != n) fail_s("write error on", path);
  fclose(f);
}

void dump_raw(char *pfx) {
  long i = 0;
  void *f;
  write_bytes(join_path(pfx, ".text"), sbuf[SEC_TEXT], slen[SEC_TEXT]);
  write_bytes(join_path(pfx, ".rdata"), sbuf[SEC_RDATA], slen[SEC_RDATA]);
  write_bytes(join_path(pfx, ".data"), sbuf[SEC_DATA], slen[SEC_DATA]);
  f = fopen(join_path(pfx, ".map"), "wb");
  if (!f) fail_s("cannot create", pfx);
  fprintf(f, "# rva text %ld rdata %ld data %ld bss %ld bsslen %ld insns %ld\n", sec_rva[SEC_TEXT],
          sec_rva[SEC_RDATA], sec_rva[SEC_DATA], sec_rva[SEC_BSS], slen[SEC_BSS], ninsns);
  while (i < 16384) {
    struct Sym *s = symtab[i];
    while (s) {
      if (s->defined) fprintf(f, "%s %d %ld\n", s->name, s->sec, s->off);
      s = s->next;
    }
    i++;
  }
  fclose(f);
}

void usage() {
  fprintf(__stderrp, "usage: qcc [-S] prog.c [-o out]\n");
  exit(1);
}

int main(int argc, char **argv) {
  char *in = 0;
  char *outp = 0;
  char *rtfile = 0;
  char *raw = 0;
  char *entry = "_efi_main";
  int just_asm = 0;
  int asm_input = 0;
  int no_rt = 0;
  int i = 1;
  char *text;
  while (i < argc) {
    char *a = argv[i];
    if (str_eq(a, "-S")) just_asm = 1;
    else if (str_eq(a, "--no-rt")) no_rt = 1;
    else if (str_eq(a, "--asm")) asm_input = 1;
    else if (str_eq(a, "--allow-undefined")) allow_undef = 1;
    else if (str_eq(a, "-o") || str_eq(a, "-r") || str_eq(a, "--raw") || str_eq(a, "-e")) {
      i++;
      if (i >= argc) usage();
      if (str_eq(a, "-o")) outp = argv[i];
      else if (str_eq(a, "-r")) rtfile = argv[i];
      else if (str_eq(a, "-e")) entry = argv[i];
      else raw = argv[i];
    } else if (a[0] == '-') usage();
    else in = a;
    i++;
  }
  if (!in) usage();
  if (asm_input) {
    text = read_file(in);
  } else {
    struct Token head;
    struct Token *last;
    head.next = 0;
    init_types();
    last = &head;
    if (!no_rt) {
      char *rt = rt_source;
      if (rtfile) rt = read_file(rtfile);
      last = tokenize_into(rt, "", last);
    }
    last = tokenize_into(read_file(in), dir_of(in), last);
    last->next = new_token(TK_EOF, "<eof>", 0);
    tok = head.next;
    emit(".text");
    program();
    dump_strings();
    text = obuf;
  }
  if (just_asm) {
    if (outp) write_bytes(outp, text, strlen(text));
    else printf("%s", text);
    return 0;
  }
  asm_run(text);
  asm_link();
  if (raw) {
    dump_raw(raw);
    return 0;
  }
  if (!outp) outp = "a.efi";
  pe_write(outp, entry);
  return 0;
}
