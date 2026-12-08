# Nova architecture (diagrams)

Living diagrams, written in Mermaid so they render on GitHub and are easy to edit. Change a diagram in the same
commit as the design change it shows. Text rules and the roadmap are in `DIRECTIONS.md`; concepts and ideas in
`IDEAS.md`. Each diagram says what is **built** and what is **planned**.

## 1. Layers

```mermaid
flowchart TB
  subgraph HW["Machine / UTM (QEMU, ARM64)"]
    CPU[CPU, RAM]
    GOPdev[Display: virtio-gpu]
    USB[USB keyboard + tablet]
    DISK[VirtIO disk: FAT volume]
    NIC[virtio-net NIC]
  end
  FW["UEFI firmware<br/>boot services: console, GOP, pointer, file protocol, LoadImage/StartImage"]
  subgraph K["Rust kernel nova-kernel.efi = BOOTAA64.EFI (kernel)"]
    SH["Shell (nova-sh)<br/>pipes, scripts, PATH lookup"]
    REG["Command registry (cmd, builtins)"]
    FS["RAM file store + disk mirror"]
    SVC["Services protocol v9<br/>(run, capture, rescan, gui, log, pointer, cores,<br/>resident services + idle hooks)"]
    GUI["GUI service<br/>window manager, compositor, pointer/keys router, coroutine tasks"]
    DISP["display: mode, /etc/nova.ini"]
    TXT["textcon: own ConOut on the nova-tui grid<br/>interrupt: Ctrl-C<br/>registry: named services (resident desktop)"]
  end
  subgraph LIB["Runtime libraries (Rust crates, no third-party code)"]
    RT["nova-sys + nova-rt<br/>UEFI/services bindings, entry, allocator"]
    NET["nova-net  Ethernet, ARP, IPv4, ICMP, UDP, TCP client,<br/>DHCP, DNS, SNTP, HTTP, TLS 1.3/1.2 + crypto<br/>over the firmware's Simple Network Protocol"]
    TUI["nova-tui  software text console"]
    GUICLI["nova-gui + nova-clients  GUI client library and desktop clients"]
    LIBC["libs/libc  C + POSIX layer (C programs only: Doom)"]
  end
  subgraph APPS["Programs in /bin (separate .efi files)"]
    A1["Rust: edit, nano, logview, man (the manual)"]
    A2["Rust: files, clock, calc, terminal, logwin, activity, code"]
    A3["Rust: realms, winmine, hello, probe, gopmodes, systest, net<br/>ping, ifconfig, arp, netstat, host, traceroute,<br/>ntpdate, wget, nc, httpd<br/>C/C++ ports: doom, diablo (ports/)"]
    NETD["netd: the network service, resident<br/>(device, address, ARP cache; answers while idle)"]
    A4["nrc: the Rust-subset compiler (/bin/nrc.efi) and the programs it builds"]
  end
  HW --> FW --> K
  K --> SVC
  RT & TUI & GUICLI & NET --> APPS
  LIBC --> A3
  APPS -- "calls back through" --> SVC
  FS <--> DISK
  GUI --> GOPdev
  NET --> NETD
  A3 -- "service_lookup net" --> NETD
  SVC -- "idle hooks: while the kernel waits,<br/>and from the timer inside a computing program" --> NETD
  NETD -. "frames via the firmware (SNP)" .-> NIC
  USB --> FW
```

**Built:** all boxes above. **Rule:** apps are never kernel modules; the GUI is the one service close to the kernel.
Everything except the ports (Doom, Diablo: third-party C/C++) is Rust, including nrc (the self-hosting compiler for a Rust subset); there is no C kernel.

## 2. Boot sequence

```mermaid
sequenceDiagram
  participant FW as UEFI firmware
  participant K as efi_main (Rust kernel)
  participant D as disk
  participant S as Shell
  FW->>K: start BOOTAA64.EFI
  K->>D: disk init, store::load (FAT to RAM store)
  K->>K: seed default files
  K->>K: display::apply_saved (/etc/nova.ini resolution)
  K->>K: banner (Nova 0.7.N)
  K->>K: register commands, install services protocol
  K->>S: run /etc/autoexec.bat, startup=, then the shell loop
```

## 3. Running a program (the single-process model)

```mermaid
sequenceDiagram
  participant U as User
  participant SH as Shell (kernel)
  participant PATH as PATH lookup
  participant P as Program (.efi)
  participant L as runtime (nova-rt) / services
  U->>SH: type "nano file.txt"
  SH->>PATH: find /bin/nano.efi (cwd, then PATH)
  SH->>P: LoadImage + StartImage (argv, cwd)
  P->>L: entry macro: argv, heap
  P->>L: open/read/write, spawn, run_command
  L->>SH: services protocol: run_command, capture output, rescan
  P-->>SH: return exit code
  SH->>SH: rescan (programs write the FAT directly)
  SH-->>U: [exit 0x0], prompt
```

No real `fork`: `spawn` (and `vfork`/`posix_spawn` in C programs) runs the child to completion (see POSIX tiers in `IDEAS.md`).

## 4. Files: RAM store and the FAT volume

```mermaid
flowchart LR
  P1["Programs (nova-rt fs / libc open/read/write)"] -- UEFI file protocol --> FAT[(FAT volume)]
  SHF["Shell commands (dir, type, copy ...)"] --> RAM["RAM file store (nova-kernel store)"]
  RAM <-- "write-through on save<br/>load at boot" --> FAT
  FAT -- "rescan after a program exits<br/>(fresh handle, SetPosition 0)" --> RAM
```

Lesson recorded in `IDEAS.md`: a UEFI directory handle keeps its position; rescans must restart the read.

## 5. GUI service and clients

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
  SCHED -- resume until wait_event --> FL[files]
  SCHED --> CK[clock]
  SCHED --> CA[calc]
  SCHED --> TM[terminal]
  FL -- launch --> SCHED
  PM & CK & CA & TM -- "surface + present(damage)" --> COMP
  COMP --> GOP[Graphics output]
  TM -- run_command / run_console --> SHELL[Shell]
```

The service is the `nova-wm` crate (`libs/nova-wm`; kernel glue in `kernel/src/gui`); the platform sits behind a trait so it is host-tested:

```mermaid
flowchart TB
  subgraph K["nova-kernel gui"]
    SVC["service.rs: NovaGui table, session loop, launch, run_console, gui command"]
    WM["wm.rs: windows, z-order, focus, events, compose (nova_gui::Look)"]
    TASK["nova-kbase task.rs: AArch64 coroutines, 2 MiB stacks"]
    BR["bridge.rs: host clipboard protocol (chunks + CRC + acks)"]
    ENV["Env trait"]
  end
  SVC --> WM
  SVC --> BR
  SVC --> TASK
  SVC --> ENV
  ENV -- "kenv.rs (UEFI)" --> GFX["display::gfx open/present/pointer/key_poll"]
  ENV -- "kenv.rs" --> RUN["services::run_client -> exec::run_file (StartImage on the task stack)"]
  ENV -- "host_read/host_write" --> UART["UEFI SerialIo (VM UART) <-> unix socket <-> scripts/vmclip.py on the Mac"]
  ENV -. "tests: scripted fake" .-> FAKE["pointer, keys, virtual time, FakeGfx"]
  TASK -- resume until wait_event --> CLIENTS["clients (Rust)"]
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
  R -- "flush at safe points:<br/>after command, program exit, error, log save, shutdown<br/>batched, file threshold (info)" --> F[("/var/log/nova.log<br/>rotated to /var/log/nova.log.1 at boot")]
  INI[("/etc/nova.ini<br/>loglevel= logfile= log.&lt;facility&gt;=")] -. read at boot .-> T
```
Facilities: kernel, disk, fs, exec, shell, display, input, gui, posix, app. Levels: critical, error, warning, info,
debug, verbose. Details: [LOGGING.md](LOGGING.md).

## 6. Where the code lives

```mermaid
flowchart LR
  subgraph rust["Rust cargo workspace (repo root)"]
    kernel["kernel/ (nova-kernel): boot, shell/dos, store, disk, display, gui service, services, klog"]
    base["libs/: nova-sys, nova-rt, nova-fs, nova-tui, nova-gui, nova-game, nova-net"]
    cores["edit-core, logview-core, man-core, diag-core, systest-core, realms-core, winmine-core, nova-clients"]
    apps["apps/ and games/: edit nano code logview man probe gopmodes net netd netutils coreutils hello systest files clock calc terminal logwin activity desktop cores crash sertx realms winmine"]
  end
  subgraph C["what stays C"]
    libc["libs/libc (+ nova/services.h, gui.h, ...: the C definition of the protocol)"]
    ports["ports/doom"]
    nrcdir["tools/nrc/: self-hosting Rust-subset compiler"]
  end
  tests["tests/cases: shared golden files; libs/libc/tests: libc host tests"]
  base --> cores --> apps
  base --> kernel
  libc --> ports
  tests -. oracle .-> rust
  libc -. "header = protocol definition, tested" .-> base
```

## 7. Target direction (planned, not built)

```mermaid
flowchart TB
  K2["Kernel core: memory, tasks, services"]
  T["Cooperative threads + sync primitives<br/>(Pintos-inspired: control block, own stack, semaphore/lock/condvar)"]
  P2["POSIX Tier 2: pthreads, signals at yield points, alarm, blocking select/poll"]
  P3["POSIX Tier 3: sh + core utilities as programs"]
  G["GUI service v2: exclusive surfaces, windowed apps incl. games"]
  K2 --> T --> P2 --> P3
  T --> G
```

## 8. Rust crates and the software console

```mermaid
flowchart TB
  subgraph prog["edit.efi (apps/edit)"]
    core["edit-core: the editor<br/>generic over Console, Fs"]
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
  subgraph eds["edit.efi, nano.efi (apps/edit)"]
    ecore["edit-core: buffer, undo log, search, files<br/>one core, two key styles"]
  end
  subgraph lv["logview.efi (apps/logview)"]
    lcore["logview-core: model, filters, search<br/>generic over Console and LogSource"]
  end
  ecore --> tui & fsa
  lcore --> tui
  rt -->|"nova_rt::log: services v4 log_read, log_clear"| svc
  lcore -.->|"LogSource"| rt
```

Phase 3B adds `cc-core` (MiniC compiler + VM behind a `Host` trait: console, colours, keys; files via `Fs`), `systest-core`
(conformance checks over `Sys` = the services protocol and `Fs`), `diag-core` (the lines of `probe`/`gopmodes`), and in
`nova-rt` the `svc` (safe services calls) and `devices` (GOP modes, USB IO, pointer protocols) modules. The `cc`/`run`
programs print through the firmware console (not the software console), as the C ones did.
Phase 3A adds the editors and the log viewer on the same layers: `edit-core` talks to files through `Fs` only, `logview-core`
reads the kernel log through the `LogSource` trait (the app implements it with `nova_rt::log`, the tests with a fake kernel).
The console's cells are 6x9 font units (one unit of line leading) and the grid is centred in the framebuffer.

`Console` keeps the characters it wants on screen and the characters it last drew; `flush` renders only the changed runs of
cells into pixel buffers and Blts them, so the file manager fills a 1920x1200 or 4K screen without a full-screen redraw per
key. Child programs (the editor, `.efi` files) get the screen back through `suspend()` and the grid is repainted after
`resume()`. Details in [TUI.md](TUI.md).

## 9. The Rust kernel `nova-kernel`

```mermaid
flowchart TB
  subgraph krn["nova-kernel.efi (kernel)"]
    boot["boot: init order"]
    shell["shell + cmd registry + builtins<br/>line editor, history"]
    dos["dos (home: pipes, batch, DOS commands)<br/>+ shell session: cwd, env, status"]
    exec["exec: PATH lookup, LoadImage/StartImage, capture"]
    svc["services table, version 9 (one file)"]
    klog["klog ring + logfile sink + log command"]
    con["console: puts, colours, keys, capture proxy"]
    store["store (home: RAM store, rescan) + disk (firmware volume)"]
    gui["gui (home: window service)"]
    disp["display (modes, mode cmd, saved resolution) + display::gfx (scale, present, pointer) + tablet (USB IO)"]
  end
  fw["UEFI firmware"]
  progs["programs in /bin (Rust; Doom, Diablo ports)"]
  boot --> shell & svc & klog & store & disp
  shell --> dos & exec & klog
  exec --> con
  svc --> dos & exec & klog & disp & gui
  shell --> con
  con & store & disp --> fw
  progs -- "services protocol (header: libs/libc/include/nova/services.h)" --> svc
  exec -- "StartImage" --> progs
```
The store mirrors the boot volume:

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
### Games (Rust)

```mermaid
flowchart TB
  subgraph progs["realms.efi / winmine.efi"]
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
  host2["host tests: scripted Platform, StdFs temp dir;<br/>recorded results and frame hashes of the former C games as oracle"]
  host2 -.-> rc & wc
```

## 10. GUI clients

```mermaid
flowchart TB
  subgraph progs["programs (apps/*, one .efi each)"]
    clock["clock"] ~~~ calc["calc"] ~~~ rterm["terminal"] ~~~ rlog["logwin"] ~~~ rfl["files"]
  end
  clients["nova-clients: Clock, Calc, Terminal, LogWin + LogModel, Files, Activity + ini<br/>generic over Gui, Host, LogSource (trait Client: event, tick, draw, run loop)"]
  gui["nova-gui: Gui / Host / LogSource traits, Event enum,<br/>Surface (clipped primitives, 5x7 text) + Look (Windows 2000 style widgets, icons, frames)"]
  font["nova-tui font table (shared, not copied)"]
  sys["nova-sys::gui: NovaGui table, events, surfaces, services log record (checked against gui.h)"]
  uefi["nova-gui::uefi: UefiGui, UefiHost, UefiLog (all unsafe here)"]
  svc[("kernel GUI service (nova-kernel gui)<br/>windows, surfaces, events, launch, run_console")]
  fake["host tests: FakeGui (real pixel buffers, event queue, virtual clock), FakeHost, FakeLog"]
  progs --> clients --> gui
  gui --> font
  gui --> sys
  uefi --> sys
  progs -->|"UefiGui::connect()"| uefi
  uefi --> svc
  fake -.-> clients
  ch[("tests/reference/pixel_hashes.txt: pixel hashes of the former C clients")] -.->|"same pixels"| clients
```

The desktop resolves `@clock` to `/bin/clock` (the Nova menu's `@name` entries); other names run as programs.

## 11. Other cores (built)

```mermaid
sequenceDiagram
  participant P as Program (core 0)
  participant K as Kernel smp (core 0)
  participant C as Core 1
  P->>K: job_start(function, argument, parts)
  K->>C: PSCI CPU_ON if it is off (shares core 0's page tables)
  par
    P->>P: takes pieces of work itself
  and
    C->>C: takes a part, runs function(argument, part)
  end
  loop until not 0
    P->>K: job_poll
  end
  C->>C: idle for 5 ms: PSCI CPU_OFF
```
A fault on core 1 fails the job and switches that core off. Ctrl-C or a crash of the program cancels its job and waits for
the running part before the program is unloaded.

## How to iterate on this file
- Edit the Mermaid block directly; preview on GitHub or in any Mermaid-aware Markdown viewer.
- Keep one diagram per question ("what are the layers", "what happens at boot", ...). Add a new section rather than
  growing a diagram until it is unreadable.
- Mark each diagram **built** or **planned**. When something ships, move it from section 7 into the relevant diagram.

## Kernel and desktop

```mermaid
flowchart LR
  K["nova-kernel<br/>shell, disk, display, input, log"]
  D["/bin/desktop<br/>nova-wm: windows, compositor, client tasks"]
  C["client programs"]
  K -- "gui command loads it" --> D
  D -- "nova_sys::desktop::Host hooks" --> K
  D -- "publishes the window table" --> K
  K -- "Services.gui" --> C
  C -- "window calls" --> D
```

Where older diagrams show the window system inside the kernel, this one is current.
