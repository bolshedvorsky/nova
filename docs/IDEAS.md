# Nova: ideas, future actions and key concepts

A living reference. `DIRECTIONS.md` holds the principles and the committed roadmap; this file holds the **key
concepts** (how Nova works, in one place) and the **idea backlog** (things we might do, with where they came from and
what they depend on). Add to it whenever a prompt, a paper or a bug teaches us something. Keep entries short.

## 1. Key concepts

| Concept | What it means in Nova | Where |
|---|---|---|
| UEFI app, not a classic kernel | `BOOTAA64.EFI` runs on firmware boot services; memory, console, disk, pointer come from UEFI protocols; no own MMU/interrupts yet | `kernel/src/boot.rs` |
| Command registry | commands register `{name, help, fn}` in `cmd.rs`; modules group registrations (`mods` lists them) | `kernel/src/cmd.rs`, `builtins.rs` |
| Apps are separate programs | edit/nano, Doom, nrc, Realms, Minesweeper, Clock, Calculator, Terminal are `/bin/*.efi`; no kernel-module exceptions | `docs/DIRECTIONS.md` principle 1 |
| GUI = system service | display, windows, pointer, focus, event routing live close to the kernel; apps are clients | principle 2, GUI-service design |
| Other cores | core 0 runs Nova; the others are started with PSCI for a job (a function run once per part) and switch off when idle; they never call the kernel or firmware | `kernel/src/smp.rs` |
| Preemption | the timer interrupt can take the processor back from a program's own code (never from kernel or firmware code) | `kernel/src/preempt.rs` |
| Single-process model | programs run synchronously via `LoadImage/StartImage`; POSIX is emulated on top (vfork emulation, posix_spawn, no real fork) | `libs/libc` (C programs), `kernel/src/exec.rs` |
| Services protocol | a UEFI protocol (GUID `4e6f7661-5365-7276-a10b-4e6f76615376`) the kernel installs so programs can call back: run command, capture output, fs rescan, GUI | `kernel/src/services.rs`, `libs/libc/include/nova/services.h` |
| RAM file store mirrored to FAT | the store keeps files in RAM; `disk` syncs with the FAT volume through the UEFI file protocol; programs write through UEFI directly, then the kernel rescans | `kernel/src/store`, `disk.rs` |
| Pointer input | the VM's tablet is a non-boot HID device; firmware pointer drivers only bind boot-protocol mice, so the pointer protocols are empty shells. Nova reads the tablet itself through `EFI_USB_IO_PROTOCOL` (6-byte reports: buttons, X, Y 0..0x7FFF, wheel) | `kernel/src/tablet.rs`, `apps/probe` |
| UEFI directory handle semantics | a directory handle keeps its read position; only a fresh `Open` or `SetPosition(0)` restarts. Forgetting this emptied the file store once. Host fakes must model it. | Rust: `kernel/src/store/tests.rs` (`reusing_an_exhausted_handle_misses_new_files`) |
| libc (`libs/libc`) | freestanding C library for the target; tested against the host libc (renamed `nova_`) plus an object check forbidding unintended self-calls (compilers turn `sqrt`, `memcpy` loops into recursion) | `tests/check_libc_obj.sh` |
| nova-tui | software text console for the text apps (own font, any resolution, key queue); replaced the C `libs/tui` | `libs/nova-tui`, [TUI.md](TUI.md) |
| LLP64 ABI | C programs (Doom, libc) target `aarch64-unknown-windows-msvc`: `long` is 32 bits, PE/COFF output, `__chkstk` stub; Rust uses `aarch64-unknown-uefi` | `Makefile` |
| Display | GOP framebuffer; Nova's own text console (`textcon.rs`) fills it and follows `mode`; `/etc/nova.ini resolution=WxH` applied at boot | `kernel/src/display{.rs,/gfx.rs}` (`Gfx` trait lets the GUI run on a fake screen) |
| nrc | our self-hosting Rust-subset compiler (replaced Quine, the C one): arm64 machine code and PE written directly, runs on Nova and compiles itself to a byte-identical fixed point | `tools/nrc/`, [NRC.md](NRC.md) |
| Versioning | `Nova 0.6.<prompts>`: the count is the number of rows in `docs/PROMPTS.md`; every user request gets a row | `VERSION`, `docs/PROMPTS.md` |
| Logging | one kernel log: structured entries {ms, facility, level, text} in a 128 KiB RAM ring; levels critical..verbose; facilities are a one-line table; sinks are the `log` command, `logview`, `logwin` and a batched `/var/log/nova.log`; programs write through services v4 / `syslog` | `docs/LOGGING.md`, `kernel/src/klog.rs` |
| Verification rule | run on the real VM and check exit codes, not greps; host tests with fake console/disk/screen are the regression oracle; agents never touch the VM | `docs/TESTING.md` |

## 2. Next up
In the order suggested; the owner decides. Finished work is not listed here (see [HISTORY.md](HISTORY.md),
[PROMPTS.md](PROMPTS.md) and the status table in [DIRECTIONS.md](DIRECTIONS.md)).

| # | Task | Size | Why now |
|---|---|---|---|
| 1 | Networking, next: ChaCha20-Poly1305, revocation checks, IPv6. Done: listening sockets, `httpd`, TCP send window, background lease renewal, HTTPS (TLS 1.3 and 1.2 with certificate checking), DNS cache | medium | [NETWORK.md](NETWORK.md) |
| 2 | POSIX leftovers when ported software needs them: cancellation, semaphores, signals from Ctrl-C, `setitimer`; rebuild Diablo against the threaded libc | small | `libs/libc/src/thread.c` |

## 3. Backlog
`later` = wanted, `maybe` = needs a decision or a spike, `check` = reported once, not re-tested.

### Kernel and system
| Idea | Status | Depends on / notes |
|---|---|---|
| Track protocols and key notifications a program installs, and undo them | maybe | `reclaim.rs` |
| Reload `desktop.efi` without a reboot | later | service registry |
| Leave UEFI boot services: own MMU, processes, real `fork` | maybe | large, a separate project; until then `guard.rs` protects only the kernel's code and constants (owner chose this over user processes). Prompt 290 asked for programs in separate processes so that networking keeps running: done as time sharing instead (preemption runs the services' background work on the system stack), which needs no address spaces |
| Intrusive list helpers in libc; walk and print all threads | later | Pintos |
| Red zones in nrc programs | maybe | `make DEBUG=1` has them for Rust and libc; nrc only poisons |
| Capture boot messages at the configured log level before `/etc/nova.ini` is read | maybe | - |
| System trace: event ring streamed to the serial port, kernel addresses named (prompt 244) | done | docs/LOGGING.md. Later: interrupt-context events from drivers, program addresses named |
| A second processor core (prompts 245-246) | done | `kernel/src/smp.rs`: other cores only run compute jobs (`nova_rt::smp::parallel`) |
| More for the other cores: pthreads for C programs on them, nrc support, parallel work in a real program (Realms AI, Doom, the compositor), taking back a core whose part never returns (needs inter-processor interrupts), several jobs at once | maybe | prompt 246; running the kernel or firmware calls on them is out while Nova sits on UEFI boot services |
| Real hardware (prompt 263): EL2 and the PSCI conduit done (prompt 264) | next | core list from the ACPI MADT done (prompt 266); USB mice by report descriptor, a missing serial port, writing a USB stick; first pick a board and boot it |
| The virtual keyboard loses keys on UTM (prompts 268, 273) | open; `make smoke` no longer affected | the VM process sometimes runs at macOS background priority (4) under UTM (not always: it has also been seen at the normal 31); plain QEMU with `-accel hvf` types 6/6 lines intact, forced to background 0/6. Also 150-200% CPU idle there against 2% (unexplained). `make smoke` now types over the serial line (31/31 at priority 4); typing by hand can still lose keys |
| Smoke test: desktop not seen after boot, once in 8 runs (prompt 273) | open | the screen check timed out after 150 s; the desktop was up and the same check passed when run by hand afterwards. The cause is unknown; a repeat now prints what the check saw and saves `build/smoke-stuck.png` |
| Host: UTM (prompts 248-259) | done | `scripts/utm.py`: AppleScript for the VM, export/import for the disk, QMP and VNC to drive it. Later: plain QEMU would use the disk in place |
| A full-screen program started any other way (a script, `sh -c`) still runs under the desktop and flickers (prompt 252) | later | the lists in `nova-wm/src/service.rs` and `nova-clients/src/terminal.rs`; better: notice when a program takes the screen |
| Log to a serial port or network sink; pid and program name per entry | maybe | a driver; programs as tasks |
| Networking: ARP/IPv4/ICMP/UDP/DHCP over UEFI SNP (prompt 288), the resident service `netd` with idle hooks (prompt 289) | done (QEMU) | [NETWORK.md](NETWORK.md). Later: sockets, DNS, TCP, lease renewal in the background, `netd` loaded at boot from `/etc/nova.ini`, our own virtio-net driver, a network log sink; prompts 110, 209 |

### Console
| Idea | Status | Notes |
|---|---|---|
| Scrollback; non-ASCII letters | later | `textcon.rs` |
| Mirror console output to the serial port again | maybe | lost with the own console |

### GUI
| Idea | Status | Notes |
|---|---|---|
| Ghost second pointer after a window closes under the pointer | check | seen in an old VM screenshot |
| Realms and Doom as exclusive full-screen clients of the window service | later | Doom has no mouse code |
| GUI file manager with drag and drop and icon view, for the desktop | later | prompt 85; `files` is the starting point |
| Nova menu with sub-menus, icons and keyboard; tray clock; desktop icons and folders | later | prompt 92 |
| Context menus on the desktop background and taskbar; Ctrl-C/V in the text editors; files and images on the clipboard | later | prompt 119 |
| Console programs in windows: resize; a console program running a plain program prints to the hidden console; edit's exit message is lost | later | prompts 108, 109 |
| Windows larger than 640x400 logical; damage rectangles for `present` | later | the frame is recomposed whole |
| Kill, not abandon, clients that ignore the close request (preemption makes it possible); kill a task from Activity Monitor (the shell has `kill`); real per-task heap | later | stacks are leaked today |

### Languages, libraries and POSIX
| Idea | Status | Notes |
|---|---|---|
| nrc after stage 5: compile the real `nova-rt`/`nova-fs` (then the coreutils); closures as values; borrowed pattern bindings and temporaries that own; bounds checks; a review of ownership tracking | later | [NRC.md](NRC.md) |
| Shell: line editing across lines, tab completion, `read`, here-documents | later | `libs/nova-sh` has none of these |
| More tools: `sed`, `awk`, `diff`, `less`, `xargs`, `date -u` | maybe | `apps/coreutils` |
| One file API for C and Rust programs | maybe | - |
| Trim unused libc modules, or rewrite libc in Rust | maybe | owner decides; the ports (Doom, Diablo) are the only C/C++ users |
| Editors: Unicode, block select, logging; log viewer colours per facility | maybe | - |

### Applications and games
| Idea | Status | Notes |
|---|---|---|
| Nova Realms: more maps and units, save games; AI upgrade research (see known issues) | later | - |
| Doom: sound, saves | later | - |
| Package installer, `/bin` manifest | maybe | - |
| Real Warcraft I via War1gus/Stratagus | maybe | user's own data, C++ runtime, SDL shim |

### Tooling
| Idea | Status |
|---|---|
| Smoke test: also drive the desktop and compare screenshots | later |

### Known issues
| Issue | Notes |
|---|---|
| Rarely the console takes no keys after leaving the desktop (once in about 12 `make smoke` runs, prompt 243) | not reproduced as a permanent hang (prompt 313: 200 rounds of leaving the desktop on UTM). One round with the clipboard daemon on the serial line stalled: the console was in `WaitForEvent`, only 37 timer interrupts in several seconds (normally about 90 a second), and the keys arrived 0.1 s after the next serial request. So probably the host does not wake the idle guest (the firmware polls the USB keyboard from its timer); not proven to be the same fault. Next time, before rebooting: `scripts/trace.py dump` twice, a minute apart, and compare `irq=` and the key times; note the QEMU process priority (`ps -o pri`) |
| Realms: the AI does not research upgrades in the window the old C test expected; the Rust port pins the same behaviour (`games/realms/core/tests/sim.rs`) | decide whether to tune the AI or the test |
| Replacing a file needs room for both versions, so on a nearly full disk a save of the same size fails (the old version stays). C programs that open a file with `fopen` "w" truncate it, as on Unix (Doom's saved games are protected, its `default.cfg` is not) | `nova_fs::Replace`, `VolBackend::save`, `ports/doom/safesave.c` |
| A file the disk refused is in memory only, so programs (`cat`, editors) do not see it until a `sync` succeeds | the warning names it |
| The command that wrote a refused file still ends with status 0: write-back learns of the failure afterwards | `sync` ends with status 1; `cache=writethrough` writes at once |

### Resolved issues worth remembering
| Issue | Fix |
|---|---|
| Second core hung under QEMU `-accel hvf` (prompts 268, 312). QEMU 11.1 lets `CPU_OFF` return, and a later `CPU_ON` resumes the core there, not at the entry point, while `AFFINITY_INFO` says on | the code after `CPU_OFF` waits to be asked for again and restarts the worker (`kernel/src/smp.rs`). Found with `-trace arm_powerctl*`, the monitor's `info registers -a` and `sample` on the QEMU process |
| `make test` failed about 1 run in 3: `gui::tests::log_console_matches_the_c_golden` raced other kernel tests on the shared klog/store/gui globals (the kernel is single-threaded by design) | `RUST_TEST_THREADS=1` for the Rust test run (Makefile `test-rust`); 3 consecutive green runs |

## 4. How to use this file
- A new idea from a prompt, article or bug goes into section 3 with its source or dependencies.
- When something ships, **delete its row** (move anything still open into a new row) and update the status in `DIRECTIONS.md`.
- Keep "Next up" to about five items.
- A concept that explains a past bug or a design decision goes into section 1 (like the directory-handle rule).
- External references reviewed so far: Pintos reference guide appendix A (assessment in `DIRECTIONS.md`, "Ideas from Pintos").

## Design notes
* The compositor reuses `nova_gui::Look`/`Buffer` (the clients' own code), so there is no third copy of the 2D layer.
* Each client is `StartImage`'d on its own stack and the scheduler switches between them while images are "running".
