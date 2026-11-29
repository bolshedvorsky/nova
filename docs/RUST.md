# Rewriting Nova in Rust: plan

Status: **step 1 done** (toolchain installed: rustc 1.100.1, target `aarch64-unknown-uefi`; workspace `rust/` with `nova-sys`,
`nova-rt` and `rhello`; verified on the VM: PATH lookup, argv with quotes, heap, formatting, services v3, exit status).
**Step 2 built and host-tested, waiting for the owner's VM check**: `nova-tui` (software console), `nova-fs` (file API traits),
`nova-rt::fs` (firmware files) and `rnc` (the file manager in Rust, `rnc.efi`, next to the C `nc.efi`; the swap is a rename
once the VM checklist in [TESTING.md](TESTING.md) passes). **Phase 3C (GUI clients) built and host-tested, waiting for the VM check**: `nova-gui`, `nova-clients`, `rclock`, `rcalc`, `rterminal`, `rlogwin`, `rprogman` (see below). Next: the other phase 3 parts, then phase 4. Build with `make rust` (also part of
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

## Done: phase 3C, the GUI client library and the desktop clients (waiting for the VM check)
Crates: `nova-sys::gui` (the `NovaGui` table, events, surfaces and the services v4 log record, exact C layout, checked against
`gui.h`/`services.h` by `rust/nova-gui/tests/abi.rs`), `nova-gui` (traits `Gui`, `Host`, `LogSource`; `Event` enum; `Surface`
trait with the clipped primitives and the 5x7 text of `gfx.c`, font shared from `nova-tui`; `Look`: bevels, buttons, sunken
fields, frames, system/min/max gadgets, the 12 program icons, the pointer; `UefiGui`/`UefiHost`/`UefiLog` backends where all
`unsafe` lives; `FakeGui`/`FakeHost`/`FakeLog` with real pixel buffers for host tests), `nova-clients` (the five clients as
libraries generic over those traits, shared `Client` trait and run loop) and one thin program crate each:
`rclock.efi`, `rcalc.efi`, `rterminal.efi`, `rlogwin.efi`, `rprogman.efi` (19-66 KB).
- **Oracle**: `rust/nova-clients/tests/reference/` builds the C clients (`apps/*.c`, `src/gui/gfx.c`) with the host compiler for
  fixed states and prints FNV-1a hashes of their surfaces (`gen.sh` -> `c_hashes.txt`, committed). The Rust tests render the same
  states and require **identical hashes**: 6 clock faces, 7 calculator states, 12 Program Manager desktops (menus, dialogs, tile,
  clicks), 7 terminal states (editing, scrollback, wrap, resize), 7 log console states. All match bit for bit.
- **Scenarios**: the C scripts `gui_menu`, `gui_ini`, `gui_look`, `gui_term` are replayed (same token language) and compared with the
  golden files (state blocks, `|` text grids, console commands); calculator cases of `gui_calc` (mouse and keys), clock times of
  `gui_clock`; launching, `!` prefix for games, double-click timing, minimise/maximise/drag, dialogs, log filters/follow/clear.
- `make test` runs 101 Rust tests in total (nova-gui 10, nova-clients 40, plus steps 1-2).
- **Launch names**: `@clock`, `@calc`, `@terminal`, `@logwin` resolve to `/apps/<name>` (service tries `.efi`). The built-in default
  desktop is an ini text (`nova_clients::ini::DEFAULT_INI`) with a `[Launch]` table; `/progman.ini` may contain
  `[Launch]` `clock=rclock` (any `name=program`) to start the Rust twins; nothing changes by default.

### Differences from the C clients (all deliberate or unavoidable)
- Program Manager defers commands chosen inside an event until the event is handled (needs the GUI object); the order of effects is the same.
- The Run dialog caret blinks from the service clock on every wake-up (C used the time of the last event, so it froze without input).
- Terminal: `cd` checks the directory through the file protocol (`Host::is_dir`) and resolves `.`/`..`; the C one used libc `chdir`.
  Output bytes > 126 print `?` (as C). The terminal needs the 32 KiB capture buffer per command (heap, not static).
- Log Console: its own model (`logmodel.rs`, no shared code with the Rust log viewer); `Esc` closes like C; tick polls every 200 ms.
- Windows have no fixed arrays (groups still limited to 14 windows and 16 items per group, captions 27 and commands 79 characters, as C).
- Calculator uses `f64` formatting as the C code (12 digits, at most 8 decimals); the display text is identical for all tested inputs.

### Limits
- Only the pieces that talk to the kernel (`UefiGui`, `UefiHost`, `UefiLog`, RTC read) are not host-testable: VM checklist in TESTING.md.
- The kernel service is still C; a Rust client cannot be tested against the real window manager on the host.

## What the owner needed to do (done)
Install the toolchain (a few minutes, no sudo):
```
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
rustup target add aarch64-unknown-uefi
```
Then say so and I start with step 1 and 2.
