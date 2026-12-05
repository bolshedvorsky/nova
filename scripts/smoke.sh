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

# every example of nrc: compiled and run here, its output and exit status as the rustc build of it gave on the Mac
# (/usr/src/nrc/expected, written by `make test-nrc`)
E=/usr/src/nrc/examples
example() {
    rm -rf ex; mkdir ex; cd ex
    if nrc "$1" -o x.efi > compile.txt; then
        if [ -n "$3" ]; then   # a puzzle: its sample is the input
            cp "$3" input.txt; ./x.efi > out.txt; echo "rc=$?" >> out.txt
        else
            ./x.efi one "two words" > out.txt; echo "rc=$?" >> out.txt
        fi
        cmp out.txt "/usr/src/nrc/expected/$2.txt" > /dev/null; expect $? 0 "nrc example $2"
    else
        report "FAIL nrc example $2 does not compile: $(head -1 compile.txt)"
    fi
    cd ..
}
for f in $E/*.rs; do example $f example-$(basename $f .rs); done
for f in $E/aoc2025/*.rs; do d=$(basename $f .rs); example $f aoc2025-$d $E/aoc2025/$d.sample; done
nrc --extern nova_sys=/usr/src/nova-sys/lib.rs $E/nova/services.rs -o services.efi > /dev/null; expect $? 0 "nrc example nova/services compiles"
./services.efi > services.txt; expect $? 0 "nrc example nova/services runs"
expect "$(grep -c 'services version' services.txt)" 1 "nrc example nova/services reaches the kernel"
nrc --extern nova_sys=/usr/src/nova-sys/lib.rs --extern nova_rt=/usr/src/nrc/rt/nova_rt.rs /usr/src/nrc/nova-hello.rs -o nhello.efi > /dev/null; expect $? 0 "nrc compiles apps/hello unchanged"
./nhello.efi > nhello.txt; expect $? 43 "and it runs"
expect "$(grep -c 'squares: ' nhello.txt)$(grep -c 'services: version' nhello.txt)" 11 "and prints what hello prints"
# Nova's gopmodes and diag-core, unchanged: it must print what the rustc build in /bin prints
nrc --extern nova_sys=/usr/src/nova-sys/lib.rs --extern nova_rt=/usr/src/nrc/rt/nova_rt.rs --extern diag_core=/usr/src/diag-core/lib.rs /usr/src/nrc/nova-gopmodes.rs -o ngop.efi > /dev/null; expect $? 0 "nrc compiles apps/gopmodes unchanged"
gopmodes > gop.want; ./ngop.efi > gop.txt; expect $? 0 "and it runs"
cmp gop.want gop.txt > /dev/null; expect $? 0 "and lists the modes as the rustc build does"
gopmodes 999 > gop.want; ./ngop.efi 999 > gop.txt; expect $? 1 "and refuses a mode that does not exist"
cmp gop.want gop.txt > /dev/null; expect $? 0 "with the same message"

cd /tmp; rm -rf smoke
report "SMOKE DONE"
