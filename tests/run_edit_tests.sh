#!/bin/bash
# Scripted editor sessions (edit + nano styles) against build/hostedit, which runs the real editor program
# (apps/edit/edit.c) on real files in a fresh temp directory with a fake screen and scripted keys.
# The output is diffed with tests/cases/edit.expected.
cd "$(dirname "$0")/.."
BIN="$PWD/build/hostedit"
hn() {   # title, keys, style, files...: every session gets its own fresh directory holding the fixture files
    local t; t=$(mktemp -d /tmp/novaedit.XXXXXX)
    echo "== $1"; shift
    ( cd "$t" && timeout 20 "$BIN" "$@" 2>/dev/null )
    rm -rf "$t"
}
hn "edit: cut, paste, find, goto, tab, auto-indent" '<f6><down><f7><^f>two<enter>X<^g>2<enter><tab><enter>Z<^s><^q>' edit notes.txt
hn "edit: discard" 'ZZZ<esc>n' edit notes.txt
hn "edit: new file never saved" 'abc<esc>n' edit brandnew.txt
hn "edit: undo (Ctrl-Z) and redo (F12)" 'abc<^z>X<^z><f12><^s><^q>' edit notes.txt
hn "nano: cut two lines, paste twice, write out" '<^k><^k><^u><^u><^o><enter><^x>' nano notes.txt
hn "nano: type, undo, type" 'abc<^z>X<^o><enter><^x>' nano notes.txt
hn "nano: undo then redo" 'abc<^z><f12><^o><enter><^x>' nano notes.txt
hn "nano: replace all" '<^\>two<enter>2<enter>a<^o><enter><^x>' nano notes.txt
hn "nano: where is" '<^w>two<enter>X<^o><enter><^x>' nano notes.txt
hn "nano: read file" '<^r>hello.c<enter><^o><enter><^x>' nano notes.txt
hn "nano: exit and discard" 'ZZZ<^x>n' nano notes.txt
hn "nano: exit and save" 'ZZZ<^x>y<enter>' nano notes.txt
hn "nano: save as" 'Q<^o><bs><bs><bs><bs><bs><bs><bs><bs><bs>new.txt<enter><^x>' nano notes.txt new.txt
hn "nano: backspace/delete merge into one undo" 'abc<bs><bs><^z>x<^o><enter><^x>' nano notes.txt
hn "nano: go to line, cur pos" '<^_>2<enter>Q<^o><enter><^x>' nano notes.txt
