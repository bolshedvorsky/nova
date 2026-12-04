#!/bin/bash
# tour.sh - start the Nova VM from its disk and capture the main screens (mouse events go straight into the VM).
# Run after `make everything && ./scripts/make-disk.sh`. Output: docs/screenshots/v<version>-*.png
# Then add a section to docs/HISTORY.md for the new version (see that file).
cd "$(dirname "$0")/.."
key()  { python3 scripts/utm.py key "$@"; sleep 1; }
line() { python3 scripts/utm.py type "$1"; sleep 1; }
shot() { ./scripts/capture.sh "$1"; }

python3 scripts/utm.py stop
./scripts/run.sh --control; python3 scripts/vmwait.py 150
shot 01-boot
# a disk that starts the desktop on boot: leave it (Nova menu > Exit Nova) to reach the shell
./scripts/mouse.sh 80 30 click; sleep 2; ./scripts/mouse.sh 140 600 click; sleep 5

line "cls"; line "ver"; line "svc"; line "dir /bin"; sleep 3; shot 02-shell-dir
line "cls"; line "while true; do echo still going; done"; sleep 2; key ctrl+c; sleep 2; shot 02b-ctrl-c   # Ctrl-C stops the loop
line "cls"; line "echo hello from nova > tour.txt"; line "nano tour.txt"; sleep 3; shot 03-nano
key ctrl+x; sleep 1                                    # Ctrl-X
line "cls"; line "nc"; sleep 4; shot 04-file-manager
key f10                                                     # F10 quits nc
line "del tour.txt"; line "cls"; sleep 1
line "cls"; line "/bin/realms"; sleep 4; shot 08-realms-menu
key ret; sleep 4; shot 09-realms-game
key f10; key down down ret; sleep 3   # F10 menu, Quit to Nova

line "cls"; line "gui"; sleep 8; shot 10-desktop
./scripts/mouse.sh 80 30 click; sleep 2; shot 11-desktop-nova-menu
echo "captured; the desktop is still open with the Nova menu"
