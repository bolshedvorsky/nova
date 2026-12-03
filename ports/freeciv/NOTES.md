# Freeciv port: spike notes

Status: feasibility only, nothing runs yet. `fetch.sh` puts Freeciv 1.5.0 (GPL-2.0) in the gitignored `src/`.

## Why 1.5.0
- 1.0k is smaller but has no `ai/` directory, so no computer opponents.
- 1.5.0: common 7k, server 8k, ai 1k, client 17k lines. 1.7.2 and 1.14.2 are much larger.

## First compile against libs/libc (common, server, ai)
27 files compile, 3 fail (warnings off):
- `sys/socket.h` and `sys/signal.h` are missing;
- `"..."VERSION_STRING` token pasting that modern preprocessors reject.
Compiling is not linking: unresolved symbols are not yet known.

## Open problems
- Client and server are two programs talking over TCP (one socket on each side, plus `select`). Nova has no
  sockets and runs one program at a time: they need to be linked together with an in-memory pipe and take turns.
- The client is X11 + Xaw (27 of 31 files, about 69 distinct X calls, some twenty widget classes). It most likely
  has to be rewritten on Nova's GUI or `nova/gui.h`. This is the bulk of the work.
- Data (`tiles.xpm`, `units.xpm`) is XPM: needs a small loader.

## Next steps
1. Start here: `ports/freeciv/fetch.sh`, then compile `common/`, `server/`, `ai/` against `libs/libc` (flags as in the
   Makefile's `LIBC_CFLAGS`, plus `-std=gnu89`) and get them to compile and then link; list the unresolved symbols.
2. Work out how client and server run as one program (in-memory pipe in place of the socket, taking turns).
3. Estimate the client rewrite, then ask the owner whether to go on.

The owner chose this spike first (prompt 204), as a change separate from other work.
