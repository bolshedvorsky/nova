# Quick start

From a fresh clone to a running Nova, on an Apple Silicon Mac.

## 1. Install the tools (once)
* [UTM](https://mac.getutm.app/) in /Applications. The first script run asks to let the terminal control UTM: allow it.
* LLVM and the linker: `brew install llvm lld`.
* Rust: install [rustup](https://rustup.rs/), then `rustup target add aarch64-unknown-uefi`.

## 2. Build and boot
    make everything           # kernel, programs, C library, nrc (and Doom if fetched)
    make run                  # update the disk and start the VM "Nova" (created the first time)

The VM must be stopped before the disk is updated: `python3 scripts/utm.py stop`. Your files are kept: the update reads
the VM's disk out of UTM, replaces the system and gives it back (the one before stays in `disk/nova.prev.raw`).
`FRESH=1 make disk` starts over and **loses them**.

Doom is optional: run `ports/doom/fetch.sh` before `make everything`. Diablo takes more steps ([GAMES.md](GAMES.md)).

## 3. First five minutes
The disk starts on the desktop. Choose **Nova menu > Exit Nova** for the shell.

| Type | To |
|---|---|
| `help` | list the commands |
| `ls /bin` | see the programs |
| `nc` | browse files |
| `nano hello.txt` | edit a file (Ctrl-X leaves) |
| `nrc /usr/src/nrc/examples/fib.rs -o fib.efi`, then `./fib.efi` | compile and run a Rust program on Nova |
| `cores` | compare one processor core with two |
| `log -n 40` | read the kernel log |
| `gui` | go back to the desktop |
| `shutdown` | power off |

Ctrl-C stops a running program. More: [USING.md](USING.md).

## 4. Check that it works
    make test                 # host tests; must exit 0
    make smoke                # checks on the real VM (it is restarted, with the control ports open)


## As on real hardware (EL2, optional)
`brew install qemu`, then `scripts/qemu.sh` boots a copy of the disk with the current build on an emulated machine that
starts at EL2. It has no window; the script's header says how to drive it. UTM's VM is not touched.

## Driving the VM from the Mac
`./scripts/run.sh --control` opens QEMU's control socket and a VNC server on localhost, so that `scripts/utm.py` can
type, click and take screenshots. They take no password: any program on the Mac can drive the VM until it is started
again without `--control`. `make smoke` leaves them open.
