# Developing Nova

Source layout, how to add to the kernel, versioning and the host-side checks. Design rules and roadmap: [DIRECTIONS.md](DIRECTIONS.md); diagrams: [ARCHITECTURE.md](ARCHITECTURE.md).

## Rules for the code
- Rust everywhere (`no_std` + our own allocator, target `aarch64-unknown-uefi`), **no third-party crates**: only `core` and `alloc`
  from the toolchain; the UEFI and services bindings are our own (`nova-sys`).
- Unsafe only at firmware/ABI seams (`nova-sys`, `nova-rt`, the `uefi` modules of `nova-tui`, `nova-gui`, `nova-game`, the kernel's firmware halves).
- Every application is a separate program; the golden files in `tests/cases` are the regression oracle.
- What is not Rust: the ports, fetched on demand and never stored in git: **Doom** (doomgeneric + Freedoom, `ports/doom`, C) and **Diablo** (DevilutionX, C++; `ports/devilution` on `ports/sdl2` and `ports/libcxx`), all on `libs/libc`, whose `include/nova/*.h` also define the services
  protocol that `nova-sys` is tested against. A few lines of assembly (coroutine switch, stack probe) stay as `global_asm!`.

## Versioning
The version is `Nova <VERSION>.<prompts>` (for example `0.7.304`): the second part is the number of prompts logged in
[PROMPTS.md](PROMPTS.md). `make` passes it (and the git commit) to cargo as `NOVA_VERSION_BASE`, `NOVA_PROMPTS`, `NOVA_GIT`; it is
shown by the boot banner, `ver` and `about`. A plain `cargo build` shows `0.7.0` / `nogit`, and host tests use fixed values so golden
files do not change.

## Build and test
    brew install lld          # one-time (needs llvm too, for libc/Doom); Rust: rustup, then `rustup target add aarch64-unknown-uefi`
    make                      # Rust kernel + all programs (cargo, `. "$HOME/.cargo/env"` is sourced by the Makefile)
    make everything           # also libc, Doom (after ports/doom/fetch.sh) and nrc
    make run                  # build, update the disk (keeps your files), create the UTM VM "Nova", start it
    make test                 # Rust host tests (RUST_TEST_THREADS=1) + libc host tests + nrc tests; must exit 0
`make DEBUG=1 ...` builds the kernel, Rust programs and libc with heap **red zones**: 16 guard bytes on each side of a
block, checked when it is freed (a Rust program panics, a C program aborts with `heap overrun`/`underrun`). Run
`make clean` when switching to or from it. Freed memory is filled with `0xCC` in every build, nrc programs included.

`make rust` is an alias of `make`; `make test-rust`, `make test-libc`, `make test-nrc` run one group. Testing on the VM: [TESTING.md](TESTING.md).

## Source layout

    Cargo.toml             cargo workspace at the root (target aarch64-unknown-uefi, no third-party crates)
    kernel/                the kernel (nova-kernel): boot, console, shell + DOS layer (dos/), command registry, RAM store + disk mirror,
                           display (mode), services protocol, GUI service (gui/: window manager, coroutine tasks), klog, USB tablet
    libs/nova-sys, nova-rt     UEFI + services bindings; runtime for programs (entry, allocator, print!, files, spawn, log)
    libs/nova-fs, nova-tui     file traits; the software text console
    libs/nova-kbase, nova-wm                 kernel foundations (Global, coroutines, threads); the window system
    libs/nova-gui, nova-clients, nova-game   GUI client library; the desktop clients as libraries; game platform
    libs/nova-net, nova-sh                   the network stack (Ethernet to TLS 1.3, docs/NETWORK.md); the POSIX-style shell
    libs/libc/             the C library + POSIX layer, used by the ports; include/nova/*.h is also the C definition of the services protocol
    apps/<name>/           one thin crate per program (edit code man logview probe gopmodes hello systest cores crash sertx desktop
                           files clock calc terminal logwin activity netd net, and the tool bundles coreutils, netutils) -> /bin/<name>.efi; program logic in apps/<name>/core
    games/<name>/          realms, winmine (same layout, with core/)
    ports/                 doom (doomgeneric + Freedoom), devilution (Diablo) on sdl2 and libcxx; each fetch.sh downloads its sources and data (gitignored)
    tools/nrc/             nrc, the self-hosting Rust-subset compiler (own Makefile and tests, emulator; see NRC.md)
    tests/                 shared golden files (tests/cases, used by the Rust tests); libc host tests are in libs/libc/tests
    scripts/               UTM disk + VM helpers

**Adding a program**: a crate under `apps/<name>` (copy `hello`), logic in a `<name>-core` crate if it should be host-tested,
add both to `members` in `Cargo.toml`, and write its manual page in `apps/man/core/src/pages*.rs` (a test fails without one). **Adding a shell command**: register it in a module of `nova-kernel` (see `builtins.rs`;
`help` and `mods` pick it up). Typing the name of a `.bat` file runs it, so batch files are user-level extensions that need no rebuild.

## Disk update
`scripts/make-disk.sh` (run by `make disk`/`make run`) keeps the disk file and the owner's files, installs
`nova-kernel.efi` as `EFI/BOOT/BOOTAA64.EFI`, removes a stale `NOVAC.EFI`, replaces the programs in `/bin` and deletes only the
known stale ones (`r*.efi` names of the transition, `posixtest.efi`, `libctest.efi`).
