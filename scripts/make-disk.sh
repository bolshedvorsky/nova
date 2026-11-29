#!/bin/bash
# Maintain disk/nova.vdi: GPT disk with one FAT32 partition.
#  - first run (or FRESH=1): create the disk from scratch
#  - otherwise: keep the disk (and the user's saved files) and only replace EFI/BOOT/BOOTAA64.EFI
set -euo pipefail
cd "$(dirname "$0")/.."
for a in "$@"; do [ "$a" = --rust-kernel ] && KERNEL=rust; done   # same as KERNEL=rust in the environment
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
# KERNEL=rust (or --rust-kernel): boot the Rust kernel (docs/KERNEL.md); the C kernel stays as EFI/BOOT/NOVAC.EFI.
# Default (KERNEL unset or c): the C kernel is BOOTAA64.EFI (a NOVAC.EFI left by an earlier Rust install is harmless).
RUST_KERNEL=rust/target/aarch64-unknown-uefi/release/nova-kernel.efi
if [ "${KERNEL:-c}" = rust ]; then
  [ -f "$RUST_KERNEL" ] || { echo "error: $RUST_KERNEL missing: run 'make rust' first" >&2; exit 1; }
  cp build/BOOTAA64.EFI "$MNT/EFI/BOOT/NOVAC.EFI"
  cp "$RUST_KERNEL" "$MNT/EFI/BOOT/BOOTAA64.EFI"
  echo "boot kernel: Rust (nova-kernel.efi); the C kernel is EFI/BOOT/NOVAC.EFI"
else
  cp build/BOOTAA64.EFI "$MNT/EFI/BOOT/BOOTAA64.EFI"
fi
# sample native programs live in /apps (copied fresh on every build)
mkdir -p "$MNT/apps"
for e in build/examples/*.efi; do [ -f "$e" ] && cp "$e" "$MNT/apps/"; done
# the text-mode applications (make apps; also logview, and logwin from the GUI group): programs, not kernel modules
for e in build/apps/*.efi; do [ -f "$e" ] && cp "$e" "$MNT/apps/"; done
# Doom (optional: scripts/fetch-doom.sh, then make doom): the program goes to /apps, its game data to the disk root
[ -f build/doom/doom.efi ] && cp build/doom/doom.efi "$MNT/apps/"
for e in rust/target/aarch64-unknown-uefi/release/*.efi; do [ -f "$e" ] && [ "$(basename "$e")" != nova-kernel.efi ] && cp "$e" "$MNT/apps/"; done      # programs written in Rust (docs/RUST.md)
# Quine: programs compiled by Quine on Nova, and the compiler sources (make quine)
# Demo sources for the on-Nova compiler, plus the compiler's own source tree (for the self-hosting test)
for c in examples/c/*.c; do [ -f "$c" ] && cp "$c" "$MNT/"; done
if [ -d quine/src ]; then rm -rf "$MNT/quine"; mkdir -p "$MNT/quine" && cp -R quine/src "$MNT/quine/src"; fi
mkdir -p "$MNT/apps/q"          # own folder: the samples share names (hello, ...) with the C-library examples
for e in build/quine/*.efi; do [ -f "$e" ] && cp "$e" "$MNT/apps/q/"; done
# Nova Realms (make realms): the RTS goes to /apps too
[ -f build/games/realms.efi ] && cp build/games/realms.efi "$MNT/apps/"
# Minesweeper (make winmine): the WINMINE clone goes to /apps; its best times are written to /winmine.ini
[ -f build/games/winmine.efi ] && cp build/games/winmine.efi "$MNT/apps/"
if [ -f assets/freedoom1.wad ] && [ ! -f "$MNT/freedoom1.wad" ]; then
  cp assets/freedoom1.wad "$MNT/" || echo "warning: could not copy freedoom1.wad (disk full?)"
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
