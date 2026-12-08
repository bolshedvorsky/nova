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
| 136 | let's audit if our codebase uses any external crates, it needs to be self sufficient | audit only: no external crates (34 workspace packages in Cargo.lock, all local; offline locked release build with an empty CARGO_HOME exits 0); noted outside inputs: Rust and LLVM toolchains, Doom/Freedoom fetch, VirtualBox/macOS script tools, the glcd 5x7 font tables |
| 137 | can we merge two fonts together, i would love game to use the same font as the rest of the codebase | Realms' copy of the 5x7 table removed; it draws text with `nova_tui::font::bitmap` (same glyphs as the console, now with descenders on g j p q y); Realms frame hashes updated (old ones still match without descenders) |
| 138 | can we use a better font? this one is hard to read | Realms text and titles use the desktop's anti-aliased `uifont` (cap 9); sidebar spacing adjusted to proportional widths; Realms frame hashes updated; the text console keeps 5x7 |
| 139 | I like that font in Realms, can we use it for the rest of the app and console? | sample only: `uifont` squeezed into fixed cells rendered outside the tree; awaiting the owner's choice (desktop apps and console unchanged) |
| 140 | let's do both (smooth font for desktop apps and console) | part 1: Log window button/status bar, window system menu and Nova button `N` now use `uifont` (hashes updated); part 2: fixed-width letter sample for review, console not changed yet |
| 141 | activity monitor updates data only once a second, can we make it a bit faster? | Activity Monitor samples every 500 ms (was 1 s); the graph still covers two minutes (240 samples) |
| 142 | let's relaunch nova with new font, i would love to check all apps | rebuilt, disk updated, VM restarted to the desktop; apps left for the owner to check (console still 5x7) |
| 143 | can we also split nova kernel and desktop processes | assessment and plan only; no code changed |
| 144 | let's do a for now (desktop as a separate program) | window system moved out of the kernel into `/bin/desktop` (`apps/desktop`) on a versioned hook table `nova_sys::desktop::Host`; kernel publishes the window service for clients while it runs; loaded per session (not resident); `make test` passes, VM boots into the new desktop |
| 145 | let's do your tests (VM checks of the desktop split) | verified on the VM: per-app disk accounting, Terminal, Realms and return, Exit Nova / `gui` round trips, clipboard Mac to Nova, no warnings or errors in the log; not tested: missing or crashing `/bin/desktop`, Doom, clipboard Nova to Mac |
| 146 | can we import one of the standard fonts and use it instead of a custom one | candidates (Terminus, Spleen, X11 fixed, Adobe Helvetica bitmaps) rendered outside the tree for the owner to choose; nothing imported yet |
| 147 | can we try to use Terminus as a single font for everything? | Terminus (OFL, `libs/nova-tui/OFL.TXT`, third-party font data, an exception to the original-work rule) replaces the 5x7 tables and `uifont` |
| 148 | don't fit the font into our layout, update the layout to fit the font; use 8x16 grid | 8x16 cells everywhere; Realms HUD and title, terminal, code, log and window chrome adjusted; other apps still to check; tests updated under prompt 157 |
| 149 | it definitely looks better, let's update the topbar as it's a bit squashed | taskbar 32 px high (was 24), more padding around the Nova button and window buttons |
| 150 | let's carry on and split kernel from desktop process | Activity Monitor lists `kernel` and `desktop` as separate processes (kernel CPU = time inside kernel calls for the desktop); desktop still loaded per session, not resident |
| 151 | move the sources in /root to the compiler's examples, drop efi files, review all examples and remove duplicate or similar tests | one `tools/nrc/examples/` (hello, fib, primes, strings, structs), installed to /usr/src/nrc/examples; `demo/`, duplicate hello test and `sample_*` removed; only demo.bat is seeded in /root; /root cleaned of .efi and duplicate sources |
| 152 | these are not mine, remove them all, happy to remove all temp files | every .efi and source file removed from /root (kept demo.bat, winmine.ini); /tmp already empty; macOS `.fseventsd` removed and make-disk now deletes it |
| 153 | can we make console apps and console background black, like in the DOS world | black backgrounds in the Terminal and Log Console windows, nc and the text editors; menu and status bars keep their colours |
| 154 | let's remember all these changes, we'll commit them in the evening | state of the uncommitted work noted for the evening commit and backed up in a stash |
| 155 | let's start another stream of work on top of existign changes, let's carry on improving rust compiler shipped in nova | nrc: `match` guards and nested enum patterns; fixed `true`/`false` patterns matching anything and `[value; N]` zero-filling struct/enum values; array literals of structs, enums and tuples; new `patterns` test (`make test-nrc` passes, not yet checked on the VM) |
| 156 | update vm | rebuilt, disk updated, VM restarted to the desktop |
| 157 | finish off tests, make sure make test passes so we can comit changes when needed | tests and reference hashes updated to the 8x16 layout (`make test` passes); fixed what they exposed: Terminal did not open on a 640x400 desktop, clock time/date crowded, Log Console buttons cut off, Realms title help line, console on a framebuffer smaller than one cell |
| 158 | let's test how nova rust compiler can solve advent of code 2025 tasks. let's have a folder for advent of code examples. Here is first day task one (puzzle text pasted) | `tools/nrc/examples/aoc2025/` with day 1 part one (prints 3 on the puzzle example); `fgetc` added to the nrc runtime; `make test-nrc` runs the solutions |
| 159 | here is my puzzle input (a file path) | day 1 part one answer: 984, from nrc on Nova, matching the host emulator and an independent check; the input stays untracked as `day01.input` |
| 160 | let's solve part 2 of the task (puzzle text pasted) | day01.rs prints both parts; checked against a click-by-click simulation and run on Nova |
| 161 | let's make sure to keep these solutions in the code, we'll keep them in source codes as examples | solutions live in `tools/nrc/examples/aoc2025/` as part of the source examples (staged, to be committed this evening); puzzle inputs stay untracked |
| 162 | let's solve day two part one (puzzle text pasted) | `aoc2025/day02.rs`; matches a Python check and the puzzle example; awaiting the owner's day 2 input |
| 163 | day two input is (pasted ranges) | day 2 part one run on the input on Nova; the input stays untracked as `day02.input` |
| 164 | let's solve part two (day 2, puzzle text pasted) | day02.rs prints both parts; checked against a brute-force search and run on Nova |
| 165 | let's solve day 3 (puzzle text, then the input, pasted) | `aoc2025/day03.rs` (part one); checked against a brute-force search and run on Nova |
| 166 | (day 3 part two, puzzle text pasted) | day03.rs prints both parts; checked against a dynamic-programming solution and run on Nova |
| 167 | let's solve day 4 part 1 (puzzle text pasted) | `aoc2025/day04.rs`; matches the puzzle example and a Python check; awaiting the owner's input |
| 168 | my input is (day 4 grid pasted) | day 4 part one run on the input on Nova; the input stays untracked as `day04.input` |
| 169 | (day 4 part two, puzzle text pasted) | day04.rs prints both parts; checked against a Python simulation and run on Nova |
| 170 | let's commit all these changes in few Prs once we are past 6:30pm | commits split by topic into pull requests after 18:30 |
| 171 | let's commit all outstanding changes, let's also cleanup all old worktrees and branches | everything committed to three PR branches; 23 old agent worktrees and branches and the merged remote branch removed; unmerged regression-suite work kept as the local tag `archive/vm-regression-suite` |
| 172 | let's merge all pull requests | PRs 1, 2 and 3 merged into `main`; merged branches removed |
| 173 | let's run vm against latest main | rebuilt from `main`, disk updated, VM restarted to the desktop |
| 174 | let's carry on developing rust compiler | nrc type checking: mismatched types, missing fields and non-bool conditions are now errors; `tests/errors` (13 programs both compilers reject) and a `typing` test of valid inference cases |
| 175 | let's work on htese improvements | nrc: exhaustive `match`, `mut`, use-before-set and literal-range checks; `for` over arrays and slices, `from_raw_parts`, lifetimes, `[]`; the AoC solutions read their input as a slice (same answers) |
| 176 | let's solve day 5 (puzzle text pasted; input from Downloads) | `aoc2025/day05.rs` (part one), run on Nova; nrc now accepts all-zero struct initialisers in statics |
| 177 | /Users/Sergey/Downloads/input-3.txt here is my input | same file already used for day 5: the answer stays 744 |
| 178 | let's do part 2 (day 5, puzzle text pasted) | day05.rs prints both parts; checked against a Python sweep and run on Nova |
| 179 | (day 6 puzzle text pasted) | `aoc2025/day06.rs` (part one); matches the puzzle example; run on the input from Downloads on Nova |
| 180 | /Users/Sergey/Downloads/input-4.txt | same file already used for day 6: the answer stays 5316572080628 |
| 181 | (day 6 part two, puzzle text pasted) | day06.rs prints both parts, run on Nova; fixed nrc indexing and `len()` through a reference to a slice or array (indexing was silently wrong) |
| 182 | (day 7 puzzle text pasted, input from Downloads) | `aoc2025/day07.rs` (part one), run on Nova |
| 183 | (day 7 part two, puzzle text pasted) | day07.rs prints both parts; checked against a memoised path count and run on Nova |
| 184 | (day 8 puzzle text pasted, input from Downloads) | `aoc2025/day08.rs` (part one), checked against Python and run on Nova |
| 185 | (day 8 part two, puzzle text pasted) | day08.rs prints both parts; checked against Python and run on Nova |
| 186 | (day 9 puzzle text pasted, input from Downloads) | `aoc2025/day09.rs` (part one), checked against Python and run on Nova |
| 187 | (day 9 part two, puzzle text pasted) | day09.rs prints both parts (coordinate compression and a prefix table); checked against Python and run on Nova |
| 188 | (day 10 puzzle text and input pasted) | `aoc2025/day10.rs` (part one), checked against a breadth-first search and run on Nova |
| 189 | (day 10 part two, puzzle text pasted) | day10.rs prints both parts (parity-halving recursion with memo); checked against Gaussian elimination and run on Nova |
| 190 | (day 11 puzzle text pasted, input from Downloads) | `aoc2025/day11.rs` (part one), run on Nova; nrc byte-string variables keep their length and array references coerce to slices |
| 191 | (day 11 part two, puzzle text pasted) | day11.rs prints both parts; checked against Python and run on Nova |
| 192 | (day 12 puzzle text pasted, input from Downloads) | `aoc2025/day12.rs`: area and 3x3-block bounds, backtracking search for the rest; run on Nova |
| 193 | let's commit these changes and update repo rEADME file and add latest screenshot to it | README brought up to date with a new desktop screenshot (also added to HISTORY); everything committed and pushed |
| 194 | let's carry on implementing features for kernel, the ones we've skipped in the past (chose all four: Ctrl-C interrupt, own text console, resident desktop + registry, write-back file cache) | first of the four: Ctrl-C stops built-in listings, batch files, pipes and printing programs, also in the desktop Terminal (`kernel/src/interrupt.rs`: firmware key notification + `BootServices Exit`); second: Nova's own text console installed as ConOut (`kernel/src/textcon.rs`), full screen at any resolution; third: the desktop stays resident (boot service driver) behind a kernel service registry (`svc`), clipboard survives Exit Nova; fourth: write-back file cache with `sync` (`kernel/src/store/cache.rs`); all VM-verified |
| 195 | let's remember that history is always sorted in descending order, you've added latest section to the bottom, but it should always come to the top | the v0.6.195 section of docs/HISTORY.md moved to the top; the rule saved to memory |
| 196 | let's review if we've added all features from https://web.stanford.edu/~ouster/cgi-bin/cs140-spring20/pintos/pintos_6.html | review table in DIRECTIONS.md ("Ideas from Pintos"): threads and synchronisation done; priorities, preemption support and freed-memory poisoning missing; paging and interrupts not applicable on UEFI |
| 197 | let's add that section (screenshots for the new features in docs/HISTORY.md) | v0.6.199 section at the top of HISTORY.md; `scripts/tour.sh` updated for boot-to-desktop, `/root` and a Ctrl-C shot; found that `goto` fails on a label with a trailing space (not fixed) |
| 198 | is everything done? | not at the time: screenshots still being checked; finished after |
| 199 | fix the goto trailing space bug | `goto` and label lines ignore blanks after the name; test in `kernel/tests/dos.rs`; VM-verified |
| 200 | is everything from the previous batch of work complete? | status given |
| 201 | let's review ideas list and cleanup completed things so it's clear what's the next thing needs to be done | IDEAS.md rewritten: ranked "Next up" list, backlog with open items only; DIRECTIONS.md roadmap points to it, stale facts fixed |
| 202 | let's pickup next 3 small tasks | freed memory filled with 0xCC (Rust and libc); Alt+F4 and Alt+Space for client windows; Doom, logview, C syslog, save-config and tour.sh verified on the VM, which found and fixed a stale view after `log save`/`save-config`; red zones left in the backlog |
| 203 | can we address these - red zones in a debug build, no poisoning in nrc programs; no test for Rust poisoning or the log save fix | `make DEBUG=1` red zones in Rust and libc; nrc runtime poisons freed memory; host tests for Rust poisoning, red zones, nrc poisoning and `log save-config` (fails without the fix) |
| 204 | can we spin up a separate change that could attempt to port a Civilisation game, the same way we did Doom? | owner chose a Freeciv feasibility spike by a background agent in its own worktree, started after the day's work is committed |
| 205 | can we start some prep work on top of current changes? | Freeciv spike prep: pinned fetch script, release survey, first compile of 1.5.0 against our libc (`ports/freeciv/NOTES.md`) |
| 206 | I'm happy to override 18:30 commit rule today, let's commit and push changes | committed and pushed under a one-day exception |
| 207 | let's reset the session and start the Civilisation port | handoff written for a fresh session (`ports/freeciv/NOTES.md` "Next steps", memory note) |
| 208 | start the Civilisation port: read ports/freeciv/NOTES.md and carry on from "Next steps" | Freeciv 1.7.2 server, AI and a headless client run as one program on the Mac and the Nova VM (in-memory network); client rewrite estimated (`ports/freeciv/NOTES.md`) |
| 209 | I think we'll need to start working on networking soon, don't you think so? | opinion: worth doing as its own project, not needed for single-player Civ; first step is to check for firmware network support |
| 210 | let's implement stages 1-3 one at a time | stage 1: `civ`, a Nova client with Freeciv's tiles, unit movement, turns, keys and mouse; host test `ports/freeciv/test.sh`; VM-verified |
| 211 | the colors and graphic are a bit off, do they match original graphics? | colours checked against Freeciv 1.7.2's image files (exact on the VM screen); layout differences explained |
| 213 | let's carry on with stage 2 | stage 2 of `civ`: found cities, city screen, choose and buy production, research, messages; visible pointer; host test extended; VM-verified |
| 214 | don't forget to commit changes and take screenshots for history | VM screenshots added to HISTORY.md; stage 2 committed and pushed |
| 215 | can we commit the current state and remember where we've left off, I need to do another project | handoff in `ports/freeciv/NOTES.md` and memory; committed and pushed |
| 216 | let's kick off a new game for Nova, lets make a Diablo game, it would be great to port one if it's there | looked at porting options (DevilutionX, FLARE, an original game in Rust); recommendation given, choice pending |
| 217 | can we go with deilution? where can I download DIABDAT.MPQ? | DevilutionX chosen; data sources given (GOG, original CD, free shareware spawn.mpq); source cloned into gitignored ports/devilution/src and sized for a compile spike |
| 218 | let's kick off migration to nova | DevilutionX 1.5.5 pinned (fetch.sh, shareware data), Mac reference build, compile check for Nova's target: 162 of 166 files pass with probe stubs; notes in ports/devilution/NOTES.md |
| 219 | let's start solving these one step at the time | port step 1: libc gained wchar.h (UTF-16/UTF-8), lldiv, FP_* and float math, alloca.h, mbstate_t, with host tests; the probe stubs are gone (162 of 166 files pass) |
| 220 | go for step 2 | port step 2: C++ runtime in ports/libcxx (pinned libc++, new/delete, global constructors, no exceptions); libc gained extern "C" guards, growable atexit, fenv.h, strtold, wcsto*, swprintf; cxxtest and Doom run on the VM |
| 221 | let's also download missign resources | fetch.sh also downloads the free fonts.mpq; the full game's DIABDAT.MPQ has to come from a purchased copy |
| 222 | carry on | port step 3: SDL 2.32.0 for Nova in ports/sdl2 (unchanged source, Nova video, input, timer and folder back ends); sdltest verified on the VM |
| 223 | go | port step 4: DevilutionX's libraries build for Nova (fmt, libmpq, bzip2, zlib, libpng, PKWare, smacker, SDL_image); libtest matches the Mac on the VM; fixed an unbalanced extern "C" in assert.h and added a C++ header check to make test |
| 224 | go (1 GB disk, then step 5), plus 1 GB of RAM | make-disk.sh grows a smaller disk (backup kept, copy compared); disk is 1 GB and the VM has 1 GB RAM; full-game data from a torrent or repack declined, the port uses the free shareware data |
| 225 | here is my copy (DIABDAT.MPQ); the wait after VM boot is too long | port step 5: DevilutionX links and runs on Nova (menus, town, walking, save, quit); scripts/vmwait.py waits for the desktop instead of a fixed sleep |
| 226 | restart the VM; remove the 256 KB file limit; add the menu entry; it got stuck | kernel store loads files over 256 KB on demand, limit now 64 MB (golden DOS output updated for it); Nova menu > Diablo; VM restarted with the new build, large copy verified; editors and nc keep their own 256 KB limit |
| 227 | sometimes the mouse disappears in the Diablo window | SDL back end now refuses hardware cursors, so the game draws its own pointer; verified in the menu on the VM |
| 228 | commit these changes and take screenshots for history | HISTORY.md section for the Diablo port with screenshots of Nova's side; game screenshots (Blizzard art) kept locally in ports/devilution/screenshots, not committed |
| 229 | let's carry on and improve kernel before we attempt to add networking | crash handling: a faulting program is ended with a report (exit 139) and Nova carries on; `/bin/crash` tests it; verified on the VM (console and desktop Command Prompt) |
| 230 | let's also implement some of the most common unix utilities so it's easier to work with the system | 30 tools as programs in `/bin` (`apps/coreutils`); pipes now reach programs (services v6) |
| 231 | I don't need to preserve dos versions of tools, lets make these pure unix style commands | DOS file and filter commands removed from the shell; exit marker only on failure; shell golden file rewritten |
| 232 | let's finish off cleanup and then do timers and preemption | cleanup: memory, events and files of every ended application are given back (it also fixes leaks on normal exit). Preemption from the timer interrupt: Ctrl-C stops computing programs, busy desktop clients take 30 ms turns |
| 233 | did you add a ps command? | there was none; added `ps` (running programs, run time, memory held) |
| 234 | what else do we need to sort out before networking support? | list: network card/SNP spike (the VM has no adapter), receive timer, blocking calls, socket cleanup, randomness, where the stack lives, socket API |
| 235 | let's fix these (POSIX Tier 2, a real sh, kill, memory protection) | decided: guard the kernel (not user processes), sh replaces the prompt. `kill` for desktop programs; kernel code, constants and page zero read-only; a POSIX-style shell (`libs/nova-sh`) replaced the DOS prompt and batch files; POSIX Tier 2 in libc (cooperative threads, `alarm`, `poll`/`select` that wait) |
| 236 | what is a golden script? | explained: saved correct output that tests compare against (`tests/cases/*.in` / `*.expected`) |
| 237 | what else do we need to fix before networking support? | list: a command froze the desktop, some app crashes restarted the machine, the 512-file limit; then the network items; suggested a VM smoke test |
| 238 | let's fix these (the three above) | a desktop command gives way (`turn.rs`); a crashing or panicking older desktop program is dropped, not a restart; 4096 files |
| 239 | let's also test doom that it runs properly | new game, walk, turn, fire, quit from the menu, twice: works; memory returned |
| 240 | do we have a low level instrument, something like system trace that would allow to debug low level issues | no: kernel log and fault reports only; proposed an event ring streamed to the serial port plus symbol lookup |
| 241 | is there anything else worth fixing before networking support, let's fix few more issues | `make smoke` (the checks on the real VM, over the serial port); random numbers (services v7, `getrandom`); piped input for C programs. Found and fixed on the way: C programs built earlier had lost the kernel services, the Mac's clipboard pings were typed into the shell, `nrc` programs ignored the current directory |
| 242 | let's carry on | finished the above; Diablo rebuilt against the fixed C library |
| 243 | don't forget to take screenshots and log history | HISTORY.md section for prompts 229-243 |
| 244 | let's focus on addressing these (weak random numbers, unexplained hang, system trace); don't worry about the hang too much | system trace (`trace`, `scripts/trace.py`, readable when the console takes no keys); `/var/random-seed` from the Mac's random source. The hang is not explained: the trace is there for next time |
| 245 | do you support multiple cores? we can enable 2 for the VM, use them, show per-core load in Activity Monitor | not yet: one core only. Recorded in IDEAS with what it takes; not started |
| 246 | let's add support for handling multiple cores | the VM has 2 cores; the second computes (PSCI `CPU_ON`, off when idle): jobs through services v8 and `nova_rt::smp::parallel`, a crash there fails only the job, `cores` program (1.7-1.9x), per-core load in Activity Monitor; Nova itself and the firmware stay on core 0 |
| 247 | we rely a lot on VirtualBox; can Nova become independent if we move to UTM? | assessment only: the dependence is mostly in the host scripts; UTM is another hypervisor, so aim for running on both; nothing ported or tested yet |
| 248 | yes, try booting a copy of the disk in UTM | boots to the desktop under UTM/QEMU; keyboard, 2 cores, crash containment, Ctrl-C, reboot, shutdown, serial work; smoke script 29/30 (the miss expects the desktop loaded, which the test disk turned off). The pointer does not: QEMU's tablet sends 6-byte reports, Nova expects VirtualBox's 8 |
| 249 | let's fix mouse | the tablet driver reads QEMU's 6-byte report as well as VirtualBox's 8-byte one: the pointer works under UTM |
| 250 | let's test other games once mouse is fixed | under UTM: Minesweeper, Realms, Doom and Diablo play with mouse and keyboard; the wheel scrolls |
| 251 | let me play diablo game a bit | the UTM VM restarted for the owner, without the automation ports |
| 252 | we need to fix desktop flickering when game is full screen | Diablo ran inside a Terminal window, so the desktop kept drawing over it; the menu and the Terminal now give it the whole screen, like the other games |
| 253 | is UTM going to be faster than VirtualBox? | for computing, about the same (the `cores` test); disk, graphics and boot time not measured |
| 254 | can we use larger graphics on UTM? | answer only: likely, by a different display device or resolution setting; not yet tried |
| 255 | I'm done, let's carry on our investigations and changes | UTM at 1920x1200 with `virtio-gpu-pci`; the flicker fix there; Diablo (menu and Command Prompt), Doom and Realms rechecked |
| 256 | let's migrate to UTM fully, I'm happy to stop using VirtualBox | not done: `scripts/utm.py` (keys, mouse, screenshots) written; the UTM app cannot use a writable disk from the repository, so the next step is a choice between plain QEMU and UTM's private disk |
| 257 | yes, go ahead, and delete VirtualBox leftovers from Nova | UTM backup made and the disk question tested; nothing of VirtualBox deleted yet |
| 258 | let's also update documentation in the repo and add a short quick start guide | docs/QUICKSTART.md; README, USING, GAMES, DIRECTIONS, KERNEL, TESTING, ARCHITECTURE and CLAUDE.md brought up to date |
| 259 | let's remove all mentions of VirtualBox, just make sure it runs under UTM only | scripts, disk update (files kept, through UTM's export), docs and comments moved to UTM; `make smoke` 31/31 there; the old tablet layout removed |
| 260 | delete it (the VirtualBox VM) | the VirtualBox `Nova` VM, its two disks and its folder deleted |
| 261 | let's delete utm-backup | disk/utm-backup deleted |
| 262 | does VirtualBox removal simplify the setup of the VM? | answer only: first-time setup is about the same, the guest is a little simpler, the disk update is more roundabout |
| 263 | can Nova become more independent of virtualisation? long term: real hardware | answer only: running on ARM64 UEFI hardware needs EL2 support, PSCI conduit and core discovery from ACPI, and general USB input; dropping UEFI is a much larger step |
| 264 | start with the EL2 work under QEMU | Nova works at EL2 as at EL1: preemption, the second core, reboot and shutdown; PSCI conduit read from ACPI (`kernel/src/cpu.rs`); `scripts/qemu.sh` boots it that way |
| 265 | I don't have a board, let's use UTM for now | answer only: UTM stays the machine Nova runs on, QEMU checks EL2; real hardware waits for a board |
| 266 | let's fix the core list from the firmware | cores and their affinity numbers read from the ACPI MADT (`kernel/src/cpu.rs`); programs no longer assume the boot core is number 0; checked under QEMU with 4 and 18 cores; `make smoke` failed on lost keystrokes, also without the change |
| 267 | I don't have an ordinary USB mouse either | USB mouse support stays parked |
| 268 | let's dig further into the smoke test's lost keystrokes | cause found: UTM sometimes runs the VM at macOS background priority, which loses keys (reproduced in plain QEMU); also found a second-core hang under accelerated QEMU, older than prompt 266, still open (`docs/IDEAS.md`) |
| 269 | do we need to go back to VirtualBox for better stability? | answer only: no; the key loss is how UTM runs the VM, and plain QEMU on the same Mac is the better thing to try |
| 270 | launch Nova in UTM for me | started the VM |
| 271 | the UTM window is an empty screen | Nova was running behind it (system trace); restarted the VM |
| 272 | commit all these changes | committed and pushed after 18:30 |
| 273 | let's try to fix the smoke test | it now types over the serial line (new `NTR? type` and `NTR? ctrl-c` requests): 7 of 8 runs passed 31/31; one run did not see the desktop after boot, cause unknown |
| 274 | let's carry on and finish this piece of work | five more passing runs, docs, commit and push |
| 275 | let's audit codebase and find dead code and remove it, is there a tool for rust compiler that could do that? | rustc's `dead_code` lint, with `pub` demoted to `pub(crate)` in a scratch copy so it also sees unused library items; removed unused functions, constants, types and one crate dependency, plus three leftovers in nrc |
| 276 | what are golden files? | explained: saved known-correct outputs that tests compare against |
| 277 | let's carry on | finished the cleanup: tests, VM check, commit and push |
| 278 | let's improve nrc, Nova has a lot of rust code, I wonder if nrc could compile more bits on top of itself? | surveyed which language features block Nova's Rust code from nrc and proposed a staged plan |
| 279 | start on stage 1 | nrc: modules and `use`, `--extern` crates, struct and array constants, function pointer calls, packed structs; compiles `nova-sys` unchanged and programs call the kernel |
| 280 | start on stage 2 | nrc: generic structs, enums, impls and functions, `Option`, `Result`, `?`; fixed a miscompile of struct values from blocks used as arguments |
| 281 | start on stage 3 | nrc: integer and slice methods (`view.rs` compiles), errors that name the file, `&str`, traits, derived `==`, `clone` and `default` |
| 282 | are you taking screenshots for some of these changes? | screenshots of the nrc stages saved in `docs/screenshots/` and added to HISTORY |
| 283 | yes, let's do that | nrc: references compare values; freed memory is reused; `Drop` with move tracking; `Vec` and `String` |
| 284 | let's carry on with stage 5 | nrc stage 5 (format macros, closures, iterators) |
| 285 | let's also add all examples to nrc smoke tests | the VM smoke test compiles and runs every nrc example and compares with rustc's output (51 checks) |
| 286 | let's try to build some of the existing nova code with updated compiler, let's run smoke tests | VM smoke test 55/55; survey of which Nova sources nrc compiles; `alloc` imports of built-ins accepted |
| 287 | yes please | ownership review (found and fixed a miscompile in iterator chains); borrowed temporaries; `diag-core` and `gopmodes` compile unchanged; `probe` not yet |
| 288 | Let's kick off networking support for nova | networking started: `nova-net` (Ethernet, ARP, IPv4, ICMP, UDP, DHCP client; host tests on a simulated network), the firmware's Simple Network Protocol in `nova-sys`/`nova-rt` (taken exclusively from EDK2's own stack), `/bin/net` (list, `dhcp`, `ping`); verified in QEMU (DHCP lease, pings answered), not yet on UTM; docs/NETWORK.md |
| 289 | I like an idea of resident service | the network stack as a resident service: `/bin/netd` (boot service driver, owns the NIC, keeps the lease, ARP cache and counters, registers `net`), services v9 (`service_register`, `service_lookup`, `idle_add`: the kernel runs idle hooks at safe points while it waits), `net` as its client (status, up, down, ping, devices), DHCP renewal; verified in QEMU, including a test peer's ARP and pings answered while idle at the prompt and in the desktop |
| 290 | I think we need to solve an issue and run doom like programs in separate processes so networking can be handled properly | programs that never call the kernel no longer starve the network: the timer preemption (as for Ctrl-C) runs the services' background work on a system stack of its own inside a computing program, then resumes it (time sharing in one address space; real processes would need Nova to leave UEFI boot services); `crash spin [seconds]`; `svc` shows background rounds; verified in QEMU at EL1 and EL2: a peer's ARP and pings answered 5/5 during a 30 s spin (0/5 before), 1.4% slower, Ctrl-C still works |
| 291 | Let's raise a pr for these changes with descriptions for reviewer | pull request for the networking work (prompts 288-290) with a reviewer's guide: design, review order, risks, test evidence, what is not yet verified on the VM |
| 292 | let's review this Pr https://github.com/bolshedvorsky/nova/pull/4 and mrege it if everything looks good and tests pass | review, tests and a run on the UTM VM; fixed a bug found there (Ctrl-C during `net ping` left netd busy until reboot) and `utm.py` losing typed characters; merged |
| 293 | let's merge it and implement mor netwroking utilities that are popular in unix | PR #4 merged; `ping`, `ifconfig`, `arp`, `netstat`, `host`, `traceroute`, `ntpdate`, `wget`, `netcat` in /bin over a TCP client, UDP exchange and TTL probes added to the stack (net service v2) |
| 294 | let's update activity monitor in the follow up changes so it reports networkign traffic | Activity Monitor's Network tab: per-task bytes and rates (background replies counted for the system), current rate in the graph title, says when the service is not loaded |
| 295 | let's also update Nova version and capture few screenshots of networking tools | version 0.7 (networking); screenshots from the VM in docs/HISTORY.md |
| 296 | let's remove nc, it's not used, and let's remove civilisation game | the `nc` file manager (program, core, its golden files) and the Freeciv port removed; the next disk update deletes them from the VM |
| 297 | let's commit all these changes | networking tools, Activity Monitor and 0.7 committed and pushed; removals and screenshots after |
| 298 | (follow-through on prompt 295) | screenshots of the network tools and the Activity Monitor in docs/HISTORY.md, taken with input over the serial line |
| 299 | let's try to fix limits and looe end | abandoned TCP connections are freed after 30 s; background frames of a connection are counted for its program; `wget` says which step failed; docs and VM checks completed |
| 300 | let's rename netcat to nc | the program is `nc` again (the name freed by the file manager's removal); the Terminal runs it inside its window and shows its output |
| 301 | I also want you to create a list of all supported commands by nova, all tools that we've created, it can be an internal help system, more like a man, and let's link to man from the main menu so it's easy to discover all tools and their options | `man`: the manual (a page for every command and program, a viewer in a window or full screen, `-l`, `-k`, `-p`), Nova menu > Manual, a test that fails when a program has no page |
| 302 | let's carry on with improving networkinging | lease renewal in the background, faster TCP sending, listening sockets, HTTPS (all four chosen), in that order |
| 303 | please don't forget to take screenshots for history for each of the major features | screenshots of the manual, the web server, pipelined sending, background lease renewal and HTTPS in docs/HISTORY.md |
| 304 | let's review our docs, if these up to date, I think we can drop c to rust migration docs as these are no logner relevant | Deleted docs/RUST.md; moved its rules to DEVELOPMENT.md; removed migration/phase references and stale 0.5 versions |
| 305 | I've also noticd this issue (Mermaid parse error in the Layers diagram: service_lookup(\"net\") on line 41) | Removed the escaped quotes from the edge label in ARCHITECTURE.md |
| 306 | check the other docs against the current code | Checked docs against the tree: paths, programs, scripts, make targets; fixed what was stale |
| 307 | let's fix FILESYSTEM.md and TUI.md still mention the former C code, and the TESTING.md checklists that no longer match the current UI | Removed former-C notes; reviewed TESTING.md checklists against the current system |
| 308 | let's carry on with important tasks | chose (from a short list) to fix silent data loss: a refused disk write is warned about, retried and kept; `sync` ends with status 1, `reboot`/`shutdown` refuse without `-f`; a move keeps its source; no truncated file replaces the copy in memory |
| 309 | let's carry on with important tasks | finished 308: checked on a full disk in QEMU, docs |
| 310 | carry on with other high important items | a replaced file is written beside the old one and renamed over it (the kernel's store and `nova_fs::write_file`, so editors too): a full disk or a power cut keeps the old version; interrupted saves are finished or discarded at boot |
| 311 | lets commit these changes | the refused-write and safe-replacement work (308-310) committed and pushed |
| 312 | let's carry on next important changes | the second core no longer hangs under QEMU with hvf: that host resumes a core after `CPU_OFF` instead of restarting it at the entry point, which Nova now handles |
| 313 | let's carry on fixing other important issues | tried to reproduce the console that takes no keys after the desktop: one temporary stall in 200 rounds, with the guest's timer almost stopped; recorded, not fixed |
| 314 | lets do number 2 and then pickup 1 | `cp`, `wget`, `log save-config` and Doom's saved games keep the old file when the disk is full |
| 315 | carry on | finished the overwrite work (Doom saving checked on the VM); networking: `netd` keeps name answers, HTTPS also with TLS 1.2 (and P-256/P-384 key exchange); `net` no longer hands the serial port back to the firmware console; the TLS tests had been skipping with OpenSSL 4 and run again |
| 316 | commit an push these changes | committed and pushed the overwrite protection and the networking work |
