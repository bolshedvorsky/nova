# Nova - directions

> Ideas, key concepts and the idea backlog live in [IDEAS.md](IDEAS.md); diagrams in [ARCHITECTURE.md](ARCHITECTURE.md); screenshots per iteration in [HISTORY.md](HISTORY.md).

A high-level map of where Nova is, where it is going and why. Details live in the README and the source; this file is
about *direction*. Keep it short and update it when a decision changes.

## What Nova is
A small hand-built operating system for **ARM64 UEFI**, developed and run as a UTM (QEMU) VM on Apple Silicon. It
boots straight from the firmware into a DOS-flavoured command-line shell, has its own file system layer on top of a
FAT disk, runs native programs, and ships a growing set of applications (editors, file manager, a Windows 2000-style
desktop, a self-hosting Rust-subset compiler (nrc), Doom and Diablo, an original strategy game, a network stack with HTTPS). The kernel and the programs are written in Rust; only the ports (Doom, Diablo) are C/C++. It is a learning/hobby system: clarity and
verifiability matter more than completeness.

## Principles
1. **Every application is its own program; the GUI is a system service.** the editors, Doom, the compilers,
   the calculator/clock, Minesweeper, Realms and the other games are native programs in `/bin`, started the same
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
5. **Originality and licensing.** No proprietary assets or code. Third-party engines (doomgeneric, Freedoom; DevilutionX, SDL2, libc++ for Diablo) are
   fetched by script and never committed; games use original art and names.
6. **Commit as we go.** Small, tested commits with clear messages. Parallel work happens on agent branches in isolated
   worktrees and is merged only after build + tests pass.

## Architecture: today and target
The whole system is Rust except the ports (Doom, Diablo); there is no C kernel.

| Layer | Today | Target |
|---|---|---|
| Firmware | UEFI (EDK2 in UTM/QEMU), GOP graphics, USB keyboard + tablet | same |
| Kernel (`kernel`) | Rust: boot, console, disk driver, command registry, shell/DOS layer, **log** (`klog` ring, `logfile` sink, `logcmd`), services protocol, service registry, own text console, Ctrl-C, display/mode, USB tablet | use the cooperative threads (`nova-kbase`) for pipes and `select`/`poll` |
| File store (`nova-kernel::store`) | RAM store mirrored to FAT through a write-back cache; big files listed but not loaded | programs use the file API; kernel resyncs after programs run |
| Shell (`nova-kernel::dos`) | POSIX-style shell (`libs/nova-sh`) as the prompt and for scripts; the file and text tools are programs (`apps/coreutils`) | job control needs processes |
| Libraries | Rust: `nova-sys`, `nova-rt`, `nova-fs`, `nova-tui` (software console), `nova-gui`, `nova-clients`, `nova-game`; `nova-net` (network stack, TLS); C: `libs/libc` (freestanding, tested against the host libc, with the POSIX layer; used by the ports) | + more POSIX |
| GUI service | **done:** `nova-kernel::gui` (window manager + compositor + pointer/keyboard router + coroutine client tasks); client API `nova/gui.h` via `NovaServices.gui`; Files, Clock, Calculator, Terminal, Log Console and others are clients; resident image `/bin/desktop` | native-resolution surfaces, games as exclusive-surface clients |
| Applications | **separate programs in `/bin`:** Rust `files` (right-click menu), `clock`, `calc`, `terminal`, `logwin`, `activity` (Activity Monitor), `edit`, `nano`, `logview`, `code`, `man`, `realms`, `winmine`, `hello`, `probe`, `gopmodes`, `systest`, `netd` + the network tools (`net`, `ping`, `wget`, `nc`, `httpd`, ...), the coreutils, `nrc`; ports: Doom (C), Diablo (C++) | windowed apps are GUI-service clients, full-screen ones request an exclusive surface |

## Roadmap
What to do next, in order, is in [IDEAS.md](IDEAS.md#2-next-up); the rest of the open ideas are in its backlog.
Direction beyond that: move full-screen programs onto the window service, and decide about preemption.

**Open questions**
- Whether the RAM file store should go away entirely in favour of direct disk access through the POSIX layer.
- Sound (none today).

## Status (what is verified where)
| Area | Host tests | Real VM |
|---|---|---|
| Shell, Unix tools, pipes into programs, batch, directories, big files | yes | yes |
| Editors (`edit`, `nano`), Rust, on `nova-tui` | yes (golden sessions on real files, tree copy/move, case-insensitive names) | yes (verified on the VM before the swap) |
| C library (`libs/libc`, for the ports) | yes (4.8M checks) | yes (Doom runs on it) |
| A full disk: refused writes are warned about, kept and retried; `reboot` refuses without `-f`; moves keep their source; a replaced file keeps its old version until the new one is written | yes (fake full disk) | QEMU with a full disk: warning, `sync` status 1, `reboot` refusal, written after freeing space and kept over a reboot |
| Native programs (`exec`), Doom | yes | yes (Doom plays on the Rust kernel; Rust programs) |
| GUI service (Rust) + Files, Clock, Calculator, Terminal, Log Console | yes (golden scenarios, frame hashes, scripted pointer/keys, fake clients) | yes (verified on the VM with the Rust kernel, `startup=gui`) |
| Code Editor (`code`, a GUI client: Rust colours, Run = nrc build + run, output panel, mouse) + `nova-gui::ui` widgets | yes (syntax tests, fake-GUI sessions: keys, mouse, pixels, a canned compiler) | yes (Run button on an untitled buffer: builds and runs, output in the panel) |
| nrc compiler (Rust subset, replaced Quine) | yes (tests against rustc, emulator, fixed point) | yes: compiles and runs programs on Nova and compiles itself there (`cmp` shows the result is byte-identical); programs use `nova-sys` and call the kernel |
| Nova Realms (Rust), Minesweeper (a desktop window on `nova-gui::ui`) | yes (sims, UI, frame hashes; fake-GUI sessions for Minesweeper) | yes (Realms: Start Game, mouse; Minesweeper: play with the mouse, resize by level, best times) |
| Logging (`klog` ring buffer, levels, facilities, `/var/log/nova.log`, `log` command, `logview`, `logwin`, services v4, `syslog`) | yes (formatter, ring wrap/drops, filters, cursors, ini, file sink on a fake volume, `log` goldens, viewers' keys, GUI snapshots, libc mapping) | **yes: `log`, `log -f`, `log level`, `log save`, `/var/log/nova.log` and `/var/log/nova.log.1` rotation, `run` logging to `app`, and the Log Console window verified on the VM; `logview`, `syslog` from a C program and `log save-config` verified too** |
| Program faults (bad access, bad jump, undefined instruction, `brk`) end the program, not the system | yes (blame and report) | yes (`crash`, from the console and the desktop Command Prompt) |
| Memory, events and open files of an ended program are given back | yes (ledger) | yes (`crash leak`, `nrc` runs leave free memory unchanged) |
| Preemption: Ctrl-C stops a computing program; a busy desktop client no longer freezes the desktop; `ps` | yes (decision, `ps`) | yes (`crash spin`; a looping Calculator, 16,000 rounds of checked integer and float work without an error while the desktop stayed usable) |
| Kernel guard: kernel code, constants and page zero read-only (catches bugs, not hostile code) | yes (PE sections) | yes (`crash null`, `crash kernel`; Doom and Diablo still run) |
| POSIX Tier 2: cooperative pthreads (mutex, condition, keys, once), `alarm`/`pause`, `poll`/`select`/`sleep` that let other threads run | yes (184 checks natively) | yes (`threadtest`; Doom still runs) |
| Desktop stays live: commands give way; a crashing desktop program is dropped; 4096 files | yes | yes (clock runs during a command; a crash and a panic in an older program) |
| Smoke test on the VM (`make smoke`), random numbers (seeded from timer jitter only if there is no hardware source), piped input for C programs | yes (RFC 8439 block, piped stdin) | yes (27 checks) |
| System trace over the serial port; random seed file for machines without a random source | yes (ring, requests, reseed) | yes (28 smoke checks; dump and stream with the desktop clipboard) |
| Second core for computing (services v8, `cores`, per-core load in Activity Monitor) | yes (job bookkeeping) | yes (1.7-1.9x on 2 cores; crash and Ctrl-C there contained; `make smoke` 31 checks); also QEMU with hvf (2x, after a reboot too) and at EL2 |
| Full-screen games get the whole screen (Diablo included) | yes (menu list, Terminal) | yes (menu and Command Prompt) |
| UTM as the host (disk update keeps files, `make smoke`) | - | yes (31 checks) |
| EL2 start, as on real hardware (PSCI by `smc` or `hvc` from ACPI) | yes (FADT parsing) | QEMU only (`scripts/qemu.sh`): smoke script 29/29, Ctrl-C, 2 cores, reboot, shutdown; not on real hardware |
| Networking: the resident service `netd` (`nova-net`: Ethernet, ARP, IPv4, ICMP, UDP, DHCP over the firmware's Simple Network Protocol) and its client `net` (up, down, status, ping); services v9 (resident services, idle hooks) | yes (wire formats against RFC bytes, simulated network with loss/NAK/silence/renewal, SNP and services layouts, idle hooks) | QEMU with EDK2 ArmVirt: DHCP, ping, the lease kept between programs; a test peer's ARP and pings answered 5/5 while idle at the prompt, with the desktop up, and while a program computes without calling the kernel (`crash spin 30`, also at EL2; 1.4% of its speed); Ctrl-C still stops it; **UTM not yet** |
| `man`: the manual, a page for every command and program (viewer in a window or full screen, Nova menu > Manual, `man -k`), completeness tested | done |
| Listening sockets (`nc -l`, `httpd`), pipelined TCP sending, background lease renewal, HTTPS: a TLS 1.3 client with certificate chain checking (SHA-2, AES-GCM, X25519, ECDSA, RSA, X.509 written for Nova; tested against the RFC vectors, OpenSSL and five real web sites) (0.7) | done (host-tested against real sites; VM run: see TESTING.md) |
| HTTPS to older servers (TLS 1.2, ECDHE with AES-GCM, downgrade check), key exchange on P-256/P-384 too, name answers kept by `netd` (0.7) | done (host-tested against OpenSSL; checked on the VM) |
| Unix network tools (`ping`, `ifconfig`, `arp`, `netstat`, `host`, `traceroute`, `ntpdate`, `wget`, `nc`), TCP client, traffic in the Activity Monitor (0.7) | done, run on the UTM VM |
| POSIX Tier 1 (libs/libc POSIX layer, kernel services protocol) | yes (4.8M library checks + 489 fd/fs checks + services) | **yes (was `posixtest` 282/282 on the C kernel; the Rust conformance test `systest` passes 175/175)** |

## GUI service design
The service is the `nova-wm` crate (`wm.rs`, `service.rs`; coroutines in `nova-kbase`). It runs as its own program, `/bin/desktop`
(`apps/desktop`), not inside the kernel: the kernel's `gui` command loads it, and it reaches the platform only through the versioned
hook table `nova_sys::desktop::Host` (`kernel/src/gui/host.rs`). While a session runs it publishes the window table through the
services protocol. It is a **resident** boot service driver: loaded at the first `gui`, it registers a `desktop` service in the
kernel's registry (`kernel/src/registry.rs`, `svc` lists it) and stays in memory, so the clipboard survives Exit Nova. This is a code boundary, not memory protection: one address space. The clients are separate EFI programs that find it as `NovaServices.gui`
(`libs/libc/include/nova/gui.h`, versioned and additive like the services protocol).
- **Windows:** a client creates a window (title, client size, flags) and gets a handle; the service allocates the pixel surface
  (32-bit BGRX, shared memory in the single address space) and the client draws into it and calls `present`. The service draws the
  Windows 2000 frame (gradient title bar, min/max/close buttons, borders) and does move, raise, focus, minimise, maximise, border resize and the
  system menu itself. Flags: resizable, no frame (a shell client's full-screen desktop window; the default desktop has none), desktop layer (always at the back),
  no minimise, **full screen** (exclusive: only that window is composed and all input goes to it).
- **Events:** one queue per window (key with scan code + character, pointer move and button with client-relative coordinates,
  focus gained/lost, close request, resize); the client blocks in `wait_event(timeout)`. Pointer and keyboard polling stay in the
  service; keys go to the focused window, the pointer to the window under it (captured by the window where a button went down).
- **Presentation:** everything is composed into the 640x400 logical frame and scaled by the kernel (`display::gfx`) as before.
- **Multi-client scheme (cooperative tasks):** programs run synchronously under UEFI `StartImage`, so the service gives each client
  its own 2 MiB stack (`nova-kbase::thread`: a kernel thread per client with a 2 MiB stack, resumed in slot order by the session loop, taken back after 30 ms). The session loop polls input, composes when
  something changed, then resumes every client task, which runs until it calls `wait_event` (or `present` after a while) and yields back.
  `launch(path)` creates a new task whose body is `LoadImage/StartImage` of the program, so Files, Clock, Calculator and
  Terminal really run side by side. The session ends with Exit Nova in the Nova menu (or when an optional shell client exits): all clients get a close request and are given 2 s.
- **Limits (honest list):** (1) preemption covers a client's own code only (30 ms slices): time spent inside a kernel or firmware call is not taken away; (2) `run_console` (editors, nc, games, the nested prompt) is modal, all clients are paused meanwhile; a Command Prompt command gives way (`turn.rs`), but not in the middle of a kernel or firmware call such as a large file copy; (3) the firmware's `StartImage` bookkeeping is not designed for interleaved images (UEFI `Exit()` called by a client
  that is not the most recently started image would fail; our clients return from `main` instead) - **unverified on the VM**;
  (4) clients that ignore the close request at session end are abandoned (leaked), not killed; (5) games (Realms, Minesweeper, Doom)
  are not yet exclusive-surface clients; (6) windows are at most 640x400 logical pixels; (7) client windows have no keyboard system menu.

## Network service design
The network stack is a **resident image like the desktop**: `/bin/netd` (`apps/netd`) is a boot service driver whose entry
point registers the `net` service (`nova_sys::net::NetService`: `up`, `down`, `status`, `ping`) with the kernel's
registry (services v9 `service_register`) and returns; the firmware keeps the image. It owns the first NIC (opened
exclusively, so EDK2's own stack stops polling it), the DHCP lease, the ARP cache and the counters. Programs find it with
`service_lookup("net")`; `net` loads it on first use. Its background work (answering ARP and pings, later timers and
sockets) runs in an **idle hook** (services v9 `idle_add`): the kernel calls it at safe points while it waits (the key wait
at the prompt, the desktop's input loop, `sleep`), never from a firmware callback, because the kernel and the firmware
calls it makes are not reentrant. A program that never waits in the kernel (Doom, a long computation) does not stop
it: the timer interrupt that finds the processor in the program's own code (the preemption Ctrl-C uses) runs the hooks
on the **system stack** and lets the program continue (prompt 290), so the program and the services share the processor
like two tasks. They still share one address space: true processes (own page tables, EL0) would need Nova to leave UEFI
boot services, since every program calls the firmware (graphics, files, network) directly; that stays a backlog item.
Limits: a call of the service runs on the caller's stack; while a program sits inside a long firmware call nothing runs;
the lease is renewed when a call notices that half of it has passed, not in the background. Details: [NETWORK.md](NETWORK.md).

## How we work

- At each major milestone run `scripts/tour.sh` and add the screenshots to `docs/HISTORY.md`; update the diagrams in `docs/ARCHITECTURE.md` when the design changes.
- Work in small commits; keep `make` warning-free and `make test` at exit code 0.
- **Log every owner prompt** as a new numbered row in [PROMPTS.md](PROMPTS.md) and commit it with the work: the row count is the
  prompt number in the version (`Nova 0.6.<prompts>`), so the running system shows how many prompts built it.
- Use isolated agent worktrees for parallel features; one owner of the VM for verification at a time.
- Record decisions here (name: **Nova**, chosen over MiniOS; target: ARM64 UEFI because the host is Apple Silicon;
  USB keyboard because the ARM firmware has no PS/2 driver; original game and art instead of porting proprietary titles).

## Ideas from Pintos (reference guide, appendix A)

Pintos is a teaching kernel for x86 with preemptive threads; Nova is a single-process UEFI/ARM64 system, so we take
the concepts, not the code (originality principle).

| Pintos idea | Fit for Nova | Plan |
|---|---|---|
| Thread = control block + own stack, `schedule()` only from block/yield/exit, new threads start through a faked stack frame | **High** (needed for POSIX Tier 2 green threads and GUI multi-client scheme) | done (`nova-kbase::thread`) |
| Semaphore, lock, condition variable (Mesa semantics), built on block/unblock | **High**, but cheap: cooperative scheduling means no interrupt masking, only run-queue handling | done; still to be used by pipes and `select`/`poll` |
| Interrupt level (`intr_disable/restore`) and `intr_yield_on_return` for time slices | **Medium**: UEFI gives us a timer event (`CreateEvent` + `SetTimer`) at TPL level, not raw IRQs | later: optional preemption via timer event; start cooperative |
| Page allocator + size-class block allocator, poison freed memory | **Medium**: libc has malloc; a debug mode that poisons freed blocks (0xcc) and red zones is cheap | poisoning and red zones done; size-class allocator not |
| Stack-overflow canary (`magic` field last in `struct thread`) | **High**, trivial | done |
| Intrusive lists / hash table (`list_elem`, `hash_elem`) | **Medium**: tidy for run queues, window lists, fd tables | small `libs/libc` intrusive list when threads land |
| Two-level page tables with accessed/dirty bits, user/kernel split, syscalls via interrupts | **Low for now**: UEFI runs everything at EL2/EL1 with firmware page tables, programs are not isolated | revisit only if we ever leave UEFI boot services (own MMU setup, real processes, `fork`) |
| Loader/boot sequence, init order in `main()` | **Low**: UEFI loads us; but a documented init order is useful | already roughly `efi_main`; keep documenting |
| 4.4BSD scheduler (priorities, nice, recent_cpu, load_avg) | **Low now**, interesting once preemptive threads exist | later |
| File system / buffer cache (other chapters of the guide) | **Medium**: our FS is FAT through UEFI with a RAM mirror | done (`store/cache.rs`) |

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
| A.5 freed memory poisoned with 0xcc | **done** (kernel and Rust programs in `nova-rt`, C in libc `free`, nrc runtime; red zones with `make DEBUG=1`) |
| A.8 hash table | Rust's collections; nothing in libc |

Not covered on that page (links to other chapters): the 4.4BSD scheduler details, virtual memory/page-fault handling,
backtraces; worth reading if we do preemption or memory protection.
