# Games

Doom, Nova Realms and Minesweeper: how they are built, run and tested.

## Doom
The [doomgeneric](https://github.com/ozkl/doomgeneric) engine (GPL-2.0) runs as a native program, with the free
[Freedoom](https://freedoom.github.io/) data (BSD-3-Clause). Neither is stored in this repository:

    scripts/fetch-doom.sh     # once: engine source + freedoom1.wad
    make doom                 # build build/doom/doom.efi
    make run                  # puts doom.efi in /apps and freedoom1.wad on the disk root
    apps/doom                 # in Nova (extra arguments go to the game, e.g. -skill 4 -warp 1 1)

Keys: arrows move/turn, `z` / `f` / any Ctrl-letter fire, Space use, `x` run, `,` `.` strafe, `1`-`7` weapons,
Tab map, Esc menu. UEFI reports key *presses* but never releases, so a release is synthesised shortly after the
last auto-repeat: holding a key works, but movement feels a bit stepped. No sound. To use the original shareware
game instead, copy `doom1.wad` to the disk and run `apps/doom -iwad doom1.wad`.
The port is `ports/doom/doomgeneric_uefi.c`: the platform layer (graphics output, timer, input) on top of the
C library (`libs/libc`, which also provides file access). The 29 MB game data is read straight from the disk (Nova lists files over
256 KB without loading them).

## Nova Realms (games/realms)

An original real-time strategy game in the spirit of the 1990s classics: gold and lumber, peasants, a base, footmen and
archers, fog of war and a computer opponent (Kingdom in blue against the Marauders in red). All art is drawn in code.

    make realms               # build/games/realms.efi (installed to /apps by make disk)
    make test-realms          # host tests: simulations, scripted-input UI tests, PNG frames in build/games/shots
    apps/realms               # in Nova

Mouse: left click selects, drag selects a group (max 9), right click orders (move / attack / harvest / rally point),
minimap click jumps, right-click on it orders. Keys: B build menu (H hall, F farm, R barracks, T tower), T/A train,
M move, A attack-move, S stop, arrows or screen edges scroll, Space jumps to the last attack, P pause, F10/Esc menu.
The code is split into pure logic (`game.c`, `ai.c`), drawing (`render.c`), the front end (`app.c`) and two platform
layers (`platform_uefi.c`, `platform_host.c`).

## Minesweeper (games/minesweeper)

A Windows 3.1 "WINMINE" look-alike as its own native program (`/apps/winmine.efi`, also in the desktop's Games group):
Beginner 9x9/10, Intermediate 16x16/40, Expert 30x16/99, LED mine counter and timer, smiley button (normal, surprised,
dead, cool), flags, optional `?` marks, chord (both buttons), first click always safe, best times in `winmine.ini`
(disk root). Colours, bevels, numerals and faces are all drawn in code.

    make winmine              # build/games/winmine.efi (linked with libs/libc, installed to /apps by make disk)
    make test-winmine         # host tests (ASan+UBSan): logic, scripted-input UI, PNG frames in build/games/mshots
    apps/winmine              # in Nova

Mouse: left reveals, right cycles flag / ? / none, left+right (or middle) on a number chords, click the smiley for a new
game. Keys: arrows move a cell cursor, Space/Enter reveal (or chord on a number), F flag, M question mark, C chord,
F2 new game, F10 opens the menu (arrows, Enter, Esc, underlined letters); Game > Exit leaves. The code is split into
pure logic (`mine.c`), drawing into caller-supplied surfaces (`render.c`), the front end (`app.c`) and two small
platform layers (`platform_uefi.c`, `platform_host.c`); the game window is rendered into its own window-sized surface.
