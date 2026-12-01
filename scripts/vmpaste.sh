#!/bin/bash
# Type the Mac clipboard (or a file, or stdin) into the focused Nova window, as if it were pasted.
#   scripts/vmpaste.sh             # the clipboard (pbpaste)
#   scripts/vmpaste.sh file.rs     # a file
#   echo 'ls' | scripts/vmpaste.sh -
# This types through the keyboard (works anywhere, slowly); for a real clipboard see scripts/vmclip.py.
# Options: -e  press Enter after the last line too;  -v NAME  VM name (default Nova).
# Lines go through `keyboardputstring`, newlines are sent as Enter (1c 9c) and tabs as Tab (0f 8f). The text is typed,
# not pasted: an editor with auto-indent will indent pasted code again, so paste into the terminal, or into a window
# without auto-indent. Leading/trailing blank lines are kept; the Mac's cursor and clipboard are not touched.
set -u
VM=Nova; FINAL=0
while getopts "ev:" o; do case $o in e) FINAL=1;; v) VM=$OPTARG;; *) exit 2;; esac; done
shift $((OPTIND - 1))
if [ $# -eq 0 ]; then src=$(pbpaste; printf x); elif [ "$1" = "-" ]; then src=$(cat; printf x); else src=$(cat -- "$1"; printf x); fi
src=${src%x}
src=${src//$'\r'/}
VBoxManage showvminfo "$VM" --machinereadable 2>/dev/null | grep -q '^VMState="running"' || { echo "vmpaste: VM $VM is not running" >&2; exit 1; }
# keyboardputstring returns before the guest has consumed the characters, and a scancode sent at once can overtake them
# (the Enter or Tab arrives first, or is dropped): wait for the text in proportion to its length.
enter() { VBoxManage controlvm "$VM" keyboardputscancode 1c 9c; }
type_chunk() { [ -n "$1" ] || return 0; VBoxManage controlvm "$VM" keyboardputstring "$1"; sleep "$(awk -v n="${#1}" 'BEGIN { printf "%.2f", 0.2 + 0.03 * n }')"; }
n=0; first=1
while IFS= read -r line || [ -n "$line" ]; do
  [ $first -eq 0 ] && { enter >/dev/null; sleep 0.1; }
  first=0
  # split the line at tabs: text, Tab, text...
  rest=$line
  while [[ $rest == *$'\t'* ]]; do
    type_chunk "${rest%%$'\t'*}" >/dev/null
    VBoxManage controlvm "$VM" keyboardputscancode 0f 8f >/dev/null
    rest=${rest#*$'\t'}
  done
  type_chunk "$rest" >/dev/null
  n=$((n + 1))
done <<< "${src%$'\n'}"
[ $FINAL -eq 1 ] && { enter >/dev/null; }
echo "vmpaste: typed $n line(s) into $VM"
