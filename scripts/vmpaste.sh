#!/bin/bash
# Type the Mac clipboard (or a file, or stdin) into the focused Nova window, as if it were pasted.
#   scripts/vmpaste.sh             # the clipboard (pbpaste)
#   scripts/vmpaste.sh file.rs     # a file
#   echo 'ls' | scripts/vmpaste.sh -
# -e presses Enter after the last line too. This types through the keyboard (works anywhere, slowly; US characters
# only) and needs the VM started with --control; for a real clipboard see scripts/vmclip.py.
set -eu
FINAL=0
[ "${1:-}" = -e ] && { FINAL=1; shift; }
cd_dir=$(dirname "$0")
if [ $# -eq 0 ]; then pbpaste; elif [ "$1" = - ]; then cat; else cat -- "$1"; fi |
  FINAL=$FINAL PYTHONPATH="$cd_dir" python3 -c '
import os, sys, utm
text = sys.stdin.read().replace("\r", "").rstrip("\n")
utm.Qmp().type(text + ("\n" if os.environ["FINAL"] == "1" else ""))
print("vmpaste: typed %d line(s)" % len(text.split("\n")))
'
