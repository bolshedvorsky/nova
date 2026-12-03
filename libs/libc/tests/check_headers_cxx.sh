#!/bin/bash
# Every C header must be usable from C++: included twice, nothing it opens (such as extern "C") may stay open.
# Usage: check_headers_cxx.sh <clang> <resource include dir>
bad=0
for h in $(cd libs/libc/include && find . -name '*.h' | sed 's#^\./##' | sort); do
    printf '#include <%s>\n#include <%s>\ntemplate <class T> struct after_header {};\n' "$h" "$h" |
        "$1" -x c++ -fsyntax-only --target=aarch64-unknown-windows-msvc -ffreestanding -fshort-wchar -nostdinc -nostdinc++ \
             -isystem "$2" -Ilibs/libc/include -U_WIN32 -U_MSC_VER -Wno-unused-command-line-argument - ||
        { echo "header check: <$h> fails from C++"; bad=1; }
done
[ $bad = 0 ] && echo "libc header check: all headers work from C++"
exit $bad
