#!/bin/bash
# SDL 2.32.0 (zlib licence), the release DevilutionX 1.5.5 pins, into the gitignored src/. Not stored in this repository.
set -euo pipefail
cd "$(dirname "$0")"
[ -d src ] && exit 0
tmp=$(mktemp -d)
curl -fsSL -o "$tmp/sdl.tar.gz" https://github.com/libsdl-org/SDL/releases/download/release-2.32.0/SDL2-2.32.0.tar.gz
echo "f5c2b52498785858f3de1e2996eba3c1b805d08fe168a47ea527c7fc339072d0  $tmp/sdl.tar.gz" | shasum -a 256 -c -
mkdir src
tar -xzf "$tmp/sdl.tar.gz" -C src --strip-components=1
rm -rf "$tmp"
