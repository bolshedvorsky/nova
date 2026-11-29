#!/bin/bash
# Scripted file-manager sessions against build/hostnc (the real apps/nc/nc.c on real files in a fresh temp tree, fake
# screen, scripted keys). Output (screens and the resulting file tree) is diffed with tests/cases/nc.expected.
# Tests that need a case-insensitive host file system (like the FAT volume) go to tests/cases/nc_case.expected, which is
# only compared when the host file system really is case-insensitive.
#   usage: run_nc_tests.sh [main|case]      (default: main)
cd "$(dirname "$0")/.."
ROOT="$PWD"
KIND=${1:-main}
BS=$(printf '<bs>%.0s' $(seq 1 300))      # clears whatever the prompt was prefilled with
dn() { printf '<down>%.0s' $(seq 1 "$1"); }   # n times the Down key
# Entries of the start directory, in the order nc lists them (index = number of Down presses from the top):
#  0 ..  1 emptydir  2 src  3 alpha.txt  4 fib.c  5 hello.c  6 huge.bin  7 long.txt  8 notes.txt  9 Report.TXT  10 tool.efi  11 Zeta.txt

# one session: a fresh tree in $T/proj, fake programs in $T/bin, log of what nc started in $T/log
session() {   # title, binary (hostnc | hostnc_nodir), keys, [what to show afterwards: tree | log | none], [start directory argument]
    local title=$1 bin=$2 keys=$3 show=${4:-tree} start=${5:-}
    local T; T=$(mktemp -d /tmp/novanc.XXXXXX)
    mkdir -p "$T/proj" "$T/bin"
    local P; P=$(cd "$T/proj" && pwd -P)
    printf '#!/bin/sh\necho "edit ${1#%s}" >> "$NCLOG"\n' "$P" > "$T/bin/edit"
    printf '#!/bin/sh\necho "run $*" >> "$NCLOG"\nexit 5\n' > "$T/bin/run"
    chmod +x "$T/bin/edit" "$T/bin/run"
    echo "== $title"
    ( cd "$T/proj" && NCLOG="$T/log" PATH="$T/bin:$PATH" timeout 30 "$ROOT/build/$bin" "$keys" $start 2>/dev/null )
    echo
    case $show in
        tree) ( cd "$T/proj" && find . | sort | while read -r f; do if [ -d "$f" ]; then echo "$f/"; else echo "$f $(wc -c < "$f" | tr -d ' ')"; fi; done ) ;;
        log)  [ -f "$T/log" ] && cat "$T/log" || echo "(nothing started)" ;;
    esac
    rm -rf "$T"
}

if [ "$KIND" = main ]; then
session "panels: sorted case-insensitively, <DIR> and sizes" hostnc '<dump>' none
session "preview panel (large file, then text file) and help" hostnc "$(dn 6)p<dump><down><dump><down><dump>h<dump><esc><f10>" none
MV="$(dn 2)<enter><tab>$(dn 4)<f5><enter><f7>tmp<enter><home>$(dn 2)<f6>${BS}tmp<enter><dump>"
session "copy a file into the other panel, make a directory, move a directory tree (rename)" hostnc "$MV" tree
session "move a directory tree when the volume cannot rename directories (copy + delete)" hostnc_nodir "$MV" tree
session "a directory is never copied into itself" hostnc "$(dn 2)<enter><tab>$(dn 2)<f5><enter><dump>" tree
session "an existing destination is never overwritten" hostnc "$(dn 2)<enter><tab>$(dn 8)<f5><enter><dump>" tree
session "copy a whole tree to a typed path, delete it (non-empty refused, then emptied from inside)" hostnc \
    "$(dn 2)<f5>${BS}copy2<enter><home><down><f8>y<dump><enter><down><enter><down><f8>y<bs><f8>y<dump>" tree
session "delete a file and an empty directory" hostnc "$(dn 4)<f8>y<home><down><f8>y<dump>" tree
session "make a directory that exists" hostnc '<f7>src<enter><dump>' tree
session "new file: created empty, then the editor is started" hostnc '<f2>fresh.txt<enter><dump>' log
session "edit (F4) starts the editor program" hostnc "$(dn 8)<f4>" log
session "a large file is neither viewed nor edited" hostnc "$(dn 6)<f4><dump><f3><dump>" none
session "run a .c file (F9) and a native program (Enter)" hostnc "$(dn 5)<f9><enter>$(dn 5)<enter><enter>" log
session "view a long file (PgDn, End)" hostnc "$(dn 7)<f3><pgdn><dump><end><dump><esc>" none
session "start directory argument, going up with Backspace" hostnc '<dump><bs><dump>' none src
fi

if [ "$KIND" = case ]; then
session "case-insensitive: rename to another letter case; copying onto the same name changes nothing" hostnc \
    "$(dn 9)<f6>${BS}report.txt<enter><dump><home>$(dn 4)<f5>${BS}FIB.C<enter><dump>" tree
session "case-insensitive: a destination that differs only in case already exists" hostnc "$(dn 5)<f5>${BS}NOTES.TXT<enter><dump>" tree
fi
