#!/bin/bash
# mouse.sh <guest_x> <guest_y> [click|dclick|none]
# Move the macOS cursor onto a point of the Nova VM screen (guest pixels, e.g. 1087 240 = the Clock icon at 1920x1200)
# and optionally click. Brings the VirtualBox VM window to the front first. This moves your real cursor.
# Needs: the VM running with the USB tablet (run-vbox.sh), and macOS accessibility permission for the terminal.
cd "$(dirname "$0")/.."
[ -x build/mouse ] || { mkdir -p build; clang -o build/mouse tools/mouse.c -framework ApplicationServices || exit 1; }
gx=$1; gy=$2; act=${3:-none}; gw=${GUEST_W:-1920}
osascript -e 'tell application "System Events" to set frontmost of process "VirtualBoxVM" to true' >/dev/null 2>&1; sleep 0.5
read wx wy ww wh < <(osascript -e 'tell application "System Events" to tell process "VirtualBoxVM" to get {position, size} of window 1' | tr -d ',')
scale=$(echo "$ww / $gw" | bc -l)                       # the VM view is scaled to the window width
tx=$(echo "$wx + $gx * $scale" | bc -l); ty=$(echo "$wy + 28 + $gy * $scale" | bc -l)   # 28 = title bar height
cx=$(( wx + ww / 2 )); cy=$(( wy + wh / 2 ))
./build/mouse "$cx" "$cy" "$tx" "$ty" 30 "$act"
