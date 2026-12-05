#!/bin/bash
# Boot Nova in plain QEMU (brew install qemu) on a machine that starts at EL2, as real ARM64 hardware does. The UTM VM
# is not touched: this runs a copy of disk/nova.raw with the current build copied in (build/qemu/disk.raw).
#   scripts/qemu.sh [el1|el2]        default el2; runs in the foreground until the VM powers off
# Drive it with: NOVA_QMP_PORT=4445 NOVA_VNC_PORT=5908 python3 scripts/utm.py type|shot|...   (no password: localhost)
# NOVA_CORES=n gives the machine n cores (default 2).
# The serial port is the file build/qemu/serial.log. The NIC is on QEMU's user network (DHCP gives 10.0.2.15, router 10.0.2.2).
set -euo pipefail
cd "$(dirname "$0")/.."
level=${1:-el2}
case $level in el1) virt=off ;; el2) virt=on ;; *) echo "usage: $0 [el1|el2]" >&2; exit 2 ;; esac
D=build/qemu; OUT=target/aarch64-unknown-uefi/release
mkdir -p $D
cp disk/nova.raw $D/disk.raw
out=$(hdiutil attach -imagekey diskimage-class=CRawDiskImage $D/disk.raw 2>/dev/null)
dev=$(echo "$out" | awk 'NR==1{print $1}'); mnt=$(echo "$out" | grep -o '/Volumes/.*' | head -1)
cp $OUT/nova-kernel.efi "$mnt/EFI/BOOT/BOOTAA64.EFI"
for f in "$mnt"/bin/*.efi; do n=$OUT/$(basename "$f"); [ -f "$n" ] && cp "$n" "$f"; done
[ -f $OUT/cores.efi ] && cp $OUT/cores.efi "$mnt/bin/"
cp scripts/smoke.sh "$mnt/usr/share/smoke.sh"
rm -rf "$mnt/.fseventsd"; hdiutil detach "$dev" >/dev/null 2>&1
share=$(brew --prefix qemu)/share/qemu
# TCG (software emulation): the Mac's hypervisor does not give a guest EL2
exec qemu-system-aarch64 -M virt,virtualization=$virt -cpu cortex-a72 -accel tcg -smp ${NOVA_CORES:-2} -m 1024 \
  -bios $share/edk2-aarch64-code.fd \
  -drive if=none,id=nova,format=raw,file=$D/disk.raw -device virtio-blk-pci,drive=nova,bootindex=0 \
  -device virtio-gpu-pci -device qemu-xhci -device usb-kbd -device usb-tablet -device virtio-rng-pci \
  -serial file:$D/serial.log -display none -nic user,model=virtio-net-pci \
  -qmp tcp:127.0.0.1:4445,server=on,wait=off -vnc 127.0.0.1:8
