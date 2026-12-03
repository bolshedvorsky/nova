#!/bin/bash
# tour.sh - boot the Nova VM from the current disk and capture the main screens (mouse events go straight into the VM).
# Run after `make everything && ./scripts/make-disk.sh`. Output: docs/screenshots/v<version>-*.png
# Then add a section to docs/HISTORY.md for the new version (see that file).
cd "$(dirname "$0")/.."
VM=Nova
key()  { VBoxManage controlvm $VM keyboardputscancode "$@" >/dev/null 2>&1; sleep 1; }
line() { VBoxManage controlvm $VM keyboardputstring "$1" >/dev/null 2>&1; key 1c 9c; }
shot() { ./scripts/capture.sh "$1"; }

VBoxManage controlvm $VM poweroff >/dev/null 2>&1; sleep 3
./scripts/run-vbox.sh >/dev/null 2>&1; sleep 75
shot 01-boot
# a disk that starts the desktop on boot: leave it (Nova menu > Exit Nova) to reach the shell
./scripts/mouse.sh 80 30 click; sleep 2; ./scripts/mouse.sh 140 600 click; sleep 5

line "cls"; line "ver"; line "svc"; line "dir /bin"; sleep 3; shot 02-shell-dir
line "cls"; line "echo :a> loop.bat"; line "echo echo still going>> loop.bat"; line "echo goto a>> loop.bat"
line "loop.bat"; sleep 2; key 1d 2e ae 9d; sleep 2; shot 02b-ctrl-c                  # Ctrl-C stops the batch loop
line "del loop.bat"
line "cls"; line "echo hello from nova > tour.txt"; line "nano tour.txt"; sleep 3; shot 03-nano
key 1d 2d ad 9d; sleep 1                                    # Ctrl-X
line "cls"; line "nc"; sleep 4; shot 04-file-manager
key 44 c4; sleep 1                                          # F10 quits nc
line "del tour.txt"; line "cls"; sleep 1
line "cls"; line "/bin/realms"; sleep 4; shot 08-realms-menu
key 1c 9c; sleep 4; shot 09-realms-game
key 44 c4; sleep 1; key e0 50 e0 d0 e0 50 e0 d0 1c 9c; sleep 3   # F10 menu, Quit to Nova

line "cls"; line "gui"; sleep 8; shot 10-desktop
./scripts/mouse.sh 80 30 click; sleep 2; shot 11-desktop-nova-menu
echo "captured; the desktop is still open with the Nova menu"
