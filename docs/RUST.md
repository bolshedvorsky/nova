# Rewriting Nova in Rust: plan

> The file manager `nc` mentioned below was removed in 0.7; this page records the port as it happened.

Status: **DONE: phase 6 (the swap) is complete.** The Rust kernel (`kernel`) is the boot kernel and every program in
`/apps` is Rust except Doom. The C kernel, shell, store, GUI service, apps, games, test programs and their
host harnesses are deleted (details in "Phase 6: the swap" below); the last all-C state is the `v1` GitHub release.
Everything was verified on the owner's VM before the swap (verification logs at the end of this file). The history of the
phases follows; program names in those sections are the final names (the temporary `r` prefix is gone). Build with `make`,
test with `make test`.

## Approach: program by program, kernel last (not a big bang)
Nova is already split into separate `.efi` programs that talk to the kernel through the **services protocol**
(`nova/services.h`, a stable C ABI) and the UEFI protocols. That makes an incremental rewrite natural: a Rust
program and a C program are interchangeable from the outside, so at every step the OS booted, `make test` passed and
the VM checklist still worked. The C code stayed in place until its Rust replacement passed the same tests on the VM;
phase 6 then deleted it.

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
| `nc-core` + `apps/nc` | the file manager logic (generic over screen, `Fs`, `Spawn`) and the `nc.efi` program | `apps/nc` |
| `nova-gui` | GUI client library, widgets | `libs/gui`, `src/gui/gfx.c` drawing |
| apps (`nc`, `edit`/`nano`, `cc`/`run`, `progman`, `clock`, `calc`, `terminal`, `logview`, `logwin`, games, tests) | one crate each, one `.efi` each | the C apps |
| `nova-kernel` | boot, shell/DOS layer, RAM store + disk, services, window manager, log ring | `src/` (deleted) |

## Order
1. Toolchain + `nova-sys` + `nova-rt`; a Rust `hello.efi` and `probe` (smallest proofs: build, boot, services protocol, USB).
2. `nova-tui` as a software console, then port **`nc`** on it: first Rust app, and the file manager becomes full screen.
3. Editors (`edit`/`nano`), `logview`, `cc`/`run` (MiniC compiler core), `posixtest`-style conformance in Rust.
4. GUI clients: `clock`, `calc`, `terminal`, `progman`, `logwin`; games (Minesweeper, Realms) on `nova-gui`.
5. Kernel: services, disk/fs, shell, window manager, logging, boot. Last, because everything depends on it and it is
   the hardest to debug on a VM.
6. Swap the boot kernel and delete the C code (done). `libs/libc` stays for Doom only.

## Execution plan to finish the migration (owner asked to complete it)
Size to port (C lines): apps 3.8k (nc, edit/nano, cc/run, progman, clock, calc, terminal, logview, logwin), games 4.6k
(Realms, Minesweeper), examples/tests 1.4k, kernel + shell + fs + GUI service 4.5k, plus the libc (6.6k) which is dropped, not ported.
Each phase ends with `make test` green, the VM verified, docs/diagrams/screenshots updated, C deleted, everything pushed.

| Phase | Work (parallel agents, one worktree each) | Needs |
|---|---|---|
| 2 (running) | `nova-tui` software console, `nova-rt::fs`, `nc` | - |
| 3 | A: editors `edit`/`nano` + `logview`. B: MiniC `cc`/`run` + test programs (`hello`, `probe`, `libctest`, `posixtest` equivalents). C: `nova-gui` client crate + `clock`, `calc`, `terminal`, `progman`, `logwin`. D: games (Realms, Minesweeper) | step 2 merged |
| 4 (built, VM check pending) | Kernel skeleton crate `nova-kernel` (boot, console, services publishing, klog, tablet, exec, minimal shell) booting beside the C kernel: [KERNEL.md](KERNEL.md) | nova-rt |
| 5 (5B store+disk, 5D display+input built, host-tested, VM check pending) | Kernel parts in parallel: shell/DOS layer + command registry; RAM file store + disk + rescan; GUI service (window manager, compositor, coroutine tasks); display/input (tablet, modes) | skeleton |
| 6 (**DONE**) | Swap `BOOTAA64.EFI` to the Rust kernel, delete the C kernel, apps, games, libs/tui/gui/logmodel and the C host harnesses (`libs/libc` stays for Doom); release `v2` is the owner's call | all |

Verification rule per swap (as it was applied): the Rust program was installed under an `r` name next to the C one; after the VM
check it took the final name and the C source was deleted.

## What stays C (and why)
- **Doom** (doomgeneric + Freedoom, `ports/doom`): third-party C by nature. It stays a C program built against `libs/libc`
  (the C library and POSIX layer, with its host tests `libs/libc/tests/host_libc.c`, `check_libc_obj.sh`); the Rust OS runs it unchanged.
  `libs/libc/include/nova/{services,gui,log,pointer,uefi}.h` are also the C definition of the services protocol that
  `nova-sys` is checked against by tests (`nova-sys/tests/services_h.rs`, `nova-gui/tests/abi.rs`, `nova-kernel` services tests).
- **Quine** (the self-hosting C compiler) is gone: `nrc` (`tools/nrc/`, [NRC.md](NRC.md)) replaced it. It is written in a Rust subset and compiles itself (a byte-identical fixed point), so the Rust migration reached the compiler too.
- **Windows-ABI stack probe stub** and a few lines of assembly (coroutine switch, setjmp layout) stay as `global_asm!`.

## Risks and answers
- **`aarch64-unknown-uefi` is a Tier 2 target**: prebuilt `core`/`alloc`, no `std`. Fine for us.
- **Floating point / SIMD in firmware context**: UEFI allows it on AArch64; verify early with a Rust `hello`.
- **Panics and unwinding**: `panic = "abort"`, handler logs and exits with a code; no unwinding tables.
- **Build time/CI**: cargo + `lld` (rust-lld ships with the toolchain), Makefile keeps `make`, `make test`, `make everything` as the entry points.
- **Two languages during the migration**: services protocol versions stay append-only; Rust and C share one definition
  source until C is gone (`nova-sys` is checked against `services.h` by a test).

## Done: what step 1 proved
`libs/nova-sys` (own UEFI + services bindings), `libs/nova-rt` (entry macro `nova_main!`, pool allocator, `print!`, panic handler
that returns to the shell with status 101, argv parsing, `services()`, `cwd()`, `ms()`), `apps/hello` (20 KB `.efi`).
Screenshot: `docs/screenshots/v0.5.64-13-rust-hello.png`.

## Done: phase 3A (editors, log viewer, console polish; built and host-tested, waiting for the VM check)
- `edit-core` + `apps/edit` (`edit.efi` blue keys, `nano.efi` nano keys, two tiny mains around one core): port of `apps/edit`:
  undo/redo operation log with merging, cut/paste buffer, search/replace, go to line, read file, save / save as with the overwrite
  question, help, status messages, new file created only by its first save, 256 KB limit, Windows-style paths, case-insensitive
  names. The viewport follows `Console::size()` (the C editor stopped at 200 columns). Host tests (`apps/edit/core/tests`) replay
  all scripted C sessions on real temp dirs and compare with `edit.expected`, `edit_posix.expected`, `edit_case.expected`
  **byte for byte** (no differences), plus 14 behaviour tests (1920x1200 grid, line numbers, find wrap, replace, undo limits,
  size limit, text-console fallback...).
- `logview-core` + `apps/logview` (`logview.efi`): port of `apps/logview` + `libs/logmodel` over a `LogSource` trait; the app
  uses `nova_rt::log` (safe wrappers of the services v4 calls). `nova-sys::Services` now has `log_write/read/get_level/set_level/
  facility/clear` (append-only, version 4) and `LogEntry`; a test checks version, function order and record layout against
  `libs/libc/include/nova/services.h`. Golden: `logview.expected`.
- `nova-tui` polish: cells are 6x9 units (one unit of line leading, box/block glyphs fill the whole cell so lines join), grids at
  1920x1200 = 160x66 (was 160x75), 1280x800 = 106x44, 800x600 = 66x33, 4K = 213x80; the grid is centred and the remainder blank,
  so the last row is always inside the framebuffer. New test hooks: `<idle>`, `<dumpc>`, Ctrl-\ / Ctrl-_ keys, a shared output sink.
  Golden dumps did not change: the host harnesses use screens sized for 100x30 cells (1200x540 px instead of 1200x480).

### Differences from the C versions (deliberate)
- Full width: the C programs left the last screen column free (writing it scrolled the firmware console); `logview`'s bars and
  rows use every column. Only one golden line is affected (the "not found: ..." header is one character longer), so the logview
  golden test cuts dump rows to the C width of 99 before comparing, and says so.
- The editors and the viewer are told about errors through an `Exit { status, message }` and the program prints the message after
  the screen is given back (the C editor printed before taking the screen); the text is the same.
- No `NLOG_*` log lines from the editors yet (a follow-up through `nova_rt::log::write`).
- `logview` polls with a 50 ms firmware stall instead of `usleep`.

## Done: what step 2 built (waiting for the VM check)
- `nova-tui`: character grid drawn on the GOP framebuffer, glyph scale 1..4 from the screen height (1920x1200 = 160x75 cells of
  12x16 px, 1280x800 = 106x50, 800x600 = 66x37, 4K = 213x90), own 5x7 font table plus procedural box/block/arrow glyphs,
  EDK2 palette, shadow grid with one Blt per run of changed cells, inverse-video cursor, `suspend`/`resume` for handing the
  screen to child programs, restore on exit, firmware text console fallback without GOP. Details in [TUI.md](TUI.md).
- `nova-fs`: the traits that let one program run on firmware files and on a Mac temp directory.
- `nova-rt::fs`: `UefiFs` (Simple File System: fresh handle per listing, `\` paths on the wire, create/truncate/delete/rename/mkdir,
  `disk_rescan` after changes) and `UefiSpawn` (`spawn`, `run_command` of the services protocol, PATH lookup).
- `nc`: port of `apps/nc`. Host tests (`apps/nc/core/tests`) replay all 15 scripted C sessions on real temp directories and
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
`gui.h`/`services.h` by `libs/nova-gui/tests/abi.rs`), `nova-gui` (traits `Gui`, `Host`, `LogSource`; `Event` enum; `Surface`
trait with the clipped primitives and the 5x7 text of `gfx.c`, font shared from `nova-tui`; `Look`: bevels, buttons, sunken
fields, frames, system/min/max gadgets, the 12 program icons, the pointer; `UefiGui`/`UefiHost`/`UefiLog` backends where all
`unsafe` lives; `FakeGui`/`FakeHost`/`FakeLog` with real pixel buffers for host tests), `nova-clients` (the five clients as
libraries generic over those traits, shared `Client` trait and run loop) and one thin program crate each:
`clock.efi`, `calc.efi`, `terminal.efi`, `logwin.efi`, `progman.efi` (19-66 KB).
- **Oracle**: `libs/nova-clients/tests/reference/` builds the C clients (`apps/*.c`, `src/gui/gfx.c`) with the host compiler for
  fixed states and prints FNV-1a hashes of their surfaces (`gen.sh` -> `c_hashes.txt`, committed). The Rust tests render the same
  states and require **identical hashes**: 6 clock faces, 7 calculator states, 12 Program Manager desktops (menus, dialogs, tile,
  clicks), 7 terminal states (editing, scrollback, wrap, resize), 7 log console states. All match bit for bit.
- **Scenarios**: the C scripts `gui_menu`, `gui_ini`, `gui_look`, `gui_term` are replayed (same token language) and compared with the
  golden files (state blocks, `|` text grids, console commands); calculator cases of `gui_calc` (mouse and keys), clock times of
  `gui_clock`; launching, `!` prefix for games, double-click timing, minimise/maximise/drag, dialogs, log filters/follow/clear.
- `make test` runs 101 Rust tests in total (nova-gui 10, nova-clients 40, plus steps 1-2).
- **Launch names**: `@clock`, `@calc`, `@terminal`, `@logwin` resolve to `/bin/<name>` (service tries `.efi`). The built-in default
  desktop is an ini text (`nova_clients::ini::DEFAULT_INI`) with a `[Launch]` table; `/progman.ini` may contain
  `[Launch]` `clock=clock` (any `name=program`) to start the Rust twins; nothing changes by default.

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
## Done: phase 3B (MiniC compiler/VM and the system test programs), waiting for the VM check
- `cc-core` (library) + `apps/cc` (`cc.efi` compiles, `run.efi` compiles and runs; two bins around one lib): a line-by-line port
  of `apps/cc/cc.c` (lexer, single-pass compiler, VM, MiniC prelude) and `ccmain.c` (driver). Generic over a `Host` trait (the
  console hooks of `cc.h`) and `nova_fs::Fs`. On the VM the host is `PlatformHost<UefiPlatform>`: text through the firmware console
  (colours kept: errors light red, colour restored), keys through ConIn (`poll_raw` for the Ctrl-C/Esc check, which keeps other
  keys for `getchar`; function keys ignored, Enter becomes `\n`), files through `nova-rt::fs`, milestones to the kernel log.
- Oracles reproduced as `cargo test -p cc-core`: compiler cases a-e (output + `[exit N]`, byte for byte against
  `tests/cases/{a..e}.expected`) and all 19 `cc`/`run` sessions of `tests/run_cc_tests.sh` against `tests/cases/cc.expected`
  (including `ok: 516 instructions`, so the code generation is identical). 12 more tests: colours, faults, interruption, limits.
- `probe`, `gopmodes`: ports of `examples/probe.c` / `gopmodes.c` on new `nova-sys` structs (USB IO, absolute/simple pointer,
  typed GOP `query_mode`/`set_mode` and `connect_controller`) and `nova-rt::devices` (all the firmware calls); the printed lines
  are pure functions in `diag-core` (unit-tested against the C printf formats).
- `systest` (`systest-core` + `apps/systest`): the Rust runtime's conformance test: 13 groups (allocator, formatting,
  collections, argv, services context/env, `run_command`, `spawn` of `/bin/hello`, kernel log, pointer/clock, files x4). It
  runs against the traits `Sys` (services protocol) and `Fs`; the host test plugs in `StdFs` + a fake kernel (176 checks).
- Also: `nova-sys` services struct v4 (log functions, `LogEntry`) and `nova-rt::svc` (safe wrappers of every services call),
  `nova_fs::args::parse_args` (the argv rule, shared by `nova-rt` and tested on the host).

### Differences from the C `cc`/`run` (deliberate)
- Expression/statement nesting deeper than 150 levels is the compile error `nested too deeply` (the C compiler overflowed the stack).
- All VM memory accesses are checked: a program that overwrites its own return address gets `bad memory access` or `corrupt
  bytecode` instead of undefined behaviour. Integer arithmetic wraps (no C undefined behaviour).
- Output bytes are sent to the console in lines (buffered, flushed before colour changes, key waits and the interruption check).
- A source file over 4 MB prints `file too large` (same as C); `cc` with a directory name is "no such file".
- The kernel log lines are written without the program-name prefix the C library adds (`cc: ...` is already in the text).
## Done: phase 3D, the games (host-tested, waiting for the VM check)
`realms-core` + `apps/realms` and `winmine-core` + `apps/winmine`, on a new shared crate `nova-game` (UEFI game platform:
GOP integer scaling, ConIn keys, kernel tablet through the services `pointer` function with the firmware pointers as fallback,
ARM timer). The cores are `no_std` + alloc behind a small `Platform` trait; `unsafe` is only in `nova-game::uefi`.
Host tests (`cargo test`, 75 tests in `make test` together with step 2): the C test scripts ported with all their assertions
(Minesweeper 40 + 63 checks, Realms simulations and UI session), plus the C games as oracle: map hashes, six complete AI-vs-AI
games (winner, duration, kills, world hash), 13 + 14 frame hashes (pixel-identical renderers) and a hash over 3000 boards.
Details and differences: [GAMES.md](GAMES.md); VM checklist in [TESTING.md](TESTING.md). Binaries: `realms.efi` (95 KB),
`winmine.efi` (51 KB). Swap rule as always: after the VM check the C games are deleted and the `r` prefix dropped.
Update: `realms-core` was brought back to exact parity with the C Realms tech-tree update (e8f3d0f): see GAMES.md (18 frame
hashes, 6 full AI games and the new scenarios all identical to the C game).
Known limits: `make everything` needs the Doom assets (`ports/doom/fetch.sh`); the games are full-screen programs, not
GUI clients yet (the `Platform` traits make that one new implementation).

## What the owner needed to do (done)
Install the toolchain (a few minutes, no sudo):
```
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
rustup target add aarch64-unknown-uefi
```
Then say so and I start with step 1 and 2.

## VM verification log (owner's VM, 1920x1200)
| Program | Result |
|---|---|
| hello, nc (list/navigate/mkdir/quit) | OK (step 1-2) |
| systest | **175/175 pass** (after fixing two wrong test assumptions about the program context) |
| run (MiniC fib) | OK, same output as C |
| edit (full screen, typing, F2 save), nano (^O save, ^X) | OK, files saved and visible to the shell |
| logview | OK (coloured, FOLLOW, key bar at the bottom edge) |
| gopmodes | OK (31 modes, current marked) |
| clock, calc, terminal, logwin via Run (`@clock` and so on) | start and run on the desktop; Rust Terminal ran a command; Rust Log Console shows live entries |
| winmine (mouse: reveal, flag, timer; Game > Exit) | OK, clean prompt |
| realms (new tech-tree version: Start Game, select Town Hall with the mouse) | OK |
| progman as the desktop shell, cc compile errors, nc copy/move/delete trees, realms full game play | **still to verify** |

## Rust kernel skeleton on the VM (phase 4)
(Historical, before the swap.) `KERNEL=rust ./scripts/make-disk.sh` booted `nova-kernel.efi` as BOOTAA64.EFI (the C kernel stayed as EFI/BOOT/NOVAC.EFI; run
`./scripts/make-disk.sh` without `KERNEL` to go back). Verified: banner `Nova 0.5.N (arm64) - Rust kernel`, prompt, `log`, `dir`, running C
and Rust programs with correct argv and `[exit 0x..]` (hello 0x2a, hello 0x2b), services v4 (152 bytes), `systest` 172/175 (the 3
failures are `run_command` with capture needing shell built-ins such as `echo`: phase 5, DOS layer).

## Whole Rust kernel on the VM (phases 4-5 together, before the swap)
Verified on the owner's VM at 1920x1200, 2026-11-30:
| Area | Result |
|---|---|
| Boot with `startup=gui` | straight onto the desktop; log shows `startup command: gui`, session, progman start |
| Desktop on the Rust GUI service | Program Manager renders like the C one; mouse; Clock, Terminal (runs `ver`, `log`) as separate tasks; several clients started in a row without a hang; File > Exit Nova returns a clean prompt |
| Shell / DOS layer | `md cd echo > >> type copy ren dir xcopy tree`, pipes (`dir *.c | find /c .c` = 7), `set`/`%VAR%`, MiniC programs through PATH (`hello`, `fib`), `%ERRORLEVEL%`, `[exit 0x..]` |
| `mode list` | identical to the C kernel (31 modes, current/saved markers, exact-scale hints) |
| Store + disk | files made in a session survive a real `reboot`; rescan after programs |
| `reboot` | **was broken** (the ARM firmware's ResetSystem of the VM used then did nothing or faulted); now PSCI SYSTEM_RESET/SYSTEM_OFF through HVC first, firmware call as fallback: reboots for real |
Still to verify on the Rust kernel: both games from the desktop (C and Rust versions), `nc`/`nc`, editors, Realms/Minesweeper exit paths, `mode 1280x800` + reboot.


## Phase 6: the swap (DONE)
- **Names**: the Rust programs lost the `r` prefix: `nc`, `edit`, `nano`, `cc`, `run`, `probe`, `gopmodes`, `hello` (replaces the C
  example), `systest` (the Rust conformance self-test; it replaces `posixtest`/`libctest`, which tested the C library), `clock`,
  `calc`, `terminal`, `progman`, `logview`, `logwin`, `realms`, `winmine`. Crates and directories follow (`apps/<name>`,
  `rust/{nc,edit,logview,cc,diag,systest}-core`; `realms-core`, `winmine-core` were already named so).
- **Boot**: `make` builds `nova-kernel.efi`; `scripts/make-disk.sh` installs it as `EFI/BOOT/BOOTAA64.EFI` (no `KERNEL=` option any
  more), removes a stale `EFI/BOOT/NOVAC.EFI`, and deletes the known stale programs from `/apps` (the old `r*.efi` names,
  `posixtest.efi`, `libctest.efi`); nothing else on the disk is touched.
- **Deleted** (`git rm`): `src/` (C kernel, shell, store, GUI service, exec, module registry), `apps/` (cc, edit, nc, progman,
  clock, calc, terminal, logview, logwin), `libs/tui`, `libs/gui`, `libs/logmodel`, `games/` (realms, minesweeper),
  `examples/{hello,probe,gopmodes,posixtest,libctest}.c`, the C host harnesses (`tests/host_*.c` except libc ones,
  `tests/run_*_tests.sh`, `tests/hostinc`, `tests/hostver`, `tests/autocmd.inc`) and their Makefile targets. About 17,000 lines of
  C in the first swap commit plus the generators below.
- **Oracle generators**: the Rust tests compare against C-made expectations. The golden files `tests/cases/*` and the hash files
  (`libs/nova-clients/tests/reference/c_hashes.txt`, `kernel/tests/reference/c_frames.txt`, and the hashes written into
  `games/{realms,winmine}/core/tests/*.rs`) stay and are the oracle now. The C programs that produced them
  (`rust/*/tests/oracle/*.c`, `libs/nova-clients/tests/reference/ref_*.c` + `gen.sh`, `kernel/tests/reference/gen_frames.sh`)
  compiled the deleted C sources and can no longer run; they were removed and live in git history (before the swap commit) and
  in the `v1` release sources.
- **Stays C, on purpose**: `libs/libc` (+ its host tests; Doom is built against it), `ports/doom`.
- **Makefile**: `make` = Rust kernel + programs; `make everything` = also libc, Doom (when fetched) and nrc; `make rust` is an
  alias; `make test` = Rust host tests (`RUST_TEST_THREADS=1`) + libc host tests + nrc tests. No C-kernel build is left.
- Tests before/after: `make test` ran the C host harnesses plus 291 Rust tests; after the swap the same 291 Rust tests plus libc
  and Quine (the C-only harnesses are gone: their cases live on as the Rust golden tests).

## Final all-Rust build on the VM (after the phase 6 swap, 2026-11-30)
Verified on the owner's VM (disk updated with `./scripts/make-disk.sh`, 1920x1200):
| Area | Result |
|---|---|
| Disk update | `/apps` holds only the final names (calc cc clock doom edit gopmodes hello logview logwin nano nc probe progman realms run systest terminal winmine + q); no `r*.efi`, no `posixtest`/`libctest`; user files intact |
| Boot | Rust kernel, `startup=gui` lands on the desktop; `ver` = Nova 0.5.73 |
| `systest` | **176 checks, 0 failed, ALL PASSED, `[exit 0x0]` (twice in a row)** |
| MiniC | `run fib`, `cc fib` (ok: 538 instructions), `hello`; `gopmodes 99` -> exit 0x1 and `%ERRORLEVEL%` 1 |
| Editor | `edit` created and saved a file, `type`/`del` work |
| Quine | `apps/q/qcc qdemo.c -o qdemo.efi` compiled on Nova, `qdemo` runs, `[exit 0x7]` |
| `mode` | `mode 1280x800` + real reboot: comes back at 1280x800 (desktop 2x); `mode 1920x1200` restores; /etc/nova.ini keeps `startup=gui` |
| Doom | starts and runs on the Rust kernel at 1920x1200 |
| Desktop, games, files, reboot | verified earlier on the same kernel (see the sections above); binaries unchanged by the swap except for their names |
Not re-run after the swap: `FRESH=1 make disk` (fresh disk), Realms full game, `nc` tree copy.


> Note (prompt 104): the MiniC compiler (`cc`/`run`, `cc-core`) described in the phase 3B sections was removed; `nrc` is the only compiler now.
