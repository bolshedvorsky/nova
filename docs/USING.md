# Using Nova

How to use the system: the shell, files, keyboard, the desktop, the file manager and the editors. For a quick start see the [README](../README.md); to test everything see [TESTING.md](TESTING.md).

## Using it
`help` lists everything (generated from the registry); `help <cmd>` explains one; `mods` lists modules.
Up/Down recall command history. The prompt is a POSIX-style shell (`libs/nova-sh`):

    ls -l *.rs | sort -r              grep -in main big.txt | head -5
    name=World; echo "Hello $name"    n=$(ls /bin | wc -l); echo $((n * 2))
    [ -f a.txt ] && cat a.txt || echo missing
    for f in *.rs; do wc -l $f; done  ./demo.sh Sergey       sh script.sh arg

* Quoting `' " \`, variables `$x ${x:-default} $? $# $1 "$@"`, `$(command)`, `$((arithmetic))`, globs `* ? [a-z]`, `~`.
* `; && || !`, pipes, `> >> <`, `{ }`, `if/elif/else`, `while`, `until`, `for`, `case`, functions.
* Built in: `cd echo export unset set shift test [ true false exit return break continue eval . sh`, plus the kernel's
  commands (`help`).
* An open quote or block continues on the next line (`>` prompt); Ctrl-C stops loops.
* `/etc/profile` runs at boot. Quote `*` when you mean the character: `calc 6 '*' 7`.
* Unlike POSIX: no background jobs (`&`) and no job control; every variable is in the environment (32 at most); one output
  stream (`2>` is accepted and ignored); pipe stages run one after the other, so an endless producer never ends.
* Paths use `/` (`\` quotes the next character). The DOS prompt, `%VAR%` and `.bat` files are gone.
* In the desktop's Command Prompt a command is one line, and a `cd` inside a longer line lasts only for that line.

## Clipboard between the Mac and Nova (`scripts/vmclip.py`)

VirtualBox's own clipboard sharing needs Guest Additions, which Nova does not have, so Nova brings its own bridge: the VM's serial port is connected (by `scripts/run-vbox.sh`) to a unix socket, `disk/nova-serial.sock`, and the desktop session speaks a small checksummed protocol over it (`libs/nova-wm/src/bridge.rs`). It works while the Nova desktop is running.

```
scripts/vmclip.py watch       # keep both clipboards in sync: Cmd-C on the Mac, then Ctrl-V in Nova; Ctrl-C in Nova, then Cmd-V on the Mac
scripts/vmclip.py push        # one shot: the Mac clipboard (or `push file.rs`) into Nova's clipboard
scripts/vmclip.py pull        # one shot: Nova's clipboard onto the Mac
```

Only one `vmclip.py` can hold the socket (stop `watch` before `push`/`pull`). Text up to 64 KiB, UTF-8, tabs and newlines kept; a 40 KB clipboard crosses in about half a second. While the desktop session runs Nova owns the serial port (the firmware's serial console is detached, and re-attached when the session ends). If the VM was started some other way than `run-vbox.sh`, run `VBoxManage modifyvm Nova --uart1 0x3F8 4 --uart-mode1 server "$PWD/disk/nova-serial.sock"` with the VM off.

### Typing text in (`scripts/vmpaste.sh`)

The fallback that needs nothing in the guest: `scripts/vmpaste.sh` types the Mac clipboard (or `vmpaste.sh file.rs`, or `... | vmpaste.sh -`) through the virtual keyboard into the focused window; `-e` adds a final Enter. It is slow and an editor with auto-indent will indent the text again, so prefer `vmclip.py` for code.

## Starting on the desktop
`make run` boots straight into the desktop: `scripts/make-disk.sh` adds `startup=gui` to `/etc/nova.ini` when the file has no `startup=`
line, and the kernel runs that command after boot (before the first prompt). When the desktop ends (File > Exit Nova) the shell
prompt follows. To get the prompt first, set an empty value or `startup=none` in `/etc/nova.ini` (it is never overwritten once present);
any shell command works there, e.g. `startup=nc`.

## Files and persistence
Files and directories live on the boot disk (`disk/nova.vdi`, a FAT volume) and survive reboots.
`make run` only swaps the OS binary and `/apps` on that disk; `FRESH=1 make disk` wipes it. Paths use `/` or `\`, can be
relative (`..`, `sub/x`) and the prompt shows the current directory. Limits: 4096 entries, 64 MB per file (the editors and `nc`: 256 KB),
paths up to 95 characters, 12 levels deep. Tools: see below.

## Unix tools
Programs in `/bin` (`apps/coreutils`):

| For | Tools |
|---|---|
| Files | `ls [-la1hRd]`, `cp [-r]`, `mv`, `rm [-rf]`, `mkdir [-p]`, `rmdir`, `touch`, `du [-sh]`, `find [-name] [-type]`, `cmp` |
| Text | `cat [-n]`, `head`/`tail [-n]`, `grep [-ivnclrF]`, `wc [-lwc]`, `sort [-rnuf]`, `uniq [-cdu]`, `cut -f/-c [-d]`, `tr [-d]`, `nl`, `rev`, `xxd`, `tee [-a]` |
| Other | `pwd`, `which`, `basename`, `dirname`, `seq`, `sleep`, `uname` |

Built into the shell: `cd tree df more echo set` and the batch words. Wildcards (`*`, `?`) work in the last part of a path.
`grep` patterns know `. * ^ $ [..]`. Quote an argument that contains spaces; a quoted `*` is still expanded.

## Keyboard
The ARM UEFI firmware has no PS/2 driver, so the VM must use a **USB keyboard** (`scripts/run-vbox.sh` sets
`--usb-xhci on --keyboard usb --mouse usbtablet` every time). With a PS/2 keyboard nothing can be typed.
This also lets you script the VM:

    VBoxManage controlvm Nova keyboardputstring "dir"; VBoxManage controlvm Nova keyboardputscancode 1c 9c   # Enter

(Shifted symbols can be mangled by this scripted typing; real typing is fine.)

The text console fills the screen at any resolution (glyph size follows the height). In `/etc/nova.ini`,
`console_scale=1`..`4` picks the size and `console=firmware` keeps the firmware's small console.

The desktop stays in memory after **Exit Nova**: `gui` comes back with the same clipboard (windows start fresh).

File writes are cached and reach the disk when the command ends (`sync` writes them now). Powering off in the middle of
a batch file can lose what it wrote; `cache=writethrough` in `/etc/nova.ini` writes at once.

**Ctrl-C** stops a long listing, a batch file, or a program that is printing or doing file I/O (it ends with
`[exit 0x82]`), at the prompt and in the desktop Terminal. A program that only computes cannot be stopped, and the editors
keep Ctrl-C for themselves.

## nc - Nova Commander
A separate Rust program (`/bin/nc.efi`, sources `apps/nc` and `apps/nc/core`; type `nc` or `nc <directory>`). It draws on the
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
                Keyboard: Alt+F4 closes the active window, Alt+Space opens its system menu (Up/Down, Enter, Esc)
    Files       the file manager: a folder tree on the left (starts at /; +/- expand, click shows a folder), Up button, address, Name / Size / Type columns (click a header to sort), folders first.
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

The programs are separate Rust programs (`apps/*`, `libs/nova-clients`): `/bin/files.efi`, `clock`, `calc`, `terminal`, `logwin`;
they only work inside a session (`apps/clock` from the prompt says so). The window system is the `nova-wm` crate hosted by the
kernel; the look is `nova_gui::Look` (two-layer 3D edges, gradient title bars) with a proportional anti-aliased font. The client API
(windows with shared pixel surfaces, per-window event queues, `wait_event`, full-screen mode, `launch`, `run_console`) is
`libs/libc/include/nova/gui.h`, reached through `NovaServices.gui` (services protocol, version 4 today); see docs/DIRECTIONS.md.
The Rust tests (`cargo test -p nova-wm -p nova-kernel -p nova-clients`) run the real service and the clients on the host with a
scripted mouse and keyboard (`tests/cases/gui_*.in`).
