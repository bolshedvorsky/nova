#!/bin/bash
# DevilutionX 1.5.5 (Sustainable Use License, non-commercial) into the gitignored src/, and the free shareware data
# into the gitignored assets/. Neither is stored in this repository.
set -euo pipefail
cd "$(dirname "$0")"
REV=7223eeac9e8274fbf665b4de86fda26d3b22c52f
if [ ! -d src ]; then
  git clone -q --depth 1 -b 1.5.5 https://github.com/diasurgical/devilutionx src
  [ "$(git -C src rev-parse HEAD)" = "$REV" ] || { echo "unexpected revision" >&2; exit 1; }
fi
mkdir -p assets
[ -f assets/spawn.mpq ] || curl -fL -o assets/spawn.mpq https://github.com/diasurgical/devilutionx-assets/releases/latest/download/spawn.mpq
# Free extra from the same project: fonts for Chinese, Japanese and Korean.
[ -f assets/fonts.mpq ] || curl -fL -o assets/fonts.mpq https://github.com/diasurgical/devilutionx-assets/releases/latest/download/fonts.mpq
# zlib and libpng, the versions DevilutionX pins (the Mac build uses the system's; Nova compiles these).
fetch_tar() {  # directory url md5
  [ -d "deps/$1" ] && return 0
  local t; t=$(mktemp -d)
  curl -fsSL -o "$t/a.tar.gz" "$2"
  [ "$(md5 -q "$t/a.tar.gz")" = "$3" ] || { echo "$1: checksum mismatch" >&2; exit 1; }
  mkdir -p "deps/$1"; tar -xzf "$t/a.tar.gz" -C "deps/$1" --strip-components=1; rm -rf "$t"
}
fetch_tar zlib https://zlib.net/fossils/zlib-1.2.13.tar.gz 9b8aa094c4e5765dabf4da391f00d15c
fetch_tar libpng https://github.com/glennrp/libpng/archive/0a158f3506502dfa23edfc42790dfaed82efba17.tar.gz 6d705417242732e8e081bff752c98c18
# The engine's own free assets, packed: small enough to test archive reading on the Nova disk.
[ -f assets/devilutionx.mpq ] || curl -fL -o assets/devilutionx.mpq https://github.com/diasurgical/devilutionx-assets/releases/latest/download/devilutionx.mpq
