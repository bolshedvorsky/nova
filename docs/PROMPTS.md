# Prompt log

Every request the owner has issued to build Nova, in order. The **number of rows in this table is the prompt count** that
is stamped into the version (`Nova <base>.<prompts>`, e.g. `0.5.42`), shown by the boot banner, `ver` and `about`, so a
running system tells you how many prompts it took to get there. Claude appends one row per new request and commits it
with the work. (Early numbering was reconstructed from the conversation and may be off by one or two.)

Columns: `#` | what was asked | delivered in (commits or notes).

| # | Prompt | Delivered |
|---|---|---|
| 1 | Make a simple command-line OS that boots in VirtualBox on the Mac | 303fa97 (UEFI arm64 kernel, shell) |
| 2 | Include a simple compiler so C programs can be written on it | 303fa97 (MiniC compiler + VM) |
| 3 | Save files to disk | 303fa97 (FAT-backed persistence) |
| 4 | A Norton-Commander-style program | 303fa97, 293896f (`nc`, later two panels) |
| 5 | How can I test it? | answered; later docs/TESTING.md (74e5b64) |
| 6 | Helper tools like MS-DOS had | 303fa97 (dir, type, copy, find, sort, pipes, batch, ...) |
| 7 | Plugin/submodule kernel architecture; merge commands into the kernel | 303fa97 (command registry + modules) |
| 8 | Make a git repo to commit versions | 303fa97 |
| 9 | Do the next steps (strings/pointers, directories) | 828284f, 293896f |
| 10 | Commit intermediate results when they pass | working rule, all later commits |
| 11 | Organise sources into directories by key systems | 77d0ddc |
| 12 | Fix bugs and start solving limits | 9f55b91, 864ad27 |
| 13 | Support struct and printf in the compiler | 4a99321 |
| 14 | How can I test these changes? | answered; TESTING.md |
| 15 | "Keyboard failure": I can't type | 4cec98e (USB keyboard in the VM) |
| 16 | Add an option to execute programs | 0b9123d, 8eec6ec (`exec`, native .efi programs) |
| 17 | Run Doom as one of the programs | 55aa9e0 |
| 18 | Add a text editor | 7335041 (`edit`) |
| 19 | Windows 3.11-style graphical interface (mouse + keyboard) | 41f884a (Program Manager) |
| 20 | Rename MiniOS to something... | asked |
| 21 | ...cooler? | asked |
| 22 | Any other, better name options? | options listed |
| 23 | Port the Quine compiler (/Users/Sergey/Repositories/Compiler) | ports/quine (merged a3ef4b3) |
| 24 | Propose 15 different names | list given |
| 25 | Rename to Nova; finish off the compiler | 599c2c9, Quine merge a3ef4b3, on-Nova compile verified |
| 26 | Make the C library reusable (Doom and other programs) | 5d8244a (libs/libc), 057d05d (sqrt fix) |
| 27 | Finish Windows 3.11 support; use agents in parallel | 41f884a; agents for libc, Quine, Realms |
| 28 | Can we port Warcraft I? | answered: original game "Nova Realms" instead |
| 29 | Do option A (original Warcraft-style game) first | 69bc8d8 (Nova Realms) |
| 30 | Add a nano-like editor | 02499b8 (`nano`, undo/redo) |
| 31 | Let's carry on (resume interrupted agents) | agents resumed and merged |
| 32 | What about Warcraft? Are you porting it? | status given (host-tested, VM pending) |
| 33 | Implement all required POSIX features | scoped into tiers; docs/DIRECTIONS.md |
| 34 | Start with Tier 1 and progress toward full POSIX | cf2ba9b, 9064ab5 (services protocol, fd layer, process emulation, rescan fix); verified on the VM |
| 35 | Keep committing changes as we go | working rule |
| 36 | Treat nc, Doom, Quine... as separate programs, no exceptions | docs/DIRECTIONS.md principle 1 |
| 37 | Keep high-level documentation about our directions | b043df5 (docs/DIRECTIONS.md) |
| 38 | Is Windows 3.11 done? | status given |
| 39 | Add Minesweeper for the Windows 3.11 desktop | a33b35c (games/minesweeper, `apps/winmine`, desktop Games group) |
| 40 | The GUI must be a system service, close to the kernel, not an app | 132d54d |
| 41 | How can I test? Just boot the system and check everything | 74e5b64 (`make everything`, docs/TESTING.md) |
| 42 | Build the number of prompts into the versioning | this change (docs/PROMPTS.md, version stamp) |
| 43 | Resizing the VM window / full screen does not resize the content | `mode` command (display module): choose and save the screen resolution; docs/TESTING.md |
| 44 | Carry on with all unfinished tasks | VM checks of Doom/Realms, then POSIX Tier 1 merge and app migration (in progress) |
| 45 | Make sure there is a terminal app that can run all the console commands | Command Prompt verified; windowed Terminal planned (needs services protocol) |
| 46 | Let's carry on | edit/nano/nc migrated to /apps (merged, VM-checked); cc migration and GUI service next |
| 47 | Review the Pintos reference guide (appendix A) for concepts useful to Nova | Assessment added to docs/DIRECTIONS.md ("Ideas from Pintos") |
| 48 | Maintain a reference doc with ideas and future actions; document key concepts | docs/IDEAS.md (key concepts + idea backlog), linked from README and DIRECTIONS |
| 49 | Wrap up the GUI layer before adding more features; I want to test it myself | GUI service v1 (windows, event queues, coroutine tasks), progman/clock/calc/terminal as /apps clients; awaiting owner test |
| 50 | I can't use the mouse, it doesn't move | probe.efi rewritten to enumerate every pointer device and count events; investigating |
| 51 | Capture and document screenshots for each major iteration | scripts/capture.sh, scripts/tour.sh, docs/HISTORY.md, docs/screenshots/ |
| 52 | Document the architecture in diagrams, to keep iterating | docs/ARCHITECTURE.md (Mermaid diagrams) |
| 53 | Created the GitHub repo bolshedvorsky/nova so changes can be pushed | origin added, main pushed |
| 54 | Track `.claude` where useful and add a CLAUDE.md with instructions | .gitignore narrowed to .claude/worktrees and settings.local.json; CLAUDE.md |
| 55 | I tried to use the mouse, it doesn't work | root cause: firmware has no driver for the non-boot USB tablet; kernel reads it via EFI_USB_IO; verified by injecting mouse input from macOS (tools/mouse.c, scripts/mouse.sh) |
| 56 | Minesweeper lost the mouse; make sure all apps can use the mouse in gui mode | kernel serves the tablet to programs via services v3 `pointer` (nova/pointer.h); Minesweeper and Realms use it; verified in Minesweeper on the VM |
| 57 | Add logging to the operating system so I can explore it myself | logging subsystem (agent running) |
| 58 | Usual log levels (critical, error, debug, verbose...) for various logs | per-facility levels (agent running) |
| 59 | Be able to see the logs in a log console | log viewer programs (agent running) |
| 60 | Can't exit Minesweeper / close window; exit should return straight to the desktop | close box click and Esc quit the game; desktop skips "Press any key" after full-screen games (winmine, realms, doom) |
| 61 | The file manager also needs to use the full screen when active | software text console in libs/tui (planned) |
| 62 | Happy with the overall state; rewrite everything in Rust (offered to install the compiler) | Rust migration plan (docs/RUST.md) |
| 63 | Before converting, mark this state as v1 in GitHub releases to preserve it | tag v1 + release https://github.com/bolshedvorsky/nova/releases/tag/v1 (binaries zip + checksums) |
| 64 | I installed Rust (`. $HOME/.cargo/env`) | rustc 1.100.1 + target aarch64-unknown-uefi; step 1 of docs/RUST.md started |
| 65 | Update the repo README: shorter, high-level overview with links, details moved into documentation | README 338 -> 44 lines; details in docs/USING, PROGRAMMING, GAMES, DEVELOPMENT |
| 66 | Remove mentions of the Quine port: it is our own program, the two projects are merged | ports/quine moved to quine/; wording fixed in README, docs, Makefile, scripts (this log keeps the original words) |
| 67 | Wrap up ongoing work and complete the Rust migration | phase plan in docs/RUST.md; step 2 agent running, phases 3-6 queued; logging verified on the VM |
| 68 | Update the Realms program and add more features so it plays like the classic 1994 RTS | Realms tech tree: lumber mill (lumber drop-off, arrow upgrades), blacksmith (weapon/armor upgrades), stables, church; knights, catapults (splash, double damage to buildings), clerics (heal with mana); peasant repair; AI climbs the tree; 129 sim checks + UI shots |
| 69 | Let's carry on building the game | (continued the same work) |
| 68 | Focus on rewriting everything to Rust | phases 3A-3D merged; phase 4 kernel skeleton and Realms sync running; verified rsystest 175/175, rrun, redit/rnano save, rlogview, rgopmodes on the VM |
| 69 | Is there a way to simulate mouse movement in the VM so I can use my Mac meanwhile? | scripts/vmmouse.py: events injected through VirtualBox's API, Mac cursor untouched |
| 70 | Make sure the GUI loads when someone runs `make run` | nova.ini `startup=` key run by the kernel after boot; make-disk.sh adds `startup=gui` if absent; verified on the VM (boots into Program Manager) |
| 71 | Make sure there are tests for all questions and directions I ask, to prevent regressions | requirements traceability + VM regression suite (agent) |
| 72 | Happy with state; asked to finish; stop the regression suite (future direction), focus on completing the Rust migration | regression-suite work kept on a branch; Rust kernel verified on the VM; phase 6 swap done (all-Rust) |
| 73 | (merged into 72: finish the tasks) | - |
| 74 | No commits or pushes during workdays Mon-Fri 08:30-18:30; accumulate changes in local stashes and commit in the evenings | rule in CLAUDE.md and agent memory; nothing committed during the window |
| 75 | Review the codebase; remove dead C code and leftovers (Quine to be deprecated soon) | removed tools/mouse.c, stale tour.sh posixtest/libctest steps, dead Makefile examples rule; libc modules unused by Doom listed for decision |
| 76 | Restructure the top level: remove rust/, replace it with higher-level systems (chose the by-layer layout) | kernel/, libs/, apps/, games/, ports/, tools/; workspace at the root |
| 77 | Is the examples folder needed, should it be a test? | examples/ folded into tools/quine/demo |
| 78 | Doom resources are spread out, should it all be inside ports? | ports/doom holds fetch.sh, doomgeneric/ and assets/ |
| 79 | Is a top-level tests folder needed, can tests live closer to the source? | libc host tests moved to libs/libc/tests; tests/cases stays (golden files shared by many crates) |
| 80 | Carry on with the highest-priority kernel features | cooperative kernel threads (`kernel/src/thread.rs`: control block, own stack, faked first frame, stack canary) with semaphore, lock and condition variable; 7 host tests |
| 81 | Capture screenshots and commit (explicitly overriding the weekday no-commit window for this commit) | boot screenshot of the Program Manager desktop on the new kernel; stale VirtualBox disk registration (old `os/` path) cleared |
| 82 | Should the GUI live outside the kernel as a standalone process, the kernel only providing support and hooks? | answered yes, in steps: extract `nova-wm` crate, move tasks onto threads, separate resident driver image + service registry |
| 83 | Do these steps (the GUI extraction) | step 1 done: `libs/nova-kbase` (Global, coroutines, threads) and `libs/nova-wm` (window manager, service table, session loop, `Env` seam with log hooks); kernel `gui` is glue; `make test` 298 OK, golden files untouched; VM: desktop + Clock window verified. Steps 2-3 (tasks on threads, resident image + registry) open |
| 84 | (queued while working) let's modernise the GUI so it looks more like a modern window manager | added to the idea backlog; style to be chosen |
| 85 | Add to future ideas: replace `nc` with a GUI file manager | idea backlog (GUI file manager) |
| 86 | Modern UI as a blend, maybe like something from Linux (and commit the GUI split, last commit before the window) | GNOME-like `Modern` theme slice 1 (see IDEAS.md); classic look and all golden files untouched; 304 tests; frames verified on the VM, Program Manager chrome still classic |
| 87 | Do the font and resolution work, then step 2 of the GUI split | modern desktop at screen/2 (960x600) with a runtime desktop size, original proportional anti-aliased stroke font (`uifont`), theme passed to client programs via `NovaGui.theme`; VM verified; step 2 follows |
| 88 | Add a bit more contrast to the UI, it is too white | chrome, header bars, buttons and content areas darkened in two steps |
| 89 | Use a bluer colour | slate-blue palette and a stronger blue accent |
| 90 | Make the main colour a darker blue | accent `0x1B4F9E`, secondary blue darker |
| 91 | More like Windows 2000 | queued: a Win2000-style theme (grey 3D chrome, gradient title bars, teal desktop) |
| 92 | Move to a desktop-style program manager with folders on the desktop for these windows | queued: desktop shell with icons/folders instead of group windows |
| 93 | Update the UI so it better matches Windows 2000 | `Win2k` theme: 3D grey chrome, gradient title bars, small raised title buttons, teal desktop |
| 94 | It should replace modern | the slate-blue Modern theme removed; `modern` is an alias of Win2k |
| 95 | No Start menu for now, taskbar at the top; instead a menu with the Nova icon that behaves like a start menu | top taskbar with a Nova menu button, window buttons, work area below it; VM verified (Nova menu > Calculator) |
| 96 | No explicit program manager any more (taskbar + Nova menu replace it); a file manager is needed to navigate the file system | Program Manager removed; GUI file manager `Files` (`/apps/files.efi`, Nova menu entry) |
| 97 | I don't need the classic theme, let's remove it | classic theme, Win3.1 widgets/icons, bottom minimised icons removed; Windows 2000 is the only look; hash goldens regenerated on purpose |
| 98 | Should we also increase the version to 0.6 as it is a major update | `VERSION` 0.6 |
| 99 | The font is hard to read, can we improve it a bit | UI font hinted to the pixel grid (crisp 1 px stems, whole-pixel advances, aligned baseline/x-height/cap height), cap height 9, `I`/`l`/`1`/`0` distinguishable; VM verified |
| 100 | Can we have a file manager icon on the desktop | a Files icon on the desktop background (click selects, double click opens Files; `wm::DESKTOP_ICONS`) |
| 101 | Use indigo as the primary system colour and the baseline of the theme instead of blue | `theme::W_INDIGO` and the indigo title gradient, desktop and selection; classic navy/blue map to it |
| 102 | Capture screenshots so they are ready for the evening commit | tour of the 0.6 desktop captured on the VM (`docs/screenshots/v0.6.*-tour-*.png`) |
| 103 | Kick off a new task independent of the staged 0.6 changes (commit those later today): deprecate the Quine C compiler and replace it with a Rust compiler shipped inside Nova that compiles itself, the way Quine does | design `docs/NRC.md` and the `tools/nrc` compiler (Rust subset, self-hosting): fixed point on the Mac, in the emulator and on the VM; Quine removed |
| 104 | Sweep legacy C files; do I need the MiniC compiler? I need only one Rust compiler | removed MiniC (`apps/cc`, `cc-core`, the shell's `.c` runner, goldens, docs); C left: libc + Doom port, the emulator host tool |
| 105 | Carry on with the Rust compiler: add missing features like enums, skip generics | nrc: C-like enums, impl blocks (methods, associated functions, Self), structs passed and returned by value; tests against rustc |
| 106 | Add data-carrying enums | nrc: tuple and struct variants, tagged-union layout, `match` destructuring, `if let` / `while let`; test `variants.rs` against rustc |
| 107 | Add slices and tuples | nrc: tuples (types, expressions, .0, let destructuring, tuple structs), slices (fat pointers, ranges, len, coercions from arrays and byte strings); test `tuples_slices.rs` against rustc |
| 108 | Review all apps and make sure they respect the GUI service: console-type apps must run inside a window, like the terminal, effectively launching terminal and executing | console programs get windows: `nova_gui::console::WindowPlatform` (nc, edit, nano, logview open a desktop window, full screen only without a session); `program_kind`/`launch_program` classify programs (GUI client / game / plain console); plain console programs from Files or the Nova menu run in a new Terminal (`terminal <cmd>`); Terminal launches windowed programs as tasks |
| 109 | Make sure these can be launched via the terminal as well | Terminal: `edit`, `nano`, `nc`, `logview` typed at its prompt start as windows (no console round trip); `terminal <command>` runs a command at start |
| 110 | Implement an app like Activity Monitor: running processes and their resource usage, memory, disk writes/activity and network activity; no networking yet, add networking support to future ideas | networking and `apps/activity` recorded in `docs/IDEAS.md`; `apps/activity` implemented: CPU, memory, disk, network tabs; per-task accounting (`nova-kbase::acct`), services v5 `acct`, GUI `proc_info`/`sys_info`; also fixed the desktop loop that never idled (`Wm::on_pointer` marked the frame dirty on every poll) |
| 111 | Commit these changes and start the Activity Monitor; show the process PID as well | committed the console-window work; PID column (real, unique, never-reused process ids) in the monitor; text apps typed in the Terminal run inside the Terminal's window (`NOVA_WINDOW`), launched directly they get their own window |
| 112 | We have a new compiler: make a small editor that allows to run and compile Rust files, more like a VS Code editor that also allows to run and compile a file so it is easy to execute it | `apps/code` (+ `apps/code/core`): syntax-highlighted Rust editor with line numbers, auto-indent, an output panel, F5 build+run with `nrc`, F6 build, F8 jump to the error line |
| 113 | Update the main README, this change is much bigger than we had in the past | README: new Code editor entry and docs link (USING.md section, PROGRAMMING.md note) |
| 114 | Make the editor view a bit more modern, it is a GUI application | `code`: toolbar with Run/Build/Save/Output/Help chips, tab strip with the open file, IDE-style status bar (message, Ln/Col, language), panel header in blue |
| 115 | Let us convert the editor UI to pure GUI | `code` becomes a real desktop client (pixel-drawn window: toolbar buttons, tabs, scrolling text, status bar, mouse) |
| 116 | Let us also update the Minesweeper app so it uses the GUI; we need to standardise the GUI interface so every app gets it by default | shared widget toolkit `nova-gui::ui` (flat buttons, toolbar, status bar, scroll bar, input box, one palette) used by the Code editor and Minesweeper; Minesweeper becomes a desktop window client |
| 117 | Commit and push it; do not forget to take screenshots for important changes | screenshots of the Code editor, Minesweeper, the Nova menu and the restyled apps in `docs/screenshots/` and a 0.6.118 section in `docs/HISTORY.md` |
| 118 | I noticed you changed the windows background colour to dark; undo that and make it lighter | the shared `nova-gui::ui` palette is light (off-white content, light grey bars, VS Code Light+ syntax colours, classic Minesweeper numbers); the apps that hard-coded dark colours follow |
| 119 | let us work on adding clipboard support, and context menu actions | a system clipboard in the GUI service (`clip_set`/`clip_get` in the `NovaGui` table, `Gui::clip_set/clip_get`, 64 KiB of text shared by all programs) and a shared right-click menu widget (`nova-gui::ui::PopupMenu`): Code (Cut/Copy/Paste/Select All/Select Line/Undo/Toggle Comment, Ctrl-C/X/V now use the system clipboard), Files (Open, Copy Path, Copy Name, Refresh), Terminal (Paste, Copy All, Clear, Ctrl-V) |
| 120 | can you update rust code gui so it allows to create a new file, save it on a disk, more like a file menu, let us support file menu in all other editors as well, we need to push file system management features | `nova-gui::ui::MenuBar` (File / Edit / Run or View / Window drop-downs). Code: File > New, Open..., Save, Save As... (will not overwrite another file), Close, with the save-changes question first. Files: New File, New Folder, Rename (F2), Delete (Del, asks), Cut/Copy/Paste of files (copies get "name copy.ext"), all on the real disk; also in the right-click menu. `edit` / `nano`: start without a file name as an untitled buffer, File menu on Ctrl-O (edit) / F4 (nano): New, Open, Save, Save As, Exit |
| 121 | lets also add an option to resize window | a Window menu (Small, Medium, Large, Fill Screen: `ui::window_size_items`, `api::apply_window_size`) in Code and Files |
| 122 | lets audit and remove dead code, lets audit if we can remove any c language code | removed 10 unreferenced public functions and an unused variable (the build has no warnings); C audit: the only C left is `libs/libc` (about 8.5k lines incl. tests and headers) and the Doom glue, all for Doom; Doom links 23 of the 30 libc modules, the other 7 (`dir getopt log misc poll sort tmp`, about 1000 lines) are dead for Doom but covered by the libc host tests (details in docs/IDEAS.md) |
| 123 | lets review all apps and make sure they call gui functions from gui layer instead of developing their own interface; the gui needs to be a layer that exposes key concepts to the apps | `nova-gui::widgets` (the behaviour layer above `ui`): `ClickTracker`, `ScrollBar`, `MenuSystem` (bar + popup priority), `Prompt`, `Confirm`, `Event::key()`; `nova_tui::TextField` for every single-line edit. Code, Files, Terminal, Log Console and Minesweeper were moved onto them (their own copies of text input, scroll bar maths, double-click timing, menu routing and prompt / question boxes are gone; Files got the shared scroll bar look); `edit` and `nc` prompts use `TextField`. Typing a name cannot contain a path separator any more |
| 124 | do not forget to update history, we have made a lot of changes since then but you have not updated history | `docs/HISTORY.md` has sections for the clipboard and menus (0.6.119), file menus and file management (0.6.122) and the GUI layer / audit (0.6.125) |
| 125 | i have noticed that sections order in history is out of sync, lets sort them from newest to oldest | `docs/HISTORY.md` sorted newest first (the 0.6 sections had been nested under v0.5.50, oldest first); every section is a top-level heading |
| 126 | lets check why github actions fail / lets try to fix it | every run was cancelled in 1-3 s: the runner label `macos-14` is no longer supported (annotation "configuration 'macos-14-arm64-us-default' is not supported"); both workflows now use `macos-15` and `build` passes; `test` then failed in `tools/nrc/Makefile` because `. "$HOME/.cargo/env"` aborts `sh` when the file is missing (Homebrew rustup on the runner), now sourced only if it exists |
| 127 | can you also try to modernise the gui a little bit, lets make it a bit more modern, it looks too outdated | flat modern look: soft grey face, 1 px borders instead of 3D bevels, solid accent title bar with flat white caption buttons (red when closing), light inactive windows, a drop shadow, a vertical gradient desktop and a flat taskbar with an accent underline on the active window; window geometry unchanged; golden frame hashes regenerated (`NOVA_UPDATE_GOLDEN=1`) because the look is the thing under test |
| 128 | is there a way I could copy data from host machine and paste it into this machine? I would love to copy some code snippets and run them | answered: no host clipboard bridge yet (VirtualBox clipboard is disabled and Nova has no Guest Additions); workaround is typing the host clipboard into the VM with `VBoxManage controlvm Nova keyboardputstring` |
| 129 | yes, build the vmpaste.sh helper | `scripts/vmpaste.sh`: types the Mac clipboard, a file or stdin into the focused VM window (newlines as Enter, tabs as Tab, `-e` for a final Enter); VM-verified in the Terminal with braces, pipes, quotes, `<>`, `%`, `$` and a tab; documented in USING.md |
| 130 | can we do option number 3 for real bridge | host clipboard bridge: `nova-wm::bridge` (chunked, CRC16, per-chunk acks; host-tested), `Env::host_{attach,detach,read,write}` served by the kernel through UEFI SerialIo (`nova-rt::devices::SerialPort`, `probe serial [take]`), `scripts/vmclip.py push/pull/watch`, `run-vbox.sh` serves the VM UART on `disk/nova-serial.sock`; VM-verified both ways (Ctrl-V in Code, Ctrl-C then pull, `watch`, 40 KB round trip byte-identical); found on the way: the firmware also reads that UART as console input (so the desktop session detaches it), a raw 20 KB burst lost 7.7 KB (hence acks), and `vmpaste.sh` dropped a final Enter (fixed) |
| 131 | lets forget about fixing github actions, lets remove it from the app | removed `.github/workflows` (build and test), the README badges and the CI remark; `make test` stays the gate and is run locally |
| 132 | let's addopt file system layout, structure that's similar to linux e.g. move files to folders that are similar to linux | Linux-like layout (docs/FILESYSTEM.md): programs in `/bin` (was `/apps`; default `PATH`, desktop and terminal launch paths, libc, Doom), `/etc/nova.ini` and `/etc/autoexec.bat`, `/var/log/nova.log(.1)`, the user's home `/home` (shell start directory, samples seeded there), `/usr/share/games/freedoom1.wad`, `/usr/src/nrc`, `/tmp`; kernel creates missing directories at boot, `make-disk.sh` migrates old disks; host tests pass (`make test` exit 0), VM check pending |
| 133 | let's also update so it treats current user as root, let's sort out all demo fiels as well | the one user is root: home `/root` (shell start directory, `HOME=/root`, `USER=root`, samples seeded there; `/home` kept empty for later users); `make-disk.sh` moves every loose file of the disk root (demo programs, notes, saves, `proj`, `.savegame`) into `/root`, so the root directory holds only directories; FILESYSTEM.md updated |
| 134 | let's update file manager so it shows file structure as a tree, with main content displaying selected fodler contents. It needs to start from / path | Files: a folder tree pane on the left (`+`/`-` boxes expand, a click shows the folder; the current folder and its ancestors are always open), the details list on the right, always starts at `/` (window 740x400); tree tests added in `libs/nova-clients/tests/files.rs` |
| 135 | let's drop /home for now | `/home` removed from the layout (kernel, make-disk migrates the first layout's `/home` samples to `/root` and deletes the empty directory, docs) |
