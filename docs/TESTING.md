# Testing Nova - boot it and check everything

## 1. Build and boot
    cd ~/Repositories/os
    scripts/fetch-doom.sh        # once: Doom engine source + Freedoom data (not stored in git)
    make everything              # kernel, examples, C library, Doom, Quine compiler, Realms (+ host tests of the compiler)
    make run                     # builds the disk image (keeps your saved files) and starts the "Nova" VM

If the VM is already running, power it off first (`VBoxManage controlvm Nova poweroff`). `FRESH=1 make disk` wipes
the disk and starts clean. Click inside the VM window to give it the keyboard (right Command releases it).
Automated checks on the Mac (no VM needed): `make test` (must exit 0; `make test-apps` runs only the editor/nc/cc sessions on real files in temp directories), `make test-realms`.

## 2. Checklist inside the VM (type at the `nova:/>` prompt)
| What | Command | Expect |
|---|---|---|
| Shell / DOS tools | `help`, `dir`, `tree`, `type hello.c \| find main`, `echo hi > a.txt`, `copy a.txt b.txt`, `md x`, `cd x` | commands work, prompt shows the directory |
| Editors (programs `/apps/nano.efi`, `/apps/edit.efi`) | `nano a.txt` (^O save, ^X exit), `edit a.txt` (Ctrl-S, Ctrl-Q); new name = new file on first save; `nano NOTES.TXT` opens `notes.txt`; also from the desktop (Text Editor) | key bar, save, undo with Ctrl-Z, `[exit 0x0]` after quitting |
| File manager (program `/apps/nc.efi`) | `nc` (Tab, Enter, F5 copy, F6 move, F7 mkdir, F8 delete, F4 edit, F9 run, F10 quit); also from the desktop (File Manager) and at 1920x1200 (`mode 1920x1200`) | two panels, copy/move of a directory tree, case-insensitive names |
| MiniC (programs `/apps/cc.efi`, `/apps/run.efi`) | `run fib.c`, `run structs.c`, `strings.c` (by name), `hello.c`, `cc fib.c` (`ok: N instructions`), a file with a syntax error (`error: line N: ...`); from nc (Enter on a `.c`, F9) and from the desktop (C Hello, Fibonacci icons); Ctrl-C stops `while(1){}` | printed output, then `[exit 0x..]` (the program's `main` result in hex) |
| Desktop (GUI service) | `gui` | Program Manager appears; **mouse** moves the arrow; click, double-click an icon, drag group title bars, open menus (also F10 + arrows); `File > Exit Nova...` then OK returns to `nova:/>` |
| Clock, Calculator | in Program Manager: Accessories > Clock, Calculator (double click or Enter) | each opens its own window; both can be open at once; drag them, click to raise/focus (title bar goes navy), calculator buttons by mouse and keys, Esc closes the Clock, minimise shows an icon at the bottom right |
| Terminal | Main > Command Prompt | a black window; type `ver`, `dir`, `echo hi`, `cd apps`, `dir`, Up arrow recalls, PgUp scrolls, drag its border to resize, `exit` closes it; `nc` or `edit x.txt` inside it switches to the console and comes back after a key |
| DOS Box | Accessories > DOS Box | nested shell full screen; `exit` returns to the desktop |
| Games from the desktop | Games > Minesweeper, Doom; Realms via Run... `apps/realms` | full-screen program, quitting returns to the desktop (key press) |
| Resolution | `mode 1920x1200`, then `gui` | the desktop is 3x scaled, mouse position matches |
| C library | `apps/libctest` | `212 checks, 0 failed: ALL PASS` |
| POSIX layer | `apps/posixtest` (run it twice) | `282 checks, 0 failed: ALL PASSED`, `[exit 0x0]` |
| Native program | `apps/hello first second` | argv listed, `[exit 0x2a]` |
| Doom | `apps/doom` (arrows, `z` fire, Space use, Esc menu) | game runs, quitting returns to Nova |
| Strategy game | `apps/realms` (mouse: select, drag box, right-click orders) | title screen, playable skirmish |
| Quine samples | `apps/q/hello`, `apps/q/fib`, `apps/q/args a b c` | printed output |
| Compiler ON Nova | `apps/q/qcc qdemo.c -o qdemo.efi`, then `reset` the VM (Nova sees new files at boot), then `qdemo` | `squared` table, `[exit 7]` |
| Self-hosting | `apps/q/qcc quine/src/qcc.c -o qcc2.efi`, reboot, `fc qcc2.efi apps/q/qcc.efi` | `FC: no differences encountered` |

Notes: the mouse needs the USB tablet (configured by `scripts/run-vbox.sh`); the C compiler and some programs only
appear after a reboot because Nova rescans the disk at boot (the services layer in POSIX Tier 1 will remove that).
If something fails, note the command and what you saw; that is enough to debug.

## Logging checklist (type at the `nova:/>` prompt)
1. `log` shows the boot (kernel: "Nova ... starting", disk: "volume loaded: N files", input: "USB tablet found" if the
   tablet is attached, "boot complete"). `log -l warning` shows only warnings and worse.
2. `hello` then `log -f exec`: lines "start ..." and "... exited with status 0 after N ms". `log | find "exec"` works.
3. `log level` lists thresholds; `log level disk debug`, `dir`, `log -f disk` shows debug detail; `log level all info` resets.
4. `edit` a file, save, quit; `log -f app` shows "edit: editing ..." and "edit: saved ...". Same for `nc` (copy/delete) and `cc`.
5. `log save`, then `type nova.log` (or `nova.log.1` after the next boot): the same lines with timestamps.
6. `log level file debug`, `log level input verbose`, `gui`, move the mouse, quit the desktop, `log -f input`:
   pointer reports (verbose, at most 4 per second). `log level input info` afterwards.
7. `gui`: Accessories > Log Console opens a window; Level / Facility buttons (left/right click), Follow, Clear, scroll
   bar work; entries appear live as you open Clock (gui debug level: `log level gui debug`). "Log (text)" runs logview.
8. `logview` on the console: scroll, `3` (warnings), `f`, `/tablet`, Space (follow), `c`, `q`. Try after `mode 1920x1200`.
9. `log level app debug`, `log save-config`, reboot: `log level` still shows app = debug and nova.ini keeps `resolution=`.
10. After a reboot `/nova.log.1` holds the previous boot and `/nova.log` the current one.
## Rust file manager (`rnc`) on the VM
Host tests (`make test`) replay the C file manager's scripted sessions on the Rust port; the GOP drawing, ConIn, the firmware
file protocol and the services calls can only be checked here. `rnc` is installed to `/apps` by `scripts/make-disk.sh`
(power the VM off first). The C `nc` stays available for comparison.
1. `mode 1920x1200`, then `rnc`: the panels fill the **whole** screen (160x75 characters, no black border at the right or
   bottom); text is the small 5x7 font at 2x. Try `mode 1280x800` (106x50) and, if offered, a 4K mode (3x glyphs).
2. Keys as in `nc`: Up/Down/PgUp/PgDn/Home/End, Tab, Enter on a directory and on `..`, Backspace goes up; `p` preview in the
   other panel; F1 help; F3 viewer (scroll with arrows/PgDn/End, Esc closes); F10 or Esc quits.
3. Moving the selection bar and scrolling feel instant (only changed cells are redrawn); no flicker.
4. F7 make a directory, F2 new file (the editor opens on it: F2 saves, Esc exits and returns to a repainted `rnc`), F4 edit
   an existing file, save, come back and check the size in the panel.
5. F5 copy a whole directory tree to the other panel's directory (give it a different name by editing the destination: the
   prompt is prefilled with the other panel's path), check files and sizes; F6 move a tree; copying onto an existing name,
   a directory into itself, and deleting a non-empty directory are refused with the same messages as `nc`.
6. F9 on a `.c` file and Enter on an `.efi` file show "Running ..." on the plain console, the exit status, "Press any key",
   then the file manager is back, repainted.
7. Names in other letter case: rename `Notes` to `NOTES` (F6) works; opening `rnc SRC` finds `src`.
8. Quit with F10: the **shell prompt returns cleanly** (blank screen, visible text cursor, normal colours, typing works).
   Run `rnc` again afterwards, and `rnc /apps`.
9. The desktop (`gui`) File Manager / Program Manager and the C `nc` are unaffected.
10. If the screen stays black or the keyboard is dead: note the resolution (`mode`) and what was on screen; that is enough.

## Rust games (`rrealms`, `rwinmine`) on the VM
Install with `./scripts/make-disk.sh` (it copies every `rust/target/.../*.efi` to `/apps`). Run from the shell prompt AND from
the desktop's File Manager / `nc` (Enter on the file). Do each once at 1280x800 and once after `mode 1920x1200`.
1. `rrealms`: the title screen appears centred and scaled (2x / 3x), cursor visible. Move the mouse: **the arrow follows the
   pointer exactly** (this is the services `pointer` path; if it only works with arrows/keys, say so). Left click on map buttons,
   Difficulty, Start Game. Keys 1-3, arrows, Enter work.
2. In game: click the town hall, **T** trains a peasant (gold 400 -> 350); drag a box around the 3 peasants, right click a gold mine
   (they mine), **B** then **F** then click to place a farm; minimap click jumps, right click on it orders; **P** pauses, **Space**
   jumps to an attack, **F10** menu: Resume / Restart / Quit to Nova. Esc in game opens the same menu.
3. `rrealms` exits: title Quit button, Esc on the title, menu > Quit to Nova. Each returns to a **clean shell prompt** (black screen,
   cursor, typing works). Run it again right after.
4. Compare with the C `realms` side by side (same map Greenwood, Normal): same start, same look, same speed.
5. `rwinmine`: the grey desktop with the Win 3.1 window appears centred. Left click opens cells (first click safe), right click
   cycles flag / ? / none, both buttons (or middle) on a number chords, the smiley starts a new game, the LED timer counts.
6. Menus: click **Game** / **Help**, hover, F10 + arrows + Enter, underlined letters (e.g. F10 then X). Game > Marks (?), levels
   (window resizes, stays centred), Best Times..., Help > About. Win a Beginner game under 999 s: the name dialog appears, type,
   Enter: Best Times opens and `winmine.ini` is written (`type winmine.ini` in the cwd).
7. `rwinmine` exits: **click the window's close box (top-left)**, **Esc with nothing open** (Esc with a menu open only closes
   the menu), Game > Exit. Each returns to a clean shell prompt.
8. Keyboard play: arrows move a dotted cursor, Space/Enter reveal (chord on a number), F flag, M question mark, C chord, F2 new game.
9. The C `realms` and `winmine` still work unchanged.

## Screen size and full screen
Nova draws at the firmware's resolution (1280x800 by default). Resizing the VM window or going full screen does not
change that, because the guest has no way to learn the window size. Two ways to use a bigger screen:
- **Inside Nova:** `mode` lists the firmware's resolutions; `mode 1920x1200` (or a number) switches and is saved in
  `nova.ini` for every boot. Graphics programs (the desktop, Doom, Realms, Minesweeper) scale their 640x400 picture by
  the largest whole number that fits (1280x800 = 2x, 1920x1200 = 3x, 2560x1600 = 4x), so those resolutions look best.
  Text gets smaller at higher resolutions (the console font has a fixed size).
- **In VirtualBox:** View > Scaled Mode (Host+C) scales the picture to whatever size the window has.

## 3. What is verified where
See the status table in [DIRECTIONS.md](DIRECTIONS.md).
