# Rewriting Nova in Rust: plan

Status: **step 1 done** (toolchain installed: rustc 1.100.1, target `aarch64-unknown-uefi`; workspace `rust/` with `nova-sys`,
`nova-rt` and `rhello`; verified on the VM: PATH lookup, argv with quotes, heap, formatting, services v3, exit status).
**Step 2 built and host-tested, waiting for the owner's VM check**: `nova-tui` (software console), `nova-fs` (file API traits),
`nova-rt::fs` (firmware files) and `rnc` (the file manager in Rust, `rnc.efi`, next to the C `nc.efi`; the swap is a rename
once the VM checklist in [TESTING.md](TESTING.md) passes). **Step 3B built and host-tested** (MiniC `rcc`/`rrun`, `rprobe`, `rgopmodes`, `rsystest`; see below), VM check pending. Build with `make rust` (also part of
once the VM checklist in [TESTING.md](TESTING.md) passes). **Phase 3A (editors `redit`/`rnano`, `rlogview`, console polish) built and host-tested, waiting for the VM check.** Next: the rest of step 3. Build with `make rust` (also part of
`make everything`); host tests with `make test` (or `make rust-test`).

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
| `nova-fs` | `Fs` / `Spawn` traits, path helpers, a std-backed `StdFs` for host tests (feature `std`) | the POSIX calls programs used |
| `nova-tui` | **software text console**: any resolution, own font, key queue, colours (see [TUI.md](TUI.md)) | `libs/tui` (and fixes "file manager must use the whole screen") |
| `rnc-core` + `apps/rnc` | the file manager logic (generic over screen, `Fs`, `Spawn`) and the `rnc.efi` program | `apps/nc` (kept until the VM check) |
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

## Done: phase 3A (editors, log viewer, console polish; built and host-tested, waiting for the VM check)
- `redit-core` + `apps/redit` (`redit.efi` blue keys, `rnano.efi` nano keys, two tiny mains around one core): port of `apps/edit`:
  undo/redo operation log with merging, cut/paste buffer, search/replace, go to line, read file, save / save as with the overwrite
  question, help, status messages, new file created only by its first save, 256 KB limit, Windows-style paths, case-insensitive
  names. The viewport follows `Console::size()` (the C editor stopped at 200 columns). Host tests (`rust/redit-core/tests`) replay
  all scripted C sessions on real temp dirs and compare with `edit.expected`, `edit_posix.expected`, `edit_case.expected`
  **byte for byte** (no differences), plus 14 behaviour tests (1920x1200 grid, line numbers, find wrap, replace, undo limits,
  size limit, text-console fallback...).
- `rlogview-core` + `apps/rlogview` (`rlogview.efi`): port of `apps/logview` + `libs/logmodel` over a `LogSource` trait; the app
  uses `nova_rt::log` (safe wrappers of the services v4 calls). `nova-sys::Services` now has `log_write/read/get_level/set_level/
  facility/clear` (append-only, version 4) and `LogEntry`; a test checks version, function order and record layout against
  `libs/libc/include/nova/services.h`. Golden: `logview.expected`.
- `nova-tui` polish: cells are 6x9 units (one unit of line leading, box/block glyphs fill the whole cell so lines join), grids at
  1920x1200 = 160x66 (was 160x75), 1280x800 = 106x44, 800x600 = 66x33, 4K = 213x80; the grid is centred and the remainder blank,
  so the last row is always inside the framebuffer. New test hooks: `<idle>`, `<dumpc>`, Ctrl-\ / Ctrl-_ keys, a shared output sink.
  Golden dumps did not change: the host harnesses use screens sized for 100x30 cells (1200x540 px instead of 1200x480).

### Differences from the C versions (deliberate)
- Full width: the C programs left the last screen column free (writing it scrolled the firmware console); `rlogview`'s bars and
  rows use every column. Only one golden line is affected (the "not found: ..." header is one character longer), so the logview
  golden test cuts dump rows to the C width of 99 before comparing, and says so.
- The editors and the viewer are told about errors through an `Exit { status, message }` and the program prints the message after
  the screen is given back (the C editor printed before taking the screen); the text is the same.
- No `NLOG_*` log lines from the editors yet (a follow-up through `nova_rt::log::write`).
- `rlogview` polls with a 50 ms firmware stall instead of `usleep`.

## Done: what step 2 built (waiting for the VM check)
- `nova-tui`: character grid drawn on the GOP framebuffer, glyph scale 1..4 from the screen height (1920x1200 = 160x75 cells of
  12x16 px, 1280x800 = 106x50, 800x600 = 66x37, 4K = 213x90), own 5x7 font table plus procedural box/block/arrow glyphs,
  EDK2 palette, shadow grid with one Blt per run of changed cells, inverse-video cursor, `suspend`/`resume` for handing the
  screen to child programs, restore on exit, firmware text console fallback without GOP. Details in [TUI.md](TUI.md).
- `nova-fs`: the traits that let one program run on firmware files and on a Mac temp directory.
- `nova-rt::fs`: `UefiFs` (Simple File System: fresh handle per listing, `\` paths on the wire, create/truncate/delete/rename/mkdir,
  `disk_rescan` after changes) and `UefiSpawn` (`spawn`, `run_command` of the services protocol, PATH lookup).
- `rnc`: port of `apps/nc`. Host tests (`rust/rnc-core/tests`) replay all 15 scripted C sessions on real temp directories and
  compare them with `tests/cases/nc.expected` and `nc_case.expected` **byte for byte** at the same 100x30 screen, plus 20 more
  scenarios (grid sizes, tree copy/move, `..`, 512 cap, big files, editor round trip, text fallback...).
- Unsafe code is confined to `nova-sys`, `nova-rt` (`fs`, startup) and `nova-tui::uefi`.
- Not on the VM yet: the UEFI backends (GOP Blt, ConIn, file protocol, services calls) can only be exercised there.

### Differences from the C `nc` (all deliberate)
- The panels, lists, viewer and bars scale with the whole grid (the C program capped the width at 200 and used the firmware grid).
- The selection is clamped to the list on every key (the C program let `sel` go to -1 / n between rebuilds and read outside the
  array).
- A name longer than the column is cut and padded with spaces (the C one left a stray `.` where its string terminator was).
- Non-ASCII characters in names are passed to the console, which draws `?` for glyphs it lacks (C: `.` per byte).
- Copy/move/delete use the entry data of the directory listing (size, directory flag) instead of a `stat` per entry.
- `rename` onto an existing name is refused by `StdFs` like on FAT; the case-only rename path therefore also runs on a
  case-sensitive host (the C `nc_case` tests were skipped there).

## Done: phase 3B (MiniC compiler/VM and the system test programs), waiting for the VM check
- `rcc-core` (library) + `apps/rcc` (`rcc.efi` compiles, `rrun.efi` compiles and runs; two bins around one lib): a line-by-line port
  of `apps/cc/cc.c` (lexer, single-pass compiler, VM, MiniC prelude) and `ccmain.c` (driver). Generic over a `Host` trait (the
  console hooks of `cc.h`) and `nova_fs::Fs`. On the VM the host is `PlatformHost<UefiPlatform>`: text through the firmware console
  (colours kept: errors light red, colour restored), keys through ConIn (`poll_raw` for the Ctrl-C/Esc check, which keeps other
  keys for `getchar`; function keys ignored, Enter becomes `\n`), files through `nova-rt::fs`, milestones to the kernel log.
- Oracles reproduced as `cargo test -p rcc-core`: compiler cases a-e (output + `[exit N]`, byte for byte against
  `tests/cases/{a..e}.expected`) and all 19 `cc`/`run` sessions of `tests/run_cc_tests.sh` against `tests/cases/cc.expected`
  (including `ok: 516 instructions`, so the code generation is identical). 12 more tests: colours, faults, interruption, limits.
- `rprobe`, `rgopmodes`: ports of `examples/probe.c` / `gopmodes.c` on new `nova-sys` structs (USB IO, absolute/simple pointer,
  typed GOP `query_mode`/`set_mode` and `connect_controller`) and `nova-rt::devices` (all the firmware calls); the printed lines
  are pure functions in `rdiag-core` (unit-tested against the C printf formats).
- `rsystest` (`rsystest-core` + `apps/rsystest`): the Rust runtime's conformance test: 13 groups (allocator, formatting,
  collections, argv, services context/env, `run_command`, `spawn` of `/apps/rhello`, kernel log, pointer/clock, files x4). It
  runs against the traits `Sys` (services protocol) and `Fs`; the host test plugs in `StdFs` + a fake kernel (176 checks).
- Also: `nova-sys` services struct v4 (log functions, `LogEntry`) and `nova-rt::svc` (safe wrappers of every services call),
  `nova_fs::args::parse_args` (the argv rule, shared by `nova-rt` and tested on the host).

### Differences from the C `cc`/`run` (deliberate)
- Expression/statement nesting deeper than 150 levels is the compile error `nested too deeply` (the C compiler overflowed the stack).
- All VM memory accesses are checked: a program that overwrites its own return address gets `bad memory access` or `corrupt
  bytecode` instead of undefined behaviour. Integer arithmetic wraps (no C undefined behaviour).
- Output bytes are sent to the console in lines (buffered, flushed before colour changes, key waits and the interruption check).
- A source file over 4 MB prints `file too large` (same as C); `rcc` with a directory name is "no such file".
- The kernel log lines are written without the program-name prefix the C library adds (`cc: ...` is already in the text).

## What the owner needed to do (done)
Install the toolchain (a few minutes, no sudo):
```
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
rustup target add aarch64-unknown-uefi
```
Then say so and I start with step 1 and 2.
