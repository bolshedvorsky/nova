#!/bin/bash
# mouse.sh <guest_x> <guest_y> [click|dclick|none]
# Drive the Nova VM's mouse with guest pixel coordinates (e.g. 1087 240 = the Clock icon at 1920x1200).
# Uses scripts/vmmouse.py, which sends the events straight into the VM through VirtualBox's API: the Mac's own cursor is
# not touched, so the owner can keep using the Mac. See vmmouse.py for drag/right click/wheel.
cd "$(dirname "$0")/.."
x=$1; y=$2; act=${3:-none}
case "$act" in
  click)  exec python3 scripts/vmmouse.py click  "$x" "$y" ;;
  dclick) exec python3 scripts/vmmouse.py dclick "$x" "$y" ;;
  *)      exec python3 scripts/vmmouse.py move   "$x" "$y" ;;
esac
