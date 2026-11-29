# Nova - directions

> Ideas, key concepts and the idea backlog live in [IDEAS.md](IDEAS.md); diagrams in [ARCHITECTURE.md](ARCHITECTURE.md); screenshots per iteration in [HISTORY.md](HISTORY.md).

A high-level map of where Nova is, where it is going and why. Details live in the README and the source; this file is
about *direction*. Keep it short and update it when a decision changes.

## What Nova is
A small hand-built operating system for **ARM64 UEFI**, developed and run as a VirtualBox VM on Apple Silicon. It
boots straight from the firmware into a DOS-flavoured command-line shell, has its own file system layer on top of a
FAT disk, runs native programs, and ships a growing set of applications (editors, file manager, a Windows 3.1-style
desktop, a C compiler, Doom, an original strategy game). It is a learning/hobby system: clarity and
verifiability matter more than completeness.

## Principles
1. **Every application is its own program; the GUI is a system service.** `nc`, the editors, Doom, the compilers,
   the calculator/clock, Minesweeper, Realms and the other games are native programs in `/apps`, started the same
   way, with no kernel-module exceptions. The **display and window system is different: it is a system service close
   to the kernel**, not an app. It owns the screen, the pointer and keyboard focus, composes windows, and exposes a
   client API through the services protocol (create a window/surface, draw into it, receive input events). The
   desktop shell (Program Manager) is a client of that service, and so are the windowed apps.
2. **POSIX-style where it makes sense.** Nova runs one program at a time in one address space (no MMU processes, no
   preemption), so we provide a *POSIX-style single-process* API on a reusable C library rather than pretending to be
   a Unix. What is emulated, stubbed or unsupported is documented, never hidden.
3. **Reusable libraries, thin programs.** Shared code lives in `libs/` (the C library, then the POSIX layer);
   programs link it. Platform glue (graphics, pointer, timer, files) is isolated behind small interfaces so logic can be
   tested on the host.
4. **Verify on the real thing.** Host tests (fake console/screen/keyboard, golden outputs, sanitizers) catch logic
   bugs; only the VM catches firmware and target bugs (32-bit `long`, compiler self-calls, GOP/pointer behaviour).
   A feature is not "done" until it has run in the VM. Always check exit codes, never just grep for "OK".
5. **Originality and licensing.** No proprietary assets or code. Third-party engines (doomgeneric, Freedoom) are
   fetched by script and never committed; games use original art and names.
6. **Commit as we go.** Small, tested commits with clear messages. Parallel work happens on agent branches in isolated
   worktrees and is merged only after build + tests pass.

## Architecture: today and target
Today the kernel still contains some applications as built-in modules; the target removes them.

| Layer | Today | Target |
|---|---|---|
| Firmware | UEFI (EDK2 in VirtualBox), GOP graphics, USB keyboard + tablet | same |
| Kernel (`src/kernel`) | boot, console, disk driver, command registry, shell dispatch, **log** (`klog.c` ring, `logfile.c` sink, `logcmd.c`) | boot, console, shell, **services protocol** (run command, cwd/env, file resync, spawn) |
| File store (`src/fs`) | RAM store mirrored to FAT; big files listed but not loaded | programs use the POSIX file API; kernel resyncs after programs run |
| Shell (`src/shell`) | DOS-style commands, pipes, redirects, batch files, env | shell + `PATH` lookup of `/apps`; tools become programs |
| Libraries (`libs/`) | `libc` (freestanding, tested against the host libc, with the POSIX layer: fds, dirs, stat, process emulation), `tui` (text screen + keyboard on the UEFI console, used by `edit`/`nano`/`nc`) | + the GUI client API |
| GUI service | **done (v1, VM verification pending):** `src/gui` in the kernel: window manager + compositor + pointer/keyboard router + cooperative client tasks; client API `nova/gui.h` via `NovaServices.gui`; Program Manager, Clock, Calculator, Terminal are clients | native-resolution surfaces, games as exclusive-surface clients, a software console |
| Applications | **separate programs in `/apps`:** GUI clients `progman`, `clock`, `calc`, `terminal`; `edit`, `nano`, `nc` (on `libs/tui` + POSIX), MiniC `cc` and `run` (`apps/cc`, files through libc; `name.c` goes through the shell's PATH lookup of `run`), Doom, Quine `qcc`, Realms, Minesweeper, samples | **all separate programs** in `/apps`; windowed apps are GUI-service clients, full-screen ones (Doom, Realms) request an exclusive surface |

## Roadmap
**Now**
- POSIX Tier 1 (done, verified on the VM): kernel services protocol, file descriptors, pipes, stat/dirent, cwd/env, time, `errno`,
  `popen`/`system`, `posix_spawn`, `vfork`+`exec` emulation via `setjmp`/`longjmp`, minimal signals, a conformance
  self-test program.
- Verify in the VM the pieces merged but not yet run there: Doom on the shared C library, Nova Realms (display, mouse,
  speed, keys), and the Quine compiler running *on* Nova.

**Next**
- **Migrate the in-kernel apps to separate programs** (needs the services protocol and file API): `edit`/`nano`, `nc` and the MiniC `cc`/`run` are
  done (host-tested, **VM verification pending** for cc/run); next move Clock/Calculator out of the desktop. Add
  `PATH`-style lookup so typing `nc` runs `/apps/nc.efi`.
- **Terminal app:** done (v1): `/apps/terminal.efi` is a GUI client (resizable window, own text grid, scrollback, history) that runs
  commands through the services protocol's captured `run_command`; programs that need the whole screen go through the
  service's `run_console`. Open: interrupting a running command, programs that read the keyboard while captured.
- **Own text console:** the UEFI text console is tied to the firmware's 1280x800 grid, so text stays small and in the
  top-left corner at larger resolutions. The GUI service should provide a software console (our font, scalable, any
  resolution, installed as ConOut so every program uses it) and that is also what the Terminal window reuses.
- **GUI service, next steps:** port Realms/Minesweeper to exclusive full-screen surfaces (the API exists: `NGUI_WF_FULLSCREEN`;
  today they still draw through the GOP directly and Program Manager starts them with `run_console`), native-resolution
  surfaces, keyboard system menu for client windows, a software console installed as ConOut.
- Quine: stage B is done (self-hosting fixed point reached on Nova). Next: grow the language/runtime (floating point,
  `getenv`, `qsort`, function pointers) and use it to build Nova's own small programs on Nova.
- Add Nova Realms (and other apps) to the desktop's groups.

**Later**
- POSIX Tier 2: cooperative pthreads (green threads), signals delivered at safe points, `select`/`poll`, `termios`.
- POSIX Tier 3: a POSIX `sh` and standard utilities (`ls`, `cat`, `cp`, `grep`, `sed`, `awk`, ...), then retire the
  built-in shell tools.
- Programs the system should be able to host: a larger set of ported software once the POSIX layer is solid.

**Open questions**
- Real Warcraft I via the War1gus/Stratagus engine: needs a freestanding C++ runtime and an SDL shim plus the user's own
  game data. A feasibility spike would decide; the original game "Nova Realms" is the delivered alternative.
- Whether the RAM file store should go away entirely in favour of direct disk access through the POSIX layer.
- Sound (none today), networking (none, out of scope for now), and real preemption (needs an MMU/scheduler design).

## Status (what is verified where)
| Area | Host tests | Real VM |
|---|---|---|
| Shell, DOS tools, pipes, batch, directories, big files | yes | yes |
| Editors (`edit`, `nano`) and file manager (`nc`) as `/apps` programs on `libs/tui` + POSIX | yes (golden sessions on real files, tree copy/move, case-insensitive names) | **partly:** nano edit+save, nc listing/quit verified; nc trees, F4/F9, desktop launch to try |
| MiniC compiler (struct, printf, pointers) | yes | yes |
| C library (`libs/libc`) | yes (4.5M checks) | yes (self-test: 212 checks pass) |
| Native programs (`exec`), Doom | yes | yes (Doom verified before the library migration; re-check pending) |
| GUI service + Program Manager, Clock, Calculator, Terminal | yes (scripted pointer/keys, two fake clients, PNG snapshots) | **not yet run on the VM since the split into a service + clients** (before it: keyboard/launch yes, mouse not yet) |
| Quine compiler | yes (emulator, fixed point) | **yes: compiles and runs programs on Nova, and compiles itself there: the result is byte-identical (self-hosting fixed point)** |
| Nova Realms | yes (sims + UI) | **partly: menu and map render at 1920x1200, Start Game, F10 menu, Quit to Nova return cleanly (keyboard); mouse and gameplay still to be tried by the owner** |
| Logging (`klog` ring buffer, levels, facilities, `/nova.log`, `log` command, `logview`, `logwin`, services v4, `syslog`) | yes (formatter, ring wrap/drops, filters, cursors, ini, file sink on a fake volume, `log` goldens, viewers' keys, GUI snapshots, libc mapping) | **yes: `log`, `log -f`, `log level`, `log save`, `/nova.log` and `/nova.log.1` rotation, `run` logging to `app`, and the Log Console window verified on the VM; `logview`, `syslog` from C apps, `log save-config` still to try** |
| POSIX Tier 1 (libs/libc POSIX layer, kernel services protocol) | yes (4.8M library checks + 489 fd/fs checks + services) | **yes: `apps/posixtest` 282/282 pass on the VM, twice in a row (a `disk_rescan` bug that emptied the RAM store was found there and fixed)** |

## GUI service design (v1)
The service (`src/gui/wm.c`) is part of the kernel; clients are separate EFI programs that find it as `NovaServices.gui`
(`libs/libc/include/nova/gui.h`, versioned and additive like the services protocol).
- **Windows:** a client creates a window (title, client size, flags) and gets a handle; the service allocates the pixel surface
  (32-bit BGRX, shared memory in the single address space) and the client draws into it and calls `present`. The service draws the
  Windows 3.1 frame (title bar, sys/min/max gadgets, borders) and does move, raise, focus, minimise, maximise, border resize and the
  system menu itself. Flags: resizable, no frame (Program Manager's full-screen desktop window), desktop layer (always at the back),
  no minimise, **full screen** (exclusive: only that window is composed and all input goes to it).
- **Events:** one queue per window (key with scan code + character, pointer move and button with client-relative coordinates,
  focus gained/lost, close request, resize); the client blocks in `wait_event(timeout)`. Pointer and keyboard polling stay in the
  service; keys go to the focused window, the pointer to the window under it (captured by the window where a button went down).
- **Presentation:** everything is composed into the 640x400 logical frame and scaled by the kernel (`os_gfx_present`) as before.
- **Multi-client scheme (cooperative tasks):** programs run synchronously under UEFI `StartImage`, so the service gives each client
  its own 2 MiB stack (`task.c`: an AArch64 register-switch coroutine, no preemption). The session loop polls input, composes when
  something changed, then resumes every client task, which runs until it calls `wait_event` (or `present` after a while) and yields back.
  `launch(path)` creates a new task whose body is `LoadImage/StartImage` of the program, so Program Manager, Clock, Calculator and
  Terminal really run side by side. When Program Manager exits the session ends: all other clients get a close request and are given 2 s.
- **Limits (honest list):** (1) no preemption: a client that never waits freezes everything; (2) `run_console` (editors, nc, games, the
  nested prompt) and a Terminal command that is running are modal, all clients are paused meanwhile and a running command cannot be
  interrupted; (3) the firmware's `StartImage` bookkeeping is not designed for interleaved images (UEFI `Exit()` called by a client
  that is not the most recently started image would fail; our clients return from `main` instead) - **unverified on the VM**;
  (4) clients that ignore the close request at session end are abandoned (leaked), not killed; (5) games (Realms, Minesweeper, Doom)
  are not yet exclusive-surface clients; (6) windows are at most 640x400 logical pixels; (7) client windows have no keyboard system menu.

## How we work

- At each major milestone run `scripts/tour.sh` and add the screenshots to `docs/HISTORY.md`; update the diagrams in `docs/ARCHITECTURE.md` when the design changes.
- Work in small commits; keep `make` warning-free and `make test` at exit code 0.
- **Log every owner prompt** as a new numbered row in [PROMPTS.md](PROMPTS.md) and commit it with the work: the row count is the
  prompt number in the version (`Nova 0.5.<prompts>`), so the running system shows how many prompts built it.
- Use isolated agent worktrees for parallel features; one owner of the VM for verification at a time.
- Record decisions here (name: **Nova**, chosen over MiniOS; target: ARM64 UEFI because the host is Apple Silicon;
  USB keyboard because the ARM firmware has no PS/2 driver; original game and art instead of porting proprietary titles).

## Ideas from Pintos (reference guide, appendix A)

Pintos is a teaching kernel for x86 with preemptive threads; Nova is a single-process UEFI/ARM64 system, so we take
the concepts, not the code (originality principle).

| Pintos idea | Fit for Nova | Plan |
|---|---|---|
| Thread = control block + own stack, `schedule()` only from block/yield/exit, new threads start through a faked stack frame | **High** (needed for POSIX Tier 2 green threads and GUI multi-client scheme) | cooperative threads reusing the setjmp register layout; fake first frame that calls the entry then `thread_exit` |
| Semaphore, lock, condition variable (Mesa semantics), built on block/unblock | **High**, but cheap: cooperative scheduling means no interrupt masking, only run-queue handling | add after threads; used by pipes, `select/poll`, GUI event waits |
| Interrupt level (`intr_disable/restore`) and `intr_yield_on_return` for time slices | **Medium**: UEFI gives us a timer event (`CreateEvent` + `SetTimer`) at TPL level, not raw IRQs | later: optional preemption via timer event; start cooperative |
| Page allocator + size-class block allocator, poison freed memory | **Medium**: libc has malloc; a debug mode that poisons freed blocks (0xcc) and red zones is cheap | add to libs/libc malloc debug option |
| Stack-overflow canary (`magic` field last in `struct thread`) | **High**, trivial | canary in every thread stack, checked on switch |
| Intrusive lists / hash table (`list_elem`, `hash_elem`) | **Medium**: tidy for run queues, window lists, fd tables | small `libs/libc` intrusive list when threads land |
| Two-level page tables with accessed/dirty bits, user/kernel split, syscalls via interrupts | **Low for now**: UEFI runs everything at EL2/EL1 with firmware page tables, programs are not isolated | revisit only if we ever leave UEFI boot services (own MMU setup, real processes, `fork`) |
| Loader/boot sequence, init order in `main()` | **Low**: UEFI loads us; but a documented init order is useful | already roughly `efi_main`; keep documenting |
| 4.4BSD scheduler (priorities, nice, recent_cpu, load_avg) | **Low now**, interesting once preemptive threads exist | later |
| File system / buffer cache (other chapters of the guide) | **Medium**: our FS is FAT through UEFI with a RAM mirror | a write-back cache with explicit sync is the natural next step |

Not covered on that page (links to other chapters): the 4.4BSD scheduler details, virtual memory/page-fault handling,
backtraces; worth reading if we do preemption or memory protection.
