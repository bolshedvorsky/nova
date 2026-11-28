# MiniOS

A tiny command-line OS for ARM64 (UEFI) with a DOS-flavoured shell, a built-in C-subset
compiler and a Norton-Commander-style file manager. Runs in VirtualBox 7.x on Apple Silicon.

    brew install lld          # one-time (needs llvm too)
    make run                  # build, create the VM "MiniOS", boot it
    make test                 # run the host-side tests (compiler, DOS layer, nc)

## Architecture

    src/kernel.c    boot (UEFI), console, keyboard, disk driver (FAT via UEFI), "core" commands
    src/cmd.c       command registry: name, group, usage, help, handler  (+ module bookkeeping)
    src/modules.c   THE MODULE LIST - one line per module
    src/dos.c       "dos" module: dir type copy ren del more find sort wc hex fc set ...,
                    plus pipes (|), redirection (> >>), %VAR% expansion, batch files
    src/cccmd.c     "cc" module: cc, run        src/cc.c  the MiniC compiler + VM
    src/nc.c        "nc" module: file manager
    src/fs.c        RAM file store, mirrored to the boot disk

**Adding a module**: write `foo.c` with `void foo_init(void)` that calls
`cmd_register_all(table)` (see `cccmd.c` for a 40-line example), declare it in `cmd.h`,
add one line to `modules.c`, add the object to `OBJS` in the Makefile. `help` and `mods`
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
Language: 64-bit `int`; globals, locals, `int a[N]`, functions, `if/else while for break continue return`;
operators `+ - * / % < > <= >= == != && || !  = += -= *= /= ++ --`.
Builtins: `print(n)` `putchar(c)` `prints("text")` `getchar()`. No pointers/structs/char/#include.

## nc - MiniOS Commander
`F3` view · `F4` edit (F2 saves, Esc exits) · `F5` copy · `F6` rename · `F7` new · `F8` delete ·
`F9`/Enter run · `F10`/Esc quit. Letters `v e c r n d x q` also work (handy when F-keys need Fn).

## Files and persistence
Files live in the root of the boot disk (`disk/minios.vdi`) and survive reboots. `make run` only swaps
the OS binary on that disk; `FRESH=1 make disk` wipes it. Flat disk (no sub-directories), 64 files x 4 KB.

## Headless checks
`make CFLAGS="... -DAUTONC"` starts nc at boot; `-DAUTOCMD -Itests` runs `tests/autocmd.inc` at boot
(useful for screenshots, since VirtualBox cannot inject keys into the ARM guest).
