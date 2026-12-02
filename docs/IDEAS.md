# Nova: ideas, future actions and key concepts

A living reference. `DIRECTIONS.md` holds the principles and the committed roadmap; this file holds the **key
concepts** (how Nova works, in one place) and the **idea backlog** (things we might do, with where they came from and
what they depend on). Add to it whenever a prompt, a paper or a bug teaches us something. Keep entries short.

## 1. Key concepts

| Concept | What it means in Nova | Where |
|---|---|---|
| UEFI app, not a classic kernel | `BOOTAA64.EFI` runs on firmware boot services; memory, console, disk, pointer come from UEFI protocols; no own MMU/interrupts yet | `kernel/src/boot.rs` |
| Command registry | commands register `{name, help, fn}` in `cmd.rs`; modules group registrations (`mods` lists them) | `kernel/src/cmd.rs`, `builtins.rs` |
| Apps are separate programs | nc, edit/nano, Doom, nrc, Realms, Minesweeper, Clock, Calculator, Program Manager, Terminal are `/bin/*.efi`; no kernel-module exceptions | `docs/DIRECTIONS.md` principle 1 |
| GUI = system service | display, windows, pointer, focus, event routing live close to the kernel; apps are clients | principle 2, GUI-service design |
| Single-process model | programs run synchronously via `LoadImage/StartImage`; POSIX is emulated on top (vfork emulation, posix_spawn, no real fork) | `libs/libc` (C programs), `kernel/src/exec.rs` |
| Services protocol | a UEFI protocol (GUID `4e6f7661-5365-7276-a10b-4e6f76615376`) the kernel installs so programs can call back: run command, capture output, fs rescan, GUI | `kernel/src/services.rs`, `libs/libc/include/nova/services.h` |
| RAM file store mirrored to FAT | the store keeps files in RAM; `disk` syncs with the FAT volume through the UEFI file protocol; programs write through UEFI directly, then the kernel rescans | `kernel/src/store`, `disk.rs` |
| Pointer input on VirtualBox | the tablet is a non-boot HID device (`80ee:0021`); firmware pointer drivers only bind boot-protocol mice, so the pointer protocols are empty console-splitter shells. Nova reads the tablet itself through `EFI_USB_IO_PROTOCOL` (8-byte reports: buttons, X, Y 0..0x7FFF) | `kernel/src/tablet.rs`, `apps/probe` |
| UEFI directory handle semantics | a directory handle keeps its read position; only a fresh `Open` or `SetPosition(0)` restarts. Forgetting this emptied the file store once. Host fakes must model it. | Rust: `kernel/src/store/tests.rs` (`reusing_an_exhausted_handle_misses_new_files`) |
| libc (`libs/libc`) | freestanding C library for the target; tested against the host libc (renamed `nova_`) plus an object check forbidding unintended self-calls (compilers turn `sqrt`, `memcpy` loops into recursion) | `tests/check_libc_obj.sh` |
| nova-tui | software text console for the text apps (own font, any resolution, key queue); replaced the C `libs/tui` | `libs/nova-tui`, [TUI.md](TUI.md) |
| LLP64 ABI | C programs (Doom, libc) target `aarch64-unknown-windows-msvc`: `long` is 32 bits, PE/COFF output, `__chkstk` stub; Rust uses `aarch64-unknown-uefi` | `Makefile` |
| Display | GOP framebuffer; text console is bound to the firmware grid, so `mode` changes GOP resolution and Nova blanks the rest; `/etc/nova.ini resolution=WxH` applied at boot | `kernel/src/display{.rs,/gfx.rs}` (`Gfx` trait lets the GUI run on a fake screen) |
| nrc | our self-hosting Rust-subset compiler (replaced Quine, the C one): arm64 machine code and PE written directly, runs on Nova and compiles itself to a byte-identical fixed point | `tools/nrc/`, [NRC.md](NRC.md) |
| Versioning | `Nova 0.5.<prompts>`: the count is the number of rows in `docs/PROMPTS.md`; every user request gets a row | `VERSION`, `docs/PROMPTS.md` |
| Logging | one kernel log: structured entries {ms, facility, level, text} in a 128 KiB RAM ring; levels critical..verbose; facilities are a one-line table; sinks are the `log` command, `logview`, `logwin` and a batched `/var/log/nova.log`; programs write through services v4 / `syslog` | `docs/LOGGING.md`, `kernel/src/klog.rs` |
| Verification rule | run on the real VM and check exit codes, not greps; host tests with fake console/disk/screen are the regression oracle; agents never touch the VM | `docs/TESTING.md` |

## 2. Idea backlog

Status: `next` = planned soon, `later` = wanted, `maybe` = needs a decision or a spike, `done` = delivered (kept for history).

### Architecture
| Idea | Status | Source | Depends on |
|---|---|---|---|
| Cooperative threads (control block + own stack, switch only at block/yield/exit, faked first frame, stack canary) | done (`libs/nova-kbase/src/thread.rs`, host tests; used by the desktop's client tasks) | Pintos appendix A | setjmp register layout |
| Semaphore / lock / condition variable on threads | done (`libs/nova-kbase/src/thread.rs`, host tests) | Pintos | threads |
| GUI as a standalone resident image (kernel gives hooks only): **done, VM-verified** (prompt 194): `nova-wm` + `nova-kbase` crates, client tasks on threads, desktop its own program, and now a **resident boot service driver** that registers a `desktop` service in the kernel's registry (`svc`), so it is loaded once and the clipboard survives Exit Nova. Open: reload without a reboot after `desktop.efi` changes | done | prompt 82, 83, 194 |
| GUI service with clients, exclusive full-screen surface, windowed Terminal | in progress (agent) | user prompts 31, 45 | event waits (threads help) |
| Own software text console (scalable at any resolution, installed as ConOut): **done, VM-verified** (`kernel/src/textcon.rs` on the `nova-tui` grid, pixel-copy scrolling; `console=firmware`, `console_scale=` in nova.ini). Open: scrollback, non-ASCII letters, nothing is mirrored to the serial port any more | done | resolution prompt, 194 | GUI font code |
| Timer-driven preemption via a UEFI timer event | maybe | Pintos | threads |
| Leave UEFI boot services: own MMU, processes, real `fork` | maybe | Pintos, POSIX | large; a separate project |
| Write-back file cache with explicit sync: **done** (`kernel/src/store/cache.rs`; flushed after every command line, before programs, scans and reboot; `sync`; `cache=writethrough` in nova.ini) | done | Pintos (file system chapters), prompt 194 | disk.rs |
| Intrusive list helpers in libc | later | Pintos | threads |
| Debug malloc: poison freed memory, red zones | later | Pintos | libc malloc |

### Logging
| Idea | Status | Source | Depends on |
|---|---|---|---|
| Kernel log: ring buffer, levels, facilities, `/var/log/nova.log`, `log` command, text + desktop viewers, `syslog` | done (VM check pending) | logging prompt | services v4 |
| Capture boot messages before `/etc/nova.ini` is read at the configured level (early mode, trim afterwards) | maybe | logging limits | - |
| Log to a serial port / network sink, remote tail | maybe | - | a driver |
| Structured fields beyond text (pid, program name per entry) | maybe | - | programs as tasks |

### GUI
| Idea | Status | Notes |
|---|---|---|
| Mouse did not move: firmware has no driver for the VirtualBox USB tablet (HID without boot protocol); kernel now reads it via EFI_USB_IO async interrupt transfer | done (VM: move, click, double-click) | `probe` shows the USB devices and raw reports |
| Ghost second pointer image seen after a window closed under the pointer (cursor sprite not restored?) | next | seen in VM screenshot after double-clicking a system box |
| **C audit (prompt 122):** the only C in the tree is `libs/libc` (30 modules, headers, host tests) and `ports/doom/doomgeneric_uefi.c`; Doom itself is fetched. A linker map of `doom.efi` shows 23 of 30 libc modules linked; `dir getopt log misc poll sort tmp` (about 1000 lines plus their header declarations and host tests) are unused today. Options: keep as is (Doom by design), trim those seven modules and their tests, or rewrite libc as a Rust `no_std` staticlib exporting the C ABI (removes all C but the Doom glue; large). Removing all C means dropping Doom. | open | owner decides |
| **System clipboard and context menus:** done, VM-verified (prompt 119). The service keeps one UTF-8 text clipboard (`clip_set`/`clip_get`, 64 KiB); `ui::PopupMenu` is the shared right-click menu, drawn inside the client's window. Next: menus on the desktop background and taskbar buttons (they live in the service, outside any client surface), Ctrl-C/V in the text-mode editors (`edit`/`nano` have their own buffer clipboard), images and files on the clipboard, **host bridge done** (prompt 130: `scripts/vmclip.py` over the VM serial port, see USING.md), copy/paste of files in Files (needs copy/move/delete there first) | done | |
| Keyboard close/move for client windows (Alt+F4, Alt+Space system menu): Calculator can only be closed with the mouse today | next | found in VM test of GUI v1 |
| Mouse for full-screen games: kernel-served tablet via services v3 `pointer` | done (VM: Minesweeper; Realms uses the same code) | Doom has no mouse code |
| **GUI file manager** (a windowed client of the GUI service, with mouse, drag and drop, icons/list view) that replaces the text-mode `nc` as the default file manager; `nc` stays only if it is still useful in the console | later | user prompt 85 |
| **Windows 2000 look for the GUI** (replaced the slate-blue/GNOME experiment; theme `Win2k`, `modern` kept as an alias; classic stays the library default so every golden/hash is unchanged). **Done:** grey `D4D0C8` 3D chrome with two-layer edges (`Look::w2k_edge`), gradient navy title bars (`title_fill`), 16x14 raised title buttons incl. a real close button, small window icon gadget, teal-blue desktop; recolour of the 14 classic colours (only grey and navy change); desktop is screen/2 (960x600 at 1920x1200, `Wm::set_desktop`, `gfx::layout_for`, `Env::desktop_size`); proportional anti-aliased stroke font (`nova-gui::uifont`, `Surface::ui_text`); theme reaches client programs through the additive `NovaGui.theme()`; `theme=win2k|classic` in /etc/nova.ini or `gui win2k|classic`. **Taskbar at the top** (22 px, no Start menu): a **Nova menu** button (blue disc + name) opens a Start-menu-like list (File Manager, Command Prompt, Text Editor, Calculator, Clock, Log Console, games, Exit Nova; commands in Program Manager's `@name`/console convention, `wm::NOVA_ITEMS`), and one button per open window (click: raise, minimise the active one, restore a minimised one); windows stay below the bar, maximise to the work area, minimised windows live on the bar. **Open:** desktop-style Program Manager (icons/folders on the desktop instead of group windows, prompt 92; Program Manager still draws its own Win3.1 title/menu bar and group windows), Nova menu from `progman.ini` and with sub-menus/icons/keyboard, clock in a tray, flat icons in 2000 style, full-screen games stay 640x400 | taskbar + look done, shell next | user prompts 84-95 |
| Realms, Minesweeper, Doom as exclusive-surface clients instead of `run_console` | later | |
| Interruptible commands (Ctrl-C): **done, VM-verified** (shell and Terminal): a firmware key notification sets a flag; built-ins and batch files check it, a program is ended with `Exit` (status 130) at its next console output or file-traffic report. Open: a program that only computes cannot be stopped (needs preemption); a stopped program's memory and open files are not reclaimed | done | prompt 194 |
| Kill straggler clients at session end | later | |
| **Console programs in windows:** done: `nova_gui::console::WindowPlatform` puts the software console (nc, edit, nano, logview) in a desktop window; `program_kind`/`launch_program` decide per program (GUI client, full-screen game, plain console -> Terminal window); Terminal launches windowed programs as tasks and `terminal <cmd>` runs a command at start. Open: `nc` running a plain program prints to the invisible firmware console (should go through a Terminal), games/Doom as exclusive-surface clients, window resize for console windows, edit's exit message is lost in window mode | VM-verified `nc` from Terminal | prompts 108, 109 |
| **Activity Monitor** (`apps/activity`, client logic `nova-clients::activity`): **done, VM-verified.** Tabs CPU / Memory / Disk / Network, one row per task with PID (unique, never reused; 0 = kernel), % CPU, CPU time, windows, memory estimate (stack + window surfaces), disk read/written and rates, network columns (zeros), graphs of the last two minutes. Plumbing: `nova-kbase::acct` per-task counters, CPU time measured around every `resume` in `nova-wm`, services **v5** `acct(kind, bytes)` (programs' file reads/writes in `nova-rt::fs` report through it, the kernel's own disk I/O is counted directly), GUI table `proc_info`/`sys_info`. Open: real per-task heap (each image has its own allocator), kill/quit a task, per-process network counters once there is networking | prompts 110, 111 |
| **Networking** (future): UEFI SNP/MNP NIC driver or own virtio-net/e1000 driver, ARP/IP/UDP/TCP, DHCP, DNS, sockets in `nova-sys`/libc, then per-process network counters for the Activity Monitor | idea, later | prompt 110 |
| Windows larger than 640x400 logical; client system menu | later | |

### Rust
| Idea | Status |
|---|---|
| Step 1: workspace, `nova-sys`, `nova-rt`, `hello` on the VM | done |
| Step 2: `nova-tui` software console, `nova-fs`, `nova-rt::fs`, `nc` file manager (full screen) | done (VM-verified; C `apps/nc` deleted in phase 6) |
| Phase 3A: `edit`/`nano` editors (one core, two key styles) and `logview` on the software console; console polish (line leading, centred grid) | done (VM-verified; C sources deleted in phase 6) |
| Editor/log viewer follow-ups: log milestones from the editors through `nova_rt::log::write`; Unicode text (the editors are ASCII like the C ones); a mouse-free "block select"; logview following several facilities with colours per facility | idea |
| Software console follow-ups: `nova-gui`-style windows reuse the same font; scrollback; mixed single/double box glyphs; bigger fonts than 5x7 scaled | idea |
| Share the file API with the POSIX layer (one `Fs` for C and Rust) | idea |
| Phase 4: `nova-kernel` skeleton (klog + log command with golden tests, services v4, USB tablet, exec, minimal shell); boots as `BOOTAA64.EFI` | done (VM-verified) |
| Kernel: `mode`, `color`, `time`, `mem` commands in the Rust kernel; boot-time `Fs` for commands from the RAM store | done (VM-verified) |
| Kernel: stdin for `run_command` (pipes) and the GUI service | done (VM-verified) |
| Games in Rust (`realms`, `winmine`, `nova-game` platform; host tests match the C games pixel for pixel; C games deleted in phase 6) | done (VM-verified) |
| Games as clients of the window service instead of full screen (Platform trait makes it one new impl) | idea |
| Phase 3C: `nova-gui` + `nova-clients`, programs `clock calc terminal logwin progman` (pixel-identical to the former C clients, host-tested) | done (VM-verified; C clients deleted in phase 6) |
| GUI follow-ups: Terminal as one `Gui` window per tab, scrollback search; Program Manager `[Launch]` table also for non-`@` names; cursor blink from the service clock | idea |
| Step 3B: `cc`/`run` MiniC (C goldens reproduced), `probe`, `gopmodes`, `systest` | done (VM-verified; the C sources and `posixtest`/`libctest` deleted in phase 6) |
| Phase 6: swap the boot kernel to Rust, delete the C kernel, apps, games, libs/tui/gui/logmodel and C host harnesses (`libs/libc` stays for Doom, Quine stays C) | done (see docs/RUST.md) |

### Known issues
| Issue | Notes |
|---|---|
| Realms: the AI does not research upgrades in the window the old C test (`test_sim.c` ~line 268) expected; the Rust port reproduces the behaviour and pins the same value (`games/realms/core/tests/sim.rs`) | from the tech-tree commit e8f3d0f; decide whether to tune the AI or the test |

### Resolved issues worth remembering
| Issue | Fix |
|---|---|
| `make test` failed about 1 run in 3: `gui::tests::log_console_matches_the_c_golden` raced other kernel tests on the shared klog/store/gui globals (the kernel is single-threaded by design) | `RUST_TEST_THREADS=1` for the Rust test run (Makefile `test-rust`); 3 consecutive green runs |

### POSIX
| Idea | Status |
|---|---|
| Tier 1: services, fds, pipes, dirent/stat, setjmp, vfork emulation, spawn, popen/system, signals on raise | done (VM-verified) |
| PATH lookup in the shell | done |
| Rust kernel shell: `%ERRORLEVEL%`, pipes into native programs via `RunRequest::input` (UEFI programs cannot read it yet: a stdin protocol for programs is an idea) | done (VM-verified) |
| Tier 2: cooperative pthreads, signals delivered at yield points, `alarm` via timer, blocking `select/poll` | next |
| Tier 3: POSIX `sh` and core utilities (`ls cat cp mv grep sed awk make`) as programs | later |
| Real `fork` | maybe (needs own MMU) |

### Applications and games
| Idea | Status | Notes |
|---|---|---|
| Nova Realms: mouse and gameplay verification, more maps/units, save games | next | menu/keyboard verified on VM |
| Real Warcraft I via War1gus/Stratagus | maybe | needs the user's own game data, C++ runtime and an SDL shim: a feasibility spike first |
| Doom: sound, saves | later | |
| nrc growth: enums, slices, tuples, `impl` blocks, generics; then building Nova's own programs on Nova | later | |
| Package/installer program, `/apps` manifest | maybe | |
| Networking (UEFI SNP/TCP4), `nc`-style tools | maybe | |

### Tooling and process
| Idea | Status |
|---|---|
| Run the whole suite in CI (host tests + build) | dropped (prompt 131: GitHub Actions removed; `make test` is run by hand) |
| Automated VM smoke test script (boot, run the checklist, compare screenshots) | later |
| Screenshot-based GUI regression (already for host snapshots) on the VM | maybe |

## 3. How to use this file
- A new idea from a prompt, article or bug goes into section 2 with a source and its dependencies.
- When something ships, mark it `done`, keep the row, and make sure `DIRECTIONS.md` status says where it was verified.
- A concept that explains a past bug or a design decision goes into section 1 (like the directory-handle rule).
- External references reviewed so far: Pintos reference guide appendix A (assessment in `DIRECTIONS.md`, "Ideas from Pintos").

## Rust GUI service notes (phase 5C)
* The compositor reuses `nova_gui::Look`/`Buffer` (the clients' own Win 3.1 code, pixel-checked against the former C gfx.c), so the kernel has no third copy of the 2D layer; the cost is that `nova-gui` is a kernel dependency.
* Coroutines on UEFI: each client is `StartImage`'d on its own stack and the scheduler switches between them while images are "running". Idea: damage rectangles (`present(x,y,w,h)` is ignored today, the frame is recomposed whole), stack guard pages, killing stragglers instead of leaking them.
* The C host harness shares statics between clients (a relaunched Terminal exits at once); the Rust port mirrors that only inside its test.
