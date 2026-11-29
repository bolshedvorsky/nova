#!/bin/bash
# What the applications write to the kernel log (nova_log / NLOG_*): the host harnesses (tests/host_tui.c) append every call
# to $NOVA_LOGTRACE as "<level letter> <facility> <message>"; the traces are diffed with tests/cases/applog.expected.
cd "$(dirname "$0")/.."
ROOT="$PWD"
T=$(mktemp -d /tmp/novalog.XXXXXX)
trap 'rm -rf "$T"' EXIT
P=$(cd "$T" && pwd -P)
printf 'int main() {\n    prints("Hello!\\n");\n    return 7;\n}\n' > "$T/hello.c"
printf 'int main() {\n    int x = ;\n    return 0;\n}\n' > "$T/bad.c"
printf 'one\ntwo\n' > "$T/notes.txt"
trace() {   # title, program, arguments...: run in the temp directory, show the log lines it wrote
    local title=$1; shift
    echo "== $title"
    rm -f "$T/trace"
    ( cd "$T" && NOVA_LOGTRACE="$T/trace" timeout 30 "$@" >/dev/null 2>&1 )
    if [ -f "$T/trace" ]; then sed "s|$P|~|g" "$T/trace"; else echo "(nothing logged)"; fi
}
trace "cc: compile a good file"  "$ROOT/build/hostcc" cc '' hello.c
trace "cc: a file with an error" "$ROOT/build/hostcc" cc '' bad.c
trace "cc: no such file"         "$ROOT/build/hostcc" cc '' missing.c
trace "run: compile and run"     "$ROOT/build/hostcc" run '' hello.c
trace "edit: open, change, save" "$ROOT/build/hostedit" '<^s><^q>' edit notes.txt
trace "edit: a new file"         "$ROOT/build/hostedit" 'x<^s><^q>' edit fresh.txt
trace "edit: a new file in a missing directory" "$ROOT/build/hostedit" '' edit nodir/x.txt
trace "nc: start, create a directory" "$ROOT/build/hostnc" '<f7>newdir<enter>'
trace "nc: delete a file"        "$ROOT/build/hostnc" '<down><down><down><down><f8>y'
