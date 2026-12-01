#!/bin/bash
# Usage: tests/check.sh <build-dir>     (run by `make test`; needs build/{quine,qcc,qcc-q,emu})
# Every step's exit status is checked; the script fails on the first problem.
cd "$(dirname "$0")/.." || exit 1
B=${1:-build}
Q=$B/qcc
W=$B/check
rm -rf "$W"; mkdir -p "$W"
fail=0
step() { echo; echo "=== $*"; }

step "1. assembler vs clang (instruction by instruction)"
progs=""
for f in tests/cases/*.c tests/nova/*.c src/qcc.c; do
  n=$(basename "$f" .c)
  "$Q" -S "$f" -o "$W/$n.s" || exit 1
  progs="$progs $W/$n.s"
done
$B/quine src/main.c > "$W/quine-main.s" || exit 1          # Quine's own source (no runtime, _main)
progs="$progs $W/quine-main.s"
for s in $progs; do
  python3 tests/asmcheck.py "$s" "$Q" "$W/ac_$(basename "$s" .s)" || { echo "asmcheck FAILED for $s"; fail=1; }
done
[ $fail -eq 0 ] || exit 1

step "2. PE validity (and header conventions vs lld-link)"
REF=${LLD_REF:-}   # optional: any lld-linked image (/base:0) to compare header conventions with
[ -f "$REF" ] || REF=""
"$Q" tests/nova/fib.c -o "$W/fib.efi" || exit 1
"$Q" tests/cases/control.c -o "$W/control.efi" || exit 1     # has a data pointer -> .reloc
python3 tests/pecheck.py "$W/fib.efi" $REF || exit 1
python3 tests/pecheck.py "$W/control.efi" $REF || exit 1
if [ -x /opt/homebrew/opt/llvm/bin/llvm-readobj ]; then
  /opt/homebrew/opt/llvm/bin/llvm-readobj --file-headers --sections --coff-basereloc "$W/control.efi" > /dev/null || exit 1
  echo "llvm-readobj accepts the image"
fi

step "3. programs run in the ARM64/UEFI emulator, compared with clang-built natives"
bash tests/nova.sh "$B" || exit 1

step "4. qcc built by Quine == qcc built by clang"
for f in tests/cases/*.c tests/nova/*.c src/qcc.c; do
  n=$(basename "$f" .c)
  "$B/qcc-q" "$f" -o "$W/q_$n.efi" || exit 1
  "$Q" "$f" -o "$W/c_$n.efi" || exit 1
  cmp "$W/q_$n.efi" "$W/c_$n.efi" || { echo "differs: $n"; exit 1; }
done
echo "identical .efi from the Quine-built and the clang-built compiler"

WR=$(python3 -c 'import os,sys;print(os.path.relpath(sys.argv[1]))' "$W")   # the emulated program sees paths relative to its volume root
step "5. self-hosting: qcc.efi (compiled by qcc) compiles itself inside the emulator"
"$Q" src/qcc.c -o "$W/qcc1.efi" || exit 1
"$B/emu" "$W/qcc1.efi" src/qcc.c -o "$WR/qcc2.efi" 2> "$W/emu2.log" || { cat "$W/emu2.log"; exit 1; }
cmp "$W/qcc1.efi" "$W/qcc2.efi" || { echo "stage1 != stage2"; exit 1; }
"$B/emu" "$W/qcc2.efi" src/qcc.c -o "$WR/qcc3.efi" 2> "$W/emu3.log" || { cat "$W/emu3.log"; exit 1; }
cmp "$W/qcc2.efi" "$W/qcc3.efi" || { echo "stage2 != stage3"; exit 1; }
"$B/emu" "$W/qcc2.efi" tests/nova/fib.c -o "$WR/fib2.efi" 2>/dev/null || exit 1
cmp "$W/fib.efi" "$W/fib2.efi" || { echo "emulated qcc output differs from host qcc"; exit 1; }
echo "FIXED POINT: stage1 == stage2 == stage3 ($(wc -c < "$W/qcc1.efi" | tr -d ' ') bytes, $(grep -o '[0-9]* instructions' "$W/emu2.log"))"
echo
echo "ALL CHECKS PASSED"
