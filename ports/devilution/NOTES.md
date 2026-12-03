# DevilutionX port: spike notes

Status (2026-12-03): **compile spike only; nothing links or runs on Nova.**

    ports/devilution/fetch.sh               # DevilutionX 1.5.5 into src/, shareware spawn.mpq into assets/ (both gitignored)
    python3 ports/devilution/probe.py       # after the Mac build below: compile check for Nova's target

## Licence
DevilutionX is under the Sustainable Use License (non-commercial) and was reconstructed by reverse engineering; the game
data is Blizzard's. Neither is stored here. This is an exception to the "no proprietary assets or code" principle in
docs/DIRECTIONS.md, chosen by the owner. Do not add it to releases.

## Why 1.5.5
C++20, SDL2, no Lua. The development branch needs SDL3, Lua with sol2, and newer C++.

## Mac reference build (builds; not yet run)
    cmake -S ports/devilution/src -B build/devilution/host -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
      -DBUILD_TESTING=OFF -DNONET=ON -DNOSOUND=ON -DDEVILUTIONX_SYSTEM_SDL2=OFF -DDEVILUTIONX_SYSTEM_LIBFMT=OFF \
      -DDEVILUTIONX_SYSTEM_BZIP2=OFF -DDEVILUTIONX_SYSTEM_ZLIB=ON -DDEVILUTIONX_SYSTEM_LIBPNG=ON -DCMAKE_CXX_FLAGS='-DFMT_CONSTEVAL='
    cmake --build build/devilution/host -j10

`make clean` deletes it (it is under build/), and `probe.py` needs it.

## Compile check
162 of 166 files (game and its bundled sources in the compile database under Source/) pass `-fsyntax-only` for
`aarch64-unknown-windows-msvc`, using Homebrew LLVM's libc++ headers over `libs/libc` (no stubs since step 1; `<new>` is force-included). The other 4: `windows.h` (2),
`find_steam_game.h` (1), `std::getenv` (1).

This says little about linking: exceptions are left on and the libraries (SDL, fmt, libmpq, ...) were not compiled.

## Work left
1. ~~libc~~ done: `<wchar.h>` (UTF-16/UTF-8, no wide stdio), `lldiv`, `FP_*`, some float math, `<alloca.h>`, `mbstate_t`.
   Host-tested; not yet run on the VM. The link may show more missing functions.
2. ~~C++ runtime~~ done (`ports/libcxx/`): pinned libc++ 23.1.6, our own `new`/`delete`, global constructors in libc's
   crt0, no exceptions or RTTI (the game does not need them: add `-DFMT_EXCEPTIONS=0` for fmt). `cxxtest` passes on the VM.
   `ports/libcxx/fetch.sh && make libc && ports/libcxx/build.sh`; `build.sh flags` prints the compile flags.
3. ~~SDL~~ done (`ports/sdl2/`): SDL 2.32.0 compiled unchanged, with Nova screen, keyboard, mouse, timer and folder back
   ends. `sdltest` runs on the VM (8-bit palette blit, typed text, mouse clicks). Frame rate not measured.
   `ports/sdl2/fetch.sh && make libc && ports/sdl2/build.sh`.
   Limits: no sound or threads (SDL_CreateThread fails: check what the game needs); key releases are synthesised and bare
   Shift/Ctrl/Alt are never reported, which the game uses (e.g. Shift+click).
4. Bundled libraries for Nova: fmt, libmpq, bzip2, zlib, libpng, and others the link shows.
5. Link, then run with spawn.mpq. Sound and network stay off.
