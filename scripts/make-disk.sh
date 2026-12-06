#!/bin/bash
# Update the Nova VM's disk (GPT with one FAT32 partition) and give it to UTM.
#  - the VM's own disk is read back first, so files saved in Nova are kept; only the system and /bin are replaced
#  - without a VM, disk/nova.raw is used, or a new disk is made (also with FRESH=1: everything on it is lost)
# The disk before the update stays as disk/nova.prev.raw.
set -euo pipefail
cd "$(dirname "$0")/.."
RAW_DISK="$PWD/disk/nova.raw"
DISK_MB=${DISK_MB:-1024}
TMP="$PWD/build/disk-work-$$"
mkdir -p disk build "$TMP"
DEV=
cleanup() { [ -z "$DEV" ] || hdiutil detach "$DEV" >/dev/null 2>&1 || true; rm -rf "$TMP"; }
trap cleanup EXIT

state=$(python3 scripts/utm.py status)
case "$state" in
  stopped) [ "${FRESH:-0}" = 1 ] || python3 scripts/utm.py pull "$RAW_DISK" ;;
  "no such VM") ;;
  *) echo "error: the VM is $state. Stop it first: scripts/utm.py stop" >&2; exit 1 ;;
esac

attach() {  # $1... = hdiutil attach arguments; sets DEV and MNT
  local out; out=$(hdiutil attach "$@" 2>/dev/null)
  DEV=$(echo "$out" | awk 'NR==1{print $1}')
  MNT=$(echo "$out" | grep -o '/Volumes/.*' | head -1)
}

WORK="$TMP/work.img"
if [ -f "$RAW_DISK" ] && [ "${FRESH:-0}" != 1 ]; then
  cp "$RAW_DISK" "$WORK"
  attach -imagekey diskimage-class=CRawDiskImage "$WORK"
  echo "updating OS on existing disk (your files are kept)"
else
  hdiutil create -size ${DISK_MB}m -layout GPTSPUD -fs "MS-DOS FAT32" -volname NOVA "$WORK" >/dev/null 2>&1
  attach "$WORK.dmg"
  echo "creating a new disk"
fi
[ -n "$MNT" ] || { echo "error: cannot mount the disk" >&2; exit 1; }
mkdir -p "$MNT/EFI/BOOT"
# The boot kernel is the Rust kernel (kernel/, `make`). The all-C kernel is gone: its last build is the `v1` GitHub
# release. A NOVAC.EFI left on the disk by the transition builds is removed.
RUST_OUT=target/aarch64-unknown-uefi/release
[ -f "$RUST_OUT/nova-kernel.efi" ] || { echo "error: $RUST_OUT/nova-kernel.efi missing: run 'make' first" >&2; exit 1; }
cp "$RUST_OUT/nova-kernel.efi" "$MNT/EFI/BOOT/BOOTAA64.EFI"
rm -f "$MNT/EFI/BOOT/NOVAC.EFI"
# The Linux-like layout (docs/FILESYSTEM.md): /bin programs, /etc configuration, /home the user's files, /tmp, /usr/share/games game data,
# /usr/src sources, /var/log logs. Earlier disks kept these in the root and in /apps: move what is there (never overwriting).
mkdir -p "$MNT/bin" "$MNT/etc" "$MNT/root" "$MNT/tmp" "$MNT/usr/share/games" "$MNT/usr/src" "$MNT/var/log"
mv_new() { [ -e "$1" ] && [ ! -e "$2" ] && mv "$1" "$2"; true; }   # move $1 to $2 unless $2 exists
mv_new "$MNT/nova.ini" "$MNT/etc/nova.ini"; mv_new "$MNT/autoexec.bat" "$MNT/etc/autoexec.bat"
mv_new "$MNT/nova.log" "$MNT/var/log/nova.log"; mv_new "$MNT/nova.log.1" "$MNT/var/log/nova.log.1"
rm -f "$MNT/nova.ini" "$MNT/nova.log" "$MNT/nova.log.1" "$MNT/autoexec.bat"   # a copy left over because the new place already had one
# the one user is root, whose home is /root: the samples (from the root or the first /home) and every other loose file of the root
# directory (demo programs, test outputs, game saves) go there, so the root holds only directories like on Linux
for n in hello.rs fib.rs primes.rs strings.rs structs.rs demo.bat; do mv_new "$MNT/home/$n" "$MNT/root/$n"; rm -f "$MNT/home/$n"; done
rmdir "$MNT/home" 2>/dev/null || true   # the first layout kept the samples in /home; there is no /home now
for f in "$MNT"/* "$MNT"/.[!.]*; do [ -f "$f" ] && [ "$(basename "$f")" != freedoom1.wad ] && mv_new "$f" "$MNT/root/$(basename "$f")"; done
mv_new "$MNT/proj" "$MNT/root/proj"; mv_new "$MNT/.savegame" "$MNT/root/.savegame"
[ -d "$MNT/apps" ] && { for f in "$MNT"/apps/*; do mv_new "$f" "$MNT/bin/$(basename "$f")"; done; }   # the user's own programs in the old /apps
# /bin: the Rust programs (edit nano probe gopmodes hello systest logview clock calc terminal activity files logwin realms winmine),
# copied fresh on every update. Programs earlier builds shipped under other names are removed (ONLY these known names; nothing else
# in /bin and nothing outside it is touched): the Rust programs' old r-prefixed names and the C library test programs.
for n in rnc redit rnano rcc rrun cc run rprobe rgopmodes rhello rsystest rclock rcalc rterminal rprogman progman rlogview rlogwin rrealms rwinmine posixtest libctest civ; do
  rm -f "$MNT/bin/$n.efi" "$MNT/apps/$n.efi"
done
rm -rf "$MNT/usr/share/games/freeciv"   # the Freeciv port was removed
# only programs the workspace builds today: the release directory also keeps the outputs of crates that were deleted (an old cc.efi
# and run.efi kept coming back that way)
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
BINS=$(cargo metadata --no-deps --format-version 1 2>/dev/null | python3 -c 'import json,sys; print("\n".join(sorted({t["name"] for p in json.load(sys.stdin)["packages"] for t in p["targets"] if "bin" in t["kind"]})))')
[ -n "$BINS" ] || { echo "error: cannot list the workspace programs (cargo metadata)" >&2; exit 1; }
for n in $BINS; do
  [ "$n" = nova-kernel ] && continue
  [ -f "$RUST_OUT/$n.efi" ] && cp "$RUST_OUT/$n.efi" "$MNT/bin/"; rm -f "$MNT/apps/$n.efi"
done
# C leftovers of the all-C system on the disk: its sample programs and the Quine compiler's outputs (only these known names)
for n in fib.c hello.c primes.c strings.c structs.c t.c qdemo.c qcc2.efi qdemo.efi qtest.tmp; do rm -f "$MNT/$n"; done
# the seeded demo.bat of the C era lists *.c files; the kernel seeds the Rust version at boot (a demo.bat the owner changed is kept)
grep -qE "dir \*\.(c|rs)" "$MNT/root/demo.bat" 2>/dev/null && rm -f "$MNT/root/demo.bat"
# the demo.bat seeded before the Unix tools replaced `dir` (an unchanged copy only)
printf '@echo off\nrem Nova demo batch file.  Try:  demo World\necho Hello, %%1!\ndate\necho.\necho Example Rust programs (build one with: nrc /usr/src/nrc/examples/fib.rs -o fib.efi):\ndir /usr/src/nrc/examples\n' | cmp -s - "$MNT/root/demo.bat" && rm -f "$MNT/root/demo.bat"
# batch files are gone (sh replaced the DOS prompt): the unchanged seeded demo.bat goes, and a user's autoexec.bat is left for them to rewrite
printf '@echo off\nrem Nova demo batch file.  Try:  demo World\necho Hello, %%1!\ndate\necho.\necho Example Rust programs (build one with: nrc /usr/src/nrc/examples/fib.rs -o fib.efi):\nls /usr/src/nrc/examples\n' | cmp -s - "$MNT/root/demo.bat" && rm -f "$MNT/root/demo.bat"
true
# threads check (make libc)
[ -f build/libc/threadtest.efi ] && cp build/libc/threadtest.efi "$MNT/bin/"
[ -f build/libc/posixcheck.efi ] && cp build/libc/posixcheck.efi "$MNT/bin/"
# random seed for machines without a random source (kernel/src/entropy.rs): from the host, new on every update
mkdir -p "$MNT/var"
head -c 32 /dev/urandom > "$MNT/var/random-seed"
cp scripts/smoke.sh "$MNT/usr/share/smoke.sh"   # make smoke
# the trusted root certificates for wget https:// (public data, taken from the Mac's system roots; /etc/ssl/cacert.pem)
mkdir -p "$MNT/etc/ssl"
if command -v security >/dev/null 2>&1; then
  security find-certificate -a -p /System/Library/Keychains/SystemRootCertificates.keychain > "$MNT/etc/ssl/cacert.pem" 2>/dev/null || rm -f "$MNT/etc/ssl/cacert.pem"
fi
# C++ runtime check (optional: ports/libcxx/fetch.sh, make libc, ports/libcxx/build.sh)
[ -f build/libcxx/cxxtest.efi ] && cp build/libcxx/cxxtest.efi "$MNT/bin/"
# SDL check (optional: ports/sdl2/fetch.sh, make libc, ports/sdl2/build.sh)
[ -f build/sdl2/sdltest.efi ] && cp build/sdl2/sdltest.efi "$MNT/bin/"
# Diablo (optional: ports/devilution/{fetch.sh,host.sh}, build.py): DevilutionX as /bin/diablo.efi, its own assets and
# the game data (your DIABDAT.MPQ if it is in assets/, else the shareware spawn.mpq) in /usr/share/games/diablo
if [ -f build/devilution/nova/devilutionx.efi ]; then
  DG_DIR="$MNT/usr/share/games/diablo"; mkdir -p "$DG_DIR"
  cp build/devilution/nova/devilutionx.efi "$MNT/bin/diablo.efi"
  rm -rf "$DG_DIR/assets" "$DG_DIR/devilutionx.mpq"; cp -RX ports/devilution/src/Packaging/resources/assets "$DG_DIR/assets"
  data=ports/devilution/assets/DIABDAT.MPQ; [ -f "$data" ] || data=ports/devilution/assets/spawn.mpq
  [ -f "$DG_DIR/$(basename "$data")" ] || cp -X "$data" "$DG_DIR/" || echo "warning: could not copy $data (disk full?)"
  cp build/devilution/nova/libtest.efi "$MNT/bin/"; cp ports/devilution/assets/devilutionx.mpq "$MNT/usr/share/games/libtest.mpq"
fi
# Doom (optional: ports/doom/fetch.sh, then make everything / make doom): the program goes to /bin, its game data to /usr/share/games
[ -f build/doom/doom.efi ] && { cp build/doom/doom.efi "$MNT/bin/"; rm -f "$MNT/apps/doom.efi"; }
# nrc, the Rust compiler (make nrc): the self-built compiler image goes to /bin, its sources and examples to /usr/src/nrc (so it can compile
# itself on Nova: nrc /usr/src/nrc/src/main.rs -o /tmp/nrc2.efi). Quine, the old C compiler, is gone: remove its leftovers.
rm -rf "$MNT/quine" "$MNT/bin/q" "$MNT/qdemo.c" "$MNT/nrc"
if [ -f build/nrc/nrc2.efi ]; then
  cp build/nrc/nrc2.efi "$MNT/bin/nrc.efi"; rm -f "$MNT/apps/nrc.efi"
  rm -rf "$MNT/usr/src/nova-sys"; cp -R libs/nova-sys/src "$MNT/usr/src/nova-sys"   # nrc --extern nova_sys=/usr/src/nova-sys/lib.rs
  rm -rf "$MNT/usr/src/nrc"; mkdir -p "$MNT/usr/src/nrc"
  mkdir -p "$MNT/usr/src/nrc/expected"   # what the rustc builds of the examples printed (for make smoke)
  for d in build/nrc/tests/example-* build/nrc/tests/aoc2025-*; do
    [ -f "$d/expected.txt" ] && cp "$d/expected.txt" "$MNT/usr/src/nrc/expected/$(basename "$d").txt"
  done
  rm -rf "$MNT/usr/src/diag-core"; cp -R libs/diag-core/src "$MNT/usr/src/diag-core"
  cp apps/hello/src/main.rs "$MNT/usr/src/nrc/nova-hello.rs"   # Nova's own hello, for nrc (make smoke)
  cp apps/gopmodes/src/main.rs "$MNT/usr/src/nrc/nova-gopmodes.rs"
  cp -R tools/nrc/src tools/nrc/rt tools/nrc/examples "$MNT/usr/src/nrc/"; mkdir -p "$MNT/usr/src/nrc/tests" && cp tools/nrc/tests/cases/*.rs "$MNT/usr/src/nrc/tests/"
fi
mv_new "$MNT/freedoom1.wad" "$MNT/usr/share/games/freedoom1.wad"; rm -f "$MNT/freedoom1.wad"
if [ -f ports/doom/assets/freedoom1.wad ] && [ ! -f "$MNT/usr/share/games/freedoom1.wad" ]; then
  cp ports/doom/assets/freedoom1.wad "$MNT/usr/share/games/" || echo "warning: could not copy freedoom1.wad (disk full?)"
fi
rm -rf "$MNT/apps"   # everything of the user's in it was moved to /bin above; what is left are stale copies of our programs
# `make run` should land on the desktop: add startup=gui to etc/nova.ini unless the owner already set a startup= line
# (an empty value or `none` turns it off; the kernel runs the command after boot, the prompt follows when it ends)
if ! grep -q '^startup=' "$MNT/etc/nova.ini" 2>/dev/null; then
  if [ -s "$MNT/etc/nova.ini" ] && [ -n "$(tail -c1 "$MNT/etc/nova.ini")" ]; then printf '\n' >> "$MNT/etc/nova.ini"; fi
  printf 'startup=gui\n' >> "$MNT/etc/nova.ini"
fi
sync
rm -rf "$MNT/.fseventsd"   # macOS event-log droppings: nothing Nova needs
hdiutil detach "$DEV" >/dev/null 2>&1
DEV=
if [ -f "$WORK.dmg" ]; then   # a new disk: flatten the image to raw
  hdiutil convert "$WORK.dmg" -format UDTO -o "$TMP/flat" >/dev/null 2>&1
  WORK="$TMP/flat.cdr"
fi
[ ! -f "$RAW_DISK" ] || mv "$RAW_DISK" "$PWD/disk/nova.prev.raw"
mv "$WORK" "$RAW_DISK"
python3 scripts/utm.py push "$RAW_DISK"
echo "disk ready (disk/nova.raw, copied into the VM)"
