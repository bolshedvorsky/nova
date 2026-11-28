#!/bin/bash
# Fetch what the Doom port needs (neither is stored in this repository):
#   third_party/doomgeneric  - the portable Doom engine (GPL-2.0), pinned to a known commit
#   assets/freedoom1.wad     - Freedoom: Phase 1, a complete free game for the Doom engine (BSD-3-Clause)
# You can use the original shareware doom1.wad instead: put it in assets/ and run it with `doom -iwad doom1.wad`.
set -euo pipefail
cd "$(dirname "$0")/.."
DG_COMMIT=e257a09
mkdir -p third_party assets
if [ ! -d third_party/doomgeneric/.git ]; then
  git clone -q https://github.com/ozkl/doomgeneric third_party/doomgeneric
fi
git -C third_party/doomgeneric checkout -q "$DG_COMMIT" 2>/dev/null || echo "note: could not pin doomgeneric to $DG_COMMIT, using whatever is checked out"
if [ ! -f assets/freedoom1.wad ]; then
  T=$(mktemp -d)
  curl -sSL -o "$T/fd.zip" https://github.com/freedoom/freedoom/releases/download/v0.13.0/freedoom-0.13.0.zip
  unzip -q -o "$T/fd.zip" 'freedoom-0.13.0/freedoom1.wad' 'freedoom-0.13.0/COPYING.txt' -d "$T"
  mv "$T/freedoom-0.13.0/freedoom1.wad" assets/
  mv "$T/freedoom-0.13.0/COPYING.txt" assets/FREEDOOM-LICENSE.txt
  rm -rf "$T"
fi
echo "ready: third_party/doomgeneric and assets/freedoom1.wad. Now: make doom && make run"
