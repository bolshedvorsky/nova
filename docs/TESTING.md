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
    ports/doom/fetch.sh        # once, optional: Doom engine source + Freedoom data (not stored in git)
    make everything              # the Rust kernel and programs, the C library, Doom (if fetched), the nrc compiler
    make run                     # builds the disk image (keeps your saved files) and starts the "Nova" VM

If the VM is already running, stop it first (`python3 scripts/utm.py stop`). `FRESH=1 make disk` wipes
the disk and starts clean. Click inside the VM window to give it the keyboard (right Command releases it).
Automated checks on the Mac (no VM needed): `make test` (must exit 0: Rust host tests, libc host tests, nrc tests; `make test-rust`, `make test-libc` and `make test-nrc` run one group). The disk update installs the kernel as `EFI/BOOT/BOOTAA64.EFI` and removes programs earlier builds shipped under other names. The `v1` GitHub release has the last all-C system.

Notes: the mouse needs the USB tablet (part of the VM UTM creates). The disk is rescanned after every program, so files a program
created show up at once; programs you copy to the disk behind Nova's back appear after a reboot.
If something fails, note the command and what you saw; that is enough to debug. `log -n 20` shows the last kernel messages.

## 2. First boot and the shell (type at the `nova:/>` prompt)
1. The banner shows `Nova 0.7.<N> (arm64)` and the prompt appears within a few seconds (or the desktop, when `startup=gui`: Nova menu > Exit Nova).
2. `ver` and `about` show the version and git hash; `help` lists the kernel's commands by group; `help log` explains one; `mods` lists the modules; `man` opens the manual.
3. `log -n 40` shows the boot in order: starting, boot volume, volume loaded (N files, M directories), previous log moved to
   `/var/log/nova.log.1`, USB tablet found, commands registered, services protocol published (version 9), boot complete.
4. Files: `ls`, `ls -l /bin`, `mkdir -p t/u`, `cd t`, `echo hi > a.txt`, `echo more >> a.txt`, `cat a.txt`, `cp a.txt b.txt`, `mv b.txt B.TXT`
   (names are case-insensitive), `cd ..`, `cp -r t t2`, `find t2`, `du t2`, `rm -r t t2`, `df`, `tree`. `cd nothere` complains.
5. Pipes and scripts: `cat big.txt | grep -i main | sort`, `ls /bin | wc -l`, `seq 20 | tail -3`, `echo abc | tr a-z A-Z`,
   `for f in *.rs; do wc -l $f; done`, `n=$(ls /bin | wc -l); echo $((n * 2))`, `./demo.sh me` (the seeded `/root/demo.sh`), `while true; do true; done` then Ctrl-C.
6. Programs: `hello a b` (argv, `services: version 9 ...`, `[exit 0x2a]`), `hello | grep services` (output of a program is captured),
   `exec hello`, `nosuch` (`not found`, status 127), `echo $?`. `calc 6 '*' 7`, `color 1f` (then `color`), `cls`, `time`, `date`, `mem`.
7. Containment: `crash read`, `crash null`, `crash kernel` each end the program with a report and leave the system running;
   `crash leak` then `mem` (memory unchanged); `crash spin` then Ctrl-C; `ps` lists the running programs.
8. `/etc/profile`: `echo 'echo profile ran' > /etc/profile`, reboot: the line appears before the prompt (`log` shows `running /etc/profile`). Remove it afterwards.
9. `startup=`: `make run` sets `startup=gui` in `/etc/nova.ini`: the desktop opens after boot and the prompt follows after Nova menu > Exit Nova; `log | grep startup` shows `startup command: gui`. With `startup=none` nothing runs.
10. `reboot` restarts, `shutdown` powers off. After a reboot `cat /var/log/nova.log` has the entries.
11. Anything black, frozen or rebooting: note the last line of `log -n 20` if the prompt is still there; else the screen.

## 3. Files and the disk
1. Persistence: create files and directories (`edit`, `mkdir`, redirects), `reboot`: they are still there. Deleting or renaming removes the old name on the disk too; power off and boot again to be sure.
2. A program that creates a directory and a file in it (`systest`): afterwards `ls` shows them. `log level disk debug` then `log -n 10` shows `rescan: 1 files read or updated`; a second run says `rescan: no changes`.
3. Tree copy and move: `cp -r` a directory with a subdirectory: the copy has all files; a directory into itself is refused; `mv` of a directory works.
4. A big file (over 256 KB, e.g. `/bin/doom.efi`): `ls -l` shows its real size, `rm` removes it on the disk.
5. `/etc/nova.ini` changed by `mode` is reloaded at the next rescan: `cat /etc/nova.ini` shows the new line.

## 4. Display
1. `mode` lists the firmware modes, marks `<-- current` and `[saved default]`; `mode 1280x800` switches, prints "saved as the default", the screen has no leftovers; `cat /etc/nova.ini` shows
   `resolution=1280x800` and still `startup=`/`loglevel=`/`log.*=`; `reboot` keeps the resolution (`log` shows "applying saved resolution"); `mode 99` / `mode banana` print errors; `mode default` removes the line.
2. After `mode 1920x1200` the text console fills the whole screen (120x37 cells, Terminus 16x32 glyphs), nothing is left outside the text area, and the desktop, Doom and the games scale their 640x400 picture by the largest whole number that fits (3x), with black borders.
3. `gopmodes` lists the modes with the current one marked; `gopmodes 2` switches (then `cls`, and `mode` back to the usual resolution).
4. Screen size: Nova draws at the firmware's resolution; resizing the VM window changes nothing in the guest. `mode` picks a bigger one (saved in `/etc/nova.ini`); in UTM the window can be resized or made full screen and the picture scales.

## 5. Logging (type at the `nova:/>` prompt)
1. `log` shows the boot (kernel: "Nova ... starting", disk: "volume loaded: N files", input: "USB tablet found" if the
   tablet is attached, "boot complete"). `log -l warning` shows only warnings and worse.
2. `hello` then `log -f exec`: lines "start ..." and "... exited with status 0 after N ms". `log | grep exec` works.
3. `log level` lists thresholds; `log level disk debug`, `ls`, `log -f disk` shows debug detail; `log level all info` resets.
4. `edit` a file, save, quit; `log -f app` shows "edit: editing ..." and "edit: saved ...".
5. `log save`, then `cat /var/log/nova.log` (or `/var/log/nova.log.1` after the next boot): the same lines with timestamps.
6. `log level input verbose`, `gui`, move the mouse, quit the desktop, `log -f input`: pointer reports (at most 4 per second). `log level input info` afterwards.
7. Desktop: Nova menu > Log Console opens a window; Level / Facility buttons (left/right click), Follow, Clear, scroll bar work; entries appear live as you open Clock (`log level gui debug`).
8. `logview` on the console: scroll, `3` (warnings), `f`, `/tablet`, Space (follow), `c`, `q`. Try after `mode 1920x1200`. While it follows, run another program that logs (start `winmine`): new lines appear within a fraction of a second without flicker.
9. `log level app debug`, `log save-config`, reboot: `log level` still shows app = debug and `/etc/nova.ini` keeps `resolution=`.
10. After a reboot `/var/log/nova.log.1` holds the previous boot and `/var/log/nova.log` the current one.

## 6. Editors (`edit`, `nano`, `code`)
Host tests replay golden sessions (`edit.expected`, `edit_posix.expected`, `edit_case.expected`); the GOP drawing, ConIn and the firmware file protocol can only be checked here.
1. `mode 1920x1200`, `edit notes.txt`: blue editor on the **whole** screen (header, text rows, F-key bar on the last row, fully visible). Type, Enter keeps indentation, Tab = 4 spaces, arrows/PgUp/PgDn/Home/End.
2. Ctrl-S saves ("saved" in the header), Ctrl-Z undo, F12 redo, Ctrl-K cut line, Ctrl-U paste, Ctrl-F find (Ctrl-N next, wraps), Ctrl-G go to line, Ctrl-L / F8 line numbers, F1 help, Ctrl-Q or Esc on a modified file asks "Save changes?" (y / n / Esc).
3. `edit newfile.txt` and quit without saving: no file is created; save once: it appears (`ls`).
4. `nano notes.txt`: header "Nova nano 1.0", two-line key bar. ^O write out (an existing other file asks "File exists, OVERWRITE ?"), ^R insert a file, ^W search, ^\ replace (Y/N/A), ^_ go to line, ^K ^K ^U paste, ^Z undo, F12 redo, ^X exit (asks to save), ^G help.
5. A directory, a file over 256 KB and a missing directory in the path (`edit nodir/x.txt`) are refused with a message; other letter case (`edit NOTES.TXT`) opens the same file.
6. After quitting either editor the shell prompt is clean (visible cursor, normal colours).
7. `code` (Nova menu > Code Editor): Rust colours, File > Open... / Save As..., Run on an untitled buffer builds with `nrc` and runs, the output shows in the panel; mouse selects text, right click gives Cut / Copy / Paste.

## 7. Desktop (Windows 2000 look) on the VM
Host tests (`make test`) draw every client into memory and compare the pixels with recorded hashes
(`libs/nova-clients/tests/reference/pixel_hashes.txt`) and drive each client with keys and mouse on a fake GUI service. What only the VM
can show: the real service, the mouse, the RTC, the firmware file protocol. `scripts/make-disk.sh` copies the programs to `/bin` (power the VM off first).
1. `gui` (or boot with `startup=gui`): an indigo desktop and a grey taskbar along the top with a **Nova** button, the Files icon at the left; the mouse arrow follows the tablet (corners reach 0,0 and 639,399).
2. Click Nova: a menu opens (Files, Command Prompt, Text Editor, Code Editor, Calculator, Clock, Log Console, Activity Monitor, Manual, Minesweeper, Realms, Doom, Diablo, Exit Nova); hover highlights an
   entry; click outside closes it. Choose Calculator: a window opens and a pressed taskbar button appears. Choosing it again raises the window.
3. Windows: gradient title bar, minimise / maximise / close at the right, drag the title bar (stops below the taskbar), maximise fills the area below the taskbar, minimise removes the window and its taskbar button restores it, close ends the client, resize at the borders (Files, Terminal), the icon at the left opens the system menu (double click closes), Alt+F4 closes the active window.
4. Files: lists `/` with folder and file icons, sizes and types; double click or Enter opens a folder (address and title follow), the tree on the left, Up and Backspace go up, header clicks sort, scroll bar and PgUp/PgDn scroll, a letter jumps; right click: Open, Copy Path, Copy Name; Enter on a `.efi` runs it, on a text file opens the editor on the console and comes back; File > New File / New Folder / Rename (F2) / Delete; Ctrl-X / Ctrl-C / Ctrl-V move and copy files.
5. Clock: hands move once a second, digital time and date (RTC) match `time`/`date`; Esc and the close button close it. Calculator: mouse presses show the pushed look and fire on release over the same button; keys 0-9 + - * / = % . Enter, Backspace, Esc (C), Del (CE), `q` sqrt, `r` 1/x, `n` +/-.
6. Command Prompt (Terminal): `ver`, `ls`, `echo hi`, `cd /bin`, `cd ..`, `cls`, Up/Down history, line editing, PgUp/PgDn scrollback, resize (the grid follows), `edit x.txt` leaves the desktop and comes back after a key, `exit` closes. Long output wraps at the window width. Ctrl-V and right click > Paste insert the clipboard.
7. Log Console: see section 5, item 7. Activity Monitor: the CPU, memory, network and program tabs update; `cores load 20` shows both cores busy; `ping` or `wget` traffic appears per program.
8. Minesweeper and Realms (full screen), Doom: quitting returns straight to the desktop. Editors and other console programs leave the graphics, run on the text console, "Press any key", and come back with all windows intact.
9. The clipboard is shared by all windows, and survives Nova menu > Exit Nova and `gui` again (no leaked windows or tasks); `log -n 20` shows "desktop session started/ended" and the client task lines. No black flashes between clients; after exit the text console is intact.
10. Mouse works in every window; typing goes to the focused window only.
11. The Mac clipboard (`scripts/vmclip.py`, see [USING.md](USING.md)) pastes into Nova and back.

## 8. Games
Install with `./scripts/make-disk.sh`. Run from the shell prompt and from the Nova menu. Do each once at 1280x800 and once after `mode 1920x1200`.
1. `realms`: the title screen appears centred and scaled (2x / 3x), cursor visible. The arrow follows the pointer exactly. Left click on map buttons, Difficulty, Start Game. Keys 1-3, arrows, Enter work.
2. In game: click the town hall, **T** trains a peasant (gold 400 -> 350); drag a box around the 3 peasants, right click a gold mine (they mine), **B** then **F** then click to place a farm; minimap click jumps, right click on it orders; **P** pauses, **Space** jumps to an attack, **F10** or Esc: Resume / Restart / Quit to Nova.
3. `realms` exits: title Quit button, Esc on the title, menu > Quit to Nova. Each returns to a clean shell prompt (or the desktop). Run it again right after.
4. `winmine`: the window appears centred. Left click opens cells (first click safe), right click cycles flag / ? / none, both buttons (or middle) on a number chords, the smiley starts a new game, the timer counts. Keys: arrows move a dotted cursor, Space/Enter reveal, F flag, M question mark, C chord, F2 new game.
5. Menus: click **Game** / **Help**, F10 + arrows + Enter, underlined letters. Game > Marks (?), levels (window resizes, stays centred), Best Times..., Help > About. Win a Beginner game: the name dialog appears, Enter: Best Times opens and `winmine.ini` is written.
6. `winmine` exits: the close box, Esc with nothing open (with a menu open it only closes the menu), Game > Exit.
7. Doom (`/bin/doom`: arrows, `z` fire, Space use, Esc menu): the game runs, quitting returns to Nova.
8. Diablo (Nova menu > Diablo, needs `ports/devilution` built; see [GAMES.md](GAMES.md)): the intro and menu appear, a new warrior enters the town, walking by mouse works, saving works.

## 9. System programs (`probe`, `gopmodes`, `systest`)
Host tests (`make test`) cover the conformance logic against a temp directory; only the firmware side is checked here.
1. `systest` (run it **twice**): every group prints `PASS`, the last line is `N checks, 0 failed: ALL PASSED`, `[exit 0x0]`; the directory `rtest_d` is gone afterwards. A `FAIL line N: ...` line names the check (`apps/systest/core/src/*.rs`); send it with `log -n 40`.
2. `probe` prints the GOP, the USB interfaces (the tablet shows as HID without boot protocol) and, for 8 s, raw tablet reports (move the mouse).
3. `cores` compares a calculation on one core and on all of them; `cores load 5` keeps both busy.

## 10. nrc
1. `nrc /usr/src/nrc/examples/hello.rs -o /tmp/hello.efi`, then `/tmp/hello.efi`: `Hello from Nova!` (the new program is visible at once).
2. Self-hosting: `nrc /usr/src/nrc/src/main.rs -o /tmp/nrc2.efi`, then `cmp /tmp/nrc2.efi /bin/nrc.efi`: no output and exit 0 (byte-identical).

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

## A fresh system
Host: `make clean; make; make everything; make test` all exit 0. Then `./scripts/make-disk.sh` (VM powered off) on the old disk and boot:
1. The disk keeps your files; `ls /bin` lists the programs (`man -l` lists every one that should be there), and **no** `rnc`, `redit`, `rhello`, `posixtest`, `libctest` or other `r*.efi`; `EFI/BOOT/NOVAC.EFI` is gone.
2. Boot straight onto the desktop (`startup=gui`); every Nova menu entry starts.
3. At the prompt: `edit`, `nano`, `systest` run twice, `probe`, `gopmodes`, `logview`.
4. `mode 1280x800`, `reboot`: resolution kept; files made before the reboot are still there; `shutdown` powers off.

## Driving the mouse from a script (no Mac cursor needed)
`scripts/utm.py move|click|dclick|drag|wheel ...` sends mouse events straight into the VM (started with `--control`), in guest pixels. Example: `python3 scripts/utm.py dclick 1087 240`. Your Mac cursor stays yours.

## What is verified where
See the status table in [DIRECTIONS.md](DIRECTIONS.md).
