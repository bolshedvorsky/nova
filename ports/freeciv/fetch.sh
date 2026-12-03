#!/bin/bash
# Fetch the Freeciv source for the porting spike (GPL-2.0, not stored in this repository): ports/freeciv/NOTES.md.
set -euo pipefail
cd "$(dirname "$0")"
V=1.5.0
SHA=37b89acb72c2590d3bc1da923728ddb2852b4fe695ca037747d4e5a0c5707568
if [ ! -d src ]; then
  T=$(mktemp -d)
  curl -sSfL -o "$T/fc.tar.gz" "https://files.freeciv.org/stable/OLD/freeciv-$V.tar.gz"
  echo "$SHA  $T/fc.tar.gz" | shasum -a 256 -c - >/dev/null
  tar -xzf "$T/fc.tar.gz" -C "$T"
  mv "$T/freeciv" src
  rm -rf "$T"
fi
echo "ready: ports/freeciv/src (Freeciv $V)"
