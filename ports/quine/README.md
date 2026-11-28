# Quine

A small C compiler, written in C, that compiles its own source code.
Target: arm64 macOS. It emits assembly; `clang` is used only as assembler/linker.

    make            # build (3-stage bootstrap)
    make test       # bootstrap fixed-point check + test programs vs clang
    build/quine prog.c > prog.s && clang prog.s -o prog

## How the pipeline flows (read in this order)

| Folder | Files | Role |
|---|---|---|
| `src/common/` | `libc.h`, `defs.h`, `util.c` | libc declarations (no headers!), all structs/enums/globals, error + file helpers |
| `src/lexer/` | `lexer.c` | text -> tokens; handles comments, literals, `#include "..."` |
| `src/sema/` | `types.c`, `symbols.c` | type constructors; variable/function/struct-tag tables |
| `src/parser/` | `tokens.c`, `ast.c`, `consteval.c`, `decl.c`, `expr.c`, `stmt.c`, `toplevel.c` | recursive-descent parser building a typed AST (pointer scaling, `a+=b` and `a++` desugaring happen here) |
| `src/codegen/` | `emit.c`, `gen_expr.c`, `gen_stmt.c`, `strings.c` | AST -> arm64 assembly using a simple stack machine (result in `x0`) |
| `src/main.c` | | includes everything in dependency order and drives the pipeline |

## Self-hosting

`make` builds three generations: stage 0 (clang builds Quine), stage 1 (stage 0 builds Quine),
stage 2 (stage 1 builds Quine). `make bootstrap` also builds stage 3 and checks the assembly of
stages 1-3 is byte-identical.

## Supported C

char/int/long/void, pointers, multi-dim arrays, structs, enums, globals with constant
initializers, all integer operators, if/while/do/for/switch/break/continue/return, calls to libc
(including variadic ones like `printf`, handled per the Apple arm64 ABI).

Not supported: typedef, goto, unsigned, floating point, function pointers,
struct by-value copy/passing, initializer lists, `#define`/`#if` (only `#include "file"`;
other `#` lines are ignored). Since there are no headers, declare libc functions yourself.

## Testing (everything is kept in `build/` for review)

    make test        # tests/run.sh   -> build/tests/<test>/
    make bootstrap   # scripts/bootstrap.sh -> build/bootstrap/

Each test folder holds `source.c`, `ref/` (clang build + output), `quine/` (generated
`program.s`, binary, output) and `result.txt`. Each bootstrap stage folder holds that
generation's `quine` binary, its `quine.s` assembly and a `sha256.txt`; the bootstrap also
re-runs the whole test suite with each self-built compiler.

## Nova backend (qcc)

This copy of Quine is part of the Nova repository. `make` also builds `qcc`, which compiles C to a Nova
(UEFI aarch64) program: `qcc prog.c -o prog.efi` (`-S` prints the assembly). Layout additions:

| Path | Role |
|---|---|
| `src/codegen/out.c` | the code generator writes assembly into a memory buffer (`out0..out3`) instead of calling printf |
| `src/asm/asm.c` | assembler for exactly the arm64 Apple-syntax subset Quine emits; fixups, GOT slots, DIR64 relocs |
| `src/pe/pe.c` | PE32+ writer (lld-link conventions: base 0, 0x1000/0x200 alignment, subsystem 10) |
| `rt/rt.c`, `src/rt_embed.c` | runtime in Quine's C subset, compiled with every program (embedded; regenerate with `scripts/embed-rt.sh`) |
| `src/qcc.c` | driver: runtime + program -> front end -> assembly -> assembler -> PE |
| `tests/` | `emu.c` ARM64/UEFI emulator, `asmcheck.py` (vs clang), `pecheck.py`, `nova.sh`, `check.sh` |

Language additions: defining variadic functions is allowed, and two intrinsics exist: `long __call(long fn, a0..a5)`
(indirect AAPCS64 call, used for UEFI services) and `long *__vargs()` (the caller's stack-passed variadic arguments).
`make test` runs everything; `make efi` builds the sample programs.
