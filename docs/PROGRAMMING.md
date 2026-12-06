# Programming for Nova

Writing programs for Nova: Rust programs on `nova-rt` (the normal way), C programs on the C library and POSIX layer (Doom is one),
and the nrc compiler. The kernel interface is `libs/libc/include/nova/services.h` (the C definition of the
protocol, kept in sync with `libs/nova-sys` by tests).

## Native programs
`exec prog.efi [args]` (or just type `prog`) loads a native ARM64 UEFI application from the disk with the firmware's
image loader, passes the arguments as its command line, shows its exit status and returns to the shell.
`make` builds every Rust program (`apps/*`) and `scripts/make-disk.sh` puts them in `/bin` on the disk:
`apps/hello first second`. Programs run in the same address space with full access: only run ones you trust.

## Rust programs
The system is a cargo workspace (repo root, target `aarch64-unknown-uefi`, `no_std`, no third-party crates). A program is a
crate under `apps/<name>` (one `.efi` per `[[bin]]`) on top of:
- `nova-sys`: UEFI types, the services protocol and GUI tables (exact C layout),
- `nova-rt`: the entry macro `nova_main!`, allocator, `print!`, panic handler, `fs` (firmware files), `svc` (safe services calls), `log`,
- `nova-fs` / `nova-tui` / `nova-gui` / `nova-game`: file traits, software text console, GUI client library, game platform.

Logic goes in a `<name>-core` library crate generic over those traits, so `cargo test` can run it on the Mac against fakes;
the program crate is a few lines. Look at `apps/hello`, then `apps/edit` + `apps/edit/core`. Add the crate to
`members` in `Cargo.toml`; `make` builds it and the disk update copies every `*.efi` to `/bin`.
`systest` is the conformance test of the Rust runtime on Nova (175 checks; run it twice).

## Desktop applications: the standard shell
Every windowed program is built the same way, so they look and behave alike:
- **`nova_clients::Client`** (`libs/nova-clients/src/app.rs`): `event`, `tick`, `draw`, `dirty`, `done`, `timeout`, `win`; `run` is the one event loop.
  The program's whole `main` is `nova_clients::start(UefiGui::connect(), "name", |gui| MyApp::open(gui, ...))`, which connects, opens, runs and
  reports "no service" / "no desktop session" the same way for everyone (see `apps/code`, `games/winmine`).
- **`nova_gui::ui`** (`libs/nova-gui/src/ui.rs`): the one (light, flat) application palette (`pal::*`) and pure-drawing widgets: `flat_button`, `status_bar`,
  `tab_strip`, `vscroll` (+ thumb geometry), `input_box`, `Rect::contains` for hit tests. The application keeps the state (hover, pressed,
  scroll) and draws and hit-tests the same rectangles. The window frame, title bar and taskbar are the desktop's, never the application's.
- **Registering:** `nova_gui::api::program_kind` (windowed programs are launched as desktop tasks, from the Terminal, Files and the Nova menu `wm::NOVA_ITEMS`).
- **Testing:** the app's logic crate is generic over `Gui`, `Fs` and (for the editor) a command runner; `nova_gui::fake::FakeGui` gives real pixel buffers and a
  scripted event queue, so clicks, keys, resizes and pixels are tested on the Mac (`apps/code/core/tests`, `games/winmine/core/tests/gui.rs`).
**The clipboard:** the GUI service keeps one system clipboard of UTF-8 text (at most 64 KiB, `CLIP_MAX`), shared by every client: `Gui::clip_set(&str)` / `Gui::clip_get() -> String` (the `clip_set` / `clip_get` members at the end of the `NovaGui` table, `gui.h`; check `size` before using them like `proc_info`). Copy in one program, paste in another; Code keeps its own line clipboard only to tell a copied whole line (pasted above the current line) from text that came from elsewhere. `FakeGui::clipboard` is the test double.
**Context menus:** `nova_gui::ui::PopupMenu` is the one right-click menu. The client opens it on a right press (`PopupMenu::open(&[MenuItem], x, y, w, h)`, it slides to stay in the window), forwards every event to `PopupMenu::event` (hover, click, Up/Down/Enter, Esc; it returns `MenuOutcome::{Open, Closed, Chosen(id)}`, or `None` for events it does not handle) and paints it last. It is drawn into the window's own surface, so it never leaves the window. Used by Code, Files and the Terminal.
**The GUI layer (`nova_gui::widgets`):** applications state what they want and the layer does the handling, so none of them writes its own: `TextField` (single-line editing, also used by `edit`, `nc` and the Terminal's command line), `Prompt` (inline "label: text" box) and `Confirm` (inline question with buttons) as modal overlays that take the events while they exist, `ScrollBar` (press, page, drag, wheel, paint), `MenuSystem` (menu bar plus right-click popup, popup first), `ClickTracker` (double clicks) and `Event::key()` (a decoded `Key`; never match on scan codes). New applications use these; a new concept that two apps need goes here.
**Menu bars:** `nova_gui::ui::MenuBar` (24 px, `MENUBAR_H`) is the File / Edit / View drop-down row: `MenuBar::event(ev, bar_rect, bounds, &items_of)` returns `MenuOutcome` like the popup menu, `paint` goes last. Give a right-click menu priority over the bar (a tall popup can slide over it). The "Window" menu is shared: `ui::window_size_items()` + `api::apply_window_size(gui, win, id)`.
**Text editors:** `edit` and `nano` (edit-core) take no file name (untitled buffer); Ctrl-O (edit) / F4 (nano) open the File menu. F10 stays Quit: the window's close button sends it.
**The wheel:** the USB tablet's wheel byte becomes `Event::Wheel { x, y, delta }` (positive = down, `NGUI_EV_WHEEL` in `gui.h`) for the window under the pointer; Code, Files, Terminal and the Log Console scroll with it.
All the desktop clients (Files, Calculator, Clock, Terminal, Log Console, Activity Monitor, Code, Minesweeper) draw with this palette; their pixel golden files are in `libs/nova-clients/tests/reference/pixel_hashes.txt` (`NOVA_UPDATE_GOLDEN=1` regenerates them when the look changes on purpose).
Text-mode programs (`edit`, `nano`, `logview`) still run in a console window (`nova_gui::console::WindowPlatform`); new applications should be desktop clients.

## C library (libs/libc)
`libs/libc` is a small freestanding C library for C programs on Nova. Its users are the ports: Doom (`ports/doom`, `make doom`) and Diablo (`ports/devilution`, with `ports/sdl2` and `ports/libcxx`); the Rust programs do not use it. It is a small freestanding C library for native Nova programs (ARM64 UEFI, `--target=aarch64-unknown-windows-msvc`,
so `long` is 32 bits and `long long`/`size_t` are 64). No third-party code. `make libc` builds `build/libc/libc.a` (`make everything` does it); the linker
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
numbers, text in/out, file protocol, graphics output, loaded image); see `ports/doom/doomgeneric_uefi.c` and `libs/nova-sys`.

**Building one.** There is no generic rule any more (the C example programs were replaced by Rust ones). Compile by hand, as the Makefile's `doom` target does:

    clang $(LIBC_CFLAGS) -c prog.c -o prog.o          # see the Makefile: -ffreestanding -nostdinc -Ilibs/libc/include ...
    lld-link /subsystem:efi_application /entry:efi_main /nodefaultlib /base:0 /filealign:512 /out:prog.efi prog.o build/libc/libc.a

**What is there.** `stdio.h` (printf family with flags/width/precision/`*`/`hh h l ll z j t`, `%d i u x X o c s p f e g %`,
exact floating point; `sscanf` with `%d i u x o f s c [set] n`; `FILE` streams: `fopen` modes `r w a` + `b`/`+`,
`fread fwrite fgets fgetc fputs fputc ungetc fseek ftell rewind feof ferror fflush`, `remove rename`; `stdin` is the keyboard
with line editing), `stdlib.h` (`malloc` family 16-byte aligned on the UEFI pool, `strtol strtoul strtoll strtoull`,
`strtod` (correctly rounded), `atoi atof`, `qsort bsearch`, `rand srand`, `abs div`, `exit abort atexit`), `string.h`/`strings.h`,
`ctype.h` (ASCII), `math.h` (`sqrt floor ceil fmod sin cos tan atan atan2 exp log log10 pow ...`, a few ulp), `time.h`
(`clock` in ms, `time` from the RTC treated as UTC, `gmtime mktime strftime`), `unistd.h`, `sys/stat.h`, `errno.h` (all POSIX names, see the POSIX layer section), `assert.h`, `inttypes.h`.

**Limits.** Single task (threads are cooperative), no locale (bytes 0-255 go to the console as code points, no UTF-8 decoding on output),
no hex floats, no `%n`/`%a` in printf, no long double (same as double). Files: the first FAT volume only, paths up to 260
characters; truncation uses `SetInfo(FileSize)` and falls back to delete + re-create; `rename` relies on the firmware supporting
file-info renames. Memory is whatever the firmware pool gives (no `brk`); `realloc` never shrinks in place. `sin/cos` lose
accuracy beyond |x| ~ 1e5. Processes, descriptors, directories, signals, environment: see "POSIX layer" below.

**Tests.** `make test` also builds the library's pure parts natively with every name prefixed `nova_`
(`libs/libc/tests/libc_rename.h`) and compares them with the host C library on millions of edge and random cases
(`libs/libc/tests/host_libc.c`: printf, sscanf, strtol/strtod, qsort, string, ctype, math, plus the POSIX layer below). The on-Nova C self-tests (`libctest`, `posixtest`) were removed with the C example programs; Doom running is the on-VM check of the library, and `systest` checks the Rust runtime.

## POSIX layer (libs/libc, Tier 1)
Nova runs **one native program at a time in one address space** (no MMU processes, no sockets, no users; the desktop's programs take turns, preempted if they do not wait).
The POSIX layer is therefore a *single-process POSIX-style API* on top of `libs/libc`, so that ordinary POSIX programs build
and run; what a single process cannot do is emulated, stubbed or refused, and the table below says which. Programs need no
special setup: `#include <unistd.h>` etc. and link with the library as before (Doom is the example).

**Pipes and random numbers (C).** Text piped into a program is its standard input. `getrandom`/`getentropy`
(`<sys/random.h>`) come from the kernel. It is seeded from a hardware source or from `/var/random-seed` (written by `make-disk.sh`); with
neither, `getrandom` still answers but the bytes are not good enough for secrets. Whoever can read the disk image can
predict them, so treat this as hobby-grade.

**Threads (C programs).** `<pthread.h>` gives cooperative threads: they take turns only when one waits or yields
(`sched_yield`, join, a held mutex, a condition variable, `sleep`/`usleep`/`nanosleep`, `poll`/`select`). `alarm` raises
`SIGALRM` at those same points. A thread that only computes keeps the processor. Details in `libs/libc/include/pthread.h`.

**Other cores.** `nova_rt::smp::parallel(parts, |i| ...)` calls the closure once for every `i < parts`, on all cores
including the caller's; it returns `Err` if a part crashed on another core. The closure only computes: share results
through atomics or disjoint slices prepared beforehand. On another core, allocating, freeing, printing or panicking ends
the job; files and services must not be used either. A part that never returns loses that core until the restart, so keep
parts finite. `cores()` says how many there are. C programs have the raw services (`cores`, `job_start`, `job_poll`,
version 8 in `services.h`). The `cores` program shows the speedup (`cores load 20` to watch the Activity Monitor).

**Services protocol** (`libs/libc/include/nova/services.h`, kernel side `kernel/src/services.rs`). Programs are separate EFI
images and cannot call the kernel, so at boot the kernel installs a UEFI protocol (GUID `4e6f7661-5365-7276-a10b-4e6f76615376`)
whose interface is `struct NovaServices {version, size, function pointers}`; a program finds it with `LocateProtocol` (boot
services slot 37) - crt0 does it for every libc program. New functions are only ever appended (check `size`).

| function | what it does |
|---|---|
| `get_context(cwd, env)` | the current directory and environment this program was started with (crt0 initialises `getcwd` and `environ` from it) |
| `run_command(line, cwd, env, input, out)` | run a shell command line synchronously through the shell's executor (built-ins, pipes, `>`, batch files, programs) in the given context, with optional stdin text and optional output capture; returns the exit status |
| `spawn(path, cmdline, cwd, env, out)` | run a native program synchronously (the kernel's `exec`), optional console capture, returns its exit status |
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
| signals | `signal sigaction sigprocmask sigemptyset sigfillset sigaddset sigdelset sigismember sigpending sigsuspend raise kill(self) abort` | handlers run only on `raise`/`kill(getpid())`/`abort` and when `sigprocmask`/`sigsuspend` unblocks a pending signal; the default action of a fatal signal ends the program with 128+sig (a vfork child is reported as killed by it) | `alarm` fires only where the program sleeps or yields; `pause` waits for it | timers (`setitimer` is `ENOSYS`), keyboard `SIGINT`, `SIGCHLD`, `sigaltstack` |
| `setjmp.h` | `setjmp longjmp _setjmp _longjmp sigsetjmp siglongjmp` in AArch64 assembly (x19-x28, fp, lr, sp, d8-d15) | | | |
| environment | `environ getenv setenv unsetenv putenv clearenv`, inherited from the shell's `set` table (the shell upper-cases names and `getenv` is case-sensitive: use upper-case names), defaults `PATH=/bin:/ HOME=/ TMPDIR=/ PWD`, passed to children | a program's changes reach the programs and commands it starts, never the shell | | |
| time | `time gmtime gmtime_r localtime localtime_r mktime timegm asctime ctime strftime` (all C99/POSIX conversions) `strptime difftime clock clock_gettime clock_getres gettimeofday nanosleep clock_nanosleep sleep usleep times getrusage` | the wall clock is the RTC second advanced by the monotonic timer (ms resolution) | `tzset` (TZ is ignored, the zone is always UTC), `getitimer` | `setitimer`, `settimeofday` (`EPERM`) |
| polling | `select pselect poll`: files and `/dev/null` always ready, pipes ready when they hold data or have no writer, the console when a key is waiting | waits by polling the keyboard; with nothing that could ever become ready an infinite wait returns 0 instead of hanging | | |
| terminal | `tcgetattr tcsetattr cfmakeraw cfsetspeed ...` (clearing `ICANON` makes `read(0)` return single keys, arrows as ANSI sequences), `ioctl(TIOCGWINSZ)` | | `tcflush tcdrain tcflow tcsendbreak` | other ioctls (`ENOTTY`) |
| system | `uname` ("Nova", "aarch64") `sysconf pathconf confstr getrlimit gethostname getlogin getopt getopt_long getopt_long_only` (GNU permutation; `+ - :` optstrings) `setlocale` ("C" only) `localeconv nl_langinfo strerror strerror_r strsignal` (every POSIX errno, numbered as on Linux) | | `setrlimit setuid setgid` (accepted), `sethostname` (`EPERM`) | `brk sbrk` (`ENOMEM`: use `malloc`) |
| headers | `<dirent.h> <fcntl.h> <sys/stat.h> <sys/types.h> <unistd.h> <sys/wait.h> <spawn.h> <sys/utsname.h> <sys/time.h> <sys/select.h> <poll.h> <termios.h> <langinfo.h> <locale.h> <limits.h> <libgen.h> <fnmatch.h> <glob.h> <getopt.h> <signal.h> <setjmp.h> <sys/resource.h> <sys/times.h> <sys/uio.h> <sys/ioctl.h> <sys/param.h> <utime.h> <pthread.h> <sched.h>` | | | sockets, `<sys/mman.h>`, `<netdb.h>` |

**Process model in practice.** `system("cmd")` and `popen("cmd", "r")` run the command line in the kernel shell with this
program's directory and environment; the result is the shell's exit status in wait-status encoding (`127` = no such command,
a native program's status otherwise). `popen(.., "w")` collects what you write and runs the command at `pclose` with it as
standard input (`sort`, `find` work). If your stdout is redirected (`dup2` onto a file or pipe) the output of every program you
start is captured and written there. `vfork()` + `execv("/bin/hello", ...)` + `waitpid()` works as on Linux (a `dup2` before
`exec` redirects only the child); `execvp` searches `PATH` (`:` or `;`) and adds `.efi`. Arguments travel in the UCS-2 command
line, split on blanks with `"quotes"` grouping (a `"` inside an argument becomes `'`). `fork()` fails with `ENOSYS`.

**Tests.** `make test` (check its exit code) builds the POSIX modules natively with generated `nova_` prefixes and checks them
against the host's libc with TZ=UTC: `strftime`/`gmtime`/`mktime`/`timegm`/`strptime`/`asctime` (400 timestamps x 46 formats,
3000 random out-of-range `mktime` inputs), `getopt`/`getopt_long` argument sequences, `fnmatch` (all pattern/flag combinations
plus 200,000 random patterns), `setenv`/`putenv`/`unsetenv`, the errno message table. Against a fake in-memory file system
(`libs/libc/tests/host_posix.c`): the descriptor table (dup/dup2/fcntl/`EMFILE`, no leaked handles), pipes (ring wrap-around, growth to
1 MB, EOF/EPIPE/EAGAIN), stat/mkdir/rmdir/rename/truncate and their errno values, path normalisation, `chdir`/`getcwd`/`realpath`,
`basename`/`dirname`, `opendir`/`readdir`/`seekdir`/`scandir`/`glob`, the vfork descriptor snapshot, readiness, and
`setjmp`/`longjmp` (the AArch64 assembly runs natively on Apple Silicon and is checked to preserve x19-x28 and d8-d15 across a
jump out of a clobbering callee). The shell side of the protocol (environment blocks, captured and piped commands, exit statuses, nested captures) is checked by `kernel/tests/dos.rs`; `libs/libc/tests/check_symbols.sh` fails the build if a host-test object
defines a symbol without the `nova_` prefix. The old on-Nova `posixtest` (282 checks, passed on the VM) was deleted with the C examples; its role is taken by `systest` for the Rust runtime.

## nrc, the Rust-subset compiler (tools/nrc/)
`nrc` compiles a small, C-like subset of Rust to a Nova program and is written in that subset, so it compiles itself (details:
[NRC.md](NRC.md)). It writes arm64 machine code and the PE image directly and links a small runtime (`rt/rt.rs`: console, heap, files
over UEFI) into every program.

    make nrc                                      # stage 0 by rustc, stages 1 and 2 by nrc itself; checks the fixed point
    build/nrc/nrc0 prog.rs -o prog.efi            # on the Mac: Rust subset -> Nova/UEFI ARM64 program
    nrc /usr/src/nrc/examples/hello.rs -o /hello.efi          # on Nova (/bin/nrc.efi), then `reset` and run `hello`

The exit status is `main`'s return value. The **Code Editor** (`code`, [USING.md](USING.md)) wraps this: F5 saves, runs `nrc` and runs the result. `make test-nrc` builds every test program with rustc and with nrc, runs the nrc image in a
host ARM64/UEFI emulator (`tests/emu.rs`) and compares output and exit status; it also checks that the compiler built by itself is
byte-identical to the one built by rustc's output.

