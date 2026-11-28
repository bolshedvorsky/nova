#!/bin/bash
# Usage: tests/nova.sh <build-dir>
# Compiles every tests/cases/*.c and tests/nova/*.c with qcc into a Nova .efi, runs it in the
# ARM64 emulator (tests/emu.c) and compares stdout + exit status with the same program built by
# clang and run natively (or with tests/nova/<name>.expected when present: output then "rc=N").
cd "$(dirname "$0")/.." || exit 1
B=${1:-build}
Q=$B/qcc
E=$B/emu
O=$B/nova-tests
rm -rf "$O"; mkdir -p "$O"
pass=0; fail=0
for f in tests/cases/*.c tests/nova/*.c; do
  n=$(basename "$f" .c)
  d=$O/$n; mkdir -p "$d"
  if ! "$Q" "$f" -o "$d/$n.efi" 2> "$d/compile.log"; then
    echo "FAIL $n (qcc)"; fail=$((fail+1)); continue
  fi
  exp=${f%.c}.expected
  if [ -f "$exp" ]; then
    cp "$exp" "$d/expected.txt"
  else
    clang -w "$f" -o "$d/ref" 2> /dev/null || { echo "FAIL $n (clang ref)"; fail=$((fail+1)); continue; }
    ( cd "$d" && ./ref > expected.txt; echo "rc=$?" >> expected.txt )
  fi
  ( cd "$d" && ../../emu "$n.efi" one "two words" > out.txt 2> err.txt; echo "rc=$?" >> out.txt )
  if cmp -s "$d/expected.txt" "$d/out.txt"; then
    echo "PASS $n  ($(grep -o '[0-9]* instructions' "$d/err.txt"))"; pass=$((pass+1))
  else
    echo "FAIL $n"; diff "$d/expected.txt" "$d/out.txt" | head -10; fail=$((fail+1))
  fi
done
echo "$pass passed, $fail failed  (artifacts: $O/)"
[ $fail -eq 0 ]
