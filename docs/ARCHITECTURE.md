# Nova architecture (diagrams)

Living diagrams, written in Mermaid so they render on GitHub and are easy to edit. Change a diagram in the same
commit as the design change it shows. Text rules and the roadmap are in `DIRECTIONS.md`; concepts and ideas in
`IDEAS.md`. Each diagram says what is **built** and what is **planned**.

## 1. Layers

```mermaid
flowchart TB
  subgraph HW["Machine / VirtualBox (ARM64)"]
    CPU[CPU, RAM]
    GOPdev[Display: QemuRamFB]
    USB[USB keyboard + tablet]
    DISK[SATA disk: FAT volume nova.vdi]
  end
  FW["UEFI firmware<br/>boot services: console, GOP, pointer, file protocol, LoadImage/StartImage"]
  subgraph K["Nova kernel  BOOTAA64.EFI"]
    SH["Shell + DOS layer<br/>pipes, batch, PATH lookup"]
    REG["Command registry (cmd.c, modules.c)"]
    FS["RAM file store + disk.c mirror"]
    SVC["Services protocol v2<br/>(run, capture, rescan, gui)"]
    GUI["GUI service<br/>window manager, compositor, pointer/keys router, coroutine tasks"]
    DISP["display.c: mode, nova.ini"]
  end
  subgraph LIB["Libraries linked into programs"]
    LIBC["libs/libc  C + POSIX layer"]
    TUI["libs/tui  text UI"]
    GUICLI["libs/gui  GUI client"]
  end
  subgraph APPS["Programs in /apps (separate .efi files)"]
    A1["nc, edit, nano, cc, run"]
    A2["progman, clock, calc, terminal"]
    A3["doom, realms, winmine"]
    A4["Quine qcc + tests: posixtest, libctest, probe"]
  end
  HW --> FW --> K
  K --> SVC
  LIB --> APPS
  APPS -- "calls back through" --> SVC
  FS <--> DISK
  GUI --> GOPdev
  USB --> FW
```

**Built:** all boxes above. **Rule:** apps are never kernel modules; the GUI is the one service close to the kernel.

## 2. Boot sequence

```mermaid
sequenceDiagram
  participant FW as UEFI firmware
  participant K as efi_main (kernel)
  participant D as disk.c
  participant S as Shell
  FW->>K: start BOOTAA64.EFI
  K->>D: disk_init, disk_load (FAT to RAM store)
  K->>K: fs_seed (default files)
  K->>K: display_apply_saved (nova.ini resolution)
  K->>K: banner (Nova 0.5.N)
  K->>K: modules_init, install services protocol
  K->>S: run autoexec.bat, then shell_loop
```

## 3. Running a program (the single-process model)

```mermaid
sequenceDiagram
  participant U as User
  participant SH as Shell (kernel)
  participant PATH as PATH lookup
  participant P as Program (.efi)
  participant L as libc / services
  U->>SH: type "nano file.txt"
  SH->>PATH: find /apps/nano.efi (cwd, then PATH)
  SH->>P: LoadImage + StartImage (argv, cwd)
  P->>L: crt0 main(argc, argv), fd table
  P->>L: open/read/write, spawn, system
  L->>SH: services protocol: run_command, capture output, rescan
  P-->>SH: return exit code
  SH->>SH: disk_rescan (programs write the FAT directly)
  SH-->>U: [exit 0x0], prompt
```

No real `fork`: `vfork`/`posix_spawn` run the child to completion (see POSIX tiers in `IDEAS.md`).

## 4. Files: RAM store and the FAT volume

```mermaid
flowchart LR
  P1["Programs (libc open/read/write)"] -- UEFI file protocol --> FAT[(FAT volume)]
  SHF["Shell commands (dir, type, copy ...)"] --> RAM["RAM file store (src/fs)"]
  RAM <-- "write-through on save<br/>disk_load at boot" --> FAT
  FAT -- "disk_rescan after a program exits<br/>(fresh handle, SetPosition 0)" --> RAM
```

Lesson recorded in `IDEAS.md`: a UEFI directory handle keeps its position; rescans must restart the read.

## 5. GUI service and clients (v1)

```mermaid
flowchart TB
  IN["Pointer + keyboard (polled)"] --> WM
  subgraph SVC["GUI service (kernel side)"]
    WM["Window manager: frames, move, resize, focus, minimise"]
    Q["Per-window event queues"]
    COMP["Compositor: 640x400 logical to GOP, integer scale"]
    SCHED["Cooperative scheduler: one coroutine task per client, 2 MiB stacks"]
  end
  WM --> Q --> SCHED
  SCHED -- resume until wait_event --> PM[progman]
  SCHED --> CK[clock]
  SCHED --> CA[calc]
  SCHED --> TM[terminal]
  PM -- launch --> SCHED
  PM & CK & CA & TM -- "surface + present(damage)" --> COMP
  COMP --> GOP[Graphics output]
  TM -- run_command / run_console --> SHELL[Shell]
```

**The Rust kernel's GUI service (phase 5C, `rust/nova-kernel/src/gui`)** has the same shape; the platform sits behind a trait so it is host-tested:

```mermaid
flowchart TB
  subgraph K["nova-kernel gui"]
    SVC["service.rs: NovaGui table, session loop, launch, run_console, gui command"]
    WM["wm.rs: windows, z-order, focus, events, compose (nova_gui::Look)"]
    TASK["task.rs: AArch64 coroutines, 2 MiB stacks"]
    ENV["Env trait"]
  end
  SVC --> WM
  SVC --> TASK
  SVC --> ENV
  ENV -- "kenv.rs (UEFI)" --> GFX["display::gfx open/present/pointer/key_poll"]
  ENV -- "kenv.rs" --> RUN["services::run_client -> exec::run_file (StartImage on the task stack)"]
  ENV -. "tests: scripted fake" .-> FAKE["pointer, keys, virtual time, FakeGfx"]
  TASK -- resume until wait_event --> CLIENTS["C and Rust clients"]
```

**Limits today:** a client that never waits freezes the desktop; games (Realms, Doom, Minesweeper) run through
`run_console` and pause every other window; no keyboard close for client windows.
**Planned:** exclusive full-screen surface clients for games, interruptible Terminal commands.

## 5b. Logging (built, VM check pending)

```mermaid
flowchart LR
  subgraph producers
    K["kernel code<br/>klog_info(KF_DISK, ...)"]
    A["programs<br/>nova_log / NLOG_* / syslog"]
    CB["firmware callback<br/>(USB tablet, raised TPL)"]
  end
  A -- "services v4 log_write" --> R
  K --> R
  CB -- "RAM only, klog_atomic" --> R
  R[("ring buffer<br/>1024 x 128 B<br/>{ms, facility, level, text}<br/>oldest overwritten, drop counters")]
  T{{"thresholds<br/>per facility + default (info)<br/>checked before formatting"}} -. filters .-> R
  R --> C["log / dmesg command"]
  R -- "services v4 log_read(cursor)" --> V["logview.efi (text)<br/>logwin.efi (desktop)"]
  R -- "flush at safe points:<br/>after command, program exit, error, log save, shutdown<br/>batched, file threshold (info)" --> F[("/nova.log<br/>rotated to /nova.log.1 at boot")]
  INI[("nova.ini<br/>loglevel= logfile= log.&lt;facility&gt;=")] -. read at boot .-> T
```
Facilities: kernel, disk, fs, exec, shell, display, input, gui, posix, app. Levels: critical, error, warning, info,
debug, verbose. Details: [LOGGING.md](LOGGING.md).

## 6. Where the code lives

```mermaid
flowchart LR
  subgraph src
    kernel["src/kernel: kernel.c, disk.c, display.c, services.c, cmd.c, modules.c, klog.c, logfile.c, logcmd.c"]
    shell["src/shell: dos.c"]
    fs["src/fs: fs.c"]
    gui["src/gui: wm.c, task.c, gfx.c"]
  end
  subgraph libs
    libc["libs/libc (+ nova/uefi.h, nova/services.h, nova/gui.h)"]
    tui["libs/tui"]
    lm["libs/logmodel"]
    guic["libs/gui"]
  end
  subgraph progs["Programs"]
    apps["apps/: cc, edit, nc, logview, logwin, progman, clock, calc, terminal"]
    examples["examples/: hello, probe, libctest, posixtest"]
    games["games/: realms, minesweeper"]
    ports["ports/: doom"]
    quinedir["quine/: self-hosting C compiler"]
  end
  tests["tests/: host harnesses with fake console/disk/screen"]
  libs --> progs
  kernel --- gui
  kernel --- shell --- fs
  tests -. exercise .-> kernel & libs & progs
```

## 7. Target direction (planned, not built)

```mermaid
flowchart TB
  K2["Kernel core: memory, tasks, services"]
  T["Cooperative threads + sync primitives<br/>(Pintos-inspired: control block, own stack, semaphore/lock/condvar)"]
  P2["POSIX Tier 2: pthreads, signals at yield points, alarm, blocking select/poll"]
  P3["POSIX Tier 3: sh + core utilities as programs"]
  G["GUI service v2: exclusive surfaces, windowed apps incl. games"]
  C["Own software text console at any resolution (built in Rust: nova-tui, see section 8)"]
  K2 --> T --> P2 --> P3
  T --> G
  G --> C
```

## 8. Rust crates and the software console (step 2, host-tested; VM check pending)

```mermaid
flowchart TB
  subgraph prog["rnc.efi (apps/rnc)"]
    core["rnc-core: panels, viewer, copy/move/delete<br/>generic over Console, Fs, Spawn"]
  end
  tui["nova-tui: Console (cell grid, shadow grid, colours, keys)"]
  fsa["nova-fs: Fs and Spawn traits, path helpers"]
  rt["nova-rt: entry, allocator, print!, UefiFs, UefiSpawn"]
  sys["nova-sys: UEFI + services protocol structs"]
  gop[("GOP framebuffer<br/>Blt of changed cells")]
  conin[("ConIn: ReadKeyStroke")]
  sfs[("Simple File System<br/>fresh handle per listing")]
  svc[("Nova services:<br/>spawn, run_command, disk_rescan")]
  core --> tui & fsa
  tui -->|"UefiPlatform"| rt
  rt --> fsa
  rt --> sys
  tui -.->|"Platform trait"| gop & conin
  rt --> sfs & svc
  host["host tests: MemPlatform (fake screen, scripted keys) + StdFs (real temp dirs)"]
  host -.-> core
  subgraph eds["redit.efi, rnano.efi (apps/redit)"]
    ecore["redit-core: buffer, undo log, search, files<br/>one core, two key styles"]
  end
  subgraph lv["rlogview.efi (apps/rlogview)"]
    lcore["rlogview-core: model, filters, search<br/>generic over Console and LogSource"]
  end
  ecore --> tui & fsa
  lcore --> tui
  rt -->|"nova_rt::log: services v4 log_read, log_clear"| svc
  lcore -.->|"LogSource"| rt
```

Phase 3B adds `rcc-core` (MiniC compiler + VM behind a `Host` trait: console, colours, keys; files via `Fs`), `rsystest-core`
(conformance checks over `Sys` = the services protocol and `Fs`), `rdiag-core` (the lines of `rprobe`/`rgopmodes`), and in
`nova-rt` the `svc` (safe services calls) and `devices` (GOP modes, USB IO, pointer protocols) modules. The `rcc`/`rrun`
programs print through the firmware console (not the software console) like the C ones did.
Phase 3A adds the editors and the log viewer on the same layers: `redit-core` talks to files through `Fs` only, `rlogview-core`
reads the kernel log through the `LogSource` trait (the app implements it with `nova_rt::log`, the tests with a fake kernel).
The console's cells are 6x9 font units (one unit of line leading) and the grid is centred in the framebuffer.

`Console` keeps the characters it wants on screen and the characters it last drew; `flush` renders only the changed runs of
cells into pixel buffers and Blts them, so the file manager fills a 1920x1200 or 4K screen without a full-screen redraw per
key. Child programs (the editor, `.efi` files) get the screen back through `suspend()` and the grid is repainted after
`resume()`. Details in [TUI.md](TUI.md).

## 9. The Rust kernel `nova-kernel` (phase 4 skeleton, host-tested; VM check pending)

```mermaid
flowchart TB
  subgraph krn["nova-kernel.efi (rust/nova-kernel)"]
    boot["boot: init order of kernel.c"]
    shell["shell + cmd registry + builtins<br/>line editor, history"]
    dos["dos (home: pipes, batch, DOS commands)<br/>+ shell session: cwd, env, status"]
    exec["exec: PATH lookup, LoadImage/StartImage, capture"]
    svc["services v4 table (one file)"]
    klog["klog ring + logfile sink + log command"]
    con["console: puts, colours, keys, capture proxy"]
    store["store (home: RAM store, rescan) + disk (firmware volume)"]
    gui["gui (home: window service)"]
    disp["display (modes, mode cmd, saved resolution) + display::gfx (scale, present, pointer) + tablet (USB IO)"]
  end
  fw["UEFI firmware"]
  progs["programs in /apps (C and Rust)"]
  boot --> shell & svc & klog & store & disp
  shell --> dos & exec & klog
  exec --> con
  svc --> dos & exec & klog & disp & gui
  shell --> con
  con & store & disp --> fw
  progs -- "services protocol, same GUID as the C kernel" --> svc
  exec -- "StartImage" --> progs
```
The store mirrors the boot volume (phase 5B):

```mermaid
flowchart LR
  cmd["DOS commands (cx.fs: StoreFs)"] --> ram["store::STORE (RAM entries)"]
  ram -- "write-through on close / mkdir / delete" --> be["disk::VolBackend"]
  be -- "RawVolume: fresh handle per directory" --> fw["firmware FAT volume"]
  prog["programs (UEFI file protocol)"] -- "write behind the kernel's back" --> fw
  fw -- "rescan after every program + disk_rescan" --> be
  be -- "load / rescan: add, reload, forget" --> ram
```
Pure modules are host-tested (including `store` and the mirror logic of `disk`, against a fake volume that keeps directory
handle positions); `console`, the firmware half of `disk`, `boot`, and the firmware halves of `exec`, `tablet`, `display`, `services`
need the VM. Module owners, global state and call rules: [KERNEL.md](KERNEL.md).
### Rust games (phase 3D, host-tested; VM check pending)

```mermaid
flowchart TB
  subgraph progs["rrealms.efi / rwinmine.efi"]
    rc["realms-core: game, AI, renderer, UI<br/>(Platform trait)"]
    wc["winmine-core: board, renderer, menus, dialogs<br/>(Platform trait, Fs for winmine.ini)"]
  end
  ng["nova-game: GameHw (scale + centre, keys, pointer, timer)"]
  rt2["nova-rt (UefiFs, services())"]
  gop2[("GOP Blt, integer scale")]
  tab[("services v3 pointer<br/>kernel USB tablet 0..32767")]
  fw[("firmware absolute / simple pointer<br/>(fallback)")]
  rc & wc -.->|"Platform"| ng
  wc --> rt2
  ng --> gop2 & tab & fw
  host2["host tests: scripted Platform, StdFs temp dir;<br/>C game results and frame hashes as oracle"]
  host2 -.-> rc & wc
```

## 9. Rust GUI clients (phase 3C, host-tested; VM check pending)

```mermaid
flowchart TB
  subgraph progs["programs (apps/r*, one .efi each)"]
    rclock["rclock"] ~~~ rcalc["rcalc"] ~~~ rterm["rterminal"] ~~~ rlog["rlogwin"] ~~~ rpm["rprogman"]
  end
  clients["nova-clients: Clock, Calc, Terminal, LogWin + LogModel, ProgMan + ini<br/>generic over Gui, Host, LogSource (trait Client: event, tick, draw, run loop)"]
  gui["nova-gui: Gui / Host / LogSource traits, Event enum,<br/>Surface (clipped primitives, 5x7 text) + Look (Win 3.1 widgets, icons, frames)"]
  font["nova-tui font table (shared, not copied)"]
  sys["nova-sys::gui: NovaGui table, events, surfaces, services v4 log record (checked against gui.h)"]
  uefi["nova-gui::uefi: UefiGui, UefiHost, UefiLog (all unsafe here)"]
  svc[("kernel GUI service (still C, src/gui/wm.c)<br/>windows, surfaces, events, launch, run_console")]
  fake["host tests: FakeGui (real pixel buffers, event queue, virtual clock), FakeHost, FakeLog"]
  progs --> clients --> gui
  gui --> font
  gui --> sys
  uefi --> sys
  progs -->|"UefiGui::connect()"| uefi
  uefi --> svc
  fake -.-> clients
  ch[("tests/reference: C clients' pixel hashes (apps/*.c + gfx.c)")] -.->|"same pixels"| clients
```

The service is unchanged: a Rust client is a drop-in for its C twin (`rclock` for `clock`...). Program Manager resolves `@clock`
to `/apps/clock`; a `[Launch]` group in `/progman.ini` (`clock=rclock`) points the names at the Rust programs.

## How to iterate on this file
- Edit the Mermaid block directly; preview on GitHub or in any Mermaid-aware Markdown viewer.
- Keep one diagram per question ("what are the layers", "what happens at boot", ...). Add a new section rather than
  growing a diagram until it is unreadable.
- Mark each diagram **built** or **planned**. When something ships, move it from section 7 into the relevant diagram.
