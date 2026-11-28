# Nova

A tiny command-line OS for ARM64 (UEFI) with a DOS-flavoured shell, a built-in C-subset
compiler and a Norton-Commander-style file manager. Runs in VirtualBox 7.x on Apple Silicon.

    brew install lld          # one-time (needs llvm too)
    make run                  # build, create the VM "Nova", boot it
    make test                 # run the host-side tests (compiler, DOS layer, nc, editor, desktop)

**Versioning:** the version is `Nova <VERSION>.<prompts>` (for example `0.5.42`): the second part is the number of prompts logged in [docs/PROMPTS.md](docs/PROMPTS.md). It is stamped into the build (`build/gen/version.h`) and shown by the boot banner, `ver` and `about`, together with the git commit.

**Try it:** [docs/TESTING.md](docs/TESTING.md) (one command to build and boot everything, plus a checklist).

**Where this is going:** see [docs/DIRECTIONS.md](docs/DIRECTIONS.md) (principles, architecture target, roadmap, status).

## Architecture

    src/kernel/   the kernel: boot + console + keyboard + disk driver (kernel.c), command registry (cmd.c),
                  module list (modules.c), shared interfaces (os.h, cmd.h)
    src/fs/       file/directory store (paths, cwd, copy/move trees), mirrored to the boot disk
    src/shell/    "dos" module: dir type copy ren del more find sort wc hex fc set ..., pipes (|),
                  redirection (> >>), %VAR% expansion, batch files
    src/lang/     MiniC compiler + VM (cc.c) and its "cc" module commands (cccmd.c)
    src/apps/     "nc" module: the file manager
    src/gui/      "gui" module: Program Manager desktop (gui.c) on a small 2D layer (gfx.c)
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

## Quine compiler (ports/quine)
[Quine](ports/quine/README.md) is a small self-hosting C compiler (a C subset: char/int/long, pointers, structs, enums, no
typedef/float/function pointers). `ports/quine` adds a native Nova backend: Quine's assembly text goes through a built-in
arm64 assembler and PE32+ writer, with a tiny runtime (`rt/rt.c`: printf, malloc, strings, files over UEFI) compiled in.

    make quine                                   # builds build/quine/qcc + sample .efi files, runs all tests
    build/quine/qcc prog.c -o prog.efi           # on the Mac: C -> Nova/UEFI ARM64 program   (-S prints the assembly)

Copy `build/quine/{hello,fib,args,primes,fmt,files}.efi` to `/apps` and run e.g. `apps/fib` or `apps/args a b c` (the exit
status is `main`'s return value). `qcc.efi` itself is the compiler as a Nova program (`qcc prog.c -o prog.efi`).
`make quine` checks the assembler against clang instruction by instruction, the PE layout against lld-link, runs the
programs in a host ARM64/UEFI emulator (`tests/emu.c`) and checks that qcc.efi reproduces itself byte for byte.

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

## Desktop (gui)
`gui` opens a Windows 3.1 style **Program Manager** (needs a graphics output; mouse and keyboard). Group windows
(Main, Accessories, Games, Applications) hold program icons; the built-in Clock and Calculator open as floating windows.

    Mouse     click selects, double click launches an icon / restores a minimised group, drag title bars,
              [v] [^] buttons minimise / maximise, double click a title bar to maximise, click the box at the left of a
              title bar for the system menu (double click closes), click menus, hover highlights entries
    Keyboard  arrows/Home/End select an icon, Enter launches, Tab / PgDn next group window, PgUp previous,
              F10 menus (arrows, Enter, Esc, or the underlined letter), F9 system menu of the active window,
              Esc closes dialogs and menus (Esc clears the calculator, closes the clock)
    Menus     File: Open, Run..., Exit Nova...   Options: Auto Arrange   Window: Cascade, Tile, group list   Help: About
    Calculator  buttons or keys 0-9 . + - * / = Enter, c / Esc clear, Del clear entry, Backspace, q sqrt, r 1/x, n +/-, % 
    Programs  text-mode and native programs take over the screen like DOS apps under Windows 3.1: the desktop leaves
              graphics, runs the command, says "Press any key to return to the desktop..." and comes back.
              "Command Prompt" starts a nested shell (`command`; type `exit` to return).

Extra groups and items come from an optional `/progman.ini` on the disk (`;` comments):

    [Tools]
    Notes=edit notes.txt
    Memory=mem

The icon is chosen from the command (`nc`, `edit`, `apps/...`, `run x.c`, ...); `@clock`, `@calc` and `@run` are built in.
The picture is a 640x400 off-screen buffer (`src/gui/gfx.c`: 5x7 font, bevels, icons) that the kernel scales by an integer factor
and blits with the Graphics Output Protocol (`os_gfx_*`); the pointer is the Absolute (tablet) or Simple (mouse) protocol, whichever reports.
`tests/host_gui.c` runs the real desktop code on the host with a scripted mouse/keyboard and writes PNG snapshots to `build/gui/`.

## Text editors
Two full-screen editors share one core (buffer, undo history, search, clipboard):

- **`nano <file>`** - the familiar nano layout and keys, with the two-line key bar: `^G` help, `^O` write out (also
  save-as), `^X` exit (asks to save), `^W` where is, `^\` replace (y/n/all), `^K` cut line (repeat to collect several),
  `^U` paste, `^C` cursor position, `^R` read (insert) a file, `^_` go to line (Ctrl-/ on some keyboards), `^Y`/`^V` page
  up/down, `^D` delete, `^A`/`^E` line start/end. F-keys work too (F1 help, F2 exit, F3 write out, ...).
- **`edit <file>`** - blue editor: `Ctrl-S` save, `Ctrl-Q`/Esc quit, `Ctrl-F`/`Ctrl-N` find / next, `Ctrl-G` go to line,
  `Ctrl-K`/`Ctrl-U` cut / paste line, `Ctrl-L` line numbers, F1 lists every key.

Both: `Ctrl-Z` undo and `F12` redo (typing and runs of Delete/Backspace undo as one step), auto-indent on Enter, Tab = 4
spaces, files up to 256 KB. `nc` uses `edit` for F4. The old line-at-a-time editor is `ed`.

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

## Nova Realms (games/realms)

An original real-time strategy game in the spirit of the 1990s classics: gold and lumber, peasants, a base, footmen and
archers, fog of war and a computer opponent (Kingdom in blue against the Marauders in red). All art is drawn in code.

    make realms               # build/games/realms.efi (installed to /apps by make disk)
    make test-realms          # host tests: simulations, scripted-input UI tests, PNG frames in build/games/shots
    apps/realms               # in Nova

Mouse: left click selects, drag selects a group (max 9), right click orders (move / attack / harvest / rally point),
minimap click jumps, right-click on it orders. Keys: B build menu (H hall, F farm, R barracks, T tower), T/A train,
M move, A attack-move, S stop, arrows or screen edges scroll, Space jumps to the last attack, P pause, F10/Esc menu.
The code is split into pure logic (`game.c`, `ai.c`), drawing (`render.c`), the front end (`app.c`) and two platform
layers (`platform_uefi.c`, `platform_host.c`).

## Minesweeper (games/minesweeper)

A Windows 3.1 "WINMINE" look-alike as its own native program (`/apps/winmine.efi`, also in the desktop's Games group):
Beginner 9x9/10, Intermediate 16x16/40, Expert 30x16/99, LED mine counter and timer, smiley button (normal, surprised,
dead, cool), flags, optional `?` marks, chord (both buttons), first click always safe, best times in `winmine.ini`
(disk root). Colours, bevels, numerals and faces are all drawn in code.

    make winmine              # build/games/winmine.efi (linked with libs/libc, installed to /apps by make disk)
    make test-winmine         # host tests (ASan+UBSan): logic, scripted-input UI, PNG frames in build/games/mshots
    apps/winmine              # in Nova

Mouse: left reveals, right cycles flag / ? / none, left+right (or middle) on a number chords, click the smiley for a new
game. Keys: arrows move a cell cursor, Space/Enter reveal (or chord on a number), F flag, M question mark, C chord,
F2 new game, F10 opens the menu (arrows, Enter, Esc, underlined letters); Game > Exit leaves. The code is split into
pure logic (`mine.c`), drawing into caller-supplied surfaces (`render.c`), the front end (`app.c`) and two small
platform layers (`platform_uefi.c`, `platform_host.c`); the game window is rendered into its own window-sized surface.
