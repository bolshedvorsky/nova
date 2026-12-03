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
x() { echo "$1" | grep Explorer | sed 's/.*Explorer#[0-9]*(\([0-9]*\),.*/\1/'; }
[ "$(x "$moved")" -eq $(( $(x "$start") - 2 )) ] || fail "two moves left: $start / $moved"
echo "$turn" | grep -q 'year -3980' || fail "ending the turn: $turn"
[ "$(head -c 2 shot.ppm)" = P6 ] || fail "no picture"
long=$(play "$(printf 'space,space,space,enter,%.0s' $(seq 40))c")
echo "$long" | grep -q 'year -3200' || fail "40 turns: $long"
has() { echo "$1" | grep -q "$2" || fail "$3: $1"; }
city=$(play tab,build)
has "$city" 'city Roma size 1 .* building unit 3' "founding a city"
has "$city" 'screen 1 ' "the new city's screen"
has "$(play tab,build,down,enter)" 'building unit 2' "changing production"
res=$(play tab,build,esc,research,down,enter,log)
has "$res" 'researching 10 screen 3' "choosing research (no popup for our own choice), then the message log"
grow=tab,build,esc$(printf ',space,space,space,enter,esc%.0s' $(seq 25))
has "$(play $grow,city)" 'city Roma size 3' "25 turns of a growing city"
rm -f civgame*.sav
echo "freeciv: harness, moving, turns, founding a city, production, research, messages: OK"
