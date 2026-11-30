# Using Nova

How to use the system: the shell, files, keyboard, the desktop, the file manager and the editors. For a quick start see the [README](../README.md); to test everything see [TESTING.md](TESTING.md).

## Using it
`help` lists everything (generated from the registry); `help <cmd>` explains one; `mods` lists modules.
Up/Down recall command history. Examples:

    dir *.c | sort /r                 type big.txt | find /i /n main | more
    echo hello > a.txt                copy a.txt+b.txt joined.txt
    set NAME=World  &  echo Hello %NAME%
    demo Sergey                       (runs demo.bat)       fib   (runs fib.c)

Batch files support `rem echo pause set if exist / if A==B goto :label call exit` and `%1`..`%9`.
Create `autoexec.bat` to run commands at every boot.

## Starting on the desktop
`make run` boots straight into the desktop: `scripts/make-disk.sh` adds `startup=gui` to `/nova.ini` when the file has no `startup=`
line, and the kernel runs that command after boot (before the first prompt). When the desktop ends (File > Exit Nova) the shell
prompt follows. To get the prompt first, set an empty value or `startup=none` in `nova.ini` (it is never overwritten once present);
any shell command works there, e.g. `startup=nc`.

## Files and persistence
Files and directories live on the boot disk (`disk/nova.vdi`, a FAT volume) and survive reboots.
`make run` only swaps the OS binary and `/apps` on that disk; `FRESH=1 make disk` wipes it. Paths use `/` or `\`, can be
relative (`..`, `sub/x`) and the prompt shows the current directory. Limits: 512 entries, 256 KB per file,
paths up to 95 characters, 12 levels deep. Shell: `cd md rd tree xcopy move ren copy del dir`.

## Keyboard
The ARM UEFI firmware has no PS/2 driver, so the VM must use a **USB keyboard** (`scripts/run-vbox.sh` sets
`--usb-xhci on --keyboard usb --mouse usbtablet` every time). With a PS/2 keyboard nothing can be typed.
This also lets you script the VM:

    VBoxManage controlvm Nova keyboardputstring "dir"; VBoxManage controlvm Nova keyboardputscancode 1c 9c   # Enter

(Shifted symbols can be mangled by this scripted typing; real typing is fine.)

## nc - Nova Commander
A separate Rust program (`/apps/nc.efi`, sources `rust/apps/nc` and `rust/nc-core`; type `nc` or `nc <directory>`). It draws on the
software console (the whole screen at any resolution), copies, moves, renames, makes and deletes through the firmware file
protocol (whole directory trees; never a directory into itself, never overwriting; a move is a rename or, if the volume refuses, copy + delete), and starts the editor and programs
through the services protocol. Names are case-insensitive like the FAT volume. Two panels; `Tab` switches the active one. `Enter` opens a directory (or runs a `.c`, `.efi` or `.bat` file / views any other file),
`Backspace` goes up. `F2` new file · `F3` view · `F4` edit (F2 saves, Esc exits) · `F5` copy · `F6` move/rename ·
`F7` mkdir · `F8` delete · `F9` run · `F10`/Esc quit. `F5`/`F6` default to the *other* panel's directory and work
on whole directory trees. `p` previews the selected file in the other panel.
Letters `n v e c r m d x q` work too (handy when F-keys need Fn).

## Text editors
Two full-screen editors are **separate programs in `/apps`** (`edit.efi`, `nano.efi`, found by the shell's PATH lookup, so
`nano file.txt` just works; the sources are `rust/apps/edit` and `rust/edit-core`). They are the same code (buffer, undo history, search, clipboard) with
a different default key style, and read and write files through the firmware file protocol (`nova-rt`):
a new file is created by its first save (one that is never saved leaves nothing behind), `^O` saves under another name, `^R`
inserts a file. The screen and keyboard come from `nova-tui` (the software console).

- **`nano <file>`** - the familiar nano layout and keys, with the two-line key bar: `^G` help, `^O` write out (also
  save-as), `^X` exit (asks to save), `^W` where is, `^\` replace (y/n/all), `^K` cut line (repeat to collect several),
  `^U` paste, `^C` cursor position, `^R` read (insert) a file, `^_` go to line (Ctrl-/ on some keyboards), `^Y`/`^V` page
  up/down, `^D` delete, `^A`/`^E` line start/end. F-keys work too (F1 help, F2 exit, F3 write out, ...).
- **`edit <file>`** - blue editor: `Ctrl-S` save, `Ctrl-Q`/Esc quit, `Ctrl-F`/`Ctrl-N` find / next, `Ctrl-G` go to line,
  `Ctrl-K`/`Ctrl-U` cut / paste line, `Ctrl-L` line numbers, F1 lists every key.

Both: `Ctrl-Z` undo and `F12` redo (typing and runs of Delete/Backspace undo as one step), auto-indent on Enter, Tab = 4
spaces, files up to 256 KB. `nc` starts `edit` for F4. The old line-at-a-time editor is `ed` (a shell built-in).

## Desktop (gui)
The **GUI is a system service in the kernel** (display, windows, pointer, keyboard focus, event routing); every window belongs
to a client program. `gui` starts a desktop session (needs a graphics output; mouse and keyboard) and launches
**Program Manager** (`/apps/progman.efi`), the first client; the command returns to the prompt when Program Manager exits
(File > Exit Nova). Program Manager's group windows (Main, Accessories, Games, Applications) hold program icons; **Clock**
(`/apps/clock.efi`), **Calculator** (`/apps/calc.efi`) and **Terminal** (`/apps/terminal.efi`) are separate programs that open as
ordinary windows next to each other. Client programs only work inside a session (`apps/clock` from the prompt says so). All of them are Rust programs (`rust/apps/*`, `rust/nova-clients`).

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
client (`@clock`, `@calc`, `@terminal`); `@run` opens the Run dialog. The desktop is a 640x400 logical picture (`nova_gui::Look`:
5x7 font, bevels, icons) that the kernel scales by an integer factor and blits with the Graphics Output Protocol;
the pointer is the Absolute (tablet) or Simple (mouse) protocol, whichever reports. The client API (windows with shared pixel
surfaces, per-window event queues, `wait_event`, full-screen mode, `launch`, `run_console`) is `libs/libc/include/nova/gui.h`,
reached through `NovaServices.gui` (services protocol, version 4 today); the scheme is described in docs/DIRECTIONS.md.
The Rust tests (`cargo test -p nova-kernel -p nova-clients`) run the real service and the client programs on the host with a scripted mouse/keyboard (`tests/cases/gui_*.in`).

