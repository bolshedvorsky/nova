#!/bin/bash
# Host checks for the Freeciv port: the headless harness, then the client driven by a script with a fixed map.
# Run ./fetch.sh first. Exit 0 means everything passed.
set -euo pipefail
cd "$(dirname "$0")/../.."
ports/freeciv/build.sh host >/dev/null
B=$PWD/build/freeciv/host
D=$PWD/ports/freeciv/src/data
mkdir -p $B/run && cd $B/run
fail() { echo "freeciv: FAILED: $1"; exit 1; }
play() { perl -e 'alarm 120; exec @ARGV' $B/civ --data $D --seed 1 --script "$1" --shot shot.ppm; }

rm -f civgame*.sav
perl -e 'alarm 120; exec @ARGV' $B/harness > harness.log || fail "harness"
start=$(play c)
moved=$(play left,left)
turn=$(play left,left,space,space,space,enter)
echo "$start" | grep -q 'year -4000, 3 units' || fail "the game did not start: $start"
x() { echo "$1" | sed 's/.*Explorer#[0-9]*(\([0-9]*\),.*/\1/'; }
[ "$(x "$moved")" -eq $(( $(x "$start") - 2 )) ] || fail "two moves left: $start / $moved"
echo "$turn" | grep -q 'year -3980' || fail "ending the turn: $turn"
[ "$(head -c 2 shot.ppm)" = P6 ] || fail "no picture"
long=$(play "$(printf 'space,space,space,enter,%.0s' $(seq 40))c")
echo "$long" | grep -q 'year -3200' || fail "40 turns: $long"
rm -f civgame*.sav
echo "freeciv: harness, start, moving, ending the turn, 40 turns: OK"
