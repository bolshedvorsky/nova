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
