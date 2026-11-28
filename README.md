# Nova

A tiny command-line OS for ARM64 (UEFI) with a DOS-flavoured shell, a built-in C-subset
compiler and a Norton-Commander-style file manager. Runs in VirtualBox 7.x on Apple Silicon.

    brew install lld          # one-time (needs llvm too)
    make run                  # build, create the VM "Nova", boot it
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

## Native programs
`exec prog.efi [args]` (or just type `prog`) loads a native ARM64 UEFI application from the disk with the firmware's
image loader, passes the arguments as its command line, shows its exit status and returns to the shell.
`make` builds the samples in `examples/*.c` (linked with the C library below) and puts them in `/apps` on the disk:
`apps/hello first second`. Programs run in the same address space with full access: only run ones you trust.

## C library (libs/libc)
`libs/libc` is a small freestanding C library for native Nova programs (ARM64 UEFI, `--target=aarch64-unknown-windows-msvc`,
so `long` is 32 bits and `long long`/`size_t` are 64). No third-party code. `make libc` builds `build/libc/libc.a`; the linker
only pulls in the objects a program uses.

**Writing a program.** Just write `main`; the library's crt0 provides the UEFI entry point, stores the system table,
disables the watchdog and splits the command line (UCS-2 load options; split on blanks, `"double quotes"` group words,
`argv[0]` is the program name) into `argc`/`argv`. The return value of `main` is the exit status shown by Nova.

    #include <stdio.h>
    int main(int argc, char **argv) {
        printf("%s got %d args\n", argv[0], argc - 1);
        FILE *f = fopen("notes.txt", "w");          /* paths: '/' or '\\', relative to the disk root */
        if (f) { fprintf(f, "x = %.3f\n", 3.14159); fclose(f); }
        return 0;
    }

Raw UEFI is available through `<nova/uefi.h>` (system table `nova_st`, image handle `nova_image`, boot-services slot
numbers, text in/out, file protocol, graphics output, loaded image); see `examples/probe.c`.

**Building one.** Drop `prog.c` into `examples/` and run `make`: the generic rule `build/examples/%.efi` compiles it with
`-Ilibs/libc/include` and links `build/libc/libc.a`; `scripts/make-disk.sh` copies it to `/apps`. By hand:

    clang $(LIBC_CFLAGS) -c prog.c -o prog.o          # see the Makefile: -ffreestanding -nostdinc -Ilibs/libc/include ...
    lld-link /subsystem:efi_application /entry:efi_main /nodefaultlib /base:0 /filealign:512 /out:prog.efi prog.o build/libc/libc.a

**What is there.** `stdio.h` (printf family with flags/width/precision/`*`/`hh h l ll z j t`, `%d i u x X o c s p f e g %`,
exact floating point; `sscanf` with `%d i u x o f s c [set] n`; `FILE` streams: `fopen` modes `r w a` + `b`/`+`,
`fread fwrite fgets fgetc fputs fputc ungetc fseek ftell rewind feof ferror fflush`, `remove rename`; `stdin` is the keyboard
with line editing), `stdlib.h` (`malloc` family 16-byte aligned on the UEFI pool, `strtol strtoul strtoll strtoull`,
`strtod` (correctly rounded), `atoi atof`, `qsort bsearch`, `rand srand`, `abs div`, `exit abort atexit`), `string.h`/`strings.h`,
`ctype.h` (ASCII), `math.h` (`sqrt floor ceil fmod sin cos tan atan atan2 exp log log10 pow ...`, a few ulp), `time.h`
(`clock` in ms, `time` from the RTC treated as UTC, `gmtime mktime strftime`), `unistd.h` (`sleep usleep unlink access getcwd`),
`sys/stat.h` (`stat mkdir`), `errno.h`, `assert.h`, `inttypes.h`.

**Limits.** Single task, no threads, no environment (`getenv` is NULL, `system` is -1), no locale (bytes 0-255 go to the console
as code points, no UTF-8 decoding on output), no file descriptors or directory listing, no hex floats, no `%n`/`%a` in printf,
no `fscanf`, no long double (same as double). Files: the first FAT volume only, paths up to 260 characters; opening for write
deletes and re-creates the file (UEFI has no truncate); `rename` relies on the firmware supporting file-info renames. Memory is
whatever the firmware pool gives (no `brk`); `realloc` never shrinks in place. `sin/cos` lose accuracy beyond |x| ~ 1e5.

**Tests.** `make test` also builds the library's pure parts natively with every name prefixed `nova_`
(`tests/libc_rename.h`) and compares them with the host C library on millions of edge and random cases
(`tests/host_libc.c`: printf, sscanf, strtol/strtod, qsort, string, ctype, math). `examples/libctest.c` is a self-test to run
inside Nova (`apps/libctest`): PASS/FAIL per group, exit status 0 only if everything passed; it also exercises writing,
reading back, renaming and deleting temporary files in the disk root.

## Doom
The [doomgeneric](https://github.com/ozkl/doomgeneric) engine (GPL-2.0) runs as a native program, with the free
[Freedoom](https://freedoom.github.io/) data (BSD-3-Clause). Neither is stored in this repository:

    scripts/fetch-doom.sh     # once: engine source + freedoom1.wad
    make doom                 # build build/doom/doom.efi
    make run                  # puts doom.efi in /apps and freedoom1.wad on the disk root
    apps/doom                 # in Nova (extra arguments go to the game, e.g. -skill 4 -warp 1 1)

Keys: arrows move/turn, `z` / `f` / any Ctrl-letter fire, Space use, `x` run, `,` `.` strafe, `1`-`7` weapons,
Tab map, Esc menu. UEFI reports key *presses* but never releases, so a release is synthesised shortly after the
last auto-repeat: holding a key works, but movement feels a bit stepped. No sound. To use the original shareware
game instead, copy `doom1.wad` to the disk and run `apps/doom -iwad doom1.wad`.
The port is `ports/doom/doomgeneric_uefi.c`: the platform layer (graphics output, timer, input) on top of the
C library (`libs/libc`, which also provides file access). The 29 MB game data is read straight from the disk (Nova lists files over
256 KB without loading them).

## Text editor
`edit <file>` opens a full-screen editor (new files are created on save). `Ctrl-S`/F2 save, `Ctrl-Q`/Esc quit
(asks if modified), `Ctrl-F`/F4 find, `Ctrl-N`/F3 find next, `Ctrl-G`/F5 go to line, `Ctrl-K`/F6 cut line,
`Ctrl-U`/F7 paste, `Ctrl-L`/F8 line numbers, F1 lists every key. Enter keeps the indentation; Tab inserts 4 spaces.
`nc` uses the same editor (F4). The old line-at-a-time editor is still there as `ed`.

## Writing C programs inside Nova
    edit hello.c       run hello.c       or just:  hello

MiniC is a C subset compiled to bytecode. Everything is one 64-bit slot (so `char` is just a small `int`).

- **Types**: `int`, `char`, pointers (`*p`, `&x`, `p[i]`; arrays decay to pointers; `p+1` is the next *slot*),
  `struct` (by value, nested, arrays of structs, self-referential pointers; `s.x`, `p->x`, `a[i].x`, `sizeof`).
  Structs are passed by pointer, and struct variables cannot be initialised or assigned as a whole.
- **Statements**: `if/else while for break continue return`, locals anywhere, globals with number/string initialisers.
- **Operators**: `+ - * / % < > <= >= == != && || !  = += -= *= /= ++ --  * & . ->`.
- **Output/input**: `printf` (`%d %i %u %x %X %c %s %%`, width, `-` and `0` flags), `print(n)`, `putchar(c)`,
  `prints(str)`, `getchar()`.
- **Library** (written in MiniC, overridable): `strlen strcmp strcpy strcat atoi abs min max puts isdigit isalpha
  toupper tolower readline`.
- **Limits**: 32768 instructions, 262144 slots of memory (arrays up to 65536 elements), 1024 symbols,
  256 functions, 8 parameters. Address 0 is NULL: dereferencing it is a runtime error. No `#include`, `typedef`,
  floats, or function pointers.

## nc - Nova Commander
Two panels; `Tab` switches the active one. `Enter` opens a directory (or runs a `.c` file / views any other file),
`Backspace` goes up. `F2` new file · `F3` view · `F4` edit (F2 saves, Esc exits) · `F5` copy · `F6` move/rename ·
`F7` mkdir · `F8` delete · `F9` run · `F10`/Esc quit. `F5`/`F6` default to the *other* panel's directory and work
on whole directory trees. `p` previews the selected file in the other panel.
Letters `n v e c r m d x q` work too (handy when F-keys need Fn).

## Files and persistence
Files and directories live on the boot disk (`disk/nova.vdi`, a FAT volume) and survive reboots.
`make run` only swaps the OS binary on that disk; `FRESH=1 make disk` wipes it. Paths use `/` or `\`, can be
relative (`..`, `sub/x`) and the prompt shows the current directory. Limits: 512 entries, 256 KB per file,
paths up to 95 characters, 12 levels deep. Shell: `cd md rd tree xcopy move ren copy del dir`.

## Keyboard
The ARM UEFI firmware has no PS/2 driver, so the VM must use a **USB keyboard** (`scripts/run-vbox.sh` sets
`--usb-xhci on --keyboard usb --mouse usbtablet` every time). With a PS/2 keyboard nothing can be typed.
This also lets you script the VM:

    VBoxManage controlvm Nova keyboardputstring "dir"; VBoxManage controlvm Nova keyboardputscancode 1c 9c   # Enter

(Shifted symbols can be mangled by this scripted typing; real typing is fine.)

## Headless checks
`make EXTRA=-DAUTONC` starts nc at boot; `make EXTRA="-DAUTOCMD -Itests"` runs `tests/autocmd.inc` at boot
(useful for screenshots, since VirtualBox cannot inject keys into the ARM guest).
