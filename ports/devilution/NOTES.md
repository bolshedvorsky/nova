# DevilutionX port: notes

Status (2026-12-03): **steps 1-4 done (libc, C++ runtime, SDL, libraries); the game itself is not linked or run yet.**

    ports/devilution/fetch.sh               # DevilutionX 1.5.5 into src/, shareware spawn.mpq into assets/ (both gitignored)
    python3 ports/devilution/probe.py       # after the Mac build below: compile check for Nova's target

## Licence
DevilutionX is under the Sustainable Use License (non-commercial) and was reconstructed by reverse engineering; the game
data is Blizzard's. Neither is stored here. This is an exception to the "no proprietary assets or code" principle in
docs/DIRECTIONS.md, chosen by the owner. Do not add it to releases.

## Why 1.5.5
C++20, SDL2, no Lua. The development branch needs SDL3, Lua with sol2, and newer C++.

## Mac reference build (`host.sh`; builds, not yet run)
    ports/devilution/host.sh

`probe.py` and `build.py` need it.

## Compile check
162 of 166 files (game and its bundled sources in the compile database under Source/) pass `-fsyntax-only` for
`aarch64-unknown-windows-msvc`, using Homebrew LLVM's libc++ headers over `libs/libc` (no stubs since step 1; `<new>` is force-included). The other 4: `windows.h` (2),
`find_steam_game.h` (1), `std::getenv` (1).

This says little about linking: exceptions are left on and the libraries (SDL, fmt, libmpq, ...) were not compiled.

## Work left
1. ~~libc~~ done: `<wchar.h>` (UTF-16/UTF-8, no wide stdio), `lldiv`, `FP_*`, some float math, `<alloca.h>`, `mbstate_t`.
   Host-tested. The link may show more missing functions.
2. ~~C++ runtime~~ done (`ports/libcxx/`): pinned libc++ 23.1.6, our own `new`/`delete`, global constructors in libc's
   crt0, no exceptions or RTTI (the game does not need them: add `-DFMT_EXCEPTIONS=0` for fmt). `cxxtest` passes on the VM.
   `ports/libcxx/fetch.sh && make libc && ports/libcxx/build.sh`; `build.sh flags` prints the compile flags.
3. ~~SDL~~ done (`ports/sdl2/`): SDL 2.32.0 compiled unchanged, with Nova screen, keyboard, mouse, timer and folder back
   ends. `sdltest` runs on the VM (8-bit palette blit, typed text, mouse clicks). Frame rate not measured.
   `ports/sdl2/fetch.sh && make libc && ports/sdl2/build.sh`.
   Limits: no sound or threads (SDL_CreateThread fails: check what the game needs); key releases are synthesised and bare
   Shift/Ctrl/Alt are never reported, which the game uses (e.g. Shift+click).
4. ~~Libraries~~ done (`ports/devilution/build.py` -> `libdeps.a`, 49 files): fmt, libmpq, bzip2, zlib, PKWare,
   libsmackerdec, SDL_image (PNG), libpng. `libtest` gives the same checksums on the VM as on the Mac. fmt needs
   `-DFMT_EXCEPTIONS=0 -DFMT_STATIC_THOUSANDS_SEPARATOR=','`; C and C++ need `-U_WIN64` too (the game compile must use these).
       ports/devilution/fetch.sh && ports/devilution/host.sh && make libc && ports/libcxx/build.sh && ports/sdl2/build.sh && python3 ports/devilution/build.py
5. Link, then run with spawn.mpq. Sound and network stay off.
6. Disk space: the Nova disk is 64 MB and Doom's data takes 27 MB, so `spawn.mpq` (25 MB) does not fit. Needs a bigger
   disk (make-disk.sh must keep the user's files) before step 5 can run.
