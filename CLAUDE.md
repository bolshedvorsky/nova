# Nova: instructions for Claude Code

Nova is a hobby ARM64 UEFI operating system written in Rust (only the ports, Doom and Diablo, are C/C++; `nrc`, our self-hosting Rust-subset compiler, replaced the Quine C compiler), run in UTM on macOS (VM named `Nova`, a copy
of its disk in `disk/nova.raw`). Read `docs/DIRECTIONS.md` (principles, roadmap, status), `docs/ARCHITECTURE.md` (diagrams) and
`docs/IDEAS.md` (key concepts, idea backlog) before larger work.

## Standing rules (from the owner)
1. **Every application is a separate program** in `/bin` (editors, Doom, nrc, Realms, Clock...). No
   application as a kernel module. The one exception by design: the **GUI is a system service** (code in the `nova-wm` crate, hosted by the kernel today; the goal is a standalone resident image, kernel providing only hooks);
   apps (Files, Clock, Calculator...) are its clients; the desktop itself is the window manager (taskbar + Nova menu), there is no Program Manager.
   The network stack is a resident service the same way (`/bin/netd`, a boot service driver; `net` is its client).
2. **Log every user prompt** as the next numbered row in `docs/PROMPTS.md` (`| # | Prompt | Delivered |`), never
   renumber. The row count is stamped into the version (`Nova 0.7.<count>`, shown by `ver`; the base is the `VERSION` file: 0.6 started with the Windows 2000 desktop, prompt 98, 0.7 with networking, prompt 295).
3. **No commits, pushes, tags or releases on weekdays (Mon-Fri) 08:30-18:30 local time** (owner rule, prompt 74): accumulate changes uncommitted, back them up with a local stash (`git stash create` + `git stash store -m "..." <sha>`), and commit/push in the evening (after 18:30) or at weekends. Check `date` first. Agents: do not commit or push during that window either (leave changes in the worktree and report); a merge that creates a commit is also a commit (use `git merge --squash` to stage without committing).
3b. **Commit as you go, once tests pass** (outside that window), with a message ending in `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
   Push `main` to `origin` (github.com/bolshedvorsky/nova) after tested commits.
4. **Verify on the real VM**, not only on the host. Check exit codes, not greps (`make test; echo $?`).
5. **Original work**: no third-party code in the tree (no third-party crates either). One exception, asked for by the owner: the Terminus font data (`libs/nova-tui/src/terminus.rs`, OFL, `libs/nova-tui/OFL.TXT`). Doom (doomgeneric + Freedoom) is fetched by
   `ports/doom/fetch.sh` into gitignored `ports/doom/doomgeneric/` and `ports/doom/assets/`; Diablo (DevilutionX, non-commercial licence, an owner exception) likewise by `ports/devilution/fetch.sh` (see `ports/devilution/NOTES.md`; never in releases).
5b. **Every program and kernel command has a manual page** (`apps/man/core/src/pages*.rs`, shown by `man` and Nova menu > Manual); a test fails without one. Update the page when options change.
6. **README stays short** (overview + links); details live in `docs/` (USING, PROGRAMMING, GAMES, DEVELOPMENT, ARCHITECTURE, DIRECTIONS, RUST, IDEAS, TESTING, HISTORY). Do not paste long sections into README.md; add or extend a doc and link it from the README table.
7. **Keep docs alive**: update `docs/DIRECTIONS.md` status table, `docs/IDEAS.md` and the diagrams in
   `docs/ARCHITECTURE.md` when the design changes; at major milestones run `scripts/tour.sh` and add the screenshots to
   `docs/HISTORY.md`.

## Build, test, run
- Rust: `. "$HOME/.cargo/env"` first when running cargo by hand (the Makefile does it). Target `aarch64-unknown-uefi` is installed.
- `make` builds the Rust kernel and all programs (cargo workspace at the repo root); `make everything` also libc, Doom (after `ports/doom/fetch.sh`) and nrc (`tools/nrc`).
- `make test` runs the Rust host tests (`RUST_TEST_THREADS=1`: the kernel crate's globals are single-threaded), the libc host
  tests against the host libc + object checks, and the nrc tests (test programs against rustc, bootstrap fixed point). It must exit 0.
- `./scripts/make-disk.sh` updates the OS (`nova-kernel.efi` as `EFI/BOOT/BOOTAA64.EFI`) and `/bin` on the persistent disk (user
  files are kept; known stale programs are removed): it reads the VM's disk out of UTM, updates it and gives it back.
  `./scripts/run.sh` starts the VM. The VM must be stopped before updating the disk: `python3 scripts/utm.py stop`.
- Drive the VM after `./scripts/run.sh --control`: `python3 scripts/utm.py type "text"` (adds Enter), `key ctrl+c`,
  `shot file.png`, `click|right|dclick|drag x y`, `wheel up|down` (guest pixels, e.g. 1920x1200); `scripts/mouse.sh`.
  The Mac's cursor is NOT touched. The control ports take no password: restart without `--control` when done. `probe`
  shows USB devices and raw pointer reports.
- `scripts/capture.sh <label>` and `scripts/tour.sh` capture screenshots into `docs/screenshots/`.

## Toolchain facts that bite
- The VM has two cores. Only core 0 may call the kernel or firmware; code run on another core (`nova_rt::smp::parallel`)
  only computes (`kernel/src/smp.rs`).
- Code that touches exception or translation registers must work at EL1 and EL2 (`kernel/src/cpu.rs`); check EL2 with
  `scripts/qemu.sh` (UTM only starts at EL1). Never issue `hvc` directly: use `cpu::psci`.
- UTM's app sandbox keeps the VM's disk private: scripts reach it only by UTM's export/configuration scripting
  (`scripts/utm.py pull|push`, `scripts/qcow2raw.py`).
- Rust programs and the kernel: `aarch64-unknown-uefi`, `no_std` + our own allocator, `panic = "abort"`; no third-party crates.
  Unsafe only at firmware/ABI seams (`nova-sys`, `nova-rt`, `nova-tui::uefi`, `nova-gui::uefi`, `nova-game::uefi`, kernel firmware halves).
- C (Doom, libc): target `aarch64-unknown-windows-msvc` (LLP64: `long` is 32 bits), PE/COFF, `-ffreestanding
  -fno-builtin`, `lld-link`. UEFI has no libc: use `libs/libc`.
- The C compiler may turn loops into self-calls (`sqrt`, `memcpy`): `libs/libc/tests/check_libc_obj.sh` forbids unintended
  recursion in libc objects (whitelist: `fm`, `strftime`, `strptime`, `intro`).
- **UEFI directory handles keep their read position**; restart with a fresh `Open` or `SetPosition(0)`. Host fakes
  must model this (`kernel/src/store/tests.rs`).
- The golden files in `tests/cases` and the hash files (`libs/nova-clients/tests/reference/pixel_hashes.txt`,
  `kernel/tests/reference/c_frames.txt`, hashes inside the realms/winmine tests) are the oracle; they were made by C
  programs that are deleted, so a change to them needs a justification.
- `libs/libc/include/nova/{services,gui}.h` define the protocol for C; `nova-sys` and the kernel are tested against them.
- zsh does not word-split unquoted variables: use bash scripts or `make`.
- The USB tablet is a non-boot HID device: the firmware does not drive it; the kernel reads it through EFI_USB_IO (see IDEAS.md).
- The VM needs the `virtio-gpu-pci` display (set by `scripts/utm.py`) for 1920x1200.
- The text console is Nova's own (`kernel/src/textcon.rs`, replaces ConOut after boot; `console=firmware` in nova.ini keeps the
  firmware grid); `mode WxH` changes the GOP resolution and the console follows.
- The kernel reboots and shuts down through PSCI (firmware `ResetSystem` is not relied on).

## Working with agents
- Use isolated worktrees (`isolation: worktree`) for parallel work. **Agents must never touch the VM**; the owner/main
  session verifies there, then merges.
- Brief agents with: goal, files to read first, the standing rules above, the test oracle (existing golden files must not
  change without justification), and the exact report wanted (branch, commits, test evidence, VM verification list).
- After a merge: `make clean; make; make everything; make test` (check exit codes), update the disk, verify on the VM,
  then update docs and push. Resolve `docs/PROMPTS.md` merge conflicts by keeping all rows, no duplicate numbers.

## Logging
Nova has a kernel log (details: `docs/LOGGING.md`). In kernel code: `klog_info!(Fac::Disk, "loaded {} files", n)` (also
`klog_crit/err/warn/debug/verb!`); filtered levels cost one table lookup. New facility = one line in the `facilities!` table in
`kernel/src/klog.rs`. Rust programs: `nova_rt::log`; C programs: `#include <nova/log.h>`, `NLOG_ERROR(...)` or
`syslog(3)`; log milestones and errors in new apps. Never call the firmware or the file system on a path that can run in a
firmware callback.
Read logs from the VM: `log -n 40` at the prompt (`python3 scripts/utm.py type "log -n 40"`,
then `utm.py shot`), or `log save` and read `/var/log/nova.log` from the disk image.
Host tests: `kernel/tests/log.rs` (`tests/cases/log.expected`), `kernel/src/gui/tests.rs` (`gui_log`, GUI scenarios), `libs/nova-wm` (window manager tests),
`apps/logview/core/tests`, `libs/libc/tests/host_libclog.c` (libc side).

## Repository map
The cargo workspace is at the repo root (`Cargo.toml`, output in `target/`): `kernel/` (nova-kernel: boot, console, shell/DOS, store,
disk, display, services, GUI service, klog); `libs/` the Rust libraries `nova-{sys,rt,fs,tui,gui,clients,game,net}` (`nova-net`: the network stack, docs/NETWORK.md), `nova-kbase` (Global, coroutines, cooperative threads + semaphore/lock/condvar) and `nova-wm` (the window system: wm, service table, session loop, `Env` seam) + `diag-core`, and
`libs/libc` the C library (+ `nova/*.h` protocol headers) for Doom; `apps/<name>` one crate per program (edit/nano,
logview, probe, net, netd (the resident network service), gopmodes, hello, systest, files, clock, calc, terminal, logwin), program logic in `apps/<name>/core`;
`games/{realms,winmine}` (same layout); `ports/{doom,devilution,sdl2,libcxx}` (ports, each with `fetch.sh`; fetched sources and assets are gitignored); `tools/nrc/` the
nrc compiler (Rust subset, self-hosting, own Makefile, emulator in `tests/emu.rs`, examples in `examples/`; docs/NRC.md); `tests/cases` the golden files shared by the Rust tests (libc host tests live in `libs/libc/tests`); `scripts/` disk/VM helpers; `docs/` all
documentation.

## Releases
- `v1` (0.5.62) is the last all-C snapshot (GitHub release with binaries). Make a release with `gh release create <tag> <files> --notes-file ...` after a tagged, tested commit; the owner decides when.
- Rust: `. "$HOME/.cargo/env"` first (cargo is not on the default PATH). Target `aarch64-unknown-uefi` is installed. See docs/DEVELOPMENT.md.
