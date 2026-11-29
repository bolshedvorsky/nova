# The Rust kernel (`nova-kernel`)

Phase 4 skeleton of [RUST.md](RUST.md): `rust/nova-kernel` builds `nova-kernel.efi`, a complete small kernel that boots on the
VM beside the C kernel, publishes the same services protocol, runs programs and has a minimal shell. Phase 5 agents fill
in the module homes below **in parallel**; this page is their contract. Boot it with `KERNEL=rust ./scripts/make-disk.sh`
(see [TESTING.md](TESTING.md)); the C kernel stays the default.

## Crate layout
`rust/nova-kernel` is a **library** (`nova_kernel`, `src/lib.rs`: every module, testable with `cargo test -p nova-kernel`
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
| `logfile` | `/nova.log` sink, rotation, `Volume`/`VolFile` traits | skeleton (done) | pure |
| `logcmd` | the `log` / `dmesg` command | skeleton (done) | pure |
| `io` | `Io` trait (what commands print/read through) + `testing::TestIo` | skeleton | pure |
| `keys`, `lineedit` | key type + type-ahead queue; line editor + history | skeleton | pure |
| `console` | ConOut/ConIn layer: puts, colours, clear, cursor, keys, **capture**, ConOut proxy, `Console: Io` | skeleton (done) | firmware |
| `cmd` | command registry, `Cx`, `Command` | **shell/DOS agent** | pure |
| `shell` | prompt, loop, dispatch (command, then program) | **shell/DOS agent** | pure |
| `builtins` | `ver help cls exit reboot shutdown` + TEMPORARY `cd dir type` | shell/DOS agent (replaces the temporary ones) | pure |
| `dos` | **home**: DOS commands, pipes, redirection, batch; today the shell *session* (cwd, env, status) | **shell/DOS agent** | pure |
| `exec` | program lookup (cwd, PATH, `.efi` optional), command line, `LoadImage`/`StartImage`, `[exit 0x..]` | skeleton (done) | pure + firmware |
| `services` | the services protocol v4 table, all functions in one file | skeleton; agents fill the TODO(phase5) ones | pure layout + firmware |
| `tablet` | USB tablet reader (EFI_USB_IO async interrupt transfer), `pointer` state | skeleton (done); display agent extends | pure + firmware |
| `disk` | firmware volume: open, read, census, `FirmwareVolume: Volume` | **store agent** | firmware |
| `store` | **home**: RAM file store + disk mirror + rescan + `StoreFs: nova_fs::Fs` | **store agent** | pure + firmware |
| `gui` | **home**: window manager, compositor, `NovaGui` table, `gui` command | **GUI agent** | pure + firmware |
| `display` | saved resolution, GOP modes, `black*`; **home** of the `mode` command and graphics open/present | **display/input agent** | pure + firmware |
| `ini` | `key=value` helpers for nova.ini | skeleton | pure |
| `platform` | `ms64`, `reset`, `system_volume` (host stand-ins) | skeleton | both |
| `boot` | the boot sequence and `run_command_line` | skeleton; each agent adds its step | firmware |

## Boot order (as `efi_main` in the C kernel, same log messages)
`klog init` -> "Nova X (git Y) starting" -> watchdog off, cursor, clear -> `disk::init` ("boot volume opened") ->
`store::load` ("volume loaded: N files, M directories in T ms") -> `logfile.init` (nova.ini log keys, rotate the previous
log, install the sink, first flush) -> `tablet::start` -> `display::apply_saved` -> banner -> register commands ("N modules,
M commands registered") -> `services::install` ("services protocol published (version 4, 152 bytes)") -> `autoexec.bat`
hook -> nova.ini `startup=<command>` (the C kernel runs it after autoexec; `make run` sets `startup=gui`; the Rust kernel must do the same) -> "boot complete after T ms, shell ready" -> `shell::run_loop`.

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

## Call rules
1. **Logging**: `klog_info!(Fac::Disk, "loaded {} files", n)` anywhere. Filtered levels cost a lookup and do not evaluate
   arguments. Never call the firmware or the file system from code that can run in a firmware callback; wrap such code in
   `klog::global().enter_callback()` / `leave_callback()` (an error entry then does not try to flush to disk).
   `klog::global().flush()` only at safe points (after a command, after a program).
2. **Output** from commands goes through `cx.io` (`out!(cx.io, "...")`), never straight to the firmware: that is what lets
   `run_command`/pipes capture it. Modules that are not commands use `console::puts`, which captures too.
3. **Files**: commands use `cx.fs` (`nova_fs::Fs`). Boot code and the log use `logfile::Volume`. Today both are firmware
   backed; the store agent makes `cx.fs` the RAM store and keeps `Volume` for `/nova.log` (written through the firmware on purpose).
4. **Programs** are started only through `exec::run_image/run_file` (it handles the capture proxy, rescan, flush).
5. **Panics** end the kernel (nova-rt's handler returns to the firmware): prefer `Option`/`Result`.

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

Status of the functions: `get_context`, `run_command` (built-ins and programs, capture; no stdin/pipes), `shell_*`, `spawn`,
`ms`, `pointer`, `log_*` work. `disk_rescan` calls `store::rescan` (a log line today). `gui` is **null** (TODO(phase5) GUI
agent: programs must check it before use; the C kernel's pointer is never null).

## Extension points for phase 5 (the contract)
| agent | replaces / adds | must keep |
|---|---|---|
| shell/DOS | `dos::execute(cx, line)` (pipes, `>`, batch, `.c` run), DOS commands, `autoexec`; stdin for `run_command` | `shell::run_line` signature, `dos::{cwd,set_cwd,getenv,setenv,environ_block,status}` used by `services`/`exec` |
| store | `StoreFs: nova_fs::Fs` as `Cx::fs`, `store::{load, rescan, read_ini}`, seed files; move `/nova.log` through `Volume` only | `logfile::Volume`, the "volume loaded" log line |
| GUI | `gui::{table, register}`, desktop session, `gui_run_program` via `exec::run_file` | services `gui` field semantics (`nova/gui.h`) |
| display/input | `mode` command, graphics open/present/close, pointer mapping | `display::{apply_saved, black, black_outside_text}`, `tablet::latest()` |

## Version stamp
`make rust` passes `NOVA_VERSION_BASE` (VERSION file), `NOVA_PROMPTS` (row count of docs/PROMPTS.md) and `NOVA_GIT`
(`git rev-parse --short HEAD`, `+` when dirty) to cargo; `version.rs` reads them with `option_env!` (no build.rs), so the
banner says `Nova 0.5.<prompts> (arm64)` like the C kernel. A plain `cargo build` shows `0.5.0` / `nogit`.

## Tests (`make test`, `cargo test -p nova-kernel`)
Unit tests in every module (klog ring/filters/ini keys, line editor, history, registry, path/PATH resolution, command line
and exit marker, version, tablet report parsing, resolution parsing, shell session, `cd`/`dir`/`type` on a host directory) and
`tests/log.rs`, the Rust port of `tests/host_log.c` + `host_klog.c`: the `/nova.log` sink, rotation, failure handling and the
`log` command compared **byte for byte** with `tests/cases/log.expected`. `services::tests::layout_matches_header` parses
`services.h` (field order, offsets, version, GUID, log entry size). The firmware parts (console, disk, exec, tablet, boot)
can only be exercised on the VM.

## What is not in the skeleton
Pipes/redirection/batch/DOS commands, the RAM store, `mode`, the GUI service, `color`, `time`, `mem`, `mods`, `calc`, `ed`,
`cat`. The shell runs `cd`, `dir`, `type` straight on the firmware volume (temporary).
