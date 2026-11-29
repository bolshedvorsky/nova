#!/bin/bash
# Regenerate c_hashes.txt: builds the C reference harnesses against the C client sources with the host compiler and runs them.
set -e
here="$(cd "$(dirname "$0")" && pwd)"; root="$here/../../../.."
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/inc"; ln -s "$root/libs/libc/include/nova" "$tmp/inc/nova"
cflags="-std=gnu11 -w -I$here -I$root/src/gui -I$root/libs/gui -I$tmp/inc -I$root/libs/logmodel"
echo "int run_ref(void); int main(void) { return run_ref(); }" > "$tmp/m.c"; cc -c "$tmp/m.c" -o "$tmp/m.o"
for c in clock calc progman terminal logwin; do
  [ -f "$here/ref_$c.c" ] || continue
  cc $cflags -Dmain=client_main -c "$here/ref_$c.c" -o "$tmp/ref_$c.o"
  cc $cflags -c "$root/src/gui/gfx.c" -o "$tmp/gfx.o"
  cc "$tmp/ref_$c.o" "$tmp/gfx.o" "$tmp/m.o" -o "$tmp/ref_$c" -lm
  "$tmp/ref_$c"
done > "$here/c_hashes.txt"
echo "wrote $here/c_hashes.txt ($(wc -l < "$here/c_hashes.txt") hashes)"
