# Nova: ideas, future actions and key concepts

A living reference. `DIRECTIONS.md` holds the principles and the committed roadmap; this file holds the **key
concepts** (how Nova works, in one place) and the **idea backlog** (things we might do, with where they came from and
what they depend on). Add to it whenever a prompt, a paper or a bug teaches us something. Keep entries short.

## 1. Key concepts

| Concept | What it means in Nova | Where |
|---|---|---|
| UEFI app, not a classic kernel | `BOOTAA64.EFI` runs on firmware boot services; memory, console, disk, pointer come from UEFI protocols; no own MMU/interrupts yet | `src/kernel/kernel.c` |
| Command registry | commands register `{name, help, fn}` in `cmd.c`; modules (`modules.c`) group registrations | `src/kernel/cmd.*`, `modules.c` |
| Apps are separate programs | nc, edit/nano, Doom, Quine, Realms, Minesweeper (and soon cc, Clock, Calculator, Program Manager, Terminal) are `/apps/*.efi`; no kernel-module exceptions | `docs/DIRECTIONS.md` principle 1 |
| GUI = system service | display, windows, pointer, focus, event routing live close to the kernel; apps are clients | principle 2, GUI-service design |
| Single-process model | programs run synchronously via `LoadImage/StartImage`; POSIX is emulated on top (vfork emulation, posix_spawn, no real fork) | `libs/libc`, `os_exec` |
| Services protocol | a UEFI protocol (GUID `4e6f7661-5365-7276-a10b-4e6f76615376`) the kernel installs so programs can call back: run command, capture output, fs rescan, GUI | `src/kernel/services.c`, `libs/libc/include/nova/services.h` |
| RAM file store mirrored to FAT | `src/fs` keeps files in RAM; `disk.c` syncs with the FAT volume through UEFI file protocol; programs write through UEFI directly, then the kernel `disk_rescan`s | `src/fs`, `src/kernel/disk.c` |
| Pointer input on VirtualBox | the tablet is a non-boot HID device (`80ee:0021`); firmware pointer drivers only bind boot-protocol mice, so the pointer protocols are empty console-splitter shells. Nova reads the tablet itself through `EFI_USB_IO_PROTOCOL` (8-byte reports: buttons, X, Y 0..0x7FFF) | `src/kernel/kernel.c` (`tablet_start`), `examples/probe.c` |
| UEFI directory handle semantics | a directory handle keeps its read position; only a fresh `Open` or `SetPosition(0)` restarts. Forgetting this emptied the file store once. Host fakes must model it. | `tests/host_disk.c`, Rust: `rust/nova-kernel/src/store/tests.rs` (`reusing_an_exhausted_handle_misses_new_files`) |
| libc (`libs/libc`) | freestanding C library for the target; tested against the host libc (renamed `nova_`) plus an object check forbidding unintended self-calls (compilers turn `sqrt`, `memcpy` loops into recursion) | `tests/check_libc_obj.sh` |
| libs/tui | screen/keyboard layer for text apps on the UEFI console; paints the GOP framebuffer black on clear | `libs/tui` |
| LLP64 ABI | target is `aarch64-unknown-windows-msvc`: `long` is 32 bits, PE/COFF output, `__chkstk` stub | `Makefile` |
| Display | GOP framebuffer; text console is bound to the firmware grid, so `mode` changes GOP resolution and Nova blanks the rest; `nova.ini resolution=WxH` applied at boot | `src/kernel/display.c`; Rust: `rust/nova-kernel/src/display{.rs,/gfx.rs}` (`Gfx` trait lets the GUI run on a fake screen) |
| MiniC | tiny C subset compiled to a VM, with a library in MiniC; separate from the native toolchain | `src/lang/cc.c` |
| Quine | our self-hosting C compiler, running natively on Nova and compiling itself to a byte-identical fixed point | `quine/` |
| Versioning | `Nova 0.5.<prompts>`: the count is the number of rows in `docs/PROMPTS.md`; every user request gets a row | `VERSION`, `docs/PROMPTS.md` |
| Logging | one kernel log: structured entries {ms, facility, level, text} in a 128 KiB RAM ring; levels critical..verbose; facilities are a one-line table; sinks are the `log` command, `logview`, `logwin` and a batched `/nova.log`; programs write through services v4 / `syslog` | `docs/LOGGING.md`, `src/kernel/klog.c` |
| Verification rule | run on the real VM and check exit codes, not greps; host tests with fake console/disk/screen are the regression oracle; agents never touch the VM | `docs/TESTING.md` |

## 2. Idea backlog

Status: `next` = planned soon, `later` = wanted, `maybe` = needs a decision or a spike, `done` = delivered (kept for history).

### Architecture
| Idea | Status | Source | Depends on |
|---|---|---|---|
| Cooperative threads (control block + own stack, switch only at block/yield/exit, faked first frame, stack canary) | next | Pintos appendix A | setjmp register layout |
| Semaphore / lock / condition variable on threads | next | Pintos | threads |
| GUI service with clients, exclusive full-screen surface, windowed Terminal | in progress (agent) | user prompts 31, 45 | event waits (threads help) |
| Own software text console (scalable at any resolution, installed as ConOut) | later | resolution prompt | GUI font code |
| Timer-driven preemption via a UEFI timer event | maybe | Pintos | threads |
| Leave UEFI boot services: own MMU, processes, real `fork` | maybe | Pintos, POSIX | large; a separate project |
| Write-back file cache with explicit sync | later | Pintos (file system chapters) | disk.c |
| Intrusive list helpers in libc | later | Pintos | threads |
| Debug malloc: poison freed memory, red zones | later | Pintos | libc malloc |

### Logging
| Idea | Status | Source | Depends on |
|---|---|---|---|
| Kernel log: ring buffer, levels, facilities, `/nova.log`, `log` command, text + desktop viewers, `syslog` | done (VM check pending) | logging prompt | services v4 |
| Capture boot messages before `nova.ini` is read at the configured level (early mode, trim afterwards) | maybe | logging limits | - |
| Log to a serial port / network sink, remote tail | maybe | - | a driver |
| Structured fields beyond text (pid, program name per entry) | maybe | - | programs as tasks |

### GUI
| Idea | Status | Notes |
|---|---|---|
| Mouse did not move: firmware has no driver for the VirtualBox USB tablet (HID without boot protocol); kernel now reads it via EFI_USB_IO async interrupt transfer | done (VM: move, click, double-click) | `apps/probe` shows the USB devices and raw reports |
| Ghost second pointer image seen after a window closed under the pointer (cursor sprite not restored?) | next | seen in VM screenshot after double-clicking a system box |
| Keyboard close/move for client windows (Alt+F4, Alt+Space system menu): Calculator can only be closed with the mouse today | next | found in VM test of GUI v1 |
| Mouse for full-screen games: kernel-served tablet via services v3 `pointer` | done (VM: Minesweeper; Realms uses the same code) | Doom has no mouse code |
| Realms, Minesweeper, Doom as exclusive-surface clients instead of `run_console` | later | |
| Interruptible Terminal commands; kill stragglers at session end | later | |
| Windows larger than 640x400 logical; client system menu | later | |

### Rust
| Idea | Status |
|---|---|
| Step 1: workspace, `nova-sys`, `nova-rt`, `rhello` on the VM | done |
| Step 2: `nova-tui` software console, `nova-fs`, `nova-rt::fs`, `rnc` file manager (full screen) | built and host-tested; VM check pending, then rename `rnc` to `nc` and delete `apps/nc` |
| Phase 3A: `redit`/`rnano` editors (one core, two key styles) and `rlogview` on the software console; console polish (line leading, centred grid) | built and host-tested against the C golden files; VM check pending, then rename to `edit`/`nano`/`logview` and delete the C sources |
| Editor/log viewer follow-ups: log milestones from the editors through `nova_rt::log::write`; Unicode text (the editors are ASCII like the C ones); a mouse-free "block select"; rlogview following several facilities with colours per facility | idea |
| Software console follow-ups: `nova-gui`-style windows reuse the same font; scrollback; mixed single/double box glyphs; bigger fonts than 5x7 scaled | idea |
| Share the file API with the POSIX layer (one `Fs` for C and Rust) | idea |
| Phase 4: `nova-kernel` skeleton (klog + log command with golden tests, services v4, USB tablet, exec, minimal shell); boot with `KERNEL=rust ./scripts/make-disk.sh` | built and host-tested; VM check pending |
| Kernel: `mode`, `color`, `time`, `mem` commands in the Rust kernel; boot-time `Fs` for commands from the RAM store | phase 5 |
| Kernel: stdin for `run_command` (pipes) and a null-safe `gui` table until the GUI service exists | phase 5 |
| Games in Rust (`rrealms`, `rwinmine`, `nova-game` platform; host tests match the C games pixel for pixel; VM check pending) | built |
| Games as clients of the window service instead of full screen (Platform trait makes it one new impl) | idea |
| Phase 3C: `nova-gui` + `nova-clients`, programs `rclock rcalc rterminal rlogwin rprogman` (pixel-identical to the C clients, host-tested) | built and host-tested; VM check pending, then rename and delete the C clients |
| GUI follow-ups: Terminal as one `Gui` window per tab, scrollback search; Program Manager `[Launch]` table also for non-`@` names; cursor blink from the service clock | idea |
| Step 3B: `rcc`/`rrun` MiniC (C goldens reproduced), `rprobe`, `rgopmodes`, `rsystest` | built and host-tested; VM check pending, then drop `apps/cc`, `examples/probe.c`, `gopmodes.c`, `posixtest.c`/`libctest.c` with the libc |
| MiniC ideas: a compile-to-`.efi` backend sharing `rcc-core`'s parser; function pointers; real `char` arrays (packed bytes) | idea |
| Steps 3-6: editors, logview, cc/run, GUI clients and games, kernel, drop libc | later (see docs/RUST.md) |

### Known issues
| Issue | Notes |
|---|---|
| C Realms `make test-realms`: 1 of 129 checks fails on main ("AI researches upgrades", test_sim.c ~line 268): the AI does not research in that window; the Rust port reproduces the behaviour and pins the same value | from the tech-tree commit e8f3d0f; decide whether to tune the AI or the test (in Rust, after the swap) |

### Resolved issues worth remembering
| Issue | Fix |
|---|---|
| `make test` failed about 1 run in 3: `gui::tests::log_console_matches_the_c_golden` raced other kernel tests on the shared klog/store/gui globals (the kernel is single-threaded by design) | `RUST_TEST_THREADS=1` for the Rust test run (Makefile `test-rust`); 3 consecutive green runs |

### POSIX
| Idea | Status |
|---|---|
| Tier 1: services, fds, pipes, dirent/stat, setjmp, vfork emulation, spawn, popen/system, signals on raise | done (VM-verified) |
| PATH lookup in the shell | done |
| Rust kernel shell: `%ERRORLEVEL%`, pipes into native programs via `RunRequest::input` (UEFI programs cannot read it yet: a stdin protocol for programs is an idea) | host-tested; VM check pending |
| MiniC `cc`/`run` as /apps programs | done (VM: cc, run, by-name, compile error verified) |
| Tier 2: cooperative pthreads, signals delivered at yield points, `alarm` via timer, blocking `select/poll` | next |
| Tier 3: POSIX `sh` and core utilities (`ls cat cp mv grep sed awk make`) as programs | later |
| Real `fork` | maybe (needs own MMU) |

### Applications and games
| Idea | Status | Notes |
|---|---|---|
| Nova Realms: mouse and gameplay verification, more maps/units, save games | next | menu/keyboard verified on VM |
| Real Warcraft I via War1gus/Stratagus | maybe | needs the user's own game data, C++ runtime and an SDL shim: a feasibility spike first |
| Doom: sound, saves | later | |
| Quine growth: floats, getenv, qsort, function pointers | later | |
| Package/installer program, `/apps` manifest | maybe | |
| Networking (UEFI SNP/TCP4), `nc`-style tools | maybe | |

### Tooling and process
| Idea | Status |
|---|---|
| Run the whole suite in CI (host tests + build) | maybe |
| Automated VM smoke test script (boot, run the checklist, compare screenshots) | later |
| Screenshot-based GUI regression (already for host snapshots) on the VM | maybe |

## 3. How to use this file
- A new idea from a prompt, article or bug goes into section 2 with a source and its dependencies.
- When something ships, mark it `done`, keep the row, and make sure `DIRECTIONS.md` status says where it was verified.
- A concept that explains a past bug or a design decision goes into section 1 (like the directory-handle rule).
- External references reviewed so far: Pintos reference guide appendix A (assessment in `DIRECTIONS.md`, "Ideas from Pintos").

## Rust GUI service notes (phase 5C)
* The compositor reuses `nova_gui::Look`/`Buffer` (the clients' own Win 3.1 code, pixel-checked against gfx.c), so the kernel has no third copy of the 2D layer; the cost is that `nova-gui` is a kernel dependency.
* Coroutines on UEFI: each client is `StartImage`'d on its own stack and the scheduler switches between them while images are "running". Idea: damage rectangles (`present(x,y,w,h)` is ignored today, the frame is recomposed whole), stack guard pages, killing stragglers instead of leaking them.
* The C host harness shares statics between clients (a relaunched Terminal exits at once); the Rust port mirrors that only inside its test.
