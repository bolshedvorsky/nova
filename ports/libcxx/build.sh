#!/bin/bash
# Build the C++ runtime for Nova: build/libcxx/libcxx.a (LLVM's libc++ sources plus runtime/) and the test program
# build/libcxx/cxxtest.efi. Needs fetch.sh once and `make libc`. `build.sh flags` prints the compile flags for programs.
set -euo pipefail
cd "$(dirname "$0")/../.."
LL=/opt/homebrew/opt/llvm/bin
S=ports/libcxx/src/libcxx
O=build/libcxx
RES=$($LL/clang -print-resource-dir)/include
# C++20 without exceptions or RTTI; libc++'s headers must come before the C library's.
FLAGS="--target=aarch64-unknown-windows-msvc -std=c++20 -O2 -ffreestanding -fshort-wchar -mno-red-zone -fno-stack-protector
  -fno-exceptions -fno-rtti -fno-threadsafe-statics -fno-math-errno -nostdinc -nostdinc++ -U_WIN32 -U_MSC_VER
  -isystem $O/include -isystem $S/include -isystem $RES -isystem libs/libc/include"
if [ "${1:-}" = flags ]; then echo $FLAGS; exit 0; fi
[ -d $S ] || { echo "run ports/libcxx/fetch.sh first" >&2; exit 1; }
rm -rf $O; mkdir -p $O/include $O/obj
python3 ports/libcxx/config.py $S $O/include
# the parts of the library a program without threads, locales, streams or files can use
for f in algorithm bind charconv chrono error_category functional hash memory optional stdexcept string system_error \
         variant vector verbose_abort exception ryu/d2fixed ryu/d2s ryu/f2s; do
  $LL/clang++ $FLAGS -D_LIBCPP_BUILDING_LIBRARY -I$S/src -I$S/../libc -w -c $S/src/$f.cpp -o $O/obj/$(basename $f).o
done
$LL/clang++ $FLAGS -Wall -Wextra -c ports/libcxx/runtime/runtime.cpp -o $O/obj/runtime.o
$LL/llvm-ar rcs $O/libcxx.a $O/obj/*.o
$LL/clang++ $FLAGS -Wall -Wextra -c ports/libcxx/test/cxxtest.cpp -o $O/cxxtest.o
lld-link /subsystem:efi_application /entry:efi_main /nodefaultlib /base:0 /filealign:512 /out:$O/cxxtest.efi \
  $O/cxxtest.o $O/libcxx.a build/libc/libc.a
echo "built $O/libcxx.a and $O/cxxtest.efi"
