#!/bin/bash
# Maintain disk/nova.vdi: GPT disk with one FAT32 partition.
#  - first run (or FRESH=1): create the disk from scratch
#  - otherwise: keep the disk (and the user's saved files) and only replace EFI/BOOT/BOOTAA64.EFI
set -euo pipefail
cd "$(dirname "$0")/.."
VM=Nova
VDI="$PWD/disk/nova.vdi"
TMP="$PWD/build/disk-work-$$"   # unique per run: a stale VirtualBox registration can never collide
mkdir -p disk build
mkdir -p "$TMP"
cleanup() {  # VirtualBox registers every clone it makes: always unregister the scratch images
  for img in "$TMP/work.img" "$TMP/work.cdr"; do VBoxManage closemedium disk "$img" >/dev/null 2>&1 || true; done
  rm -rf "$TMP"
}
trap cleanup EXIT

if VBoxManage showvminfo "$VM" --machinereadable 2>/dev/null | grep -q '^VMState="running"'; then
  echo "error: VM '$VM' is running. Power it off first (VBoxManage controlvm $VM poweroff)." >&2; exit 1
fi
# release the disk from the VM / media registry so the file can be replaced
VBoxManage storageattach "$VM" --storagectl SATA --port 0 --device 0 --medium none >/dev/null 2>&1 || true
VBoxManage closemedium disk "$VDI" >/dev/null 2>&1 || true

attach() {  # $1 = image file; sets DEV and MNT
  local out; out=$(hdiutil attach "$1" 2>/dev/null)
  DEV=$(echo "$out" | awk 'NR==1{print $1}')
  MNT=$(echo "$out" | grep -o '/Volumes/.*' | head -1)
}

if [ -f "$VDI" ] && [ "${FRESH:-0}" != 1 ]; then
  VBoxManage clonemedium disk "$VDI" "$TMP/work.img" --format RAW >/dev/null
  attach "$TMP/work.img"
  echo "updating OS on existing disk (your files are kept)"
else
  rm -f "$VDI"
  hdiutil create -size 64m -layout GPTSPUD -fs "MS-DOS FAT32" -volname NOVA "$TMP/work.img" >/dev/null 2>&1
  attach "$TMP/work.img.dmg"
  echo "creating a new disk"
fi
mkdir -p "$MNT/EFI/BOOT"
# The boot kernel is the Rust kernel (kernel/, `make`). The all-C kernel is gone: its last build is the `v1` GitHub
# release. A NOVAC.EFI left on the disk by the transition builds is removed.
RUST_OUT=target/aarch64-unknown-uefi/release
[ -f "$RUST_OUT/nova-kernel.efi" ] || { echo "error: $RUST_OUT/nova-kernel.efi missing: run 'make' first" >&2; exit 1; }
cp "$RUST_OUT/nova-kernel.efi" "$MNT/EFI/BOOT/BOOTAA64.EFI"
rm -f "$MNT/EFI/BOOT/NOVAC.EFI"
# /apps: the Rust programs (nc edit nano cc run probe gopmodes hello systest logview clock calc terminal files logwin realms winmine),
# copied fresh on every update. Programs earlier builds shipped under other names are removed (ONLY these known names; nothing else
# in /apps and nothing outside it is touched): the Rust programs' old r-prefixed names and the C library test programs.
mkdir -p "$MNT/apps"
for n in rnc redit rnano rcc rrun rprobe rgopmodes rhello rsystest rclock rcalc rterminal rprogman progman rlogview rlogwin rrealms rwinmine posixtest libctest; do
  rm -f "$MNT/apps/$n.efi"
done
for e in "$RUST_OUT"/*.efi; do [ -f "$e" ] && [ "$(basename "$e")" != nova-kernel.efi ] && cp "$e" "$MNT/apps/"; done
# Doom (optional: ports/doom/fetch.sh, then make everything / make doom): the program goes to /apps, its game data to the disk root
[ -f build/doom/doom.efi ] && cp build/doom/doom.efi "$MNT/apps/"
# Quine: programs compiled by Quine on Nova, and the compiler sources (make quine)
# Demo sources for the on-Nova compiler, plus the compiler's own source tree (for the self-hosting test)
for c in tools/quine/demo/qdemo.c; do [ -f "$c" ] && cp "$c" "$MNT/"; done
if [ -d tools/quine/src ]; then rm -rf "$MNT/quine"; mkdir -p "$MNT/quine" && cp -R tools/quine/src "$MNT/quine/src"; fi
mkdir -p "$MNT/apps/q"          # own folder: the samples share names (hello, ...) with the C-library examples
for e in build/quine/*.efi; do [ -f "$e" ] && cp "$e" "$MNT/apps/q/"; done
if [ -f ports/doom/assets/freedoom1.wad ] && [ ! -f "$MNT/freedoom1.wad" ]; then
  cp ports/doom/assets/freedoom1.wad "$MNT/" || echo "warning: could not copy freedoom1.wad (disk full?)"
fi
# `make run` should land on the desktop: add startup=gui to nova.ini unless the owner already set a startup= line
# (an empty value or `none` turns it off; the kernel runs the command after boot, the prompt follows when it ends)
if ! grep -q '^startup=' "$MNT/nova.ini" 2>/dev/null; then
  if [ -s "$MNT/nova.ini" ] && [ -n "$(tail -c1 "$MNT/nova.ini")" ]; then printf '\n' >> "$MNT/nova.ini"; fi
  printf 'startup=gui\n' >> "$MNT/nova.ini"
fi
sync
hdiutil detach "$DEV" >/dev/null 2>&1

RAW="$TMP/work.img"
if [ ! -f "$RAW" ]; then   # fresh path: flatten the UDIF image to raw
  hdiutil convert "$TMP/work.img.dmg" -format UDTO -o "$TMP/work.cdr" >/dev/null 2>&1
  RAW="$TMP/work.cdr"
fi
VBoxManage closemedium disk "$TMP/work.img" >/dev/null 2>&1 || true
rm -f "$VDI"
VBoxManage convertfromraw "$RAW" "$VDI" --format VDI >/dev/null 2>&1
echo "disk ready: disk/nova.vdi"
