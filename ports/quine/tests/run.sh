#!/bin/sh
# Usage: tests/run.sh [compiler] [outdir]
# For every tests/cases/*.c, builds it with clang (oracle) and with Quine and compares output.
# Artifacts per test are kept in <outdir>/<test>/ :
#   source.c        copy of the test program
#   ref/            clang build:   binary, stdout, exit code
#   quine/          Quine build:   program.s (generated assembly), binary, stdout, exit code
#   result.txt      PASS or FAIL (+ diff of the outputs)
cd "$(dirname "$0")/.." || exit 1
Q=${1:-build/quine}
O=${2:-build/tests}
rm -rf "$O"; mkdir -p "$O"
pass=0; fail=0
for f in tests/cases/*.c; do
  n=$(basename "$f" .c); d="$O/$n"; mkdir -p "$d/ref" "$d/quine"
  cp "$f" "$d/source.c"
  clang -w "$f" -o "$d/ref/binary" 2> "$d/ref/build.log"
  "$d/ref/binary" > "$d/ref/stdout.txt"; echo $? > "$d/ref/exitcode.txt"
  if "$Q" "$f" > "$d/quine/program.s" 2> "$d/quine/compile.log" \
     && clang "$d/quine/program.s" -o "$d/quine/binary" 2> "$d/quine/link.log"; then
    "$d/quine/binary" > "$d/quine/stdout.txt"; echo $? > "$d/quine/exitcode.txt"
    if cmp -s "$d/ref/stdout.txt" "$d/quine/stdout.txt" && cmp -s "$d/ref/exitcode.txt" "$d/quine/exitcode.txt"; then
      echo PASS > "$d/result.txt"
    else
      { echo FAIL; diff "$d/ref/stdout.txt" "$d/quine/stdout.txt"; } > "$d/result.txt"
    fi
  else
    echo "FAIL (could not build with Quine, see quine/compile.log)" > "$d/result.txt"
  fi
  if head -1 "$d/result.txt" | grep -q '^PASS'; then pass=$((pass+1)); echo "PASS $n"; else fail=$((fail+1)); echo "FAIL $n"; fi
done
echo "$pass passed, $fail failed  (artifacts: $O/)"
[ $fail -eq 0 ]
