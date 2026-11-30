#!/bin/bash
# Regenerate c_frames.txt: the FNV-1a hash of every `<png name>` frame the C GUI service presents in the scripted scenarios
# (tests/cases/gui_*.in). The Rust service tests (rust/nova-kernel/src/gui/tests.rs) must produce the same pixels.
# Usage: from the repository root, `rust/nova-kernel/tests/reference/gen_frames.sh`.
set -e
cd "$(dirname "$0")/../../../.."
make build/guihost/hostgui >/dev/null
out=rust/nova-kernel/tests/reference/c_frames.txt
tmp=$(mktemp -d)
: > "$out"
run() { # case shell [ini]
    NOVA_GUI_HASH_FILE="$PWD/$out" NOVA_GUI_CASE="$1" build/guihost/hostgui "tests/cases/gui_$1.in" "$tmp" "$2" $3 >/dev/null
}
for t in look launch win calc clock menu; do run $t progman; done
run ini progman tests/cases/gui_progman.ini
run wm testa
run term terminal
run log logwin
rm -rf "$tmp"
wc -l "$out"
