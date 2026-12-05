# The Rust kernel (`nova-kernel`)

The kernel of Nova since phase 6 of [RUST.md](RUST.md): `kernel` builds `nova-kernel.efi`, which
`scripts/make-disk.sh` installs as `EFI/BOOT/BOOTAA64.EFI`. It boots, publishes the services protocol, runs programs, has the
DOS-flavoured shell, the RAM store mirrored to the disk, the display/mode code, the GUI service and the USB tablet. The module
map below was the contract the phase 5 agents filled in; "C kernel" in this page means the former all-C kernel (release `v1`),
which these modules replaced and which is deleted. Boot it with `make run` (see [TESTING.md](TESTING.md)).

## Crate layout
`kernel` is a **library** (`nova_kernel`, `src/lib.rs`: every module, testable with `cargo test -p nova-kernel`
on the Mac) plus the **binary** `nova-kernel` (`src/main.rs`: only the UEFI entry, an empty `main` on the host).
Code that touches the firmware is `#[cfg(target_os = "uefi")]`; everything else is plain `core`/`alloc`. No third-party
crates; `unsafe` only at firmware calls, each with a safety comment. Dependencies: `nova-fs` (paths, the `Fs` trait),
and on UEFI `nova-rt` (allocator, panic handler, entry, `UefiFs`) and `nova-sys`.

## Module map and owners
| module | what it is | owner | pure / firmware |
|---|---|---|---|
| `global` | `Global<T>`: the one pattern for global state | skeleton | pure |
| `version` | `0.5.<prompts>` + git (env vars, see below) | skeleton | pure |
| `klog` | ring buffer, levels, facilities (`facilities!` table), thresholds, ini keys, `klog_*!` macros | skeleton (done) | pure |
| `logfile` | `/var/log/nova.log` sink, rotation, `Volume`/`VolFile` traits | skeleton (done) | pure |
| `logcmd` | the `log` / `dmesg` command | skeleton (done) | pure |
| `io` | `Io` trait (what commands print/read through) + `testing::TestIo` | skeleton | pure |
| `keys`, `lineedit` | key type + type-ahead queue; line editor + history | skeleton | pure |
| `console` | ConOut/ConIn layer: puts, colours, clear, cursor, keys, **capture**, ConOut proxy, `Console: Io` | skeleton (done) | firmware |
| `cmd` | command registry, `Cx`, `Command`, module table for `mods` | shell/DOS (done) | pure |
| `shell` | prompt, loop, nested `command` prompt; `run_line` = `dos::execute` | shell/DOS (done) | pure |
| `builtins` | module `core`: `help mods about time mem color clear command reboot shutdown calc ed` | shell/DOS (done) | pure |
| `dos` | the DOS layer: session (cwd, env, status), `engine` (expansion, pipes, `>`, batch, lookup, `run_ex`, `autoexec`, `startup=`), `files`, `filters`, `misc`, `vol` | shell/DOS (done) | pure |
| `memfs` | `MemFs`: in-memory `nova_fs::Fs` for host tests (case-insensitive, virtual big files) | shell/DOS | pure |
| `exec` | program lookup (cwd, PATH, `.efi` optional), command line, `LoadImage`/`StartImage`, `[exit 0x..]` | skeleton (done) | pure + firmware |
| `services` | the services protocol table (version 9), all functions in one file | skeleton; agents fill the TODO(phase5) ones | pure layout + firmware |
| `tablet` | USB tablet reader (EFI_USB_IO async interrupt transfer), `pointer` state; `display::gfx::pointer` maps it to logical pixels (done, 5D) | skeleton (done) | pure + firmware |
| `disk` | boot volume: `RawVolume`/`RawHandle` traits (the UEFI file protocol), `VolBackend` (write-through, fresh-handle directory scans), firmware `FwVolume`, `FirmwareVolume: Volume` for the log. **Done (5B)** | **store agent** | pure + firmware |
| `store` | RAM file store (limits of the C store), disk mirror, `load`/`rescan`, seed files, tree copy/move, `chkdsk`, `read_ini`/`write_ini`, `StoreFs: nova_fs::Fs` (`store/storefs.rs`). **Done (5B)** | **store agent** | pure + firmware |
| `gui` | glue only: the window system is the `nova-wm` crate (window manager, `NovaGui` table, session loop, `Env` seam; coroutines in `nova-kbase::task`); here: the `gui` command, `log_to_klog`, the UEFI platform (`gui/kenv.rs`). **Done (5C), split out of the kernel in prompt 83** | **GUI agent** | pure + firmware |
| `display` | saved resolution, GOP modes (`Modes` trait, `Firmware`), `black*`, the `mode` command, `apply_saved`; **`display::gfx`**: `layout`, `scale_frame`, `PointerState`, `Gfx` trait + `testing::FakeGfx`, free fns `open/close/present/pointer`. **Done (5D)** | **display/input agent** | pure + firmware |
| `ini` | `key=value` helpers for /etc/nova.ini | skeleton | pure |
| `platform` | `ms64`, `reset`, `system_volume` (host stand-ins) | skeleton | both |
| `boot` | the boot sequence and `run_command_line` | skeleton; each agent adds its step | firmware |

## Boot order (the log messages are the ones of the former C kernel)
`klog init` -> "Nova X (git Y) starting" -> watchdog off, cursor, clear -> `disk::init` ("boot volume opened") ->
`store::load` ("volume loaded: N files, M directories in T ms") -> `logfile.init` (/etc/nova.ini log keys, rotate the previous
log, install the sink, first flush) -> `tablet::start` -> `display::apply_saved` -> banner -> register commands ("N modules,
M commands registered") -> `services::install` ("services protocol published (version 9, 240 bytes)") -> `/etc/autoexec.bat`
hook -> /etc/nova.ini `startup=<command>` (run after autoexec; `make run` sets `startup=gui`) -> "boot complete after T ms, shell ready" -> `shell::run_loop`.

## Ownership of global state
One pattern: `static X: Global<T>` and `X.with(|t| ...)` (a `RefCell` behind an `unsafe impl Sync`; the kernel is single
threaded). A nested `with` on the same global panics, so **never hold `with` across a call that can print, run a command or
start a program**. Exceptions by design: `klog` (atomics + `busy` flag: callable from the USB firmware callback) and
`tablet` (atomics written by the callback).

| state | owner module | readers |
|---|---|---|
| log ring, thresholds (`klog::KLOG`) | `klog` | everybody through `klog_*!`; `logcmd`, `logfile`, `services` |
| log file cursor/failed flag (`logfile::LOGFILE`) | `logfile` | `logcmd` |
| console state: base colour, capture stack, key queue, ConOut proxy | `console` | via the `console::` functions or `Console: Io` |
| shell session: cwd, environment, last status | `dos` | prompt, `services`, `exec`, `builtins` |
| command registry | `cmd` | `shell`, `help` |
| services context snapshot + table | `services` | programs (through the protocol) |
| tablet state | `tablet` | `services::pointer`, the GUI |
| boot volume root handle | `disk` | `FirmwareVolume`, `exec` |
| the RAM file store `store::STORE` (entries, disk backend) | `store` | `StoreFs` (`store::fs()`), `store::{rescan, chkdsk, read_ini}`, `boot`, `services` |

## Call rules
1. **Logging**: `klog_info!(Fac::Disk, "loaded {} files", n)` anywhere. Filtered levels cost a lookup and do not evaluate
   arguments. Never call the firmware or the file system from code that can run in a firmware callback; wrap such code in
   `klog::global().enter_callback()` / `leave_callback()` (an error entry then does not try to flush to disk).
   `klog::global().flush()` only at safe points (after a command, after a program).
2. **Output** from commands goes through `cx.io` (`out!(cx.io, "...")`), never straight to the firmware: that is what lets
   `run_command`/pipes capture it. Modules that are not commands use `console::puts`, which captures too.
3. **Files**: commands use `cx.fs` (`nova_fs::Fs`). Boot code and the log use `logfile::Volume`. `cx.fs` is `store::fs()` (`StoreFs`, the RAM store mirrored to the volume;
   it follows `dos::cwd()`); `Volume` stays for `/var/log/nova.log` and programs are read straight from the firmware (written through on purpose).
4. **Programs** are started only through `exec::run_image/run_file` (it handles the capture proxy, rescan, flush).
5. **Panics** end the kernel (nova-rt's handler returns to the firmware): prefer `Option`/`Result`.
6. **Faults** (`fault.rs`): a processor exception in the most recently started program ends it (status 139) and the report goes
   to the console and the log; the hook is `EFI_CPU_ARCH_PROTOCOL`. A fault in the kernel or firmware prints the report and restarts the machine
   after 10 s. There is no memory protection.
7. **Resources** (`reclaim.rs`): UEFI frees nothing when a program ends, so the boot services `AllocatePool/Pages`,
   `CreateEvent` and the file protocol are hooked; what code inside an application's image took is given back when it ends.
   Resident drivers keep theirs. Protocols and key notifications a program installs are not tracked.
8. **Preemption** (`preempt.rs`): Nova's vector table sits in front of the firmware's. On a timer interrupt taken in a
   program's own code, the return goes to a trampoline that saves every register and then either ends the program (Ctrl-C)
   or, for a desktop client past its 30 ms slice, yields its thread, or, when the system services' background work is
   due (`idle.rs`, every 10 ms), runs it on the system stack (64 KiB of its own) and lets the program continue: so a game
   that never calls the kernel shares the processor with the network service. The kernel, firmware and desktop are never
   preempted, because none of them is reentrant. `ps` lists the running programs; `svc` the background work done.
9. **Guard** (`guard.rs`): the kernel's code and constants, the vector table and page zero are read-only
   (`SetMemoryAttributes`), so a stray or null write faults the program that made it. Kernel data stays writable.
10. **Turns** (`turn.rs`): a desktop task running a command gives way on a used-up slice, in a program's `Stall` (hooked),
   between shell commands and in kernel waits. Its directory, environment, status, captures and piped input are set aside
   meanwhile. A crashing desktop program that is not the newest (so it cannot `Exit`) has its task abandoned.
11. **Random numbers** (`entropy.rs`, services v7): ChaCha20 with fast key erasure; seeded from RNDR or the firmware's RNG,
    else timer jitter. A machine with no random source (this VM) also gets `/var/random-seed`: `make-disk.sh` writes it
   from the Mac's `/dev/urandom`, and every boot replaces it before anyone can ask. The boot log says what was used.
12. **Other cores** (`smp.rs`, services v8): started with PSCI `CPU_ON` on core 0's page tables, interrupts masked, own
    stack and vector table. They run only the open job's function, never kernel or firmware code, and switch off after 5 ms
    without work. `Global`, the heap and the firmware still assume core 0.
13. **Serial port**: taken from the firmware console at boot (it would read the Mac's bytes as typing). The desktop's
    clipboard bridge and `sertx` use it directly.
14. **System trace** (`trace.rs`, docs/LOGGING.md): events in a ring, sent over the serial port by a timer callback.

## Privilege level and power control
`cpu.rs`: the firmware starts Nova at EL1 (UTM) or EL2 (most hardware). At EL2 without the host extensions the exception
and translation registers have `_el2` names; preemption and the other cores use whichever applies. PSCI (reset, shutdown,
starting cores) is called by `hvc` or `smc` as the ACPI FADT says.

The cores come from the ACPI MADT, by affinity number (MPIDR), which need not be 0, 1, 2; Nova numbers them itself, the
boot core first, and logs the pairs. Without a MADT it probes 1, 2, .. as simple machines number them. At most 8 are used.

## Text console
`textcon.rs` implements `SimpleTextOutput` on the `nova-tui` character grid and, after `display::apply_saved`, replaces
`SystemTable.ConOut` and `StdErr`, so the kernel and all programs draw through it. It rebuilds the grid when the GOP size
changes, `ClearScreen` repaints everything, and `textcon::repaint` redraws after a program used the screen. Scrolling copies
pixels (`Platform::move_up`). The firmware consoles are restored when the kernel exits.

## Service registry and the resident desktop
`registry.rs` maps names to versioned `#[repr(C)]` tables that live for the rest of the boot (`svc` lists them).
`/bin/desktop.efi` is linked as a boot service driver (`apps/desktop/build.rs`): its entry registers `desktop`
(`nova_sys::desktop::Desktop`) through the host hook `register_service` and returns, and the firmware keeps the image.
`gui` loads it when the name is not registered, then calls `session`. A changed `desktop.efi` takes effect after a reboot.

## File cache
`store::cache::Cache` wraps the disk backend. `save` queues (one entry per file); `delete` writes the queue first, so a move
never removes the source before its copy is on disk; `scan_dir` writes first too. `store::sync` runs after each command
line, in `exec::run_image` (programs read the disk directly) and before reboot, shutdown and exit. A write that fails at
flush time leaves the entry RAM only; the command that made it has already reported success.

## Ctrl-C
`interrupt.rs` holds a sticky flag and the stack of running images. The flag is set by `console::install_ctrl_c`
(`SimpleTextInputEx.RegisterKeyNotify`, so the keystroke is not taken from whoever reads the keyboard) and cleared when a new
command line starts. Built-ins with long output call `Io::interrupted`. A program is ended with `BootServices->Exit`
(status 130) from the ConOut proxy or the `acct` service, both of which run on its stack; call
`console::stop_if_interrupted` only where nothing is borrowed. While a program runs ConIn is proxied too: a program that
reads Ctrl-C itself (the editors) takes the request with it. The desktop and its clients are `interrupt::protect_next`ed.

## How to add a command
```rust
// in your module (e.g. src/dos.rs)
use crate::cmd::{self, Command, Cx};
use crate::out;

fn c_hello(cx: &mut Cx, args: &str) {
    out!(cx.io, "hello {}\n", args);        // all output through cx.io
    cx.status = 0;                           // exit status (0 ok, 127 not found, ...)
}
pub fn register() {
    cmd::register_all("mymodule", &[
        Command { name: "hello", group: Some("Tools"), usage: "hello [name]", help: "say hello", run: c_hello },
        Command { name: "hi", group: None, usage: "", help: "", run: c_hello },     // group None = hidden alias
    ]);
}
```
Call your `register()` from `boot::run` next to `builtins::register()`. Later registrations replace earlier ones (a DOS
`dir` replaces the temporary one). Test it on the host: build a `Cx { io: &mut TestIo::new(), fs: &mut StdFs::new(..), status: 0 }`
and call `shell::run_line` (see `builtins.rs` tests).

## How to add a service function
`services.rs` is the only place: (1) the C header `libs/libc/include/nova/services.h` gets the new field **appended** (and
`NOVA_SERVICES_VERSION` bumped); (2) append the field to the `Services` struct, its name to `FIELD_NAMES`, the offset check
follows from `expected_offset`; (3) write the `unsafe extern "efiapi" fn` in `imp` and list it in `build()`; (4) `cargo test`
fails until the header and the struct agree (`layout_matches_header` parses the header). The protocol is published
on a new handle with the same GUID as the C kernel, so C and Rust programs work unchanged.

Status of the functions: `get_context`, `run_command` (commands, programs, capture, `input` as stdin through `dos::run_ex`), `shell_*`, `spawn`,
`ms`, `pointer`, `log_*` work. `disk_rescan` calls `store::rescan` (the real resync; `exec` calls it after every program too). `gui` is the real `NovaGui` table of `gui::table()` (phase 5C, below).

## The GUI service (phase 5C)
Port of src/gui/{wm,task,gfx,gui}.c; clients (C and Rust) run unchanged. Layers:
* `gui::wm::Wm` (pure): 24 window slots with client-owned 640-stride BGRX surfaces, z-order and focus, frames/titlebars/icons drawn with
  `nova_gui::Look` into a 640x400 `Buffer` (the same Win 3.1 code the Rust clients use: no third copy of gfx.c; the 5x7 font is nova-tui's),
  per-window 64-entry event queues with coalesced pointer moves, move/raise/minimise (icons bottom right)/maximise/border resize, system menu
  (double click on the gadget closes), exclusive full-screen window, pointer and key routing.
* `gui::task`: `Co` = one coroutine per client on a 2 MiB stack (`naked_asm!` switch saving x19-x30, sp, d8-d15, like task.c).
* `gui::service`: the `NovaGui` table (`extern "efiapi"` functions), `session()` (compose + `Env::present` when dirty, poll pointer and
  keys, route, resume every task until it waits, reap finished ones; end: close requests + 2 s grace, stragglers abandoned = leaked),
  `launch` (single-instance flag), `run_console` (close graphics, run the command through the shell, "Press any key" unless nested prompt
  or `!` + status 0, reopen), the `gui` command. Clients are started with `services::run_client` (= spawn through `exec::run_file`) on the task stack.
* `Env` (trait) is the seam: `gui::kenv::KernelEnv` uses `display::gfx::{open,close,present,pointer,key_poll}` and the console; tests install a
  scripted fake. While the desktop owns the screen `gui::screen_owned()` is true and `exec` does not blank/recolour the console after a client.
* Limits (as C): 24 windows, 8 tasks, 64 events/window, 2 MiB stacks; a client that does not wait is preempted after 30 ms (`preempt.rs`).
Differences from C: windows are `Vec`s (allocation failure gives -ENOMEM, not a crash); a destroyed window also clears drag/capture/menu state that C left dangling.

## Extension points for phase 5 (the contract)
| agent | replaces / adds | must keep |
|---|---|---|
| shell/DOS | `dos::execute(cx, line)` (pipes, `>`, batch, `.c` run), DOS commands, `autoexec`; stdin for `run_command` | `shell::run_line` signature, `dos::{cwd,set_cwd,getenv,setenv,environ_block,status}` used by `services`/`exec` |
| store (done) | `StoreFs: nova_fs::Fs` as `Cx::fs`, `store::{load, rescan, read_ini, write_ini, seed, chkdsk}` | `logfile::Volume`, the "volume loaded" log line |
| GUI (done) | `gui::{table, register, install_env, screen_owned}`, `services::run_client` (clients via `exec::run_file`) | services `gui` field semantics (`nova/gui.h`) |
| display/input | `mode` command, graphics open/present/close, pointer mapping | `display::{apply_saved, black, black_outside_text}`, `tablet::latest()` |

## Version stamp
`make rust` passes `NOVA_VERSION_BASE` (VERSION file), `NOVA_PROMPTS` (row count of docs/PROMPTS.md) and `NOVA_GIT`
(`git rev-parse --short HEAD`, `+` when dirty) to cargo; `version.rs` reads them with `option_env!` (no build.rs), so the
banner says `Nova 0.5.<prompts> (arm64)` like the C kernel. A plain `cargo build` shows `0.5.0` / `nogit`.

## Tests (`make test`, `cargo test -p nova-kernel`)
Unit tests in every module (klog ring/filters/ini keys, line editor, history, registry, path/PATH resolution, command line
and exit marker, version, tablet report parsing, resolution parsing, shell session, `cd`/`dir`/`type` on a host directory) and
`tests/log.rs`, the Rust port of `tests/host_log.c` + `host_klog.c`: the `/var/log/nova.log` sink, rotation, failure handling and the
`log` command compared **byte for byte** with `tests/cases/log.expected`. `services::tests::layout_matches_header` parses
`services.h` (field order, offsets, version, GUID, log entry size). The firmware parts (console, disk, exec, tablet, boot)
can only be exercised on the VM.

## The RAM store and the disk (phase 5B)
`store::STORE` holds every file and directory (limits: 4096 entries, 64 MB per file (files over 256 KB are loaded only when opened), paths under 96
characters; bigger files on the disk are listed as size-only "big" stubs: deletable and executable, nothing else).
Writes go to the disk when a file is closed (`StoreFs::close`/drop), directories and deletes at once.
`rescan` (after every program, and the `disk_rescan` service) re-reads the volume with a FRESH directory handle per
directory and never deletes anything on the disk; a failed or empty enumeration forgets nothing; RAM-only entries survive.
DOS-layer helpers beyond `Fs`: `store::chkdsk()`
(bytes, files, dirs, free of 512, 256 KB max per file), `store::STORE.with(|s| s.children(..))` for listings. `Fs::rename`
is a move (copy + delete, case-only change in place, never overwrites). `store::set_clock` can stamp times on new files.
Boot order: `disk::init` -> `store::load` -> `store::read_ini` -> logfile -> `store::seed` -> tablet ...

## The DOS layer (phase 5A)

**Since prompt 235 the command language is `libs/nova-sh`**: `kernel/src/dos/engine.rs` is its host (registered commands,
programs on `PATH`, environment, files). Batch files, `%VAR%` and `autoexec.bat` are gone; `/etc/profile` runs at boot. The
exit marker `[exit 0x..]` is gone too (use `$?`). The text below describes the earlier DOS layer.

**Since prompt 230 the DOS file tools are gone** (`dir type copy ren del md rd move xcopy find sort wc hex fc cat chkdsk`): Unix
programs in `apps/coreutils` replace them; the shell keeps `cd tree df more` and the batch words. Piped input reaches a program
through services v6 (`read_stdin`, `stdout_captured`), and the `[exit ..]` marker appears only for failures outside pipes and files.
The text below that names a removed command describes the earlier shell.
Port of src/shell/dos.c on `nova_fs::Fs` (the store's `StoreFs` on the device, `MemFs`/`StdFs` in host tests).
* **Line**: `dos::execute(cx, line)`: `%VAR%`, `%1..%9` (batch), `%%`, `%ERRORLEVEL%` expansion; split on an unquoted `|`
  (left side captured with `CaptureIo`, becomes stdin of the right: `dos::stdin()` for filters, `RunRequest::input` for
  native programs); `>` / `>>` (captured text written to the file, big files refused); then the command word: registered
  command, `name[.bat]` in the cwd, `name[.c]` (rewritten to `run /name.c args`), native program (cwd, then PATH, default
  `/apps`, `.efi` optional; a name with a path only directly), else `Bad command or file name` (127).
* **Status** = `%ERRORLEVEL%`: every command resets it to 0 and sets it on failure (1 for errors of the file commands, 126
  program could not start, 127 not found, a program's exit code & 0xFF). `%ERRORLEVEL%` is a real variable when one is set.
  The C shell had no such variable: this is an addition (golden-tested in `tests/dos.rs`).
* **Programs** start through `dos::set_runner(fn(&mut dyn Io, &RunRequest) -> Result<u64, String>)`; boot installs
  `exec::device_runner` (redirects the program's console output into `io` when capturing, reads big files from the disk;
  stdin cannot be delivered to a UEFI program: it is logged and dropped). The shell prints the `[exit 0x..]` marker.
* **Services**: `boot::run_command_ex(line, input, capture)` -> `dos::run_ex` (batch/pipe state of the caller saved and
  restored); `dos::with_context` for `cwd`/`env` overrides; `shell_chdir` uses the store.
* **Boot**: registration order = the C module order (core, dos, exec, gui, log) so `help`/`mods` list alike; then
  `dos::autoexec` (when `/etc/autoexec.bat` exists), `dos::run_startup` (/etc/nova.ini `startup=<cmd>`, empty or `none` = nothing,
  logs `startup command: <cmd>`), then the shell.
* **Hooks for others**: `mode` (display) and `gui` register their own commands in modules `display` / `gui`; `mods` lists
  those modules even when empty.
* **Differences from the C shell**: `exit` at the prompt leaves the kernel (inside a batch file it stops the batch file,
  in the nested `command` prompt it returns); a directory named like a program gives `Bad command or file name` instead of
  `no such program`; environment names are upper case but longer than 15 characters work; lines are not cut at 255 bytes and
  pipe/redirect buffers are not limited to 64 MB (the written file still is); `cd` failure, `type` of a missing file ... set a non-zero
  status; `date`/`time`/`mem` use `platform::{now, memory}` (fixed values on the host). `chkdsk` counts the volume through
  `Fs` (4096 entries and 64 MB per file are the store's limits, `dos::vol::{MAX_ENTRIES, FILE_MAX}`).
  Big files (above 64 MB) are listed, run and deleted by the shell but refused by type/copy/xcopy/ren/redirect, as in C.

## What is not in the skeleton
`mode`, the GUI service (their agents). `exec` of a native program with stdin (UEFI has no stdin pipe).
## Display and graphics (phase 5D)
`mode [list|N|WxH|default]` is the C output byte for byte (`display::tests` compares with `tests/cases/display.expected`); it saves
`resolution=WxH` in /etc/nova.ini through `store::write_ini`, keeping every other key. `display::apply_saved` runs before the banner.
`display::gfx` is what the GUI codes against: `open()` (GOP + pointers, scale = min(w/640, h/400) >= 1, centred, cursor off, screen black),
`present(&[u32])` (640x400 BGRX scaled into a buffer allocated once; the GOP Blt buffer is always BGRX, so no R/B swap), `pointer()` (logical
pixels; tablet first, then firmware absolute/simple pointer; `None` until a device reported), `key_poll()`, `close()` (whole framebuffer black,
console cleared, cursor on). The `Gfx` trait (`open/close/present/pointer`, default `key_poll`) is implemented by `testing::FakeGfx`.
Host builds of the free functions return `None`/do nothing.

## What is not in the skeleton
Pipes/redirection/batch/DOS commands, the GUI service, `color`, `time`, `mem`, `mods`, `calc`, `ed`,
`cat`. The shell runs the temporary `cd`, `dir`, `type` on the RAM store.
