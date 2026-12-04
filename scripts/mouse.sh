#!/bin/bash
# mouse.sh <guest_x> <guest_y> [click|dclick|none]
# Drive the Nova VM's mouse with guest pixel coordinates (e.g. 1087 240 at 1920x1200). The Mac's own cursor is not
# touched. The VM must be started with --control; see scripts/utm.py for drag, right click and the wheel.
cd "$(dirname "$0")/.."
case "${3:-none}" in
  click|dclick) exec python3 scripts/utm.py "$3" "$1" "$2" ;;
  *)            exec python3 scripts/utm.py move "$1" "$2" ;;
esac
