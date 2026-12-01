# Nova: how it looks over time

A visual log of the OS at each major iteration. Screenshots are taken from the real VM (not mocked) by
`scripts/tour.sh`, which boots the current disk and captures the main screens without needing the mouse. Files are
named `docs/screenshots/v<version>-<NN>-<screen>.png`, where `<version>` is the number `ver` prints (`0.5.<prompts>`).

**How to add an iteration** (do this at each major milestone, e.g. after a merge that changes what the user sees):
1. `make everything && ./scripts/make-disk.sh`
2. `./scripts/tour.sh` (about two minutes; leaves the desktop open, then power the VM off).
3. Add a section below, newest first, with the images and one line on what changed since the previous section.
4. Commit the PNGs together with this file.

Earlier iterations (shell, MiniC, `nc`, Doom, first desktop) were not captured at the time, so the log starts at 0.5.50.

---

## v0.5.76 - all Rust

![all-rust desktop](screenshots/v0.5.76-18-all-rust-desktop.png) **The final build: Rust kernel, Rust programs; only Doom and Quine stay C**

---

## v0.5.71 - the Rust kernel boots

![rust kernel](screenshots/v0.5.71-17-rust-kernel.png) **`nova-kernel` (Rust) booted on the VM, running C and Rust programs**

---

## v0.5.71 - Rust desktop clients

![rust desktop clients](screenshots/v0.5.71-16-rust-desktop-clients.png) **Rust Terminal, Clock and Log Console running as desktop clients**

---

## v0.5.67 - Rust file manager on the software console

![nc](screenshots/v0.5.67-15-rust-file-manager.png) **`nc` (Rust) filling the whole 1920x1200 screen**

---

## v0.5.66 - logging

![log console](screenshots/v0.5.66-14-log-console.png) **Log Console window on the desktop: live kernel log, level/facility filters**

---

## v0.5.64 - first Rust program on Nova (extra capture)

![rust hello](screenshots/v0.5.64-13-rust-hello.png) **`hello.efi`, written in Rust: argv, heap, services v3, exit 0x2b**

---

## v0.5.50 - everything is a program; GUI is a service with clients

What changed since the beginning: `nc`, `edit`/`nano`, MiniC `cc`/`run` are separate programs in `/apps`; POSIX Tier 1
(`posixtest` 282/282 on the VM); the desktop is a system service with Program Manager, Clock, Calculator and Terminal
as clients; Nova Realms runs; shell finds programs through `PATH`. Known gap: the mouse does not move on the owner's VM
(investigating, see `docs/IDEAS.md`).

| | |
|---|---|
| ![boot](screenshots/v0.5.50-01-boot.png) **Boot banner** | ![shell](screenshots/v0.5.50-02-shell-dir.png) **Shell, `dir apps`** |
| ![nano](screenshots/v0.5.50-03-nano.png) **`nano` as `/apps/nano.efi`** | ![nc](screenshots/v0.5.50-04-file-manager.png) **`nc` file manager** |
| ![minic](screenshots/v0.5.50-05-minic.png) **MiniC: `cc`, `run`** | ![posix](screenshots/v0.5.50-06-posix-selftest.png) **POSIX self-test, 282/282** |
| ![libc](screenshots/v0.5.50-07-libc-selftest.png) **C library self-test, 212/212** | ![realms menu](screenshots/v0.5.50-08-realms-menu.png) **Nova Realms menu** |
| ![realms](screenshots/v0.5.50-09-realms-game.png) **Nova Realms in game** | ![desktop](screenshots/v0.5.50-10-desktop.png) **Desktop (Program Manager client)** |
| ![clock](screenshots/v0.5.50-11-desktop-clock.png) **Clock client window** | ![calc](screenshots/v0.5.50-12-desktop-calculator.png) **Calculator client, 7*6 = 42** |

### Kernel threads (prompt 80)
Cooperative kernel threads, semaphore, lock and condition variable (`kernel/src/thread.rs`, host tests only so far); the VM still boots to the desktop.

![desktop after kernel threads](screenshots/v0.5.82-boot-prompt.png)
