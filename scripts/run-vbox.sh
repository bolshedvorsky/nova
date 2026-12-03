#!/bin/bash
# Create (if needed) and start the Nova VM in VirtualBox.
set -euo pipefail
cd "$(dirname "$0")/.."
VM=Nova
VDI="$PWD/disk/nova.vdi"

if VBoxManage showvminfo "$VM" >/dev/null 2>&1; then
  # Rebuilt disk => detach old one, re-register the new file.
  VBoxManage storageattach "$VM" --storagectl SATA --port 0 --device 0 --medium none 2>/dev/null || true
else
  VBoxManage createvm --name "$VM" --ostype Other_arm64 --register >/dev/null
  VBoxManage modifyvm "$VM" --memory 1024 --cpus 1 --firmware efi --graphicscontroller qemuramfb --nic1 none 2>/dev/null \
    || VBoxManage modifyvm "$VM" --memory 1024 --cpus 1 --firmware efi --nic1 none
  VBoxManage storagectl "$VM" --name SATA --add sata --controller IntelAhci >/dev/null
fi
# The ARM UEFI firmware has no PS/2 keyboard driver: without a USB keyboard nothing can be typed.
VBoxManage modifyvm "$VM" --usb-xhci on --keyboard usb --mouse usbtablet >/dev/null 2>&1 || true
# No screen recording (it writes a growing video file next to the VM). Display size: see `mode` inside Nova, and
# VirtualBox's View > Scaled Mode (Host+C) to scale the picture to the window.
VBoxManage modifyvm "$VM" --recording off >/dev/null 2>&1 || true
# The clipboard bridge (scripts/vmclip.py): the VM's serial port is served on a unix socket next to the disk image.
python3 scripts/vmclip.py stop >/dev/null 2>&1 || true
rm -f "$PWD/disk/nova-serial.sock"
VBoxManage modifyvm "$VM" --uart1 0x3F8 4 --uart-mode1 server "$PWD/disk/nova-serial.sock" >/dev/null 2>&1 || true
# Drop any stale registration of the (rebuilt) VDI before attaching.
VBoxManage closemedium disk "$VDI" 2>/dev/null || true
VBoxManage storageattach "$VM" --storagectl SATA --port 0 --device 0 --type hdd --medium "$VDI"
VBoxManage startvm "$VM" --type gui
# Something must read the serial port from the first second: the firmware prints its console there and stalls while nobody
# does (the boot then takes minutes instead of seconds). The daemon also keeps the Mac and Nova clipboards in sync.
python3 scripts/vmclip.py daemon >>"$PWD/disk/vmclip.log" 2>&1 </dev/null &
disown
