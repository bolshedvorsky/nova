# Freeciv port: spike notes

Status: **client stages 1 and 2 of 3 work on Nova** (`civ`: map, units, turns, cities, research, messages).

    ports/freeciv/fetch.sh          # Freeciv 1.7.2 (GPL-2.0) into the gitignored src/, one line patched
    ports/freeciv/build.sh host     # build/freeciv/host/harness, runs on the Mac
    make libc && ports/freeciv/build.sh nova    # build/freeciv/nova/fcspike.efi

`harness [turns]` (default 30) joins, adds computer players, ends its turn each year and prints each player's cities and
units. Verified on the Mac and on the VM: 30 turns, the AI founds cities, exit 0. It writes `civgame-*.sav` where run.
It is not installed by `make-disk.sh`; for the VM run it was copied into Doom's place and Doom restored afterwards.

## Why 1.7.2
1.5.0 was tried first and dropped: its README says it is multiplayer only (`ai/` is a stub). 1.7.2 has a working AI and
the `aifill` setting.

## How it fits Nova (source unmodified apart from the one-line patch)
- `shim/`: the BSD network headers libc lacks.
- `port/fcwrap.h` (forced include) + `port/fcnet.c`: the TCP connection becomes two memory pipes. The server runs on its
  own 1 MiB stack (`port/fcswitch.c`) and yields when its `select` has nothing to read.
- Client and server each keep a world under the same global names: the client gets its own copy of `common/`, every
  symbol renamed `cl_*` by `build.sh`.

## Open points
- A test player that does nothing can be wiped out (seen at turns 38 and 62 with random maps); its client then waits
  for ever. The harness fixes the seeds. A real client needs to handle defeat.
- Long games, memory use on Nova, saving/loading and a clean exit are untested.

## The client (`client/`; the owner asked for stages 1-3, one at a time)
The 1.7.2 client is about 16,900 lines: about 15,700 are tied to X11/Xaw (map view, dialogs, menus) and about 1,200 are
not much tied to it (`packhand.c`, `civclient.c`, `climisc.c`); those still call into the UI. A new Nova client is
needed. Rough estimates, not measured:

| Stage | Content | New C |
|---|---|---|
| 1 | full-screen map with tiles (`tiles.xpm`, `units.xpm`: XPM loader), move units, end turn | ~1,500 lines |
| 2 | found cities, city screen, choose production and research, messages | ~2,000 lines |
| 3 | diplomacy, reports, help, save/load menus, rates and government | ~3,000+ lines |

Stage 1 is done: `civ` (about 600 lines), installed by `make-disk.sh` as `/bin/civ.efi` with its graphics in
`/usr/share/games/freeciv/`. `ports/freeciv/test.sh` runs the harness and a scripted client on the Mac (fixed map).
The colours on screen are exactly those of `tiles.xpm`/`units.xpm`; the layout is ours, not the X11 client's (no side
panel or overview map).

Stage 2 is done: `client/screens.c` (city, research, message log). Not covered by any stage so far: settlers' road,
irrigation and mine orders, fortify/sentry, moving workers inside a city, naming a city (Freeciv's suggestion is used).
Add them to stage 3.
