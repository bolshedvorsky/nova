#!/bin/bash
# The Mac reference build of DevilutionX, in the gitignored ports/devilution/host/. It also downloads the bundled
# libraries (host/_deps) and writes compile_commands.json, which the Nova build takes its file list from.
set -euo pipefail
cd "$(dirname "$0")/../.."
H=ports/devilution/host
cmake -S ports/devilution/src -B $H -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5 -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
  -DBUILD_TESTING=OFF -DNONET=ON -DNOSOUND=ON -DDEVILUTIONX_SYSTEM_SDL2=OFF -DDEVILUTIONX_SYSTEM_LIBFMT=OFF \
  -DDEVILUTIONX_SYSTEM_BZIP2=OFF -DDEVILUTIONX_SYSTEM_ZLIB=ON -DDEVILUTIONX_SYSTEM_LIBPNG=ON -DCMAKE_CXX_FLAGS='-DFMT_CONSTEVAL='
cmake --build $H -j10
