# Developing Nova

Source layout, how to add to the kernel, versioning and the host-side checks. Design rules and roadmap: [DIRECTIONS.md](DIRECTIONS.md); diagrams: [ARCHITECTURE.md](ARCHITECTURE.md).

## Versioning
The version is `Nova <VERSION>.<prompts>` (for example `0.5.64`): the second part is the number of prompts logged in
[PROMPTS.md](PROMPTS.md). It is stamped into the build (`build/gen/version.h`) and shown by the boot banner, `ver` and
`about`, together with the git commit. Host tests use a fixed version (`tests/hostver/version.h`) so golden files do not change.

## Build and test
    brew install lld          # one-time (needs llvm too)
    make run                  # build, create the VM "Nova", boot it
    make everything           # also Doom, Quine, Realms, Minesweeper and the Rust programs
    make test                 # host-side tests (compiler, DOS layer, nc, editor, desktop, libc, POSIX ...)
Rust programs: `make rust` (needs `. "$HOME/.cargo/env"`), see [RUST.md](RUST.md). Testing on the VM: [TESTING.md](TESTING.md).

## Source layout (architecture)

    src/kernel/   the kernel: boot + console + keyboard + disk driver (kernel.c), command registry (cmd.c),
                  module list (modules.c), shared interfaces (os.h, cmd.h), the services protocol for native programs (services.c)
    src/fs/       file/directory store (paths, cwd, copy/move trees), mirrored to the boot disk
    src/shell/    "dos" module: dir type copy ren del more find sort wc hex fc set ..., pipes (|),
                  redirection (> >>), %VAR% expansion, batch files
    src/apps/     "exec" module: run native programs (`exec`, and typing a program's name)
    src/gui/      the GUI service: `gui` command (gui.c), window manager + compositor + input router + client scheduler
                  (wm.c), cooperative tasks (task.c), 2D layer with the Win 3.1 frame (gfx.c)
    libs/gui/     client side of the GUI service (guicli.c); API in libs/libc/include/nova/gui.h
    apps/         standalone programs: `edit`, `nano` (apps/edit), `nc` (apps/nc), `cc` and `run` (apps/cc: the MiniC
                  compiler + VM), and the GUI clients `progman`, `clock`, `calc`, `terminal`, built to `/apps/*.efi`
    libs/         libc (the C library + POSIX layer) and tui (screen/keyboard layer of the text-mode programs)
    tests/        host-side tests (`make test`) with fake console / keyboard
    scripts/      VirtualBox disk + VM helpers

**Adding a module**: write `foo.c` with `void foo_init(void)` that calls
`cmd_register_all(table)` (see `src/apps/exec.c` for a short example), declare it in `cmd.h`,
add one line to `modules.c`. (The Makefile picks up any `src/*/*.c` automatically.) `help` and `mods`
pick it up automatically. Typing the name of a `.bat` file runs it, and typing the name of a `.c` file runs
`/apps/run.efi` on it (the shell finds `run` through its PATH lookup), so MiniC programs and batch files are user-level
extensions that need no rebuild.

## Headless checks
`make EXTRA="-DAUTOCMD -Itests"` runs `tests/autocmd.inc` at boot
(useful for screenshots, since VirtualBox cannot inject keys into the ARM guest).

