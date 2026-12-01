# Using Nova

How to use the system: the shell, files, keyboard, the desktop, the file manager and the editors. For a quick start see the [README](../README.md); to test everything see [TESTING.md](TESTING.md).

## Using it
`help` lists everything (generated from the registry); `help <cmd>` explains one; `mods` lists modules.
Up/Down recall command history. Examples:

    dir *.rs | sort /r                type big.txt | find /i /n main | more
    echo hello > a.txt                copy a.txt+b.txt joined.txt
    set NAME=World  &  echo Hello %NAME%
    demo Sergey                       (runs demo.bat)       fib   (runs fib.efi, after `nrc fib.rs -o fib.efi`)

Batch files support `rem echo pause set if exist / if A==B goto :label call exit` and `%1`..`%9`.
Create `autoexec.bat` to run commands at every boot.

## Pasting from the Mac (`scripts/vmpaste.sh`)

VirtualBox's clipboard sharing needs Guest Additions, which Nova does not have, so Cmd-V on the Mac does not reach the VM. `scripts/vmpaste.sh` types text into the focused Nova window instead: with no argument it types the Mac clipboard, `vmpaste.sh file.rs` a file, `... | vmpaste.sh -` stdin; `-e` presses Enter after the last line. Newlines become Enter and tabs become Tab. Click the window you want first (the Terminal is the safest target: editors with auto-indent indent the text again). Your Mac's cursor and clipboard are not touched. Pasted code can be saved from the Code editor and run as usual.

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
A separate Rust program (`/apps/nc.efi`, sources `apps/nc` and `apps/nc/core`; type `nc` or `nc <directory>`). It draws on the
software console (the whole screen at any resolution), copies, moves, renames, makes and deletes through the firmware file
protocol (whole directory trees; never a directory into itself, never overwriting; a move is a rename or, if the volume refuses, copy + delete), and starts the editor and programs
through the services protocol. Names are case-insensitive like the FAT volume. Two panels; `Tab` switches the active one. `Enter` opens a directory (or runs a `.c`, `.efi` or `.bat` file / views any other file),
`Backspace` goes up. `F2` new file · `F3` view · `F4` edit (F2 saves, Esc exits) · `F5` copy · `F6` move/rename ·
`F7` mkdir · `F8` delete · `F9` run · `F10`/Esc quit. `F5`/`F6` default to the *other* panel's directory and work
on whole directory trees. `p` previews the selected file in the other panel.
Letters `n v e c r m d x q` work too (handy when F-keys need Fn).

## Code editor (`code`)
`code <file.rs>` (or **Nova menu > Code Editor**, an untitled buffer that starts from a small working program; double-clicking a `.rs` file in Files opens it too) is a Rust editor in the spirit of
VS Code, a **desktop client** (a pixel-drawn, resizable window; `apps/code`, logic in `apps/code/core`, widgets from `nova-gui::ui`). It has a toolbar (green **Run**, Build, Save, Find,
Output), a tab with the file name (a dot when modified), line numbers, Rust syntax colours, a scroll bar, an output panel and a status bar (message, line/column, language).
Auto-indent: a level deeper after `{`, `}` steps back, Enter between `{}` opens a block. Files up to 256 KB.

- **Run** (`F5` / `Ctrl-R`) saves, builds with `nrc` (`foo.rs` becomes `foo.efi` next to it) and runs; the compiler's messages and the program's output
  appear in the output panel with its exit status. **Build** (`F6` / `Ctrl-B`) builds only. A build error jumps to its line; clicking an error line in the panel (or `F8`) jumps again.
- Mouse: click to place the cursor, drag to select, double-click a word, wheel to scroll (text and output panel), click toolbar buttons, drag the scroll bar, click a panel line. `Ctrl-A` select all, `Ctrl-L` select line, `Ctrl-C` / `Ctrl-X` / `Ctrl-V` copy, cut, paste (typing replaces a selection). Keys: `F7` panel hidden / small / large, `F2` / `Ctrl-S` save (a name box opens when untitled), `F4` / `Ctrl-F` find,
  `F3` / `Ctrl-N` next, `Ctrl-G` go to line, `Ctrl-K` / `Ctrl-U` cut / paste line, `Ctrl-D` duplicate line, `Ctrl-T` toggle `//` comment, `Ctrl-Z` / `Ctrl-Y` undo / redo, `F1` help, `Ctrl-Q` quit (asks when modified).
- Programs run to the end inside the editor, so they cannot read the keyboard; run interactive ones from the Terminal. The language is the subset
  nrc compiles ([NRC.md](NRC.md)): `main` is `pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32` with `#![no_main]`.

## Text editors
Two full-screen editors are **separate programs in `/apps`** (`edit.efi`, `nano.efi`, found by the shell's PATH lookup, so
`nano file.txt` just works; the sources are `apps/edit` and `apps/edit/core`). They are the same code (buffer, undo history, search, clipboard) with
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
The **GUI is a system service** (display, windows, pointer, keyboard focus, event routing, taskbar); every window belongs to a
client program. `gui` starts a desktop session (needs a graphics output; mouse and keyboard). The desktop has the Windows 2000
look: grey 3D windows with gradient title bars and small minimise / maximise / close buttons, an indigo background, and a
**taskbar along the top** with the **Nova menu** button and one button per open window. There is no Program Manager and no
Start menu; the Nova menu does that job. The desktop is as large as the screen allows at 2x pixels (960x600 at 1920x1200).

    Nova menu   click the Nova button: Files, Command Prompt, Text Editor, Calculator, Clock, Log Console, Activity Monitor, Minesweeper, Realms,
                Doom, Exit Nova (ends the session and returns to the prompt). Clients start as windows (one instance);
                text-mode and full-screen programs take over the screen and come back ("Press any key to return to the desktop...")
    Taskbar     one button per window: click raises it, clicks the active one to minimise it, restores a minimised one
    Windows     drag the title bar, buttons at the right minimise / maximise / close, double click the title bar to maximise,
                click the small icon at the left for the system menu (double click closes), resizable ones (Files, Terminal)
                resize at the border; windows stay below the taskbar
    Files       the file manager: Up button, address, Name / Size / Type columns (click a header to sort), folders first.
                Double click or Enter opens a folder, `.efi` programs run, other files open in the editor, Backspace = up,
                Up/Down/PgUp/PgDn/Home/End select, a letter jumps to the next name, F5 refreshes; right click a row: Open, Copy Path, Copy Name
                File menu: New File (Ctrl-N), New Folder, Open, Rename (F2), Delete (Del, asks first; folders must be empty);
                Edit menu / Ctrl-X, Ctrl-C, Ctrl-V cut, copy and paste files (a copy in the same folder gets "name copy.ext";
                folders can be moved, not copied yet); View: sort, Up, Refresh; Window: Small / Medium / Large / Fill Screen
    Code        File: New, Open... (Ctrl-O), Save, Save As..., Close; Edit; Run; Window sizes. `edit` / `nano`: Ctrl-O / F4 = File menu
    Calculator  buttons or keys 0-9 . + - * / = Enter, c / Esc clear, Del clear entry, Backspace, q sqrt, r 1/x, n +/-, %
    Terminal    type any shell command (output is captured into the window), Up/Down history, Left/Right/Home/End/Del/Backspace
                line editing, PgUp/PgDn scrollback, Esc clears the line, `cd`, `cls`, `exit`; editors, `nc`, games and the
                nested prompt need the whole screen and run on the console (the desktop pauses and comes back);
                Ctrl-V or right click > Paste inserts the clipboard, right click > Copy All copies the scrollback
    Clipboard   one system clipboard for all windows: copy a path in Files, a selection in Code (Ctrl-C / Ctrl-X, or right click in the
                text: Cut, Copy, Paste, Select All, Select Line, Undo, Toggle Comment) and paste it anywhere (Ctrl-V / Paste)

The programs are separate Rust programs (`apps/*`, `libs/nova-clients`): `/apps/files.efi`, `clock`, `calc`, `terminal`, `logwin`;
they only work inside a session (`apps/clock` from the prompt says so). The window system is the `nova-wm` crate hosted by the
kernel; the look is `nova_gui::Look` (two-layer 3D edges, gradient title bars) with a proportional anti-aliased font. The client API
(windows with shared pixel surfaces, per-window event queues, `wait_event`, full-screen mode, `launch`, `run_console`) is
`libs/libc/include/nova/gui.h`, reached through `NovaServices.gui` (services protocol, version 4 today); see docs/DIRECTIONS.md.
The Rust tests (`cargo test -p nova-wm -p nova-kernel -p nova-clients`) run the real service and the clients on the host with a
scripted mouse and keyboard (`tests/cases/gui_*.in`).
