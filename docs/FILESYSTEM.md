# File system layout

The boot volume (FAT32) follows the familiar Linux layout. The kernel creates any missing directory at boot (`store::ensure_layout`), and
`scripts/make-disk.sh` moves files of older disks (root, `/apps`) to their new places without overwriting anything.

| Path | Holds |
|---|---|
| `/bin` | every program (`.efi`): the shell's default `PATH` is `/bin:/` (was `/apps`) |
| `/etc` | configuration: `nova.ini` (`startup=`, `resolution=`, log keys), `autoexec.bat` (run at every boot, before `startup=`) |
| `/root` | the home of the one user, root: the shell starts here (`HOME=/root`, `USER=root`) and the sample programs (`hello.rs`, `fib.rs`, ..., `demo.bat`) are seeded here; your own files, game saves and test programs belong here too |
| `/tmp` | scratch files |
| `/usr/share/games` | game data (`freedoom1.wad`, the default IWAD of Doom) |
| `/usr/src/nrc` | the nrc compiler's sources and demos, so it can compile itself on Nova: `nrc /usr/src/nrc/src/main.rs -o /tmp/nrc2.efi` |
| `/var/log` | `nova.log` (current boot) and `nova.log.1` (previous boot) |
| `/EFI/BOOT` | `BOOTAA64.EFI`, the kernel (the firmware requires this path; hidden from the shell) |

Notes
- The root directory holds only directories. `make-disk.sh` moves loose files of older disks (demo programs, notes, saves) into `/root`.
- Nova has one user, root: no login, no permissions, so there is no `/home` (it would come with more users).
- Names are case-insensitive, `/` and `\` both separate (FAT).
- A disk that has a `nova.ini` or `autoexec.bat` in the root is migrated by `make-disk.sh`; the kernel itself only looks in `/etc`.
- Not adopted from Linux: `/boot` (the firmware fixes the location of the kernel), `/dev`, `/proc`, `/sys` (no such file systems yet).
