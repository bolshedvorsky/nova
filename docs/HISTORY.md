# Nova: how it looks over time

A visual log of the OS at each major iteration. Screenshots are taken from the real VM (not mocked) by
`scripts/tour.sh`, which boots the current disk and captures the main screens without needing the mouse. Files are
named `docs/screenshots/v<version>-<NN>-<screen>.png`, where `<version>` is the number `ver` prints (`0.6.<prompts>` since 0.6; 0.5.x before).

**How to add an iteration** (do this at each major milestone, e.g. after a merge that changes what the user sees):
1. `make everything && ./scripts/make-disk.sh`
2. `./scripts/tour.sh` (about two minutes; leaves the desktop open, then power the VM off).
3. Add a section below, newest first, with the images and one line on what changed since the previous section.
4. Commit the PNGs together with this file.

Earlier iterations (shell, MiniC, `nc`, Doom, first desktop) were not captured at the time, so the log starts at 0.5.50.

---

## v0.7.304 - the manual, and more networking (prompts 299-303)

* **`man`**: a page for every command and program (97), grouped and searchable, in a window (Nova menu > Manual) or full
  screen; `man -l`, `-k`, `-p` print text. A test fails when a program or kernel command has no page. `netcat` became `nc`.

![The manual's index, full screen](screenshots/v0.7.302-man-index.png)
![A page in the desktop window](screenshots/v0.7.302-man-window.png)

* **Listening sockets and `httpd`**: Nova serves files to the Mac (546 KB in 90 ms), `nc -l` receives them. Paths that leave the
  directory get 403. A program stopped with Ctrl-C loses its port after 8 s.

![httpd serving the Mac's requests: 200, 404 and a refused ../](screenshots/v0.7.304-httpd.png)

* **Pipelined TCP sending**: up to 8 segments on the wire before the first acknowledgement, go-back-N after a second of silence. A
  546 KB file left Nova for the Mac in 25 ms, byte for byte (the 1.1 s on the screen is `nc -w 1` waiting for an answer).

![nc sending /www/doom.bin to the Mac](screenshots/v0.7.304-tcp-upload.png)

* **Background lease renewal**: after half the lease the idle hook renewed the address by itself, unattended (half an hour on the VM).

![the log after 32 minutes: lease renewed in the background, lease age 119 s](screenshots/v0.7.304-lease-renewal.png)

* **HTTPS**: a TLS 1.3 client and everything under it written for Nova (SHA-2, HMAC/HKDF, AES-GCM, X25519, big numbers, ECDSA P-256/P-384,
  RSA PKCS#1/PSS, X.509 chains, host names, dates), tested against the published vectors, against OpenSSL and against five real web sites.
  `wget https://...` checks the certificate chain against the Mac's 150 system roots (copied to `/etc/ssl/cacert.pem` by `make-disk.sh`).

![wget over HTTPS on the VM: example.com and Wikipedia checked; the Mac's self-signed server only with -k](screenshots/v0.7.304-https-more.png)

## v0.7.298 - networking (prompts 288-298)

* Nova is on the network: the resident service `netd`, Unix tools (`ping`, `ifconfig`, `arp`, `netstat`, `host`,
  `traceroute`, `ntpdate`, `wget`, `nc`) and per-task traffic in the Activity Monitor. The `nc` file manager and the
  Freeciv port were removed.

![ifconfig, ping, host and arp](screenshots/v0.7.298-net-tools.png)
![wget from a server on the Mac, ntpdate and netstat](screenshots/v0.7.298-net-wget.png)
![Activity Monitor, Network tab, after two 6 MB downloads](screenshots/v0.7.298-net-activity.png)

## v0.6.282 - nrc compiles Nova's own source (prompts 279-282)

* `nrc`, the compiler that runs on Nova, grew modules, generics, `Option`/`Result`, `&str`, traits, `Drop`, `Vec` and `String`. Programs it builds
  can use `nova-sys`, the kernel interface the Rust programs use. Stage by stage:

![A program nrc compiled on Nova calls the firmware and the kernel](screenshots/nrc-kernel-calls.png)
![Generics, Option and Result, compiled on Nova](screenshots/nrc-generics.png)
![Traits and derives, compiled on Nova](screenshots/nrc-traits.png)
![Vec and String, compiled on Nova](screenshots/nrc-collections.png)
![apps/hello, unchanged, compiled and run by nrc on Nova](screenshots/nrc-hello.png)

## v0.6.246 - a second core (prompt 246)

* The VM has two cores. Nova stays on the first; programs hand compute work to the second (`parallel`), and the Activity
  Monitor shows the load of each.

![Activity Monitor with both cores computing](screenshots/v0.6.246-cores-activity.png)

## v0.6.244 - a sturdier kernel before networking (prompts 229-243)

* A faulting program is ended with a report and Nova carries on; what any program held is given back; kernel code and page
  zero are read-only.
* Preemption: Ctrl-C stops a program that only computes, a busy or crashing desktop program no longer takes the desktop
  with it, and a command in the Command Prompt lets the other windows run. `ps` and `kill`.
* The DOS tools and prompt are gone: Unix utilities in `/bin` and a POSIX-style shell with scripts.
* Cooperative pthreads, piped input and random numbers for C programs; 4096 files; `make smoke` checks it all on the VM.

![The new shell](screenshots/v0.6.244-shell.png)
![Programs that fault are contained, and their memory comes back](screenshots/v0.6.244-crashes.png)
![A command running while Clock and Calculator stay live](screenshots/v0.6.244-desktop-command-and-apps.png)
![ps in the desktop's Command Prompt](screenshots/v0.6.244-ps.png)
![Threads, a piped C program and random bytes](screenshots/v0.6.244-threads-pipes-random.png)
![Doom still runs](screenshots/v0.6.244-doom.png)

## v0.6.227 - Diablo (DevilutionX), C++ and SDL (prompts 216-227)

DevilutionX 1.5.5 runs as `diablo` (Nova menu > Diablo): menus, the town, walking by mouse and saving were tried. On the way
Nova got a C++ runtime, SDL, more of libc, files over 256 KB, a 1 GB disk and 1 GB of memory. The game's own screens are
not shown here: the artwork is Blizzard's.

![Diablo in the Nova menu](screenshots/v0.6.227-nova-menu-diablo.png)
![The C++ runtime check](screenshots/v0.6.227-cxxtest.png)
![The SDL check: palette, keys, mouse](screenshots/v0.6.227-sdltest.png)
![The game's libraries reading an archive](screenshots/v0.6.227-libtest.png)
![Copying a file over 256 KB](screenshots/v0.6.227-large-file-copy.png)

## v0.6.214 - Freeciv, stage 2: cities and research (prompt 213)

`civ` can found cities, show a city (worked squares, food, shields, trade, buildings), choose or buy production, pick
research and list the game's messages. The mouse pointer is visible on black now.

![A city](screenshots/v0.6.214-freeciv-city.png)
![Choosing research](screenshots/v0.6.214-freeciv-research.png)
![Messages](screenshots/v0.6.214-freeciv-messages.png)

## v0.6.212 - Freeciv, stage 1 (prompt 210)

`civ` is Nova's own client for Freeciv 1.7.2, with the server and computer players in the same program: the map with
Freeciv's tiles, moving units and ending turns.

![Freeciv on Nova](screenshots/v0.6.212-freeciv-stage1.png)

## v0.6.199 - Nova's own console, Ctrl-C, a resident desktop, a write-back cache (prompts 194-197)

The text console is now Nova's own and fills the screen at 1920x1200. Ctrl-C stops listings, batch files, pipes and printing
programs. The desktop is loaded once and registered as a service (`svc`). File writes go through a write-back cache, which has
nothing to show on screen.

![ver, svc and dir /bin on the full-screen console](screenshots/v0.6.199-02-shell-dir.png)
![Ctrl-C stops a looping batch file](screenshots/v0.6.199-02b-ctrl-c.png)
![nano](screenshots/v0.6.199-03-nano.png)
![nc](screenshots/v0.6.199-04-file-manager.png)
![Realms](screenshots/v0.6.199-09-realms-game.png)
![the desktop's Nova menu](screenshots/v0.6.199-11-desktop-nova-menu.png)

## v0.6.195 - Terminus font, desktop as its own program, a stricter nrc

The whole system uses the Terminus 8x16 font; the window system moved out of the kernel into `/bin/desktop`; `nrc` gained type
and flow checks and `for` over slices, and compiles solutions to Advent of Code 2025 on Nova itself.

![desktop](screenshots/v0.6.195-terminal-aoc.png)

## 0.6.130: a clipboard bridge to the Mac (prompts 128-130)

Copy on the Mac, paste into Nova and back. The host's clipboard sharing needs guest tools, so the VM's serial port is wired to the Mac and the desktop session speaks a small protocol over it: chunks of 192 bytes with a CRC and an acknowledgement each, because a raw burst over the virtual UART loses data (a 20 KB test delivered 12 KB). `scripts/vmclip.py watch` keeps both clipboards in sync; a 40 KB clipboard round-trips byte-identical in half a second. The first, simpler helper, `scripts/vmpaste.sh`, types text through the virtual keyboard.

## 0.6.128: a modern flat look, CI fixed (prompts 126-127)

The Windows 2000 bevels are gone: soft grey faces, 1 px borders, a solid indigo title bar with flat white caption buttons, light inactive windows, a vertical gradient desktop and a flat taskbar. Only `nova-gui::{theme,look}` and the taskbar drawing in `nova-wm` changed; window geometry did not, so no client needed edits. GitHub Actions had been cancelled on every push because the `macos-14` runner label was retired; both workflows now use `macos-15`.

![Files in the flat look](screenshots/v0.6.128-modern-flat-look.png)

## 0.6.125: the GUI as a layer, a dead code audit (prompts 122-125)
The apps no longer carry their own widget logic: `nova-gui::widgets` is the layer that exposes the key concepts, and Code, Files, Terminal,
Log Console and Minesweeper call it (`TextField` for typed text, `Prompt` and `Confirm` for the inline name box and question, `ScrollBar`,
`MenuSystem` for the menu bar plus right-click popup, `ClickTracker` for double clicks, `Event::key()` instead of scan codes); `edit` and `nc`
share `TextField` too. Typing a name no longer accepts a `/`. A dead code audit removed 10 unreferenced public functions (the build has no
warnings); the C that is left is `libs/libc` and the Doom glue (see `docs/IDEAS.md`). This file is now sorted newest first.

![Files: Ctrl-N opens the shared Prompt, the scroll bar is the shared one](screenshots/v0.6.125-files-prompt-shared-widgets.png)

## 0.6.122: file menus, file management, window sizes (prompts 120-121)
Files has a menu bar (File, Edit, View, Window) and manages the disk: new file and folder, rename, delete, cut/copy/paste. Code has File >
New / Open / Save As, `edit` and `nano` a File menu of their own. Verified on the VM: New File made `todo.txt` on the disk, Window > Large
resized the window, Del + y removed the file again.

![files file menu](screenshots/v0.6.122-files-file-menu.png)

## 0.6.119: a system clipboard and context menus (prompt 119)
The GUI service gained a text clipboard shared by all programs (`clip_set` / `clip_get` at the end of the `NovaGui` table), and
`nova-gui::ui::PopupMenu` is the one right-click menu. Verified on the VM: Copy Path in Files, then Paste from Code's menu and from
the Terminal's menu inserts `/hello.rs`.

| | |
|---|---|
| ![files menu](screenshots/v0.6.119-files-context-menu.png) **Files: right click selects the row; Open, Copy Path, Copy Name, Refresh** | ![code menu](screenshots/v0.6.119-code-context-menu.png) **Code: Cut, Copy, Paste, Select All/Line, Undo, Toggle Comment** |
| ![terminal menu](screenshots/v0.6.119-terminal-context-menu.png) **Terminal: Paste, Copy All, Clear** | |

## 0.6.118: the Code editor, Minesweeper as a window, one light application look, mouse wheel (prompts 112-118)
`code` is a desktop client (toolbar with Run/Build, tab, syntax colours, output panel, selection and clipboard); Run saves, builds
with `nrc` and runs the program on Nova. Minesweeper is a window on the same widget toolkit (`nova-gui::ui`), and Files, Calculator,
Clock, Terminal, Log Console and Activity Monitor share its light look inside the Windows 2000 frames (a dark first version was
made lighter on request, prompt 118). The USB tablet's wheel scrolls Files, Terminal, the Log Console and Code. The disk no longer
carries any C sample files: the seeded programs are Rust, built with `nrc`. Captured on the VM with `scripts/mouse.sh` and `scripts/capture.sh`.

| | |
|---|---|
| ![code editor](screenshots/v0.6.120-code-editor-gui-run-select.png) **Code: Run built and ran `/demo.rs`; a dragged selection; the output panel with the exit status** | ![nova menu](screenshots/v0.6.118-nova-menu-code-editor.png) **The Nova menu now lists Code Editor** |
| ![minesweeper](screenshots/v0.6.120-minesweeper-gui-lost.png) **Minesweeper (Expert) after hitting a mine: mines shown, the exploded one red, the dead face** | ![files, calculator, clock](screenshots/v0.6.120-light-files-calc-clock.png) **Files, Calculator and Clock** |
| ![activity monitor](screenshots/v0.6.120-light-activity-monitor.png) **Activity Monitor** | ![log console](screenshots/v0.6.120-light-log-console.png) **Log Console** |

## nrc grows: enums with data, tuples, slices (prompts 105-107)
Verified on the VM with the extended compiler: `nrc` compiled itself again on Nova (`fc` shows `/nrc2.efi` identical to
`/apps/nrc.efi`) and compiled the `variants` and `tuples_slices` tests, which print the same numbers as in the emulator.

![tuples and slices compiled on Nova](screenshots/v0.6.109-nrc-tuples-slices-on-nova.png)

## nrc: a Rust compiler that compiles itself on Nova (prompt 103)
Verified on the VM: `nrc /nrc/demo/hello.rs -o /hello.efi`, then `nrc /nrc/src/main.rs -o /nrc2.efi`; after a reset `fc` reports no
differences against `/apps/nrc.efi` (the self-hosting fixed point) and the compiled `hello` runs (`[exit 0x7]`).

![nrc on Nova](screenshots/v0.6.105-nrc-on-nova.png)

## 0.6: the indigo Windows 2000 desktop (prompts 93-102)
A taskbar with the Nova menu instead of Program Manager, a Files icon on the desktop, the Files file manager, the hinted UI
font, indigo as the primary colour. Captured with `scripts/mouse.sh` and `scripts/capture.sh` on the VM.

| | |
|---|---|
| ![desktop](screenshots/v0.6.104-tour-1-desktop.png) **The bare desktop: taskbar, Nova button, Files icon** | ![files](screenshots/v0.6.104-tour-2-files.png) **Files opened from the desktop icon** |
| ![folder](screenshots/v0.6.104-tour-3-folder.png) **Browsing `/apps`** | ![windows](screenshots/v0.6.104-tour-4-windows.png) **Files, Calculator, Clock and Terminal, each with a taskbar button** |
| ![nova menu](screenshots/v0.6.104-tour-5-nova-menu.png) **The Nova menu** | |

## Windows 2000 theme and top taskbar (prompts 93-95)

| | |
|---|---|
| ![nova menu](screenshots/v0.5.94-win2k-nova-menu.png) **Nova menu on the top taskbar** | ![calculator](screenshots/v0.5.94-win2k-calc-from-menu.png) **Calculator launched from it, with its taskbar button** |

## Kernel threads (prompt 80)
Cooperative kernel threads, semaphore, lock and condition variable (`kernel/src/thread.rs`, host tests only so far); the VM still boots to the desktop.

![desktop after kernel threads](screenshots/v0.5.82-boot-prompt.png)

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
