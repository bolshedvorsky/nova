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
(`clock` in ms, `time` from the RTC treated as UTC, `gmtime mktime strftime`), `unistd.h`, `sys/stat.h`, `errno.h` (all POSIX names, see the POSIX layer section), `assert.h`, `inttypes.h`.

**Limits.** Single task, no threads, no locale (bytes 0-255 go to the console as code points, no UTF-8 decoding on output),
no hex floats, no `%n`/`%a` in printf, no long double (same as double). Files: the first FAT volume only, paths up to 260
characters; truncation uses `SetInfo(FileSize)` and falls back to delete + re-create; `rename` relies on the firmware supporting
file-info renames. Memory is whatever the firmware pool gives (no `brk`); `realloc` never shrinks in place. `sin/cos` lose
accuracy beyond |x| ~ 1e5. Processes, descriptors, directories, signals, environment: see "POSIX layer" below.

**Tests.** `make test` also builds the library's pure parts natively with every name prefixed `nova_`
(`tests/libc_rename.h`) and compares them with the host C library on millions of edge and random cases
(`tests/host_libc.c`: printf, sscanf, strtol/strtod, qsort, string, ctype, math, plus the POSIX layer below). `examples/libctest.c` is a self-test to run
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

## POSIX layer (libs/libc, Tier 1)
Nova runs **one native program at a time in one address space** (no MMU processes, no preemption, no sockets, no users).
The POSIX layer is therefore a *single-process POSIX-style API* on top of `libs/libc`, so that ordinary POSIX programs build
and run; what a single process cannot do is emulated, stubbed or refused, and the table below says which. Programs need no
special setup: `#include <unistd.h>` etc. and link with the library as before (see `examples/posixtest.c`).

**Services protocol** (`libs/libc/include/nova/services.h`, kernel side `src/kernel/services.c`). Programs are separate EFI
images and cannot call the kernel, so at boot the kernel installs a UEFI protocol (GUID `4e6f7661-5365-7276-a10b-4e6f76615376`)
whose interface is `struct NovaServices {version, size, function pointers}`; a program finds it with `LocateProtocol` (boot
services slot 37) - crt0 does it for every libc program. New functions are only ever appended (check `size`).

| function | what it does |
|---|---|
| `get_context(cwd, env)` | the current directory and environment this program was started with (crt0 initialises `getcwd` and `environ` from it) |
| `run_command(line, cwd, env, input, out)` | run a shell command line synchronously through `dos_exec` (built-ins, pipes, `>`, batch files, programs) in the given context, with optional stdin text and optional output capture; returns the exit status |
| `spawn(path, cmdline, cwd, env, out)` | run a native program synchronously (wraps `os_exec`/`os_exec_file`), optional console capture, returns its exit status |
| `shell_getcwd/chdir/getenv/setenv/environ` | the *live* shell state (a program's own `chdir`/`setenv` never touch it) |
| `disk_rescan()` | files were changed behind the kernel's back: load what is new on the disk, reload what changed (size or modification time), drop what vanished. The kernel also does it after every `exec` and around `run_command`/`spawn` |
| `ms()` | monotonic milliseconds |

The kernel hands a snapshot of the shell's current directory and `set` variables to every program it starts (shell, `exec`,
desktop launcher, `run_command`, `spawn`); a program started by another program gets that program's directory and environment.
No NVRAM variables are involved. Capturing a native program's output works by swapping `ConOut` for a proxy while it runs; it
covers `popen("apps/hello")`, `system()` into a redirect, `posix_spawn` file actions and `prog | more` in the shell.

**What is implemented, emulated, stubbed, unsupported**

| area | implemented (real) | emulated | stubbed (succeeds / fixed answer) | unsupported |
|---|---|---|---|---|
| descriptors | `open creat close read write lseek pread pwrite dup dup2 dup3 pipe pipe2 fcntl` (`F_DUPFD F_DUPFD_CLOEXEC F_GETFD F_SETFD F_GETFL F_SETFL`) `fsync ftruncate truncate isatty ttyname fstat`; `O_RDONLY O_WRONLY O_RDWR O_CREAT O_EXCL O_TRUNC O_APPEND O_DIRECTORY O_CLOEXEC`; 64 descriptors, offsets shared after `dup`, 0/1/2 = console, `/dev/null /dev/tty /dev/console /dev/stdin /dev/stdout /dev/stderr` | pipes are in-memory ring buffers (4 KB growing to 1 MB): reading an empty pipe gives EOF when the write end is closed **and also when it is still open** (in a single process nobody else could write: no deadlock), with `O_NONBLOCK` it gives `EAGAIN`; a full pipe gives `EAGAIN`; writing without a reader gives `EPIPE` (no SIGPIPE) | `O_NONBLOCK O_SYNC O_NOCTTY` accepted, `F_GETLK F_SETLK` succeed, `sync fdatasync` | `O_NOFOLLOW`, `fork` (`ENOSYS`) |
| stdio | `fopen fdopen freopen fileno fclose fflush fread fwrite fseek(o) ftell(o) fgetpos fsetpos getline getdelim dprintf asprintf fscanf scanf tmpfile tmpnam tempnam mkstemp mkdtemp perror` over descriptors (console streams unbuffered, others buffered; flushed at exit and before any program is started) | `popen`/`pclose` (see below) | `setvbuf flockfile` | |
| files, directories | `stat fstat lstat access mkdir rmdir unlink remove rename` (replaces the target) `chdir fchdir getcwd realpath opendir fdopendir readdir readdir_r rewinddir telldir seekdir closedir dirfd scandir alphasort versionsort glob globfree fnmatch basename dirname`; `st_mode` is S_IFREG/S_IFDIR with 0644/0755 (`.efi` and `.bat` files 0755), `st_size`, `st_mtime` from the firmware | relative paths are resolved by the library against a per-program cwd inherited from the shell; `.` and `..` are synthesised; `st_ino` is a hash of the path | `chmod fchmod chown fchown lchown utime utimes futimes umask` succeed without effect | `link symlink` (`ENOSYS`), `readlink` (`EINVAL`), `mkfifo` (`ENOSYS`) |
| processes | `system popen pclose posix_spawn posix_spawnp exec* wait waitpid _exit getpid` (1) `getppid` (0) | `vfork()` (a macro over `setjmp`; descriptor table and cwd are restored when the child ends), `exec*` = run the program, then end this one with its status (inside a vfork child: return to the parent), `posix_spawn` file actions on fd 1/2 by output capture, `waitpid` returns the statuses recorded when children ended | `setsid setpgid getpgrp getuid geteuid getgid getegid` (root), `nice setpriority` | `fork` (`ENOSYS`: use `vfork`/`posix_spawn`), stdin of a started program (always the keyboard), `kill` of any pid but oneself (`ESRCH`) |
| signals | `signal sigaction sigprocmask sigemptyset sigfillset sigaddset sigdelset sigismember sigpending sigsuspend raise kill(self) abort` | handlers run only on `raise`/`kill(getpid())`/`abort` and when `sigprocmask`/`sigsuspend` unblocks a pending signal; the default action of a fatal signal ends the program with 128+sig (a vfork child is reported as killed by it) | `alarm` (returns 0, never fires), `pause` (`EINTR`) | timers (`setitimer` is `ENOSYS`), keyboard `SIGINT`, `SIGCHLD`, `sigaltstack` |
| `setjmp.h` | `setjmp longjmp _setjmp _longjmp sigsetjmp siglongjmp` in AArch64 assembly (x19-x28, fp, lr, sp, d8-d15) | | | |
| environment | `environ getenv setenv unsetenv putenv clearenv`, inherited from the shell's `set` table (the shell upper-cases names and `getenv` is case-sensitive: use upper-case names), defaults `PATH=/apps:/ HOME=/ TMPDIR=/ PWD`, passed to children | a program's changes reach the programs and commands it starts, never the shell | | |
| time | `time gmtime gmtime_r localtime localtime_r mktime timegm asctime ctime strftime` (all C99/POSIX conversions) `strptime difftime clock clock_gettime clock_getres gettimeofday nanosleep clock_nanosleep sleep usleep times getrusage` | the wall clock is the RTC second advanced by the monotonic timer (ms resolution) | `tzset` (TZ is ignored, the zone is always UTC), `getitimer` | `setitimer`, `settimeofday` (`EPERM`) |
| polling | `select pselect poll`: files and `/dev/null` always ready, pipes ready when they hold data or have no writer, the console when a key is waiting | waits by polling the keyboard; with nothing that could ever become ready an infinite wait returns 0 instead of hanging | | |
| terminal | `tcgetattr tcsetattr cfmakeraw cfsetspeed ...` (clearing `ICANON` makes `read(0)` return single keys, arrows as ANSI sequences), `ioctl(TIOCGWINSZ)` | | `tcflush tcdrain tcflow tcsendbreak` | other ioctls (`ENOTTY`) |
| system | `uname` ("Nova", "aarch64") `sysconf pathconf confstr getrlimit gethostname getlogin getopt getopt_long getopt_long_only` (GNU permutation; `+ - :` optstrings) `setlocale` ("C" only) `localeconv nl_langinfo strerror strerror_r strsignal` (every POSIX errno, numbered as on Linux) | | `setrlimit setuid setgid` (accepted), `sethostname` (`EPERM`) | `brk sbrk` (`ENOMEM`: use `malloc`) |
| headers | `<dirent.h> <fcntl.h> <sys/stat.h> <sys/types.h> <unistd.h> <sys/wait.h> <spawn.h> <sys/utsname.h> <sys/time.h> <sys/select.h> <poll.h> <termios.h> <langinfo.h> <locale.h> <limits.h> <libgen.h> <fnmatch.h> <glob.h> <getopt.h> <signal.h> <setjmp.h> <sys/resource.h> <sys/times.h> <sys/uio.h> <sys/ioctl.h> <sys/param.h> <utime.h>` | | | sockets, `<pthread.h>`, `<sys/mman.h>`, `<netdb.h>` |

**Process model in practice.** `system("cmd")` and `popen("cmd", "r")` run the command line in the kernel shell with this
program's directory and environment; the result is the shell's exit status in wait-status encoding (`127` = no such command,
a native program's status otherwise). `popen(.., "w")` collects what you write and runs the command at `pclose` with it as
standard input (`sort`, `find` work). If your stdout is redirected (`dup2` onto a file or pipe) the output of every program you
start is captured and written there. `vfork()` + `execv("/apps/hello", ...)` + `waitpid()` works as on Linux (a `dup2` before
`exec` redirects only the child); `execvp` searches `PATH` (`:` or `;`) and adds `.efi`. Arguments travel in the UCS-2 command
line, split on blanks with `"quotes"` grouping (a `"` inside an argument becomes `'`). `fork()` fails with `ENOSYS`.

**Tests.** `make test` (check its exit code) builds the POSIX modules natively with generated `nova_` prefixes and checks them
against the host's libc with TZ=UTC: `strftime`/`gmtime`/`mktime`/`timegm`/`strptime`/`asctime` (400 timestamps x 46 formats,
3000 random out-of-range `mktime` inputs), `getopt`/`getopt_long` argument sequences, `fnmatch` (all pattern/flag combinations
plus 200,000 random patterns), `setenv`/`putenv`/`unsetenv`, the errno message table. Against a fake in-memory file system
(`tests/host_posix.c`): the descriptor table (dup/dup2/fcntl/`EMFILE`, no leaked handles), pipes (ring wrap-around, growth to
1 MB, EOF/EPIPE/EAGAIN), stat/mkdir/rmdir/rename/truncate and their errno values, path normalisation, `chdir`/`getcwd`/`realpath`,
`basename`/`dirname`, `opendir`/`readdir`/`seekdir`/`scandir`/`glob`, the vfork descriptor snapshot, readiness, and
`setjmp`/`longjmp` (the AArch64 assembly runs natively on Apple Silicon and is checked to preserve x19-x28 and d8-d15 across a
jump out of a clobbering callee). `tests/host_dos.c --services` checks the shell side of the protocol (environment blocks,
captured and piped commands, exit statuses, nested captures); `tests/check_symbols.sh` fails the build if a host-test object
defines a symbol without the `nova_` prefix. **In Nova**, run `apps/posixtest` (needs `apps/hello`; uses a scratch directory
`ptest_d` in the current directory): PASS/FAIL per group, exit status 0 only if everything passed.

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
The **GUI is a system service in the kernel** (display, windows, pointer, keyboard focus, event routing); every window belongs
to a client program. `gui` starts a desktop session (needs a graphics output; mouse and keyboard) and launches
**Program Manager** (`/apps/progman.efi`), the first client; the command returns to the prompt when Program Manager exits
(File > Exit Nova). Program Manager's group windows (Main, Accessories, Games, Applications) hold program icons; **Clock**
(`/apps/clock.efi`), **Calculator** (`/apps/calc.efi`) and **Terminal** (`/apps/terminal.efi`) are separate programs that open as
ordinary windows next to each other. Client programs only work inside a session (`apps/clock` from the prompt says so).

    Mouse     click selects, double click launches an icon / restores a minimised group, drag title bars,
              [v] [^] buttons minimise / maximise, double click a title bar to maximise, click the box at the left of a
              title bar for the system menu (double click closes), click menus, hover highlights entries;
              windows of other programs: drag the title bar, click to raise/focus, resizable ones (Terminal) can be
              resized at the border; minimised windows sit as icons at the bottom right (double click restores)
    Keyboard  arrows/Home/End select an icon, Enter launches, Tab / PgDn next group window, PgUp previous,
              F10 menus (arrows, Enter, Esc, or the underlined letter), F9 system menu of the active group window,
              Esc closes dialogs and menus (Esc clears the calculator, closes the clock)
    Menus     File: Open, Run..., Exit Nova...   Options: Auto Arrange   Window: Cascade, Tile, group list   Help: About
    Calculator  buttons or keys 0-9 . + - * / = Enter, c / Esc clear, Del clear entry, Backspace, q sqrt, r 1/x, n +/-, %
    Terminal  type any shell command (output is captured into the window), Up/Down history, Left/Right/Home/End/Del/Backspace
              line editing, PgUp/PgDn scrollback, Esc clears the line, `cd`, `cls`, `exit`; editors, `nc`, games and the
              nested prompt need the whole screen and run on the console (the desktop pauses and comes back)
    Programs  text-mode and native programs (items without a leading @) take over the screen like DOS apps under Windows 3.1:
              the desktop leaves graphics, runs the command, says "Press any key to return to the desktop..." and comes back.
              "DOS Box" starts a nested shell (`command`; type `exit` to return).

Extra groups and items come from an optional `/progman.ini` on the disk (`;` comments):

    [Tools]
    Notes=edit notes.txt
    Memory=mem

The icon is chosen from the command (`nc`, `edit`, `apps/...`, `run x.c`, ...); `@name` launches `/apps/name.efi` as a GUI
client (`@clock`, `@calc`, `@terminal`); `@run` opens the Run dialog. The desktop is a 640x400 logical picture (`src/gui/gfx.c`:
5x7 font, bevels, icons) that the kernel scales by an integer factor and blits with the Graphics Output Protocol (`os_gfx_*`);
the pointer is the Absolute (tablet) or Simple (mouse) protocol, whichever reports. The client API (windows with shared pixel
surfaces, per-window event queues, `wait_event`, full-screen mode, `launch`, `run_console`) is `libs/libc/include/nova/gui.h`,
reached through `NovaServices.gui` (services protocol version 2); the scheme is described in docs/DIRECTIONS.md.
`tests/host_gui.c` runs the real service and client programs on the host with a scripted mouse/keyboard and writes PNG
snapshots to `build/gui/` (`tests/cases/gui_*.in`).

## Text editors
Two full-screen editors are **separate programs in `/apps`** (`edit.efi`, `nano.efi`, found by the shell's PATH lookup, so
`nano file.txt` just works; the sources are `apps/edit/`). They are the same code (buffer, undo history, search, clipboard) with
a different default key style, and read and write files through the C library's POSIX calls (`open`/`read`/`write`/`stat`):
a new file is created by its first save (one that is never saved leaves nothing behind), `^O` saves under another name, `^R`
inserts a file. The screen and keyboard come from `libs/tui`.

- **`nano <file>`** - the familiar nano layout and keys, with the two-line key bar: `^G` help, `^O` write out (also
  save-as), `^X` exit (asks to save), `^W` where is, `^\` replace (y/n/all), `^K` cut line (repeat to collect several),
  `^U` paste, `^C` cursor position, `^R` read (insert) a file, `^_` go to line (Ctrl-/ on some keyboards), `^Y`/`^V` page
  up/down, `^D` delete, `^A`/`^E` line start/end. F-keys work too (F1 help, F2 exit, F3 write out, ...).
- **`edit <file>`** - blue editor: `Ctrl-S` save, `Ctrl-Q`/Esc quit, `Ctrl-F`/`Ctrl-N` find / next, `Ctrl-G` go to line,
  `Ctrl-K`/`Ctrl-U` cut / paste line, `Ctrl-L` line numbers, F1 lists every key.

Both: `Ctrl-Z` undo and `F12` redo (typing and runs of Delete/Backspace undo as one step), auto-indent on Enter, Tab = 4
spaces, files up to 256 KB. `nc` starts `edit` for F4. The old line-at-a-time editor is `ed` (a shell built-in).

## Writing C programs inside Nova
    edit hello.c       run hello.c       or just:  hello

MiniC is a C subset compiled to bytecode. `cc` and `run` are separate programs (`/apps/cc.efi`, `/apps/run.efi`, sources
`apps/cc/`: the compiler core `cc.c` talks to the world only through a few console hooks, `ccmain.c` reads the source with
`fopen`/`fread` and prints through stdio; `cc file` compiles and reports errors, `run file` also runs it and returns `main`'s
result as its exit status, shown by the shell as `[exit 0x..]`; arguments after the file name are ignored because `main`
takes none). Ctrl-C / Esc stops a running program. Everything is one 64-bit slot (so `char` is just a small `int`).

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
A separate program too (`/apps/nc.efi`, sources `apps/nc/`; type `nc` or `nc <directory>`). It lists directories with
`opendir`/`readdir`/`stat`, copies, moves, renames, makes and deletes with the POSIX calls (whole directory trees; never a
directory into itself, never overwriting; a move is a `rename` or, if the volume refuses, copy + delete), and starts the editor and programs
with `posix_spawn`/`system`. Names are case-insensitive like the FAT volume. Two panels; `Tab` switches the active one. `Enter` opens a directory (or runs a `.c`, `.efi` or `.bat` file / views any other file),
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
`make EXTRA="-DAUTOCMD -Itests"` runs `tests/autocmd.inc` at boot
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


Docs: [docs/DIRECTIONS.md](docs/DIRECTIONS.md) (principles, roadmap, status), [docs/IDEAS.md](docs/IDEAS.md) (key concepts, idea backlog), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (diagrams), [docs/HISTORY.md](docs/HISTORY.md) (screenshots over time), [docs/TESTING.md](docs/TESTING.md), [docs/PROMPTS.md](docs/PROMPTS.md).
