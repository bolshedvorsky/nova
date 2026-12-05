#!/bin/bash
# Usage: tests/run.sh   (from tools/nrc, after ./build.sh)
# Compiles every tests/cases/*.rs and examples/*.rs with nrc0 (built by rustc) and with the self-built compiler, runs both images in the
# ARM64/UEFI emulator and compares stdout + exit status with the same program built by rustc and run natively.
cd "$(dirname "$0")/.." || exit 1
. "$HOME/.cargo/env"
B=${B:-build}
O=$B/tests
rm -rf "$O"; mkdir -p "$O"
[ -x $B/emu ] || rustc --edition 2021 -O tests/emu.rs -o $B/emu || exit 1
pass=0; fail=0
for f in tests/cases/*.rs examples/*.rs examples/aoc2025/*.rs; do
  n=$(basename "$f" .rs)
  case "$f" in examples/aoc2025/*) n=aoc2025-$n ;; examples/*) n=example-$n ;; esac
  [ "$n" = common ] && continue
  d=$O/$n; mkdir -p "$d"
  # "// extern: name=lib.rs" on line 1: a crate both compilers are given
  ext=(); rext=()
  spec=$(sed -n '1s|^// extern: ||p' "$f")
  if [ -n "$spec" ]; then
    ext=(--extern "$spec")
    rustc --edition 2021 -A warnings --crate-type rlib --crate-name "${spec%%=*}" -o "$d/lib${spec%%=*}.rlib" "${spec#*=}" || { echo "FAIL $n (rustc crate)"; fail=$((fail+1)); continue; }
    rext=(--extern "${spec%%=*}=$d/lib${spec%%=*}.rlib")
  fi
  if ! $B/nrc0 ${ext[@]+"${ext[@]}"} "$f" -o "$d/$n.efi" > "$d/compile.log" 2>&1; then
    echo "FAIL $n (nrc0: $(head -1 $d/compile.log))"; fail=$((fail+1)); continue
  fi
  if [ -f "$B/nrc1.efi" ]; then
    if ! $B/emu -C . $B/nrc1.efi ${ext[@]+"${ext[@]}"} "$f" -o "$d/$n.stage1.efi" > "$d/compile1.log" 2>&1 || ! cmp -s "$d/$n.efi" "$d/$n.stage1.efi"; then
      echo "FAIL $n (self-built compiler differs)"; fail=$((fail+1)); continue
    fi
  fi
  # a puzzle program reads input.txt: give both builds the sample next to the source
  [ -f "${f%.rs}.sample" ] && cp "${f%.rs}.sample" "$d/input.txt"
  args=(one "two words"); [ -f "$d/input.txt" ] && args=()
  exp=${f%.rs}.expected
  if [ -f "$exp" ]; then
    cp "$exp" "$d/expected.txt"
  else
    rustc --edition 2021 -O -C overflow-checks=off ${rext[@]+"${rext[@]}"} -o "$d/ref" "$f" 2> "$d/ref.log" || { echo "FAIL $n (rustc reference)"; head -5 "$d/ref.log"; fail=$((fail+1)); continue; }
    ( cd "$d" && ./ref > expected.txt; echo "rc=$?" >> expected.txt )
  fi
  ( cd "$d" && ../../emu "$n.efi" ${args[@]+"${args[@]}"} > out.txt 2> err.txt; echo "rc=$?" >> out.txt )
  if cmp -s "$d/expected.txt" "$d/out.txt"; then
    echo "PASS $n  ($(grep -o '[0-9]* instructions' "$d/err.txt"))"; pass=$((pass+1))
  else
    echo "FAIL $n"; diff "$d/expected.txt" "$d/out.txt" | head -10; fail=$((fail+1))
  fi
done
# programs for Nova itself (they use its interface crate, so there is no native reference): the emulator has the firmware
# but no Nova kernel
d=$O/nova-services; mkdir -p "$d"
sys=nova_sys=../../libs/nova-sys/src/lib.rs
if $B/nrc0 --extern $sys examples/nova/services.rs -o "$d/a.efi" > "$d/compile.log" 2>&1 &&
   $B/emu -C . $B/nrc1.efi --extern $sys examples/nova/services.rs -o "$d/b.efi" > "$d/compile1.log" 2>&1 && cmp -s "$d/a.efi" "$d/b.efi"; then
  ( cd "$d" && ../../emu a.efi > out.txt 2> err.txt; echo "rc=$?" >> out.txt )
  if printf 'firmware\nservices: not available (not started by Nova)\nrc=1\n' | cmp -s - <(tr -d '\r' < "$d/out.txt"); then
    echo "PASS nova-services"; pass=$((pass+1))
  else
    echo "FAIL nova-services"; cat "$d/out.txt" "$d/err.txt" | head; fail=$((fail+1))
  fi
else
  echo "FAIL nova-services (compile: $(head -1 $d/compile.log))"; fail=$((fail+1))
fi
# Nova's own hello, unchanged, against nrc's stand-in for nova-rt
d=$O/nova-hello; mkdir -p "$d"
ex=(--extern nova_sys=../../libs/nova-sys/src/lib.rs --extern nova_rt=rt/nova_rt.rs)
if $B/nrc0 "${ex[@]}" ../../apps/hello/src/main.rs -o "$d/a.efi" > "$d/compile.log" 2>&1; then
  ( cd "$d" && ../../emu a.efi one two > out.txt 2> err.txt; echo "rc=$?" >> out.txt )
  printf '%s\n' 'Hello from Rust on Nova!' 'argc = 3' '  argv[0] = "a"' '  argv[1] = "one"' '  argv[2] = "two"' \
    'squares: [1, 4, 9, 16, 25]' 'services: not available (not started by Nova)' 'rc=43' > "$d/expected.txt"
  if tr -d '\r' < "$d/out.txt" | cmp -s - "$d/expected.txt"; then
    echo "PASS nova-hello"; pass=$((pass+1))
  else
    echo "FAIL nova-hello"; diff "$d/expected.txt" "$d/out.txt" | head; fail=$((fail+1))
  fi
else
  echo "FAIL nova-hello (compile: $(head -1 $d/compile.log))"; fail=$((fail+1))
fi
# Nova's own gopmodes with its diag-core, unchanged (the emulator has no graphics output; make smoke compares on the VM)
d=$O/nova-gopmodes; mkdir -p "$d"
if $B/nrc0 "${ex[@]}" --extern diag_core=../../libs/diag-core/src/lib.rs ../../apps/gopmodes/src/main.rs -o "$d/a.efi" > "$d/compile.log" 2>&1; then
  ( cd "$d" && ../../emu a.efi > out.txt 2> err.txt; echo "rc=$?" >> out.txt )
  if printf 'no graphics output\nrc=1\n' | cmp -s - <(tr -d '\r' < "$d/out.txt"); then
    echo "PASS nova-gopmodes"; pass=$((pass+1))
  else
    echo "FAIL nova-gopmodes"; cat "$d/out.txt" "$d/err.txt" | head; fail=$((fail+1))
  fi
else
  echo "FAIL nova-gopmodes (compile: $(head -1 $d/compile.log))"; fail=$((fail+1))
fi
# programs that must not compile: rustc rejects them too, and nrc's message holds the text after "// error: " on line 1
for f in tests/errors/*.rs; do
  n=error-$(basename "$f" .rs); want=$(sed -n '1s|^// error: ||p' "$f")
  if rustc --edition 2021 -A warnings --crate-type staticlib -o "$O/$n.a" "$f" > /dev/null 2>&1; then
    echo "FAIL $n (rustc accepts it)"; fail=$((fail+1))
  elif $B/nrc0 "$f" -o "$O/$n.efi" > "$O/$n.log" 2>&1; then
    echo "FAIL $n (nrc accepts it)"; fail=$((fail+1))
  elif ! grep -qF -- "$want" "$O/$n.log"; then
    echo "FAIL $n ($(head -1 "$O/$n.log"))"; fail=$((fail+1))
  else
    echo "PASS $n"; pass=$((pass+1))
  fi
done
echo "$pass passed, $fail failed  (artifacts: $O/)"
[ $fail -eq 0 ]
