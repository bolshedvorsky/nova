# Nova - directions

> Ideas, key concepts and the idea backlog live in [IDEAS.md](IDEAS.md); diagrams in [ARCHITECTURE.md](ARCHITECTURE.md); screenshots per iteration in [HISTORY.md](HISTORY.md).

A high-level map of where Nova is, where it is going and why. Details live in the README and the source; this file is
about *direction*. Keep it short and update it when a decision changes.

## What Nova is
A small hand-built operating system for **ARM64 UEFI**, developed and run as a VirtualBox VM on Apple Silicon. It
boots straight from the firmware into a DOS-flavoured command-line shell, has its own file system layer on top of a
FAT disk, runs native programs, and ships a growing set of applications (editors, file manager, a Windows 3.1-style
desktop, a self-hosting Rust-subset compiler (nrc), Doom, an original strategy game). The kernel and the programs are written in Rust; only Doom stays C (see [RUST.md](RUST.md)). It is a learning/hobby system: clarity and
verifiability matter more than completeness.

## Principles
1. **Every application is its own program; the GUI is a system service.** `nc`, the editors, Doom, the compilers,
   the calculator/clock, Minesweeper, Realms and the other games are native programs in `/apps`, started the same
   way, with no kernel-module exceptions. The **display and window system is different: it is a system service close
   to the kernel**, not an app. It owns the screen, the pointer and keyboard focus, composes windows, and exposes a
   client API through the services protocol (create a window/surface, draw into it, receive input events). The
   desktop shell is the window manager itself (a taskbar with the Nova menu, Windows 2000 style), and the windowed apps (Files, Clock, Calculator, Terminal, Log Console) are clients of that service.
2. **POSIX-style where it makes sense.** Nova runs one program at a time in one address space (no MMU processes, no
   preemption), so we provide a *POSIX-style single-process* API (the C library `libs/libc` for C programs, `nova-rt` for Rust ones) rather than pretending to be
   a Unix. What is emulated, stubbed or unsupported is documented, never hidden.
3. **Reusable libraries, thin programs.** Shared code lives in library crates (`nova-sys`, `nova-rt`, `nova-fs`, `nova-tui`, `nova-gui`) and `libs/libc` for the C programs;
   programs link it. Platform glue (graphics, pointer, timer, files) is isolated behind small interfaces so logic can be
   tested on the host.
4. **Verify on the real thing.** Host tests (fake console/screen/keyboard, golden outputs, sanitizers) catch logic
   bugs; only the VM catches firmware and target bugs (ABI and layout, compiler self-calls in C, GOP/pointer behaviour).
   A feature is not "done" until it has run in the VM. Always check exit codes, never just grep for "OK".
5. **Originality and licensing.** No proprietary assets or code. Third-party engines (doomgeneric, Freedoom) are
   fetched by script and never committed; games use original art and names.
6. **Commit as we go.** Small, tested commits with clear messages. Parallel work happens on agent branches in isolated
   worktrees and is merged only after build + tests pass.

## Architecture: today and target
Since phase 6 of the Rust migration the whole system is Rust except Doom; there is no C kernel.

| Layer | Today | Target |
|---|---|---|
| Firmware | UEFI (EDK2 in VirtualBox), GOP graphics, USB keyboard + tablet | same |
| Kernel (`kernel`) | Rust: boot, console, disk driver, command registry, shell/DOS layer, **log** (`klog` ring, `logfile` sink, `logcmd`), services protocol v4, display/mode, USB tablet | + more services; **cooperative threads, semaphore/lock/condvar done** (`thread.rs`), next: use them for GUI event waits, pipes, `select/poll` |
| File store (`nova-kernel::store`) | RAM store mirrored to FAT; big files listed but not loaded | programs use the file API; kernel resyncs after programs run |
| Shell (`nova-kernel::dos`) | DOS-style commands, pipes, redirects, batch files, env, `PATH` lookup of `/apps` | POSIX `sh`; tools become programs |
| Libraries | Rust: `nova-sys`, `nova-rt`, `nova-fs`, `nova-tui` (software console), `nova-gui`, `nova-clients`, `nova-game`; C: `libs/libc` (freestanding, tested against the host libc, with the POSIX layer; used by Doom) | + more POSIX |
| GUI service | **done:** `nova-kernel::gui` (window manager + compositor + pointer/keyboard router + coroutine client tasks); client API `nova/gui.h` via `NovaServices.gui`; Program Manager, Clock, Calculator, Terminal, Log Console are clients | native-resolution surfaces, games as exclusive-surface clients |
| Applications | **separate programs in `/apps`:** Rust `files` (right-click menu), `clock`, `calc`, `terminal`, `logwin`, `activity` (Activity Monitor), `edit`, `nano`, `nc`, `logview`, `realms`, `winmine`, `hello`, `probe`, `gopmodes`, `systest`; C: Doom, Quine `qcc` | **all separate programs** in `/apps`; windowed apps are GUI-service clients, full-screen ones request an exclusive surface |

## Roadmap
**Now**
- POSIX Tier 1 (done, verified on the VM): kernel services protocol, file descriptors, pipes, stat/dirent, cwd/env, time, `errno`,
  `popen`/`system`, `posix_spawn`, `vfork`+`exec` emulation via `setjmp`/`longjmp`, minimal signals, a conformance
  self-test program.
- Rust migration (phase 6, the swap): **done**; verify on the VM after the swap: Doom on the shared C library and nrc
  compiler running *on* Nova (checklist in [TESTING.md](TESTING.md)).

**Next**
- **Applications as separate programs:** done (all of them, `PATH` lookup so typing `nc` runs `/bin/nc.efi`).
- **Terminal app:** done (v1): `/bin/terminal.efi` is a GUI client (resizable window, own text grid, scrollback, history) that runs
  commands through the services protocol's captured `run_command`; programs that need the whole screen go through the
  service's `run_console`. Ctrl-C stops a running command that prints or does file I/O (also at the shell prompt). Open: programs that read the keyboard while captured.
- **Own text console:** done: the kernel installs a software console (`textcon.rs`) as ConOut, so the shell and every
  program's text fill the screen at any resolution. Open: scrollback.
- **GUI service, next steps:** port Realms/Minesweeper to exclusive full-screen surfaces (the API exists: `NGUI_WF_FULLSCREEN`;
  today they still draw through the GOP directly and Program Manager starts them with `run_console`), native-resolution
  surfaces, keyboard system menu for client windows.
- nrc (replaced Quine): the compiler for a Rust subset compiles itself (fixed point on the Mac and in the emulator). Verified on the VM. The subset has enums, slices, tuples, `impl` and `match` guards and nested patterns. It type-checks, and has `for` over slices. Next: function pointers, generics; and build Nova's own small programs on Nova ([NRC.md](NRC.md)).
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
| Editors (`edit`, `nano`) and file manager (`nc`), Rust, on `nova-tui` | yes (golden sessions on real files, tree copy/move, case-insensitive names) | yes (verified on the VM before the swap) |
| C library (`libs/libc`, now for Doom only) | yes (4.8M checks) | yes (Doom runs on it) |
| Native programs (`exec`), Doom | yes | Doom: re-check on the Rust kernel after the swap; Rust programs: yes |
| GUI service (Rust) + Files, Clock, Calculator, Terminal, Log Console | yes (golden scenarios, frame hashes, scripted pointer/keys, fake clients) | yes (verified on the VM with the Rust kernel, `startup=gui`) |
| Code Editor (`code`, a GUI client: Rust colours, Run = nrc build + run, output panel, mouse) + `nova-gui::ui` widgets | yes (syntax tests, fake-GUI sessions: keys, mouse, pixels, a canned compiler) | yes (Run button on an untitled buffer: builds and runs, output in the panel) |
| nrc compiler (Rust subset, replaced Quine) | yes (tests against rustc, emulator, fixed point) | yes: compiles and runs programs on Nova and compiles itself there (`fc` shows the result is byte-identical) |
| Nova Realms (Rust), Minesweeper (a desktop window on `nova-gui::ui`) | yes (sims, UI, frame hashes; fake-GUI sessions for Minesweeper) | yes (Realms: Start Game, mouse; Minesweeper: play with the mouse, resize by level, best times) |
| Rust migration, phase 6 (the swap) | yes (`make test`) | the swapped system is to be re-verified: see the checklist in [TESTING.md](TESTING.md) |
| Logging (`klog` ring buffer, levels, facilities, `/var/log/nova.log`, `log` command, `logview`, `logwin`, services v4, `syslog`) | yes (formatter, ring wrap/drops, filters, cursors, ini, file sink on a fake volume, `log` goldens, viewers' keys, GUI snapshots, libc mapping) | **yes: `log`, `log -f`, `log level`, `log save`, `/var/log/nova.log` and `/var/log/nova.log.1` rotation, `run` logging to `app`, and the Log Console window verified on the VM; `logview`, `syslog` from C apps, `log save-config` still to try** |
| POSIX Tier 1 (libs/libc POSIX layer, kernel services protocol) | yes (4.8M library checks + 489 fd/fs checks + services) | **yes (was `posixtest` 282/282 on the C kernel; the Rust conformance test `systest` passes 175/175)** |

## GUI service design
The service is the `nova-wm` crate (`wm.rs`, `service.rs`; coroutines in `nova-kbase`). It runs as its own program, `/bin/desktop`
(`apps/desktop`), not inside the kernel: the kernel's `gui` command loads it, and it reaches the platform only through the versioned
hook table `nova_sys::desktop::Host` (`kernel/src/gui/host.rs`). While a session runs it publishes the window table through the
services protocol. It is a **resident** boot service driver: loaded at the first `gui`, it registers a `desktop` service in the
kernel's registry (`kernel/src/registry.rs`, `svc` lists it) and stays in memory, so the clipboard survives Exit Nova. This is a code boundary, not memory protection: one address space, no preemption. The clients are separate EFI programs that find it as `NovaServices.gui`
(`libs/libc/include/nova/gui.h`, versioned and additive like the services protocol).
- **Windows:** a client creates a window (title, client size, flags) and gets a handle; the service allocates the pixel surface
  (32-bit BGRX, shared memory in the single address space) and the client draws into it and calls `present`. The service draws the
  Windows 3.1 frame (title bar, sys/min/max gadgets, borders) and does move, raise, focus, minimise, maximise, border resize and the
  system menu itself. Flags: resizable, no frame (a shell client's full-screen desktop window; the default desktop has none), desktop layer (always at the back),
  no minimise, **full screen** (exclusive: only that window is composed and all input goes to it).
- **Events:** one queue per window (key with scan code + character, pointer move and button with client-relative coordinates,
  focus gained/lost, close request, resize); the client blocks in `wait_event(timeout)`. Pointer and keyboard polling stay in the
  service; keys go to the focused window, the pointer to the window under it (captured by the window where a button went down).
- **Presentation:** everything is composed into the 640x400 logical frame and scaled by the kernel (`display::gfx`) as before.
- **Multi-client scheme (cooperative tasks):** programs run synchronously under UEFI `StartImage`, so the service gives each client
  its own 2 MiB stack (`nova-kbase::thread`: a kernel thread per client with a 2 MiB stack, resumed in slot order by the session loop, no preemption). The session loop polls input, composes when
  something changed, then resumes every client task, which runs until it calls `wait_event` (or `present` after a while) and yields back.
  `launch(path)` creates a new task whose body is `LoadImage/StartImage` of the program, so Files, Clock, Calculator and
  Terminal really run side by side. The session ends with Exit Nova in the Nova menu (or when an optional shell client exits): all clients get a close request and are given 2 s.
- **Limits (honest list):** (1) no preemption: a client that never waits freezes everything; (2) `run_console` (editors, nc, games, the
  nested prompt) and a Terminal command that is running are modal, all clients are paused meanwhile (Ctrl-C stops a command that prints or
  does file I/O, not one that only computes); (3) the firmware's `StartImage` bookkeeping is not designed for interleaved images (UEFI `Exit()` called by a client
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

**Review against the appendix (prompt 196).** Sections A.3.5 to A.8 were read only as a summary (the fetch was cut).

| Appendix A | In Nova |
|---|---|
| A.2 threads: control block, own stack, faked first frame, canary, create/block/unblock/current/yield/exit | **done** (`nova-kbase::thread`); used by the desktop's client tasks only, the kernel itself spawns none |
| A.2 `thread_foreach`, `thread_tick`, `thread_print_stats` | **partly**: no walk over all threads; per-task CPU time is counted for the Activity Monitor |
| A.2 priority, nice, recent_cpu, load average (stubs there) | **missing** |
| A.3.1-A.3.4 semaphore, lock, condition variable | **done** (no interrupt disabling: cooperative) |
| A.3.5 `barrier()`, A.4 interrupt levels, `intr_yield_on_return` | **missing**, only needed with preemption |
| A.1 loader and init order | the firmware loads us; init order is in KERNEL.md |
| A.4 IDT and handlers, A.6 virtual addresses, A.7 page tables | **missing by design** while Nova runs on UEFI boot services |
| A.5 page and block allocators | the firmware pool does it |
| A.5 freed memory poisoned with 0xcc | **missing** (kernel allocator and libc `malloc`) |
| A.8 hash table | Rust's collections; nothing in libc |

Not covered on that page (links to other chapters): the 4.4BSD scheduler details, virtual memory/page-fault handling,
backtraces; worth reading if we do preemption or memory protection.
