#!/bin/bash
# Start the Nova VM in UTM (scripts/make-disk.sh creates it). --control opens the ports the test tools need to type,
# click and take screenshots (scripts/utm.py).
set -euo pipefail
cd "$(dirname "$0")/.."
python3 scripts/vmclip.py stop >/dev/null 2>&1 || true
python3 scripts/utm.py start "$@"
# the clipboard daemon: keeps the Mac and Nova clipboards in sync and records the system trace
python3 scripts/vmclip.py daemon >>"$PWD/disk/vmclip.log" 2>&1 </dev/null &
disown
