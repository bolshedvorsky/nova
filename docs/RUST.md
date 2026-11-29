# Rewriting Nova in Rust: plan

Status: **step 1 done** (toolchain installed: rustc 1.100.1, target `aarch64-unknown-uefi`; workspace `rust/` with `nova-sys`,
`nova-rt` and `rhello`; verified on the VM: PATH lookup, argv with quotes, heap, formatting, services v3, exit status).
Next: step 2 (`nova-tui` software console + `nc`). Build with `make rust` (also part of `make everything`).

## Approach: program by program, kernel last (not a big bang)
Nova is already split into separate `.efi` programs that talk to the kernel through the **services protocol**
(`nova/services.h`, a stable C ABI) and the UEFI protocols. That makes an incremental rewrite natural: a Rust
program and a C program are interchangeable from the outside, so at every step the OS boots, `make test` passes and
the VM checklist still works. The C code stays in place until its Rust replacement passes the same tests on the VM,
then the C is deleted in the same commit.

## Rules
1. **No third-party crates.** Same originality rule as the C code: only `core` (and `alloc`, with our own allocator)
   from the toolchain. The UEFI/services bindings are our own small crate. No `uefi`, `x86`, `spin`... crates.
2. **Same oracles.** The golden files in `tests/cases` and the PNG snapshots stay the regression oracle; Rust host tests
   (`cargo test`, plain `std` on the Mac against fake console/disk/screen like today) must reproduce them byte for byte.
3. **Verify on the VM** at each step, as today. Apps stay separate programs; the GUI stays a service.
4. **Commit as we go**; each step ends with the C replaced and the docs, diagrams and screenshots updated.

## Workspace layout (cargo workspace, target `aarch64-unknown-uefi`, `no_std`)
| crate | purpose | replaces |
|---|---|---|
| `nova-sys` | UEFI types/protocols, services protocol (all versions), GUI API structs, USB IO | `nova/uefi.h`, `services.h`, `gui.h`, `pointer.h` |
| `nova-rt` | entry point, panic handler (prints and exits), bump/pool allocator, `print!`, `fs`/`env`/`spawn` wrappers, logging macros | libc crt0 + the parts of libc programs really use |
| `nova-tui` | **software text console**: any resolution, own font, key queue, colours | `libs/tui` (and fixes "file manager must use the whole screen") |
| `nova-gui` | GUI client library, widgets | `libs/gui`, `src/gui/gfx.c` drawing |
| apps (`nc`, `edit`/`nano`, `cc`/`run`, `progman`, `clock`, `calc`, `terminal`, `logview`, `logwin`, games, tests) | one crate each, one `.efi` each | the C apps |
| `nova-kernel` | boot, shell/DOS layer, RAM store + disk, services, window manager, log ring | `src/` |

## Order
1. Toolchain + `nova-sys` + `nova-rt`; a Rust `hello.efi` and `probe` (smallest proofs: build, boot, services protocol, USB).
2. `nova-tui` as a software console, then port **`nc`** on it: first Rust app, and the file manager becomes full screen.
3. Editors (`edit`/`nano`), `logview`, `cc`/`run` (MiniC compiler core), `posixtest`-style conformance in Rust.
4. GUI clients: `clock`, `calc`, `terminal`, `progman`, `logwin`; games (Minesweeper, Realms) on `nova-gui`.
5. Kernel: services, disk/fs, shell, window manager, logging, boot. Last, because everything depends on it and it is
   the hardest to debug on a VM.
6. Remove `libs/libc` once nothing links it.

## Execution plan to finish the migration (owner asked to complete it)
Size to port (C lines): apps 3.8k (nc, edit/nano, cc/run, progman, clock, calc, terminal, logview, logwin), games 4.6k
(Realms, Minesweeper), examples/tests 1.4k, kernel + shell + fs + GUI service 4.5k, plus the libc (6.6k) which is dropped, not ported.
Each phase ends with `make test` green, the VM verified, docs/diagrams/screenshots updated, C deleted, everything pushed.

| Phase | Work (parallel agents, one worktree each) | Needs |
|---|---|---|
| 2 (running) | `nova-tui` software console, `nova-rt::fs`, `rnc` | - |
| 3 | A: editors `edit`/`nano` + `logview`. B: MiniC `cc`/`run` + test programs (`hello`, `probe`, `libctest`, `posixtest` equivalents). C: `nova-gui` client crate + `clock`, `calc`, `terminal`, `progman`, `logwin`. D: games (Realms, Minesweeper) | step 2 merged |
| 4 | Kernel skeleton crate `nova-kernel` (boot, console, services publishing, klog) booting beside the C kernel | nova-rt |
| 5 | Kernel parts in parallel: shell/DOS layer + command registry; RAM file store + disk + rescan; GUI service (window manager, compositor, coroutine tasks); display/input (tablet, modes) | skeleton |
| 6 | Swap `BOOTAA64.EFI` to the Rust kernel, delete C kernel, libc, libs/tui/gui; release `v2` | all |

Verification rule per swap: the Rust program is installed under its `r` name next to the C one; after the VM check it takes
the final name and the C source is deleted in the same commit.

## What stays C (and why)
- **Doom** (doomgeneric + Freedoom): third-party C by nature. It stays a C program using a small C shim for the services
  protocol; the Rust OS runs it unchanged.
- **Quine** (`quine/`): our own self-hosting C compiler. It stays in C on purpose: it compiles itself (a byte-identical
  fixed point), and that property is its test. Rust programs and Quine-compiled programs run side by side.
- **Windows-ABI stack probe stub** and a few lines of assembly (coroutine switch, setjmp layout) stay as `global_asm!`.

## Risks and answers
- **`aarch64-unknown-uefi` is a Tier 2 target**: prebuilt `core`/`alloc`, no `std`. Fine for us.
- **Floating point / SIMD in firmware context**: UEFI allows it on AArch64; verify early with a Rust `hello`.
- **Panics and unwinding**: `panic = "abort"`, handler logs and exits with a code; no unwinding tables.
- **Build time/CI**: cargo + `lld` (rust-lld ships with the toolchain), Makefile keeps `make`, `make test`, `make everything` as the entry points.
- **Two languages during the migration**: services protocol versions stay append-only; Rust and C share one definition
  source until C is gone (`nova-sys` is checked against `services.h` by a test).

## Done: what step 1 proved
`rust/nova-sys` (own UEFI + services bindings), `rust/nova-rt` (entry macro `nova_main!`, pool allocator, `print!`, panic handler
that returns to the shell with status 101, argv parsing, `services()`, `cwd()`, `ms()`), `rust/apps/rhello` (20 KB `.efi`).
Screenshot: `docs/screenshots/v0.5.64-13-rust-hello.png`.

## What the owner needed to do (done)
Install the toolchain (a few minutes, no sudo):
```
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
rustup target add aarch64-unknown-uefi
```
Then say so and I start with step 1 and 2.
