#!/bin/bash
# Fetch the Freeciv source for the porting spike (GPL-2.0, not stored in this repository): ports/freeciv/NOTES.md.
set -euo pipefail
cd "$(dirname "$0")"
V=1.7.2
SHA=f0f5c65e61533b4c370cafa5f189da9fb62fffab18945eac6d5a111ec119d5a3
if [ ! -d src ]; then
  T=$(mktemp -d)
  curl -sSfL -o "$T/fc.tar.bz2" "https://files.freeciv.org/stable/OLD/freeciv-$V.tar.bz2"
  echo "$SHA  $T/fc.tar.bz2" | shasum -a 256 -c - >/dev/null
  tar -xjf "$T/fc.tar.bz2" -C "$T"
  mv "$T/freeciv-$V" src
  rm -rf "$T"
fi
# the one change to the source: an old-style token paste that today's compilers reject
sed -i.orig 's/"Freeciv version "##VERSION_STRING/"Freeciv version " VERSION_STRING/' src/common/shared.h && rm -f src/common/shared.h.orig
echo "ready: ports/freeciv/src (Freeciv $V)"
