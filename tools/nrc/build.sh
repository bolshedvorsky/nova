#!/bin/bash
# stage 0: rustc builds nrc
set -e
cd "$(dirname "$0")"
. "$HOME/.cargo/env"
mkdir -p build
rustc --edition 2021 -O -C overflow-checks=off src/main.rs -o build/nrc0 2>&1 | grep -E "^error" -A8 && exit 1
exit 0
