# MiniOS

A tiny command-line OS for ARM64 (UEFI) with a DOS-flavoured shell, a built-in C-subset
compiler and a Norton-Commander-style file manager. Runs in VirtualBox 7.x on Apple Silicon.

    brew install lld          # one-time (needs llvm too)
    make run                  # build, create the VM "MiniOS", boot it
    make test                 # run the host-side tests (compiler, DOS layer, nc)

## Architecture

    src/kernel/   the kernel: boot + console + keyboard + disk driver (kernel.c), command registry (cmd.c),
                  module list (modules.c), shared interfaces (os.h, cmd.h)
    src/fs/       file/directory store (paths, cwd, copy/move trees), mirrored to the boot disk
    src/shell/    "dos" module: dir type copy ren del more find sort wc hex fc set ..., pipes (|),
                  redirection (> >>), %VAR% expansion, batch files
    src/lang/     MiniC compiler + VM (cc.c) and its "cc" module commands (cccmd.c)
    src/apps/     "nc" module: the file manager
    tests/        host-side tests (`make test`) with fake console / keyboard
    scripts/      VirtualBox disk + VM helpers

**Adding a module**: write `foo.c` with `void foo_init(void)` that calls
`cmd_register_all(table)` (see `cccmd.c` for a 40-line example), declare it in `cmd.h`,
add one line to `modules.c`. (The Makefile picks up any `src/*/*.c` automatically.) `help` and `mods`
pick it up automatically. Typing the name of a `.bat` or `.c` file also runs it, so MiniC
programs and batch files are user-level extensions that need no rebuild.

## Using it
`help` lists everything (generated from the registry); `help <cmd>` explains one; `mods` lists modules.
Up/Down recall command history. Examples:

    dir *.c | sort /r                 type big.txt | find /i /n main | more
    echo hello > a.txt                copy a.txt+b.txt joined.txt
    set NAME=World  &  echo Hello %NAME%
    demo Sergey                       (runs demo.bat)       fib   (runs fib.c)

Batch files support `rem echo pause set if exist / if A==B goto :label call exit` and `%1`..`%9`.
Create `autoexec.bat` to run commands at every boot.

## Writing C programs inside MiniOS
    edit hello.c   (type lines; a single '.' saves)       run hello.c       or just:  hello
Language: `int`; globals, locals, `int a[N]`, functions, `if/else while for break continue return`;
operators `+ - * / % < > <= >= == != && || !  = += -= *= /= ++ --`.
Also `char`, pointers (`*p`, `&x`, `p[i]`, arrays decay to pointers; every value is one 64-bit slot, so `p+1` is the next element),
string literals, and a built-in library: `strlen strcmp strcpy strcat atoi abs min max puts isdigit isalpha
toupper tolower readline` (a program may redefine any of them).
Builtins: `print(n)` `putchar(c)` `prints(str)` `getchar()`. No structs, `#include` or `printf`.

## nc - MiniOS Commander
Two panels; `Tab` switches the active one. `Enter` opens a directory (or runs a `.c` file / views any other file),
`Backspace` goes up. `F2` new file · `F3` view · `F4` edit (F2 saves, Esc exits) · `F5` copy · `F6` move/rename ·
`F7` mkdir · `F8` delete · `F9` run · `F10`/Esc quit. `F5`/`F6` default to the *other* panel's directory and work
on whole directory trees. `p` previews the selected file in the other panel.
Letters `n v e c r m d x q` work too (handy when F-keys need Fn).

## Files and persistence
Files and directories live on the boot disk (`disk/minios.vdi`, a FAT volume) and survive reboots.
`make run` only swaps the OS binary on that disk; `FRESH=1 make disk` wipes it. Paths use `/` or `\`, can be
relative (`..`, `sub/x`) and the prompt shows the current directory. Limits: 128 entries, 4 KB per file,
paths up to 47 characters, 6 levels deep. Shell: `cd md rd tree xcopy move ren copy del dir`.

## Headless checks
`make EXTRA=-DAUTONC` starts nc at boot; `make EXTRA="-DAUTOCMD -Itests"` runs `tests/autocmd.inc` at boot
(useful for screenshots, since VirtualBox cannot inject keys into the ARM guest).
