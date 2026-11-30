# Developing Nova

Source layout, how to add to the kernel, versioning and the host-side checks. Design rules and roadmap: [DIRECTIONS.md](DIRECTIONS.md); diagrams: [ARCHITECTURE.md](ARCHITECTURE.md).

## Versioning
The version is `Nova <VERSION>.<prompts>` (for example `0.5.64`): the second part is the number of prompts logged in
[PROMPTS.md](PROMPTS.md). `make` passes it (and the git commit) to cargo as `NOVA_VERSION_BASE`, `NOVA_PROMPTS`, `NOVA_GIT`; it is
shown by the boot banner, `ver` and `about`. A plain `cargo build` shows `0.5.0` / `nogit`, and host tests use fixed values so golden
files do not change.

## Build and test
    brew install lld          # one-time (needs llvm too, for libc/Doom/Quine); Rust: rustup, then `rustup target add aarch64-unknown-uefi`
    make                      # Rust kernel + all programs (cargo, `. "$HOME/.cargo/env"` is sourced by the Makefile)
    make everything           # also libc, Doom (after scripts/fetch-doom.sh) and Quine
    make run                  # build, update disk/nova.vdi (keeps your files), create the VM "Nova", boot it
    make test                 # Rust host tests (RUST_TEST_THREADS=1) + libc host tests + Quine tests; must exit 0
`make rust` is an alias of `make`; `make test-rust`, `make test-libc`, `make test-quine` run one group. Testing on the VM: [TESTING.md](TESTING.md).

## Source layout

    rust/                  cargo workspace (target aarch64-unknown-uefi, no third-party crates), see RUST.md
      nova-kernel/         the kernel: boot, console, shell + DOS layer (dos/), command registry, RAM store + disk mirror (store/, disk),
                           display (mode), services protocol, GUI service (gui/: window manager, coroutine tasks), klog, USB tablet
      nova-sys/ nova-rt/   UEFI + services bindings; runtime for programs (entry, allocator, print!, files, spawn, log)
      nova-fs/ nova-tui/   file traits; the software text console
      nova-gui/ nova-clients/ nova-game/   GUI client library; the desktop clients as libraries; game platform
      *-core/              program logic generic over the traits above (nc, edit, cc, logview, diag, systest, realms, winmine)
      apps/<name>/         one thin crate per program: nc edit nano cc run logview probe gopmodes hello systest
                           progman clock calc terminal logwin realms winmine -> /apps/<name>.efi
    libs/libc/             the C library + POSIX layer, used by Doom; include/nova/*.h is also the C definition of the services protocol
    ports/doom/            the Doom port (doomgeneric fetched by scripts/fetch-doom.sh into the gitignored third_party/)
    quine/                 the self-hosting C compiler (own Makefile, own tests)
    examples/c/            MiniC / Quine demo sources copied to the disk root
    tests/                 golden files (tests/cases, used by the Rust tests) and the libc host tests
    scripts/               VirtualBox disk + VM helpers

**Adding a program**: a crate under `rust/apps/<name>` (copy `hello`), logic in a `<name>-core` crate if it should be host-tested,
add both to `members` in `rust/Cargo.toml`. **Adding a shell command**: register it in a module of `nova-kernel` (see `builtins.rs`;
`help` and `mods` pick it up). Typing the name of a `.bat` file runs it, and typing the name of a `.c` file runs
`/apps/run.efi` on it (the shell finds `run` through its PATH lookup), so MiniC programs and batch files are user-level
extensions that need no rebuild.

## Disk update
`scripts/make-disk.sh` (run by `make disk`/`make run`) keeps the disk file and the owner's files, installs
`nova-kernel.efi` as `EFI/BOOT/BOOTAA64.EFI`, removes a stale `NOVAC.EFI`, replaces the programs in `/apps` and deletes only the
known stale ones (`r*.efi` names of the transition, `posixtest.efi`, `libctest.efi`).
