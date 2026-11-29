#!/bin/bash
# tour.sh - boot the Nova VM from the current disk and capture the main screens (no mouse needed).
# Run after `make everything && ./scripts/make-disk.sh`. Output: docs/screenshots/v<version>-*.png
# Then add a section to docs/HISTORY.md for the new version (see that file).
cd "$(dirname "$0")/.."
VM=Nova
key()  { VBoxManage controlvm $VM keyboardputscancode "$@" >/dev/null 2>&1; sleep 1; }
line() { VBoxManage controlvm $VM keyboardputstring "$1" >/dev/null 2>&1; key 1c 9c; }
shot() { ./scripts/capture.sh "$1"; }

VBoxManage controlvm $VM poweroff >/dev/null 2>&1; sleep 3
./scripts/run-vbox.sh >/dev/null 2>&1; sleep 55
shot 01-boot

line "ver"; line "dir apps"; sleep 3; shot 02-shell-dir
line "cls"; line "echo hello from nova > tour.txt"; line "nano tour.txt"; sleep 3; shot 03-nano
key 1d 2d ad 9d; sleep 1                                    # Ctrl-X
line "cls"; line "nc"; sleep 4; shot 04-file-manager
key 44 c4; sleep 1                                          # F10 quits nc
line "del tour.txt"; line "cls"; line "cc fib.c"; line "run fib.c"; sleep 3; shot 05-minic
line "cls"; line "apps/posixtest"; sleep 20; shot 06-posix-selftest
line "cls"; line "apps/libctest"; sleep 8; shot 07-libc-selftest
line "cls"; line "apps/realms"; sleep 4; shot 08-realms-menu
key 1c 9c; sleep 4; shot 09-realms-game
key 44 c4; sleep 1; key e0 50 e0 d0 e0 50 e0 d0 1c 9c; sleep 3   # F10 menu, Quit to Nova

line "cls"; line "gui"; sleep 8; shot 10-desktop
key 0f 8f; key 1c 9c; sleep 4; shot 11-desktop-clock       # Tab to Accessories, open Clock
key 01 81; key e0 4d e0 cd; key 1c 9c; sleep 3             # Esc closes Clock, open Calculator
VBoxManage controlvm $VM keyboardputstring "7*6" >/dev/null 2>&1; key 1c 9c; sleep 2; shot 12-desktop-calculator
echo "captured; the desktop is still open (close windows with the mouse, then File > Exit)"
