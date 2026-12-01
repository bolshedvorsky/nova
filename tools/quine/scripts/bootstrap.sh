#!/bin/sh
# Self-hosting test. Builds Quine four times, each generation compiled by the previous one,
# and keeps everything in build/bootstrap/stageN/ :
#   quine           the compiler binary of that generation
#   quine.s         its assembly (what the previous compiler generated from src/main.c)
#   sha256.txt      checksum of quine.s
# stage0: built by clang from src/main.c
# stage1: built by stage0      stage2: built by stage1      stage3: built by stage2
# Passes when stage1.s == stage2.s == stage3.s, and every compiler passes the test suite.
cd "$(dirname "$0")/.." || exit 1
B=build/bootstrap
rm -rf "$B"; mkdir -p "$B/stage0"
clang -w src/main.c -o "$B/stage0/quine" || exit 1
echo "stage0: clang       -> $B/stage0/quine"
prev=stage0
for s in stage1 stage2 stage3; do
  mkdir -p "$B/$s"
  "$B/$prev/quine" src/main.c > "$B/$s/quine.s" || { echo "FAIL: $prev could not compile src/main.c"; exit 1; }
  clang "$B/$s/quine.s" -o "$B/$s/quine" || { echo "FAIL: could not assemble $s"; exit 1; }
  shasum -a 256 "$B/$s/quine.s" > "$B/$s/sha256.txt"
  echo "$s: $prev -> $B/$s/quine   $(cut -c1-16 "$B/$s/sha256.txt")  ($(wc -l < "$B/$s/quine.s" | tr -d ' ') lines of asm)"
  prev=$s
done
ok=0
cmp -s "$B/stage1/quine.s" "$B/stage2/quine.s" && cmp -s "$B/stage2/quine.s" "$B/stage3/quine.s" || ok=1
[ $ok -eq 0 ] && echo "FIXED POINT: stage1, stage2 and stage3 assembly are byte-identical" \
              || echo "FAIL: generations differ (diff $B/stage1/quine.s $B/stage2/quine.s)"
# every generation must also pass the test suite
for s in stage1 stage2 stage3; do
  echo "--- test suite with $s compiler"
  sh tests/run.sh "$B/$s/quine" "$B/tests-$s" | tail -1 || ok=1
done
exit $ok
