# DevilutionX port: notes

Status (2026-12-03): **the game runs on the VM**: intro video, menus, new warrior, town, walking by mouse, save, quit. Not yet tried: loading
a save, the dungeon and combat, long play. Frame rate not measured. No sound.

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
5. ~~Link and run~~ done: `build.py` links `devilutionx.efi` (installed as `/bin/diablo.efi`, data and the source's assets in
   `/usr/share/games/diablo`, saves and `diablo.ini` in `/root/.devilution`). Nova-specific settings: POSIX file code,
   `-DDVL_NO_FILESYSTEM`, `-Dthread_local=` (one thread).
6. ~~Disk~~ done: `make-disk.sh` grows the disk to 1 GB (VM memory 1 GB).

## Data
`make-disk.sh` installs `assets/DIABDAT.MPQ` if you put your own copy there, else the shareware `spawn.mpq`. Neither is in
git, and screenshots of the game are not committed (Blizzard's art).

## Left to do
- Try loading, the dungeon, combat, a longer session; (saves are written straight through the firmware by libc, so no kernel file limit applies to them).
- The back end refuses hardware cursors (SDL would otherwise pretend, and the pointer vanished); the game then draws its
  own and logs `SDL_CreateColorCursor` errors.
- Shift/Ctrl/Alt alone are not reported by Nova's input (Shift+click does not work).
- Frame rate; sound. (Nova menu > Diablo starts it.)
