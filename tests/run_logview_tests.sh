#!/bin/bash
# Scripted sessions of the text-mode log viewer (build/hostlogview: apps/logview + libs/logmodel, fake screen, fake kernel log).
# Output is diffed with tests/cases/logview.expected. <dumpc> prints the screen with each row's colour attribute.
cd "$(dirname "$0")/.."
s() { echo "== $1"; timeout 20 build/hostlogview "$2" 2>&1; }
s "start: follows the end of the log" '<dumpc>q'
s "scroll: Home, PgDn, Up pause following" '<home><dump><pgdn><dump><up><dump>q'
s "level filter: 3 = warning and worse, 6 = everything" '3<dump>6<dump>q'
s "facility filter: f f, then F back, F again" 'ff<dump>F<dump>FF<dump>q'
s "search: / text, n, N, not found" '/tablet<enter><dumpc>n<dump>N<dump>/nosuchthing<enter><dump>q'
s "live entries arrive while following" '<idle><idle><dump>q'
s "paused: new entries do not move the view" '<up><idle><idle><dump><end><dump>q'
s "clear the kernel log" 'c<dump><idle><dump>q'
s "sideways scrolling" '<right><right><dump><left><left><left><dump>q'
s "Esc quits" '<esc>'
