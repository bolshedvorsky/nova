#!/bin/bash
# Editor sessions that exercise the file side (POSIX calls on real files): saving a new file, save-as, overwrite
# questions, insert-file, files longer than a screen and files too large for the editor. Same harness and style as
# run_edit_tests.sh; the output is diffed with tests/cases/edit_posix.expected (main) or edit_case.expected (case,
# only meaningful on a case-insensitive host file system, like the FAT volume).
#   usage: run_edit_posix_tests.sh [main|case]
cd "$(dirname "$0")/.."
BIN="$PWD/build/hostedit"
KIND=${1:-main}
hn() {   # title, keys, style, files...: every session gets its own fresh directory holding the fixture files
    local t; t=$(mktemp -d /tmp/novaedit.XXXXXX)
    echo "== $1"; shift
    ( cd "$t" && timeout 20 "$BIN" "$@" 2>/dev/null )
    rm -rf "$t"
}
dn() { printf '<down>%.0s' $(seq 1 "$1"); }
BS=$(printf '<bs>%.0s' $(seq 1 100))

if [ "$KIND" = main ]; then
hn "edit: a new file is created by its first save" 'hello<enter>world<^s><^q>' edit fresh.txt
hn "edit: a new file in a missing directory cannot be started" 'abc<^s><^q>' edit nodir/x.txt
hn "edit: a directory cannot be edited" 'abc' edit src
hn "edit: a file over 256 KB is refused" 'abc' edit huge.bin
hn "edit: saving a new file leaves the other files alone" 'x<^s><^q>' edit fresh.txt notes.txt
hn "edit: save changes on quit (y) writes the file" 'ZZ<esc>y' edit notes.txt
hn "nano: a new file shows New File / New Buffer, ^O names it" '<dump>text<^o><enter><^x>' nano fresh.txt
hn "nano: save as a new name keeps editing that one" 'Q<^o>'"$BS"'copy.txt<enter>R<^o><enter><^x>' nano notes.txt copy.txt
hn "nano: save as over an existing file asks first (n cancels)" 'Q<^o>'"$BS"'hello.c<enter>n<esc><^x>n' nano notes.txt hello.c
hn "nano: save as over an existing file asks first (y overwrites)" 'Q<^o>'"$BS"'hello.c<enter>y<^x>' nano notes.txt hello.c
hn "nano: save as onto a directory is refused" 'Q<^o>'"$BS"'src<enter><dump><^x>n' nano notes.txt
hn "nano: save as into a missing directory is refused" 'Q<^o>'"$BS"'nodir/a.txt<enter><dump><^x>n' nano notes.txt
hn "nano: insert a file that is too large is refused" '<^r>huge.bin<enter><dump><^x>' nano notes.txt
hn "nano: insert a file that does not exist is refused" '<^r>nothing.txt<enter><dump><^x>' nano notes.txt
hn "nano: a file longer than the screen: page down twice, then page up" '<pgdn><pgdn><dump><pgup><pgup><pgup><dump><^x>' nano long.txt
hn "nano: a file longer than the screen: go to line 90 and edit it" '<^_>90<enter>X<dump><^o><enter><^x>' nano long.txt
hn "edit: a file longer than the screen: End of file via go to line, edit, save" '<^g>100<enter><end>!<^s><^q>' edit long.txt
fi

if [ "$KIND" = case ]; then
hn "case-insensitive: a name in another letter case opens the same file" 'X<^s><^q>' edit NOTES.TXT notes.txt
hn "case-insensitive: save as the same name in another case does not ask to overwrite" 'Q<^o>'"$BS"'NOTES.TXT<enter><^x>' nano notes.txt
hn "case-insensitive: save as another file differing only in case asks" 'Q<^o>'"$BS"'HELLO.C<enter>y<^x>' nano notes.txt hello.c
fi
