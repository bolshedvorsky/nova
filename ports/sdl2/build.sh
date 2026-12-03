#!/bin/bash
# Build SDL for Nova: build/sdl2/libSDL2.a, headers in build/sdl2/include, and the test program build/sdl2/sdltest.efi.
# Needs fetch.sh once and `make libc`. SDL's source is compiled unchanged; nova/ replaces its dummy back ends.
set -euo pipefail
cd "$(dirname "$0")/../.."
LL=/opt/homebrew/opt/llvm/bin
S=ports/sdl2/src
O=build/sdl2
[ -d $S ] || { echo "run ports/sdl2/fetch.sh first" >&2; exit 1; }
rm -rf $O; mkdir -p $O/include $O/obj
cp $S/include/*.h $O/include/
cp ports/sdl2/config/SDL_config.h $O/include/
# DYNAPI_NEEDS_DLOPEN: no dynamic loading here, so SDL calls its functions directly, not through its override table
FLAGS="--target=aarch64-unknown-windows-msvc -O2 -ffreestanding -fshort-wchar -mno-red-zone -fno-stack-protector
  -fno-builtin -fno-math-errno -nostdinc -DDYNAPI_NEEDS_DLOPEN=1 -U_WIN32 -U_MSC_VER -isystem $($LL/clang -print-resource-dir)/include
  -I$O/include -isystem libs/libc/include"
# directory (relative to SDL's src/) : the files in it, or * for all
files() { local d=$1; shift; if [ "$1" = all ]; then ls $S/src/$d/*.c; else for f in "$@"; do echo $S/src/$d/$f.c; done; fi; }
SRCS="$(ls $S/src/*.c)
  $(files atomic all) $(files cpuinfo all) $(files events all) $(files file all) $(files libm all)
  $(files stdlib all) $(files video all) $(files video/yuv2rgb all) $(files render all) $(files render/software all)
  $(files joystick SDL_joystick SDL_gamecontroller SDL_steam_virtual_gamepad controller_type) $(files joystick/dummy all)
  $(files haptic SDL_haptic) $(files haptic/dummy all) $(files sensor SDL_sensor) $(files sensor/dummy all)
  $(files timer SDL_timer) $(files thread SDL_thread) $(files thread/generic all) $(files loadso/dummy all)
  $(files power SDL_power) $(files misc SDL_url) $(files misc/dummy all) $(files locale SDL_locale) $(files locale/dummy all)"
n=0
for f in $SRCS; do
  n=$((n+1)); o=$O/obj/$(echo ${f#$S/src/} | tr / _); $LL/clang $FLAGS -w -I$S/src -c $f -o ${o%.c}.obj
done
for f in video timer filesystem audio; do $LL/clang $FLAGS -Wall -I$S/src -I$S/src/video -c ports/sdl2/nova/$f.c -o $O/obj/nova_$f.obj; done
$LL/llvm-ar rcs $O/libSDL2.a $O/obj/*.obj
$LL/clang $FLAGS -Wall -Wextra -c ports/sdl2/test/sdltest.c -o $O/sdltest.o
lld-link /subsystem:efi_application /entry:efi_main /nodefaultlib /base:0 /filealign:512 /out:$O/sdltest.efi \
  $O/sdltest.o $O/libSDL2.a build/libc/libc.a
echo "built $O/libSDL2.a ($n SDL files) and $O/sdltest.efi"
