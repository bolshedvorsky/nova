# Nova: instructions for Claude Code

Nova is a hobby ARM64 UEFI operating system written in C, run in VirtualBox on macOS (VM named `Nova`, disk
`disk/nova.vdi`). Read `docs/DIRECTIONS.md` (principles, roadmap, status), `docs/ARCHITECTURE.md` (diagrams) and
`docs/IDEAS.md` (key concepts, idea backlog) before larger work.

## Standing rules (from the owner)
1. **Every application is a separate program** in `/apps` (nc, editors, cc, Doom, Quine, Realms, Clock...). No
   application as a kernel module. The one exception by design: the **GUI is a system service** close to the kernel;
   apps (Program Manager first) are its clients.
2. **Log every user prompt** as the next numbered row in `docs/PROMPTS.md` (`| # | Prompt | Delivered |`), never
   renumber. The row count is stamped into the version (`Nova 0.5.<count>`, shown by `ver`).
3. **Commit as you go, once tests pass**, with a message ending in `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
   Push `main` to `origin` (github.com/bolshedvorsky/nova) after tested commits.
4. **Verify on the real VM**, not only on the host. Check exit codes, not greps (`make test; echo $?`).
5. **Original work**: no third-party code in the tree. Doom (doomgeneric + Freedoom) is fetched by
   `scripts/fetch-doom.sh` into gitignored `third_party/` and `assets/`.
6. **README stays short** (overview + links); details live in `docs/` (USING, PROGRAMMING, GAMES, DEVELOPMENT, ARCHITECTURE, DIRECTIONS, RUST, IDEAS, TESTING, HISTORY). Do not paste long sections into README.md; add or extend a doc and link it from the README table.
7. **Keep docs alive**: update `docs/DIRECTIONS.md` status table, `docs/IDEAS.md` and the diagrams in
   `docs/ARCHITECTURE.md` when the design changes; at major milestones run `scripts/tour.sh` and add the screenshots to
   `docs/HISTORY.md`.

## Build, test, run
- `make` builds the kernel and libraries; `make everything` also Doom, Quine, Realms, Minesweeper.
- `make test` runs the host test suite (compiler goldens, shell, disk, display, editors, nc, GUI snapshots, libc
  against the host libc, POSIX, object checks). It must exit 0.
- `./scripts/make-disk.sh` updates the OS and `/apps` on the persistent disk (user files are kept);
  `./scripts/run-vbox.sh` boots the VM (about 55 s to the prompt). The VM must be powered off before updating the disk:
  `VBoxManage controlvm Nova poweroff`.
- Drive the VM with `VBoxManage controlvm Nova keyboardputstring "text"` plus `keyboardputscancode 1c 9c` (Enter) and
  `screenshotpng`. Mouse: `scripts/vmmouse.py` (and `scripts/mouse.sh <x> <y> [click|dclick]`) send mouse events straight into the VM through VirtualBox's Python API (guest pixels, e.g. 1920x1200; move/click/dclick/drag/right click/wheel). The Mac's real cursor is NOT touched, so the owner can keep using the Mac while a test runs. The old CGEvent approach (tools/mouse.c) moved the owner's cursor and needed the VM window in front: do not use it. `apps/probe` shows USB devices and raw pointer reports.
- `scripts/capture.sh <label>` and `scripts/tour.sh` capture screenshots into `docs/screenshots/`.

## Toolchain facts that bite
- Target `aarch64-unknown-windows-msvc` (LLP64: `long` is 32 bits), PE/COFF, `-ffreestanding -fno-builtin`,
  `lld-link`, `__chkstk` stub. UEFI has no libc: use `libs/libc`.
- The compiler may turn loops into self-calls (`sqrt`, `memcpy`): `tests/check_libc_obj.sh` forbids unintended
  recursion in libc objects (whitelist: `fm`, `strftime`, `strptime`, `intro`).
- **UEFI directory handles keep their read position**; restart with a fresh `Open` or `SetPosition(0)`. Host fakes
  must model this (`tests/host_disk.c`).
- zsh does not word-split unquoted variables: use bash scripts or `make`.
- VirtualBox USB tablet is a non-boot HID device: the firmware does not drive it; the kernel reads it through EFI_USB_IO (see IDEAS.md).
- `scripts/run-vbox.sh` attaches the disk and sets the tablet; starting the VM with a bare `VBoxManage startvm` can leave the disk detached ("No bootable option").
- Text console is tied to the firmware grid; `mode WxH` changes the GOP resolution and Nova blanks the rest.
- Never run `VBoxManage clonemedium` against the registered disk without a scratch dir and cleanup: a failed clone once
  emptied the VM registry (including another VM, `server`).

## Working with agents
- Use isolated worktrees (`isolation: worktree`) for parallel work. **Agents must never touch the VM**; the owner/main
  session verifies there, then merges.
- Brief agents with: goal, files to read first, the standing rules above, the test oracle (existing golden files must not
  change without justification), and the exact report wanted (branch, commits, test evidence, VM verification list).
- After a merge: `make clean; make; make everything; make test` (check exit codes), update the disk, verify on the VM,
  then update docs and push. Resolve `docs/PROMPTS.md` merge conflicts by keeping all rows, no duplicate numbers.

## Logging
Nova has a kernel log (details: `docs/LOGGING.md`). In kernel code: `#include "klog.h"` and
`klog_info(KF_DISK, "loaded %d files", n)` (also `klog_crit/err/warn/debug/verb`); filtered levels cost one table lookup.
New facility = one line in `KLOG_FACILITIES` (`src/kernel/klog.h`). Programs: `#include <nova/log.h>`, `NLOG_ERROR(...)`,
`nova_log("disk", NOVA_LOG_INFO, ...)` or `syslog(3)`; log milestones and errors in new apps. Never call the firmware or
the file system on a path that can run in a firmware callback (wrap callback code in `klog_atomic++/--`).
Read logs from the VM: `log -n 40` at the prompt (`VBoxManage controlvm Nova keyboardputstring "log -n 40"`, Enter =
`keyboardputscancode 1c 9c`, then `screenshotpng`), or `log save` and read `/nova.log` from the disk image.
Host tests: `tests/host_klog.c`, `host_log.c` (sink + `log` goldens), `host_libclog.c`, `run_logview_tests.sh`,
`run_applog_tests.sh`, `cases/gui_log.in`.

## Repository map
`src/kernel` boot, console, disk, display, services, command registry, log (klog, logfile, logcmd); `src/shell` DOS-like shell; `src/fs` RAM file
store; `src/gui` window service; `libs/{libc,tui,gui}` program libraries; `apps/` cc, edit, nc, progman, clock, calc,
terminal; `examples/` hello, probe, libctest, posixtest; `games/` realms, minesweeper; `quine/` the Quine compiler; `ports/` doom;
`tests/` host harnesses with fake console/disk/screen and golden files in `tests/cases`; `docs/` all documentation.

## Releases
- `v1` (0.5.62) is the last all-C snapshot (GitHub release with binaries). Make a release with `gh release create <tag> <files> --notes-file ...` after a tagged, tested commit; the owner decides when.
- Rust: `. "$HOME/.cargo/env"` first (cargo is not on the default PATH). Target `aarch64-unknown-uefi` is installed. See docs/RUST.md.
