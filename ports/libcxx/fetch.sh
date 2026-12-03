#!/bin/bash
# LLVM's libc++ (Apache-2.0 with LLVM exceptions), matching the Homebrew clang, into the gitignored src/. Only libcxx/ and the
# headers it borrows from libc/ are checked out. Not stored in this repository.
set -euo pipefail
cd "$(dirname "$0")"
TAG=llvmorg-23.1.6
REV=5b10d2d74929eae78912771222c9855af97496f4
[ -d src ] && exit 0
git clone -q --depth 1 --filter=blob:none --sparse -b $TAG https://github.com/llvm/llvm-project src
git -C src sparse-checkout set libcxx libc/shared libc/src libc/include libc/hdr
[ "$(git -C src rev-parse HEAD)" = "$REV" ] || { echo "unexpected revision" >&2; exit 1; }
