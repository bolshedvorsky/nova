#!/bin/bash
# Sessions of the cc / run programs (build/hostcc = apps/cc/ccmain.c + the compiler core, fake screen and scripted keys)
# on real files in a fresh temp directory. Output is diffed with tests/cases/cc.expected.
cd "$(dirname "$0")/.."
ROOT="$PWD"
T=$(mktemp -d /tmp/novacc.XXXXXX)
trap 'rm -rf "$T"' EXIT
put() { printf '%b' "$2" > "$T/$1"; }
put hello.c 'int main() {\n    prints("Hello!\\n");\n    return 7;\n}\n'
put fib.c 'int fib(int n) { if (n<2) return n; return fib(n-1)+fib(n-2); }\nint main() { print(fib(10)); return 0; }\n'
put bad.c 'int main() {\n    int x = ;\n    return 0;\n}\n'
put div.c 'int main() { int z = 0; print(1); return 5 / z; }\n'
put echo.c 'char buf[40];\nint main() { prints("name? "); readline(buf, 40); printf("hi %s (%d)\\n", buf, strlen(buf)); return 0; }\n'
mkdir "$T/sub"; put sub/p.c 'int main() { prints("in subdir\\n"); return 0; }\n'
for c in a b c d e; do cp "tests/cases/$c.c" "$T/case_$c.c"; done
go() {   # title, mode, keys, arguments...
    local title=$1 mode=$2 keys=$3; shift 3
    echo "== $title"
    ( cd "$T" && timeout 30 "$ROOT/build/hostcc" "$mode" "$keys" "$@" 2>&1 )
}
go "run: exit status"            run '' hello.c
go "run: .c is optional"         run '' hello
go "run: extra arguments are ignored" run '' fib.c one two
go "run: file in a subdirectory" run '' sub/p.c
go "cc: only compiles"           cc  '' fib.c
go "cc: .c is optional"          cc  '' fib
go "cc: error with line number"  cc  '' bad.c
go "run: error with line number" run '' bad.c
go "run: runtime error"          run '' div.c
go "run: keyboard input"         run 'Ann<bs>y<enter>' echo.c
go "cc: no such file"            cc  '' nothere.c
go "run: no such file"           run '' nothere
go "cc: usage"                   cc  ''
go "run: usage"                  run ''
for c in a b c d e; do go "run: compiler case $c" run '' "case_$c.c"; done
