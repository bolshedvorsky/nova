# Testing Nova - boot it and check everything

## 1. Build and boot
    cd ~/Repositories/os
    scripts/fetch-doom.sh        # once: Doom engine source + Freedoom data (not stored in git)
    make everything              # kernel, examples, C library, Doom, Quine compiler, Realms (+ host tests of the compiler)
    make run                     # builds the disk image (keeps your saved files) and starts the "Nova" VM

If the VM is already running, power it off first (`VBoxManage controlvm Nova poweroff`). `FRESH=1 make disk` wipes
the disk and starts clean. Click inside the VM window to give it the keyboard (right Command releases it).
Automated checks on the Mac (no VM needed): `make test` (must exit 0), `make test-realms`.

## 2. Checklist inside the VM (type at the `nova:/>` prompt)
| What | Command | Expect |
|---|---|---|
| Shell / DOS tools | `help`, `dir`, `tree`, `type hello.c \| find main`, `echo hi > a.txt`, `copy a.txt b.txt`, `md x`, `cd x` | commands work, prompt shows the directory |
| Editors | `nano a.txt` (^O save, ^X exit), `edit a.txt` (Ctrl-S, Ctrl-Q) | key bar, save, undo with Ctrl-Z |
| File manager | `nc` (Tab, Enter, F5 copy, F10 quit) | two panels |
| MiniC | `run fib.c`, `run structs.c`, `strings.c` | printed output |
| Desktop | `gui` | Program Manager; **try the mouse**: click, double-click an icon, drag a title bar, open menus; open Clock/Calculator |
| C library | `apps/libctest` | `212 checks, 0 failed: ALL PASS` |
| Native program | `apps/hello first second` | argv listed, `[exit 0x2a]` |
| Doom | `apps/doom` (arrows, `z` fire, Space use, Esc menu) | game runs, quitting returns to Nova |
| Strategy game | `apps/realms` (mouse: select, drag box, right-click orders) | title screen, playable skirmish |
| Quine samples | `apps/q/hello`, `apps/q/fib`, `apps/q/args a b c` | printed output |
| Compiler ON Nova | `apps/q/qcc qdemo.c -o qdemo.efi`, then `reset` the VM (Nova sees new files at boot), then `qdemo` | `squared` table, `[exit 7]` |
| Self-hosting | `apps/q/qcc quine/src/qcc.c -o qcc2.efi`, reboot, `fc qcc2.efi apps/q/qcc.efi` | `FC: no differences encountered` |

Notes: the mouse needs the USB tablet (configured by `scripts/run-vbox.sh`); the C compiler and some programs only
appear after a reboot because Nova rescans the disk at boot (the services layer in POSIX Tier 1 will remove that).
If something fails, note the command and what you saw; that is enough to debug.

## 3. What is verified where
See the status table in [DIRECTIONS.md](DIRECTIONS.md).
