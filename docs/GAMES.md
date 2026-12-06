# Games

Doom (C) and Diablo (C++), both ports, Nova Realms and Minesweeper (Rust): how they are built, run and tested.

In the desktop, games take the whole screen, from the Nova menu or typed in the Command Prompt.

## Doom
The [doomgeneric](https://github.com/ozkl/doomgeneric) engine (GPL-2.0) runs as a native program, with the free
[Freedoom](https://freedoom.github.io/) data (BSD-3-Clause). Neither is stored in this repository:

    ports/doom/fetch.sh     # once: engine source + freedoom1.wad
    make doom                 # build build/doom/doom.efi (builds libs/libc first; also part of make everything)
    make run                  # puts doom.efi in /bin and freedoom1.wad in /usr/share/games
    /bin/doom                 # in Nova (extra arguments go to the game, e.g. -skill 4 -warp 1 1)

Keys: arrows move/turn, `z` / `f` / any Ctrl-letter fire, Space use, `x` run, `,` `.` strafe, `1`-`7` weapons,
Tab map, Esc menu. UEFI reports key *presses* but never releases, so a release is synthesised shortly after the
last auto-repeat: holding a key works, but movement feels a bit stepped. No sound. To use the original shareware
game instead, copy `doom1.wad` to the disk and run `/bin/doom -iwad doom1.wad`.
The port is `ports/doom/doomgeneric_uefi.c`: the platform layer (graphics output, timer, input) on top of the
C library (`libs/libc`, which also provides file access). The 29 MB game data is read straight from the disk (Nova lists files over
256 KB without loading them).

## Diablo (DevilutionX 1.5.5, C++)
`ports/devilution` builds [DevilutionX](https://github.com/diasurgical/devilutionx) (Sustainable Use License, non-commercial: an
owner-approved exception, never put it in a release) for Nova on top of `ports/sdl2` (SDL 2.32.0 with Nova screen, keyboard, mouse,
timer and folder back ends) and `ports/libcxx` (libc++, our own `new`/`delete`, no exceptions or RTTI). None of it is stored in git:

    ports/devilution/fetch.sh && ports/devilution/host.sh      # sources + shareware spawn.mpq; Mac reference build
    make libc && ports/libcxx/build.sh && ports/sdl2/build.sh && python3 ports/devilution/build.py
    make run                  # /bin/diablo.efi, data in /usr/share/games/diablo, saves in /root/.devilution

`make-disk.sh` installs your own `ports/devilution/assets/DIABDAT.MPQ` if you put one there, else the shareware data. Start it
from Nova menu > Diablo or `diablo`. Works on the VM: intro, menus, town, walking by mouse, saving. Not done: sound, Shift/Ctrl/Alt
alone (so no Shift+click), a measured frame rate, long play. Details and status: `ports/devilution/NOTES.md`.

## Nova Realms (games/realms/core, games/realms)

An original real-time strategy game in the spirit of the 1990s classics: gold and lumber, peasants, a base, footmen and
archers, fog of war and a computer opponent (Kingdom in blue against the Marauders in red). All art is drawn in code.

    make                      # target/aarch64-unknown-uefi/release/realms.efi (installed to /bin by make disk)
    cargo test -p realms-core # host tests (make test runs them): simulations, scripted UI session, frame hashes; REALMS_SHOTS=dir writes PNG frames
    apps/realms               # in Nova

Mouse: left click selects, drag selects a group (max 9), right click orders (move / attack / harvest / repair / rally
point), minimap click jumps, right-click on it orders. Keys: B build menu (H hall, F farm, R barracks, L lumber mill,
S blacksmith, T tower, K stables, C church), M move, A attack-move, S stop, R repair (peasants), arrows or screen edges
scroll, Space jumps to the last attack, P pause, F10/Esc menu. Hovering a button names it and any missing building.

Tech tree (all original names and art; Kingdom / Marauders):

| Building | Needs | Gives |
|---|---|---|
| Town Hall | - | peasants (T); gold and lumber drop-off; 4 food |
| Farm | - | 4 food |
| Barracks | - | footmen (T), archers (A), knights (K), catapults (C) |
| Lumber Mill | - | lumber drop-off; Arrows upgrade (A): +2 archer and tower damage |
| Blacksmith | Barracks | Weapons (W): +2 footman/knight damage; Armor (R): +1 armor for all units |
| Guard Tower | Lumber Mill | shoots enemies in range |
| Stables | Blacksmith | allows knights (fast, armored riders) |
| Church | Lumber Mill | clerics (T): heal the most wounded friend in range, using mana |

Catapults also need a blacksmith and a lumber mill: slow, long range, boulders splash the units around the target and
do double damage to buildings. Upgrades have two levels (the second costs double) and take no food. Peasants repair
damaged buildings for 1 gold + 1 lumber per 10 hit points. The computer opponent builds the same tree, researches
upgrades and mixes knights, catapults and clerics into its waves.
The code is split into pure logic (`game.rs`, `ai.rs`), drawing (`render.rs`) and the front end (`app.rs`) behind a `Platform` trait.

## Minesweeper (games/winmine/core, games/winmine)

Minesweeper is a **desktop window** (`/bin/winmine.efi`, a client of the GUI service like Files or Code; Nova menu > Minesweeper),
drawn with the standard `nova-gui::ui` widgets in the light application style: a toolbar (New, Beginner, Intermediate, Expert, Best Times,
Marks), red counters for mines left and seconds, a face button (normal, surprised, dead, cool), flat squares with flags, `?` marks and
mines, and a status bar. The window resizes to the level: Beginner 9x9/10, Intermediate 16x16/40, Expert 30x16/99. Flags, optional `?`
marks, chord (both buttons), first click always safe, best times in `winmine.ini` (disk root; a record asks for a name).

    make                      # target/aarch64-unknown-uefi/release/winmine.efi (installed to /bin by make disk)
    cargo test -p winmine-core # host tests (make test runs them): logic, fake-GUI sessions (clicks, keys, resize, best times, pixels)
    apps/winmine              # in Nova (or the Nova menu)

Keyboard: arrows move a cursor, Space/Enter reveal, `F` flags, `C` chords, `M` toggles `?` marks, `B` best times, `1`/`2`/`3` levels,
`F2` new game, Ctrl-Q quits.

Mouse: left reveals, right cycles flag / ? / none, left+right (or middle) on a number chords, click the smiley for a new
game. Keys: arrows move a cell cursor, Space/Enter reveal (or chord on a number), F flag, M question mark, C chord,
F2 new game, F10 opens the menu (arrows, Enter, Esc, underlined letters); Game > Exit leaves. The code is split into
pure logic (`mine.rs`), drawing into caller-supplied surfaces (`render.rs`) and the front end (`app.rs`) behind a `Platform` trait; the game window is rendered into its own window-sized surface.

## How the games are built (Rust; the former C games were deleted)

Both games are Rust programs (`/bin/realms.efi`, `/bin/winmine.efi`). They replaced the original C games with the same maps,
rules, AI, art (pixel for pixel), menus and key bindings.

    make                      # builds realms.efi and winmine.efi with everything else
    make test                 # runs the Rust host tests, including both games against the recorded results of the C games

Crates: `realms-core` (game, AI, 640x400 software renderer, UI state machine; `no_std`) and `winmine-core` (board logic,
Win 3.1 renderer, menus, dialogs, mouse/keyboard state machines, best times through `nova-fs`), each behind a small
`Platform` trait (clock, poll input, present frame, sleep). `nova-game` is the shared UEFI platform: the 640x400 picture
is integer-scaled and centred on the GOP (2x on 1280x800, 3x on 1920x1200), keys come from ConIn, the **mouse comes from the
kernel's USB tablet through the services `pointer` function** (services v3, whole-screen 0..32767 mapped through the picture
offset and scale; the firmware's absolute and simple pointer protocols are the fallback and are polled too), time from the ARM
generic timer. `winmine` keeps its best times in `winmine.ini` through `nova-rt::fs`. Quitting restores a black screen,
a cleared text console and the cursor, so the shell prompt comes back clean.

Quit paths: Realms: Esc on the title, F10/Esc in game then "Quit to Nova", the title's Quit button. Minesweeper: **click on
the window's close box** (top-left control box), **Esc when no menu/dialog is open**, Game > Exit.

How the port is verified (host tests, `cargo test`): the C tests are re-created with the same scripts and assertions
(Minesweeper: all 40 logic and 63 UI checks; Realms: the simulation scenarios and the scripted UI session), and the C games
themselves served as oracle: small C programs (since removed) printed the C game's results, which
the Rust tests hard-code: the three generated maps (terrain hash and RNG state), six complete AI-vs-AI games (winner, duration,
kills, gold, world hash), 13 Realms and 14 Minesweeper frames (a hash of all 256000 pixels each, so the renderers are
byte-identical) and a hash over 3000 Minesweeper boards. Set `REALMS_SHOTS=dir` / `WINMINE_SHOTS=dir` to write the frames as PNG.

Realms parity with the tech-tree update (C commit e8f3d0f: knights, catapults, clerics, lumber mill, blacksmith, stables, church,
three upgrades, repair, new AI steps, new HUD/art): `realms-core` follows the C game; the recorded hashes were regenerated from the
new C sources before the C game was deleted. The Rust tests reproduce the 3 map hashes, the six AI-vs-AI games (winner, duration, kills, gold, world hash) and all
**18 frames** of the extended UI script (build menu with requirements, blacksmith research, new units fighting, cleric selected)
bit for bit; the new C scenarios (tech tree, research, repair, mill drop-off, cleric healing, catapult splash, knights) are ported.
Quirks kept on purpose: a research button that is already busy counts as enabled (a C macro precedence effect; the click answers
"Nothing to do"). The old C check "AI researches upgrades" (`test_sim.c` line 268) was red on the last C game; the Rust test pins the
same outcome (0 upgrades in that window) instead of asserting `>= 1`.

Differences from the C games (all deliberate or unobservable): Realms: the build menu leaves the four unused button slots
empty (C read uninitialised stack there); entity fields that were `u8`/`u16` are `i32` (no value ever wraps). Minesweeper:
names in `winmine.ini` keep printable ASCII only (C also let bytes >= 128 through); the 640x400 desktop surface and window
surfaces are separate buffers as before.

## Diablo (ports/devilution)
DevilutionX 1.5.5 (non-commercial licence) on our SDL back end; needs your own `DIABDAT.MPQ` or the free shareware data.

    ports/devilution/fetch.sh && ports/devilution/host.sh && ports/libcxx/fetch.sh && ports/sdl2/fetch.sh
    make libc && ports/libcxx/build.sh && ports/sdl2/build.sh && python3 ports/devilution/build.py && ./scripts/make-disk.sh
    diablo               (or Nova menu > Diablo)

Mouse to move and act, Esc for the game menu. No sound; Shift+click does not work yet. Details:
[ports/devilution/NOTES.md](../ports/devilution/NOTES.md).
