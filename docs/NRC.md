# nrc: the Nova Rust compiler

`nrc` compiles a small subset of Rust to a Nova (UEFI, aarch64) program, and it is written in that subset, so it compiles
itself. It replaces Quine, the old self-hosting C compiler. Sources: `tools/nrc/`.

    make nrc                                   # stage 0 (rustc), stage 1 and 2 (nrc itself, run in the emulator); checks the fixed point
    make test-nrc                              # the test programs against rustc, the bootstrap check, the demos
    build/nrc/nrc0 prog.rs -o prog.efi         # on the Mac
    nrc /usr/src/nrc/examples/hello.rs -o /hello.efi           # on Nova (/bin/nrc.efi; sources and examples are in /usr/src/nrc)
    nrc --extern nova_sys=/usr/src/nova-sys/lib.rs /usr/src/nrc/examples/nova/services.rs -o services.efi   # calls the kernel

## How it works
| Step | File | Role |
|---|---|---|
| lexer | `src/lexer.rs` | text to tokens; `include!("f.rs")` splices a file in, `include_bytes!("f")` becomes a byte string |
| modules | `src/modules.rs` | drops `#[cfg(test)]` items, declares every item and `use`, reads the module files that are named, turns paths into full names |
| parser | `src/parser.rs` | recursive descent to an AST; items go straight into the symbol table; constants are folded with `const_eval` |
| generics | `src/generics.rs` | remembers where each generic item is and parses it again for every set of types, naming the result `Option<i32>`; infers types from arguments and from what is expected |
| types, symbols | `src/types.rs`, `src/defs.rs` | type constructors, struct layout (`repr(C)` rules), hashed global symbols |
| code generator | `src/gen.rs`, `src/arm64.rs` | one pass over the AST: it types each expression and emits arm64 machine code directly (stack machine: result in `x0`, locals at `x29 + offset`, no assembler) |
| PE writer | `src/pe.rs` | PE32+ for UEFI (`.text` + `.data` with the bss as its tail; lld-link conventions) |
| runtime | `rt/rt.rs` | written in the same subset, compiled in with every program: UEFI console, heap, files, `argc/argv`, `exit`, `efi_main` |
| driver | `src/main.rs` | `nrc [--no-rt] [-r rt.rs] [--extern name=lib.rs] prog.rs [-o out.efi]` |

The compiler uses no library: it declares the few libc functions it needs (`malloc`, `fopen`, `putchar`...). On the Mac they come from
the C library (stage 0, built by rustc); on Nova they come from `rt/rt.rs`.

## The language
A program in the subset is also a valid Rust program (that is how the tests work: every test is built by rustc and by nrc and the
output and exit status must match). It is "C written in Rust syntax":

- **Items:** `fn` (also `unsafe fn`, `pub`, `extern "C" fn`), `extern "C" { fn ...; }` declarations, `struct` (field order and
  padding as `repr(C)`), `const NAME: T = expr;`, `static` / `static mut` (zero-initialised ones go to the bss), `type` aliases,
  `include!("file.rs");`, `#[attributes]` (only `repr` and `cfg(test)` matter; `repr(C, packed)` works), `enum` (C-like with explicit discriminants, `i32`
  unless `#[repr(T)]` says otherwise; or carrying data: tuple variants `V(T, U)` and struct variants `V { a: T }`, laid out as a
  4-byte tag plus the largest payload), `impl Type { ... }` blocks with associated functions (`Type::new(..)`, `Self`) and methods
  (`&self`, `&mut self`; `x.method(..)` passes the address of `x`), tuple structs (`struct P(i64, i64);`, `P(1, 2)`, `p.0`).
- **Modules:** `mod x { .. }` and `mod x;` (reads `x.rs` beside the file, and only if some path names `x`), `use` with
  `{..}`, `as` and `*`, `crate::`, `self::`, `super::`, and other crates given as `--extern name=lib.rs`. There are no
  visibility checks. Items of the root module keep their bare names. Imports from `alloc` of `Vec`, `String`, `format!` and `vec!` are accepted (they are built in).
- **Constants:** numbers, and structs and arrays (nested too) as read-only data, also inside `impl`. `&str` constants work.
  A struct held by value has to be defined before the one holding it. `const _: () = ..;` assertions are left to rustc.
- **Strings:** `&str` (a fat pointer), literals, constants, `len`, `is_empty`, `as_bytes`, `as_ptr`, `starts_with`,
  `ends_with`, `&s[a..b]` (bytes, not checked for UTF-8), `match` on literals. No `chars`, `split` or `parse`.
- **Traits:** static dispatch only: `trait` with provided methods and constants, `impl Trait for Type` (built-in types too,
  and `impl<T>` of a generic type), `self` by value, `T::X` in generic code. No `dyn`, `impl Trait`, associated types,
  blanket impls or operator traits.
- **`derive`:** `==`/`!=` compare strings, structs, enums, tuples and arrays field by field (a type's own `eq` wins; references compare
  what they refer to, as in rustc), `clone` copies, `Type::default()` gives zeros, `None` and the fields' own
  defaults. nrc does not require the `derive` (rustc does). No `Debug`, `PartialOrd` or `Hash`.
- **Methods of integers and slices:** `min`, `max`, `saturating_sub` (unsigned), `wrapping_*`, `copy_within`.
- **Formatting:** `print! println! format! panic! assert! assert_eq! assert_ne! unreachable! matches! vec!` (`eprint*`
  go to the console too). `{}`, `{name}`, `{:?}` (generated for any struct, enum, tuple, array, `Vec`), width, `<>^`,
  `0`, `x X b o`. Format strings are read at compile time. No `Display` impls of your own, precision or `{:#?}`.
- **Closures** are inlined, not values: call one kept in a `let`, or give it to an iterator or `Option` method
  (`map and_then unwrap_or_else is_some_and map_or`). They cannot be passed to your functions or stored, and have no
  `return` or `?` inside.
- **Iterator chains** become one loop and must be consumed where written. Sources: a range, `.iter()`, `.bytes()`.
  Adaptors: `map filter enumerate take skip copied cloned rev` (right after the source). Ends: `for`, `sum count any all
  find position max min fold collect` (to a `Vec`) `for_each`. No iterating over owned values.
- **Borrowed temporaries:** `f(&format!(..))` and `&make()` work for a `String` or a `Vec` whose elements are silent
  when dropped; it lives to the end of the statement. `let x = &make();` is refused.
- **More methods:** `trim trim_start trim_end` (ASCII white space only), `first last get(i)` on slices,
  `u8::is_ascii_digit`. `let Some(x) = e else { .. };` (one name). A `Vec` can be iterated by value if its elements own
  nothing.
- **`libs/diag-core`** and **`apps/gopmodes`** compile unchanged (gopmodes with the stand-in `nova_rt`).
- **`apps/hello`** compiles unchanged with `--extern nova_rt=rt/nova_rt.rs`, a small stand-in for `libs/nova-rt` (which
  nrc cannot compile), and `--extern nova_sys=..`. `nova_main!` is built into the compiler.
- **`Vec` and `String`** (in the runtime): `new push pop len is_empty clear clone`, `String::from push_str`, indexing,
  `&v` as a slice (`&s` as a `&str`), `for x in &v`, and every slice or `&str` method. Indexes are not checked. No comparing two `Vec`s. Write the type of `let mut v: Vec<T> = Vec::new();`.
- **`Drop`:** values are dropped where rustc drops them (end of scope, `return`, `?`, `break`, `continue`, assignment),
  moves are tracked at run time, `drop(x)`, `core::mem::forget`, `core::ptr::read`/`write`. What nrc could not drop
  correctly it refuses: moving out of a field, element or reference; an unnamed temporary that owns something (`f(&g())`);
  naming an owned part of a borrowed value (`if let Some(s) = &self.name`); a derived `clone` of an owning type; `for` by
  value over owned elements.
- **Generics:** structs, enums, `impl<T>` blocks and functions (bounds and `where` are skipped: rustc checks them, and an
  operation a type cannot do fails when that instance is compiled). Types are inferred from arguments and from the expected
  type (`let`, parameter, field, result, the other arm); a bare literal makes an `i32`. Write the type when nrc says it
  cannot tell. A generic struct literal or `Type::new()` needs the expected type. No generic methods inside an `impl`,
  and no generic tuple structs.
- **`Option`, `Result`, `?`:** defined in the runtime. Methods: `is_some is_none is_ok is_err unwrap unwrap_or` (`unwrap`
  of nothing prints and exits 101). `?` returns `None` or the same error type: there is no `From` conversion.
  `Option<fn(..)>` stays a bare pointer and cannot be matched on.
- **Function pointers:** the types (`unsafe extern "efiapi" fn(..) -> T`, `Option<..>` of one) and calls, `(table.f)(a)` or
  through a local. Scalar arguments and results only, at most 8. A function's name cannot be used as a value yet.
- **Types:** `i8 i16 i32 i64 isize u8 u16 u32 u64 usize bool`, `*const T`, `*mut T`, `&T`, `&mut T` (references are plain pointers),
  `[T; N]` (also of structs, enums and tuples), structs, enums, tuples `(T, U)`, slices `&[T]` / `&mut [T]` (a fat pointer `{ptr, len}`), `()`/`!` as "no value". No
  floats or closures.
- **Expressions:** integer arithmetic with wrap-around at the type's width, comparisons (signed or unsigned by type), `&& || !`, `as`
  casts, `&x`, `*p`, `.field`, `a[i]` on arrays, struct literals, `[v; N]` and `[a, b, c]`, `size_of::<T>()`, byte strings
  `b"abc\0"` (a pointer to the bytes, always NUL-terminated; `.len()`, `.as_ptr()`), `'x'` and `b'x'` literals, `if`/`else` as
  expressions, blocks as values, `match` on integers, `bool` and enums (literals, `a | b`, `a..=b`, constants, `E::A`, `_`, a binding; for data enums `E::V(x, _, 3)`,
  `E::V { a, b: y, .. }`; patterns nest, e.g. `T::Num(V::Int(0..=9))`; arms may have `if` guards; bindings copy the payload, so write `match *self`, not `match self`;
  `|` only at the top level of an arm; no tuple or struct patterns),
  `if let P = e { } else { }` and `while let P = e { }`, `loop`, `while`,
  `for i in a..b` and `a..=b`, `for x in a` over an array (x is the element), `for x in &a`, `slice` or `.iter()` (x points at the
  element; `for &x` copies it), `break`, `continue`, `return`. Lifetimes (`&'static [u8]`) are accepted and ignored;
  `core::slice::from_raw_parts(ptr, len)` makes a slice.
- **Pointer methods:** `.add(n) .sub(n) .offset(n)` (scaled), `.is_null()`, `.as_ptr()` / `.as_mut_ptr()` on arrays, `.cast::<T>()`,
  `.wrapping_add/sub/mul`.
- **Tuples:** `(a, b)`, `t.0`, `let (x, _) = t;`, tuples as parameters and results; fields are laid out like a C struct (not
  reordered like rustc does, so `size_of` can differ). Patterns in `let` are flat: names and `_`.
- **Slices:** `&a[1..3]`, `&a[..n]`, `&a[i..]`, `&a[..=k]` on arrays, slices and raw pointers; `.len()`, `.is_empty()`, `.as_ptr()`,
  `s[i]` (not bounds-checked: there is no panic), `&mut s[..]`. A `&array`, `&mut array` or byte string is turned into a slice where
  a slice parameter or a declared `let` type expects one. No iterator adaptors (`enumerate`, `map`, ...).
- **Structs by value:** they can be passed and returned (the caller passes the address, the callee copies it; results come back
  through the hidden result pointer in `x8`); array and struct values are copied on assignment. Enum methods get a copy of the
  receiver (`&mut self` on an enum does not change the original).
- **Limits:** up to 8 arguments; an integer literal without a type is `i64` unless the context gives one.
- **Intrinsic (runtime only):** `__call(fn, a0, ..., a5)` is an indirect AAPCS64 call; the runtime reaches UEFI through it.

## Type checking
nrc checks that a value fits where it is used: `let`, assignment, operators, arguments, results, struct and enum fields (all must
be given), conditions, `if` and `match` arms, literal patterns. It also rejects a `match` that does not cover every value (enums
with their payloads, `bool`, bytes; guarded arms do not count), assigning to a variable declared without `mut`, using a variable
before it has a value, and integer literals that do not fit their type. `tests/errors/*.rs` are programs that rustc and nrc must both reject.

It is still far looser than rustc: there is no type inference (`let n = 1;` is "some integer" and fits every integer type), `()` and
`!` are one type, pointers and references are not told apart, arrays, slices and tuples are not compared. `mut` is checked for assignment only (not for `&mut x` or `&mut self` methods, nor
for writes through a `&T`), there is no borrow checking, and a value assigned inside `loop` counts as set after it.

## Bootstrap and tests
`tools/nrc/Makefile` builds three generations: stage 0 (rustc builds nrc), stage 1 (stage 0 compiles `src/main.rs`; the image runs
in the emulator `tests/emu.rs`, an ARM64/UEFI interpreter with a fake firmware), stage 2 (stage 1 compiles itself). Stage 1 and
stage 2 must be byte-identical: that fixed point is the self-hosting test. `tests/run.sh` compiles every `tests/cases/*.rs` with
stage 0 **and** with the self-built compiler (the two images must be identical), runs the image in the emulator and compares the
output and exit status with the same program built by rustc and run natively. On the VM the same check runs on Nova (see
[TESTING.md](TESTING.md)).

## Advent of Code
`tools/nrc/examples/aoc2025/` holds puzzle solutions used to find gaps in the compiler; its README lists them.

## Plan
The goal is a compiler for enough of Rust that Nova's own programs (`hello`, `calc`, ...) could one day be built on Nova.
Each stage ends with more of Nova's real source compiling.

| Stage | What | State |
|---|---|---|
| 1 | modules, crates, aggregate constants, function pointer calls: programs use `nova-sys` and call the kernel | **done** (checked against rustc's layout, run on the VM) |
| 2 | generics, `Option`, `Result`, `?` | **done** (checked against rustc) |
| 3 | `&str`, traits, the common `derive`s; integer and slice methods | **done** (`nova-game/src/view.rs` compiles unchanged) |
| 4 | `Vec`, `String`, `Drop` | **done** (drop order checked against rustc) |
| 5 | closures, iterators, format macros | **done**: `guard.rs` and `apps/hello` (with a stand-in `nova-rt`) compile unchanged; the coreutils do not yet |

Next: the real `nova-rt` and `nova-fs`, which the coreutils are built on.
