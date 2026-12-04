# The checks run inside Nova by scripts/smoke.py, installed as /usr/share/smoke.sh. Every line of the report leaves
# through the serial port as soon as it is known: PASS/FAIL name, then SMOKE DONE.
report() { echo "$*" | sertx > /dev/null; echo "$*"; }
expect() { if [ "$1" = "$2" ]; then report "PASS $3"; else report "FAIL $3: got '$1', wanted '$2'"; fi; }

report "SMOKE START"
cd /tmp
rm -rf smoke; mkdir -p smoke/sub; cd smoke
expect "$(echo hello | tr a-z A-Z)" HELLO "pipe into a program"
echo one > a; echo two >> a; cp a sub/b
expect "$(cat sub/b | wc -l)" 2 "redirect, copy, count"
mv a A; expect "$(ls | grep -c '^A$')" 1 "case-only rename"
x=0; for i in 1 2 3 4; do x=$((x + i)); done; expect $x 10 "loop and arithmetic"
f() { return 7; }; f; expect $? 7 "function status"
expect "$(find . -type f | sort | head -1)" "./A" "find and sort"
rm -r sub; expect "$(ls | wc -l)" 1 "recursive remove"

hello > /dev/null; expect $? 43 "run a program"
for k in read write jump undef abort null kernel leak; do crash $k > /dev/null; expect $? 139 "crash $k is contained"; done
crash panic > /dev/null; expect $? 101 "panic is contained"
expect "$(ps | wc -l)" 3 "nothing left running"

cores > co.txt; expect $? 0 "a job on all cores matches one core"
cores crash > /dev/null; expect $? 0 "a crash on another core is contained"
cores > co.txt; expect $? 0 "and the core comes back"

systest > st.txt; expect $? 0 "systest"
threadtest > th.txt; expect $? 0 "threadtest"
expect "$(echo through | posixcheck cat)" through "a C program reads a pipe"
posixcheck random > r1; expect $? 0 "random bytes"
posixcheck random > r2; cmp r1 r2 > /dev/null; expect $? 1 "random bytes differ between runs"
nrc /usr/src/nrc/examples/fib.rs -o fib.efi > /dev/null; expect $? 0 "nrc compiles"
expect "$(ls fib.efi)" fib.efi "the output is where it was asked for"
./fib.efi > fib.txt; expect "$(tail -1 fib.txt)" 377 "the compiled program runs"

cd /tmp; rm -rf smoke
report "SMOKE DONE"
