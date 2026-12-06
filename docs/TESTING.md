# Testing Nova - boot it and check everything

## 0. Smoke test (automatic)
`make smoke` updates the disk, boots the VM and runs `scripts/smoke.sh` inside it (shell and tools, fault containment,
Ctrl-C, `systest`, threads, C pipes, random numbers, `nrc` and every one of its examples (compiled and run on Nova, the
output compared with what the `rustc` build printed on the Mac), the system trace; a stuck run saves
`build/smoke-trace.log`), reading the report from the serial port. Exit 0 = all passed.

The test types its commands over the serial line too (below), not on the virtual keyboard, which can lose keys. So
`make smoke` does not test the keyboard: its Ctrl-C check raises the interrupt over the serial line.
It powers the VM off first. It does not cover the desktop, the games or the editors: the checklists below do.

## 1. Build and boot
    cd ~/Repositories/os
    ports/doom/fetch.sh        # once: Doom engine source + Freedoom data (not stored in git)
    make everything              # the Rust kernel and programs, the C library, Doom, the nrc compiler
    make run                     # builds the disk image (keeps your saved files) and starts the "Nova" VM

If the VM is already running, stop it first (`python3 scripts/utm.py stop`). `FRESH=1 make disk` wipes
the disk and starts clean. Click inside the VM window to give it the keyboard (right Command releases it).
Automated checks on the Mac (no VM needed): `make test` (must exit 0: Rust host tests, libc host tests, nrc tests; `make test-rust`, `make test-libc` and `make test-quine` run one group). The disk update installs the Rust kernel as the boot kernel (`EFI/BOOT/BOOTAA64.EFI`) and removes programs earlier builds shipped under other names.

## 2. Checklist inside the VM (type at the `nova:/>` prompt)
| What | Command | Expect |
|---|---|---|
| Shell and tools | `help`, `ls -l`, `tree`, `cat /usr/src/nrc/examples/hello.rs \| grep main`, `echo hi > a.txt`, `cp a.txt b.txt`, `mkdir x`, `cd x`, `crash read`, `crash leak` then `mem` (unchanged), `crash spin` then Ctrl-C, `ps`, `crash null`, `crash kernel`, `./demo.sh me`, a `for` loop typed over three lines, `while true; do true; done` then Ctrl-C, `threadtest` | commands work, prompt shows the directory |
| Editors (programs `/bin/nano.efi`, `/bin/edit.efi`) | `nano a.txt` (^O save, ^X exit), `edit a.txt` (Ctrl-S, Ctrl-Q); new name = new file on first save; `nano NOTES.TXT` opens `notes.txt`; also from the desktop (Text Editor) | key bar, save, undo with Ctrl-Z, `[exit 0x0]` after quitting |
| Desktop (GUI service) | `gui` | Program Manager appears; **mouse** moves the arrow; click, double-click an icon, drag group title bars, open menus (also F10 + arrows); `File > Exit Nova...` then OK returns to `nova:/>` |
| Clock, Calculator | in Program Manager: Accessories > Clock, Calculator (double click or Enter) | each opens its own window; both can be open at once; drag them, click to raise/focus (title bar goes navy), calculator buttons by mouse and keys, Esc closes the Clock, minimise shows an icon at the bottom right |
| Terminal | Main > Command Prompt | a black window; type `ver`, `dir`, `echo hi`, `cd bin`, `dir`, Up arrow recalls, PgUp scrolls, drag its border to resize, `exit` closes it; `nc` or `edit x.txt` inside it switches to the console and comes back after a key |
| DOS Box | Accessories > DOS Box | nested shell full screen; `exit` returns to the desktop |
| Games from the desktop | Games > Minesweeper, Doom; Realms via Run... `apps/realms` | full-screen program, quitting returns to the desktop (key press) |
| Resolution | `mode 1920x1200`, then `gui` | the desktop is 3x scaled, mouse position matches |
| Runtime conformance | `systest` (run it twice) | every group `PASS`, `175 checks, 0 failed: ALL PASSED`, `[exit 0x0]` |
| Native program | `apps/hello first second` | argv listed, `[exit 0x2a]` (Rust `hello`) |
| Doom | `/bin/doom` (arrows, `z` fire, Space use, Esc menu) | game runs, quitting returns to Nova |
| Strategy game | `apps/realms` (mouse: select, drag box, right-click orders) | title screen, playable skirmish |
| Compiler ON Nova | `nrc /usr/src/nrc/examples/hello.rs -o /hello.efi`, then `reset` the VM (Nova sees new files at boot), then `hello` | `Hello from Nova!` |
| Self-hosting | `nrc /usr/src/nrc/src/main.rs -o /nrc2.efi`, reset, `fc nrc2.efi /bin/nrc.efi` | `FC: no differences encountered` |

Notes: the mouse needs the USB tablet (part of the VM UTM creates); the C compiler and some programs only
appear after a reboot because Nova rescans the disk at boot (the services layer in POSIX Tier 1 will remove that).
If something fails, note the command and what you saw; that is enough to debug.

## Logging checklist (type at the `nova:/>` prompt)
1. `log` shows the boot (kernel: "Nova ... starting", disk: "volume loaded: N files", input: "USB tablet found" if the
   tablet is attached, "boot complete"). `log -l warning` shows only warnings and worse.
2. `hello` then `log -f exec`: lines "start ..." and "... exited with status 0 after N ms". `log | find "exec"` works.
3. `log level` lists thresholds; `log level disk debug`, `dir`, `log -f disk` shows debug detail; `log level all info` resets.
4. `edit` a file, save, quit; `log -f app` shows "edit: editing ..." and "edit: saved ...". Same for `nc` (copy/delete) and `cc`.
5. `log save`, then `type /var/log/nova.log` (or `/var/log/nova.log.1` after the next boot): the same lines with timestamps.
6. `log level file debug`, `log level input verbose`, `gui`, move the mouse, quit the desktop, `log -f input`:
   pointer reports (verbose, at most 4 per second). `log level input info` afterwards.
7. `gui`: Accessories > Log Console opens a window; Level / Facility buttons (left/right click), Follow, Clear, scroll
   bar work; entries appear live as you open Clock (gui debug level: `log level gui debug`). "Log (text)" runs logview.
8. `logview` on the console: scroll, `3` (warnings), `f`, `/tablet`, Space (follow), `c`, `q`. Try after `mode 1920x1200`.
9. `log level app debug`, `log save-config`, reboot: `log level` still shows app = debug and /etc/nova.ini keeps `resolution=`.
10. After a reboot `/var/log/nova.log.1` holds the previous boot and `/var/log/nova.log` the current one.
## Rust kernel (`nova-kernel`) on the VM
Host side: `make rust && make test` must exit 0 (the Rust kernel's `log` output is compared with `tests/cases/log.expected`).
Since the swap (phase 6) it is the only kernel. Boot it (the VM must be powered off):

    make
    ./scripts/make-disk.sh
    ./scripts/run.sh                          # or simply: make run

**Going back to the all-C system:** the `v1` GitHub release has the last all-C binaries (kernel + programs); there is no C
fallback kernel on the disk any more (`make-disk.sh` removes a stale `EFI/BOOT/NOVAC.EFI`).

Checklist (type at the `nova:/>` prompt of the Rust kernel):
1. The banner shows `Nova 0.5.<N> (arm64) - Rust kernel; ...` and the prompt `nova:/> ` appears within a few seconds.
2. `ver` and `about` show the version and git hash; `help` lists commands by group; `help dir` explains one.
3. `log -n 40` shows the boot entries in C order: starting, boot volume (debug), volume loaded: N files, M directories, previous
   log moved to /var/log/nova.log.1, USB tablet found (or "no USB devices"), commands registered, services protocol published
   (version 9, 240 bytes), boot complete. `log stats`, `log level`, `log level disk debug`, `log save`, `log tail` (any key stops).
4. `dir`, `dir bin`, `cd bin`, `cd ..`, `type /etc/nova.ini` (temporary commands on the RAM store), `cd nothere` complains.
5. Programs by name, with or without `.efi`, from the cwd and from `/apps`: `hello`, `hello` (shows `[exit 0x2b]`, argv, and
   `services: version 4 ... up N ms`), `probe` (USB devices, raw pointer reports), `nc`, `nc`, `edit`, `logview` (shows the kernel log through
   the services `log_*` functions), `cc`/`run`. After a program that wrote files, `dir` shows them.
6. Graphics programs after a mode with `mode` are NOT available (no `mode` command yet): check Minesweeper/Realms only at the
   default resolution; the desktop `gui` command is not in this kernel (`Bad command or file name`).
7. Mouse: `probe` or Minesweeper shows pointer reports from the USB tablet (services `pointer`).
8. Up/Down recall history, Backspace edits; Ctrl-C in `log tail` is not needed (any key).
9. `reboot` restarts, `shutdown` powers off, `exit` returns to the firmware menu. After a reboot `type /var/log/nova.log` has the entries.

RAM store and disk (phase 5B; then at the prompt):
10. `dir` shows the seeded `demo.bat` next to the disk's files; `log -n 40` has
    `volume loaded: N files, M directories in T ms` (the `EFI` directory is not counted).
11. Programs that create files show up at once: run `cc`/`edit` (or `hello` if it writes), save a file, quit, `dir` lists it
    (this is the rescan after every program: `log level disk debug` then `log -n 10` shows `rescan: 1 files read or updated`).
    Run a program twice in a row: the second time `rescan: no changes` (debug), nothing is forgotten.
12. Persistence: `cd bin`, `cd ..`; create files with `edit`; `reboot`; the files and directories are still there. Files saved by
    kernel commands (redirect, `copy`, `ren`, `md`, `del`, `rd`) are on the disk too: power off and boot again;
    `dir` shows the same. Deleting or renaming in the Rust kernel removes the old name on the disk.
13. Tree copy/move (`copy`/`move`, or `ren dir newdir`): copy a directory
    with a subdirectory, the copy has all files; a directory into itself is refused; an existing file is not overwritten without asking.
14. A program that creates a directory and a file in it (e.g. `systest`, or `md x` then a program writing `x\a`): after the
    program, `dir x` shows the file; `echo hi > x\sys.txt` works. Delete a file with a program; `dir` no longer lists it.
15. A big file (over 256 KB, e.g. `/bin/doom.efi` if installed): `dir` lists it with its real size, `type` shows nothing, `del` removes it on the disk, `doom` still starts.
17. Display (5D): `mode list` shows all firmware modes, `<-- current`, `[saved default]`, "(exact Nx ...)"
    like the C kernel; `mode 1280x800` switches, prints "saved as the default", screen has no leftovers; `type /etc/nova.ini` shows
    `resolution=1280x800` and still `startup=`/`loglevel=`/`log.*=`; `reboot` keeps the resolution and `log` shows "applying saved
    resolution"; `mode 99` / `mode banana` print the errors; `mode default` removes the line. After `mode 1920x1200` start a graphics
    program (`doom`, `gui`): picture integer scaled (3x), black borders, and after it exits nothing is left outside the text area.
    Pointer in the desktop follows the tablet exactly (corners reach 0,0 and 639,399), buttons work.
16. /etc/nova.ini: with `/etc/nova.ini` edited behind the kernel's back by `mode` (display agent) the next rescan reloads it; `type /etc/nova.ini` shows the new line.
10. Anything black, frozen or rebooting: note the last line of `log -n 20` if the prompt is still there; else the screen.
## Rust games (`realms`, `winmine`) on the VM
Install with `./scripts/make-disk.sh` (it copies every `target/.../*.efi` to `/apps`). Run from the shell prompt AND from
the desktop's File Manager / `nc` (Enter on the file). Do each once at 1280x800 and once after `mode 1920x1200`.
1. `realms`: the title screen appears centred and scaled (2x / 3x), cursor visible. Move the mouse: **the arrow follows the
   pointer exactly** (this is the services `pointer` path; if it only works with arrows/keys, say so). Left click on map buttons,
   Difficulty, Start Game. Keys 1-3, arrows, Enter work.
2. In game: click the town hall, **T** trains a peasant (gold 400 -> 350); drag a box around the 3 peasants, right click a gold mine
   (they mine), **B** then **F** then click to place a farm; minimap click jumps, right click on it orders; **P** pauses, **Space**
   jumps to an attack, **F10** menu: Resume / Restart / Quit to Nova. Esc in game opens the same menu.
3. `realms` exits: title Quit button, Esc on the title, menu > Quit to Nova. Each returns to a **clean shell prompt** (black screen,
   cursor, typing works). Run it again right after.
4. Map Greenwood, Normal: the same start, look and speed as in the C version (release `v1`).
5. `winmine`: the grey desktop with the Win 3.1 window appears centred. Left click opens cells (first click safe), right click
   cycles flag / ? / none, both buttons (or middle) on a number chords, the smiley starts a new game, the LED timer counts.
6. Menus: click **Game** / **Help**, hover, F10 + arrows + Enter, underlined letters (e.g. F10 then X). Game > Marks (?), levels
   (window resizes, stays centred), Best Times..., Help > About. Win a Beginner game under 999 s: the name dialog appears, type,
   Enter: Best Times opens and `winmine.ini` is written (`type winmine.ini` in the cwd).
7. `winmine` exits: **click the window's close box (top-left)**, **Esc with nothing open** (Esc with a menu open only closes
   the menu), Game > Exit. Each returns to a clean shell prompt.
8. Keyboard play: arrows move a dotted cursor, Space/Enter reveal (chord on a number), F flag, M question mark, C chord, F2 new game.
## Rust desktop clients (`progman`, `clock`, `calc`, `terminal`, `logwin`) on the VM
Host tests (`make test`) draw every client into memory and compare the pixels with the hashes of the former C clients
(`libs/nova-clients/tests/reference/c_hashes.txt`), replay the C scenarios (menus, ini, terminal session) and drive
each client with keys and mouse on a fake GUI service. What only the VM can show: the real service, the mouse, the RTC, the
firmware file protocol. `scripts/make-disk.sh` copies the programs to `/apps` (power the VM off first).
1. `gui` starts the desktop. In Program Manager run `Run...` (File menu) and type `@clock`, then `@calc`, `@terminal`,
   `@logwin`: each opens its window (Clock at 420,60, Calculator at 200,80, Terminal at 60,50, Log Console at 40,30) with
   the Windows 3.1 look. Starting one twice raises the window.
2. Clock: hands move once a second, digital time and date (RTC) match `time`/`date`; Esc and the close gadget close it.
3. Calculator: mouse presses show the pushed look and fire on release over the same button, a press released elsewhere does
   nothing; keys 0-9 + - * / = % . , Enter, Backspace, Esc (C), Del (CE), `q` sqrt, `r` 1/x, `n` +/-; MS/MR/M+/MC show an `M`.
4. Terminal: `ver`, `dir`, `echo hi`, `cd bin`, `cd ..`, `cls`, Up/Down history, Left/Right/Home/End/Del/Esc editing,
   PgUp/PgDn scrollback, resize the window (the grid follows), `nc` and `edit x.txt` leave the desktop and come back,
   `exit` closes. Long output wraps at the window width.
5. Log Console: lines appear while you work in other windows, keys `1`..`6`, `f`/`F`, Space, `c`, Up/Down/PgUp/PgDn/Home/End,
   mouse buttons (left = next, right = previous), the scroll bar pages; Clear empties the kernel log too (`log` shows it).
6. Program Manager: the `gui` command starts `/bin/progman.efi`: groups tiled, menus (F10, mouse hover and accelerators), Run/About/Exit dialogs, double click
   and Enter start items, minimise/maximise/drag group windows, Window > Tile/Cascade, Tab cycles, `/progman.ini` extra groups
   and items appear, `[Launch]` aliases (`clock=clock`) start the programs, games (`/bin/doom`, `winmine`) return to the
   desktop without "Press any key".
7. Mouse works in every window; typing goes to the focused window only; after leaving the desktop (`Exit Nova`) the shell
   prompt is clean.
## System programs on the VM (`probe`, `gopmodes`, `systest`)
Host tests (`make test`) cover the conformance logic against a temp directory;
only the firmware side is checked here. Power the VM off, `./scripts/make-disk.sh`, boot.
1. `systest` (run it **twice**): every group prints `PASS`, the last line is `N checks, 0 failed: ALL PASSED`, `[exit 0x0]`; the
   directory `rtest_d` is gone afterwards. A `FAIL line N: ...` line names the check (file `systest-core/src/*.rs`); send it with
   `log -n 40`. Groups that depend on the firmware (files: rename/remove_dir semantics, case-only rename) may need adjusting, not the kernel.
7. `gopmodes` lists the modes with the current one marked ; `gopmodes 2` switches (then `cls`, and
   `mode` back to the usual resolution).
8. `probe` prints the GOP, the USB interfaces (the tablet shows as HID without boot protocol) and, for 8 s, raw tablet reports
   (move the mouse), then the pointer devices before/after "connect all" like `probe`. 
## Networking (`net`, `netd`) on the VM
UTM: the VM needs a network card (Network: "Shared Network", card virtio-net-pci). Details: [NETWORK.md](NETWORK.md).
1. `net`: "the network service is not loaded", then `net0: mac ...  link connected  mtu 1500  [.../pci/mac]`, exit 0.
   "no network device" means the firmware offers no Simple Network Protocol: check the VM's network card.
2. `net up`: an address (UTM shared network: usually 192.168.64.x/24), router, DNS and lease, exit 0. `svc` lists `net`.
3. `net`: the same address and counters; `netd`: "already loaded", exit 1.
4. `net ping` gets 4 replies from the router, exit 0. `net ping 192.0.2.1 1` (nobody there): `no answer`, exit 1;
   `net ping 1.2.3`: `not an address`, exit 2.
5. In background: from the Mac, `ping -c 5 <Nova's address>` while Nova sits at the prompt: 5 replies; `net` then shows
   "answered N ping". Again with the desktop up (`gui`, then ping from the Mac), during `crash spin 30` (a program that
   never calls the kernel) and while Doom plays. `svc` shows how many background rounds ran inside programs.
   `crash spin` (endless) still stops with Ctrl-C.
6. `net down`, `net` shows down; `net ping` brings it up again by itself.
7. `log -n 20` shows `net: service loaded`, `net: device ... up`, `net: address ...` (facility `app`).
8. The tools: `ifconfig`, `arp`, `ping -c 3 <router>`, `host example.com`, `traceroute <host>`, `ntpdate`,
   `wget http://example.com` exit 0; `netstat` shows no connection afterwards.
9. `nc` prints a reply: put a request with its closing blank line in a file, `cat req.txt | nc example.com 80`.
10. Ctrl-C in a transfer (`nc -w 60` to a server that stays silent): `netstat` shows the connection, and 30 s
    later it is gone.
11. Listening: `httpd /www` (a folder with a few files), then from the Mac `curl http://<Nova's address>:8080/file`: 200 and the
    same bytes (`cmp`), `/` a listing, a missing file 404, `/../x` 403; every request is printed; Ctrl-C stops it, and the port is
    free again 8 s later. `nc -l -o /tmp/up 9000`, then `nc <Nova> 9000 < file` on the Mac: `saved /tmp/up (N bytes)`, `cmp`
    equal. `netstat` shows `LISTEN` while one waits.
12. Sending: `nc -w 1 -i /www/big.bin <Mac> 8002` to a listener on the Mac (`python3` socket server): all bytes arrive, a
    546 KB file in well under a second. `log` shows `tcp_send ... sent again` only when frames were lost.
13. Background lease renewal: boot, `net up`, leave Nova alone for half the lease (30 min of the usual hour): `log` then has
    `net: lease renewed in the background` (the DHCP server shows the REQUEST).
14. HTTPS (host: `NOVA_ONLINE_TESTS=1 cargo test -p nova-net --test tls_interop` also checks real web sites with the Mac's roots). On the VM: `wget -O /tmp/e.html https://example.com` says `TLS 1.3, certificate checked (N trusted roots)` and `saved`, exit 0
    (needs /etc/ssl/cacert.pem from make-disk.sh and a set clock). `wget https://192.168.64.1:4433/` (a Mac `openssl s_server` with a
    self-signed certificate) is refused ("not trusted" or "not for this host name"); with `-k` it works and says the certificate
    was NOT checked. A wrong clock (`date`) makes real sites fail with "not valid yet" or "expired".

## The manual (`man`) on the VM
1. At the prompt `man`: the index, grouped (The shell, System, Files...); Down/PgDn move, Enter opens a page, `q` back, `q` quits to a clean prompt.
2. `man ls` opens the page at once; `man -l | more` lists everything; `man -k network`; `man -p ping` prints text; `man nosuch` says so, exit 1.
3. Desktop: **Nova menu > Manual** opens a window with the index; `/` searches, Enter opens, Esc/`q` closes it. In the Command Prompt window `man wget` opens the viewer in that window.

## Rust editors (`edit`, `nano`) and log viewer (`logview`) on the VM
Host tests replay the C golden sessions (`edit.expected`, `edit_posix.expected`, `edit_case.expected`, `logview.expected`)
byte for byte; the GOP drawing, ConIn, the firmware file protocol and the log service calls can only be checked here. Power the
VM off, `./scripts/make-disk.sh`, boot.
1. `mode 1920x1200`, `edit notes.txt`: blue editor on the **whole** screen (160x66; header, 64 text rows, F-key bar on the last
   row, fully visible, rows of text do not touch). Type, Enter keeps indentation, Tab = 4 spaces, arrows/PgUp/PgDn/Home/End.
2. Ctrl-S saves ("saved" in the header), Ctrl-Z undo, F12 redo, Ctrl-K cut line (twice = two lines), Ctrl-U paste, Ctrl-F
   find (Ctrl-N next, wraps: "Search Wrapped"), Ctrl-G go to line, Ctrl-L / F8 line numbers, F1 help (any key returns),
   Ctrl-Q or Esc on a modified file asks "Save changes?" (y / n / Esc).
3. `edit newfile.txt` and quit without saving: no file is created; save once: it appears (`dir`).
4. `nano notes.txt`: header "Nova nano 1.0", two-line key bar at the bottom. ^O write out (edit the name = save as; an existing
   other file asks "File exists, OVERWRITE ?"), ^R insert a file, ^W search, ^\ replace (Y/N/A), ^_ go to line (Ctrl-Shift-- or
   Ctrl-/ on some keyboards), ^C cursor position, ^K ^K ^U paste, ^Z undo, F12 redo, ^X exit (asks to save), ^G help.
5. A directory, a file over 256 KB and a missing directory in the path (`edit nodir\x.txt`) are refused with a message on
   the shell screen; Windows-style paths (`edit src\a.c`) and other letter case (`edit NOTES.TXT`) open the same file.
6. From `nc`: F4 on a file starts the editor named `edit`; `nano` and `edit` work from the
   shell prompt. After quitting, the shell prompt is clean (visible cursor, normal colours).
7. `logview` (after `mode 1920x1200`): full-screen log, coloured by level (critical white on red, error red, warning
   yellow, info grey, debug cyan, verbose dark grey), header says FOLLOW. Up/PgUp pause, End follows again, `3` shows
   warnings and worse, `6` everything, `f`/`F` step through facilities, `/tablet` Enter then `n`/`N`, Space toggles follow,
   Left/Right scroll sideways, `c` clears the kernel log (check with `log`), `q`, Esc or F10 quit cleanly.
8. While `logview` follows, run another program that logs (for example start `winmine`): new lines
   appear within a fraction of a second without flicker.

18. GUI service (5C; riskiest: interleaved `StartImage` on the 2 MiB task stacks and the AArch64 coroutine
    switch on real hardware): `gui` shows the desktop with Program Manager , the mouse arrow follows the tablet.
    Double-click Clock, Calculator, Terminal (type `dir`, `ver`), Log Console: each opens in its own window and all stay responsive while
    others are open (tick of the clock, calculator buttons, typing in the Terminal). Move, raise, minimise (icons bottom right, double click
    restores), maximise/restore, resize at the borders, system menu double click closes. Minesweeper and Realms (full screen, `!` games return
    straight to the desktop), File Manager (`nc`) and the editor leave the graphics, run on the text console, "Press any key", and come back with
    all windows intact. File > Exit Nova returns to the prompt; `gui` again works a second time (no leaked windows/tasks); `log -n 20` shows
    "desktop session started/ended" and the client task lines. With `startup=gui` in /etc/nova.ini the desktop starts after boot. No black flashes
    between clients; after exit the text console is intact.

## Screen size and full screen
Nova draws at the firmware's resolution (1280x800 by default). Resizing the VM window or going full screen does not
change that, because the guest has no way to learn the window size. Two ways to use a bigger screen:
- **Inside Nova:** `mode` lists the firmware's resolutions; `mode 1920x1200` (or a number) switches and is saved in
  `/etc/nova.ini` for every boot. Graphics programs (the desktop, Doom, Realms, Minesweeper) scale their 640x400 picture by
  the largest whole number that fits (1280x800 = 2x, 1920x1200 = 3x, 2560x1600 = 4x), so those resolutions look best.
  Text gets smaller at higher resolutions (the console font has a fixed size).
- **In UTM:** resize the window or go full screen; the picture scales.

## 3. What is verified where
See the status table in [DIRECTIONS.md](DIRECTIONS.md).

## Driving the mouse from a script (no Mac cursor needed)
`scripts/utm.py move|click|dclick|drag|wheel ...` sends mouse events straight into the VM (started with `--control`), in guest pixels. Example: `python3 scripts/utm.py dclick 1087 240`. Your Mac cursor stays yours.

### Rust kernel: DOS layer (phase 5A)
Host: `cargo test -p nova-kernel` runs `kernel/tests/dos.rs`: the C shell's golden script
(`tests/cases/dos.in` -> `dos.expected`) byte for byte on `MemFs` and on the RAM store, `host_dos.c`'s services checks,
pipes into native programs, `%ERRORLEVEL%`, PATH order, batch flow, `startup=`, `help`/`mods`.
On the VM (then at the prompt):
1. `help` lists System / Tools / Files / Filters / Batch / Programs groups like the C kernel; `help dir`; `mods` shows core, dos, exec, display, gui, log with counts.
2. `ver`, `date`, `time`, `mem`, `about`, `color 1f` (then `color` resets), `calc 6 * 7`, `cls`.
3. `ls`, `ls -l /bin`, `ls *.rs`, `mkdir -p t/u`, `cd t`, `echo hi > a.txt`, `echo more >> a.txt`, `cat a.txt`, `cp a.txt b.txt`, `mv b.txt B.TXT`, `cd ..`, `cp -r t t2`, `find t2`, `du t2`, `rm -r t t2`, `df`.
4. Pipes: `cat big.txt | grep -i main | sort`, `ls /bin | wc -l`, `seq 20 | tail -3`, `echo abc | tr a-z A-Z`.
5. Programs: `hello` (the `.c` through `run`: prints and `[exit 0x7]`), `nc`, `hello | find H` (output of a native program is captured), `exec hello`, `nosuch` (Bad command or file name).
6. Batch: `ed t.bat` with `@echo off` / `echo args %1` / `if exist notes.txt echo yes` / `exit`, run `t X`; `echo %ERRORLEVEL%` after a failing and a succeeding command; `demo` (the seeded demo.bat).
7. `/etc/autoexec.bat`: create one with `echo autoexec ran`, reboot: the line appears before the prompt (`log` shows `running /etc/autoexec.bat`).
8. `startup=`: `make run` sets `startup=gui`: the desktop opens after boot and the prompt follows after File > Exit; `log | find startup` shows `startup command: gui`. With `startup=none` nothing runs.
9. A program calling `run_command` with input (Rust `terminal`, `systest`) gets the captured output of `echo hi` and `sort` with stdin text.


## Checklist after the swap (phase 6): the Rust kernel is the only kernel
Host: `make clean; make; make everything; make test` all exit 0. Then `./scripts/make-disk.sh` (VM powered off) on the old disk and boot:
1. The disk keeps your files; `dir bin` lists `nc edit nano probe gopmodes hello systest logview clock calc terminal logwin
   progman realms winmine doom` and `q`, and **no** `rnc`, `redit`, `rhello`, `posixtest`, `libctest` or other `r*.efi`; `EFI/BOOT/NOVAC.EFI` is gone.
2. Boot straight onto the desktop (`startup=gui`); Program Manager groups; Clock, Calculator, Terminal, Log Console; the
   `[Launch]` aliases `@clock`, `@calc`, `@terminal`, `@logwin`; games from the desktop (Minesweeper, Realms, Doom).
3. At the prompt: `nc`, `edit`, `nano`, `systest` run twice (`175 checks, 0 failed`), `probe`, `gopmodes`, `logview`.
4. `mode 1280x800`, `reboot`: resolution kept; files made before the reboot are still there; `shutdown` powers off.
5. Doom (`/bin/doom`) starts, plays, quits. nrc: `nrc /usr/src/nrc/examples/hello.rs -o /hello.efi`, reboot, `hello` (`Hello from Nova!`); self-hosting `fc` check as in section 2.

## Windows 2000 desktop, taskbar and Files (0.6) on the VM
1. `gui` (or boot with `startup=gui`): an indigo desktop and a grey taskbar along the top with a **Nova** button; no Program Manager.
2. Click Nova: a menu opens (Files, Command Prompt, Text Editor, Calculator, Clock, Log Console, games, Exit Nova); hover highlights an
   entry; click outside closes it. Choose Calculator: a window opens and a pressed taskbar button appears.
3. Windows: gradient title bar, minimise / maximise / close at the right, drag the title bar (stops below the taskbar), maximise
   fills the area below the taskbar, minimise removes the window and its taskbar button restores it, close ends the client.
4. Files: lists `/` with folder and file icons, sizes and types; double click or Enter opens a folder (address and title follow),
   Up and Backspace go up, header clicks sort, the scroll bar and PgUp/PgDn scroll, a letter jumps; Enter on a `.efi` runs it,
   on a text file opens the editor on the console and comes back.
5. File Manager text mode (`nc`) still works from Command Prompt; **Exit Nova** returns to the prompt.

