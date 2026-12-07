//! Manual pages, part 1: the shell and the system commands built into the kernel, the shell language, and the file tools.
use crate::{Group::*, Page};

pub const PAGES: &[Page] = &[
Page { name: "sh", group: Shell, summary: "the command language of the prompt and of scripts", body: "\
## SYNOPSIS
  sh script.sh [arg...]      ./script.sh [arg...]      (the prompt itself is the same shell)
## DESCRIPTION
A POSIX-style shell (libs/nova-sh). Type a command, or a program's name: /bin is searched.
  quoting       'text'  \"text with $vars\"  \\x
  variables     name=value   $name  ${name:-default}  $?  $#  $1  \"$@\"
  substitution  $(command)   $((1 + 2 * 3))
  wildcards     *  ?  [a-z]  and ~ for home
  lists         a ; b    a && b    a || b    ! a
  pipes         a | b | c        redirects  > file  >> file  < file
  control       if/elif/else/fi  while/until/do/done  for x in ...  case  { ...; }  functions
## BUILT IN
cd echo export unset set shift test [ true false exit return break continue eval . source sh
plus the kernel commands (see help, man help).
## LIMITS
No background jobs (&) and no job control. Every variable is in the environment (32 at most). 2> is accepted and ignored.
Pipe stages run one after the other, so an endless producer never ends. An open quote or block continues on the next
line. Ctrl-C stops loops. /etc/profile runs at boot.
## EXAMPLES
  for f in *.rs; do wc -l $f; done
  n=$(ls /bin | wc -l); echo $((n * 2))
  [ -f a.txt ] && cat a.txt || echo missing
## SEE ALSO
test, echo, cd, ls, grep" },
Page { name: "test", group: Shell, summary: "check file types and compare values ([ is the same)", body: "\
## SYNOPSIS
  test expression        [ expression ]
## EXPRESSIONS
  -f file   a file exists         -d dir    a directory exists      -e path  exists
  -z str    empty string          -n str    not empty        -s file  exists and is not empty
  a = b     equal strings         a != b    different
  n -eq m   -ne -lt -le -gt -ge   numbers
  ! expr    not                   expr -a expr / -o expr   and / or
## EXAMPLES
  [ -f a.txt ] && cat a.txt || echo missing
## SEE ALSO
sh" },
Page { name: "echo", group: Shell, summary: "print its arguments", body: "\
## SYNOPSIS
  echo [-n] text...
## DESCRIPTION
Prints the arguments separated by spaces and a newline (-n: no newline). Built into the shell.
## SEE ALSO
sh, cat" },
Page { name: "export", group: Shell, summary: "variables and arguments: export, unset, set, shift", body: "\
## SYNOPSIS
  export name=value...     unset name...     set [-- arg...]     shift [n]
## DESCRIPTION
Every variable is in the environment (32 at most), so export only sets. unset removes a variable or function. set
without arguments lists the variables, with arguments it replaces $1, $2... shift drops the first n (default 1).
## SEE ALSO
sh" },
Page { name: "cd", group: Shell, summary: "change the current directory", body: "\
## SYNOPSIS
  cd [directory]
## DESCRIPTION
No argument: the home directory (/root). The prompt shows the current directory. Paths use / and may be relative
(.. and sub/x). In the desktop's Command Prompt a cd inside a longer line lasts only for that line.
## SEE ALSO
pwd, ls, tree" },
Page { name: "help", group: System, summary: "the short list of the kernel's commands", body: "\
## SYNOPSIS
  help [command]
## DESCRIPTION
Lists the commands built into the kernel with one line each, or the usage of one. Programs in /bin are not listed
there: man lists everything, with every option.
## SEE ALSO
man, mods, svc" },
Page { name: "man", group: System, summary: "this manual", body: "\
## SYNOPSIS
  man                  the index of every command and program (full screen)
  man name             the page of one command
  man -l               the index as plain text
  man -k word          the commands whose name or summary has the word
  man -p name          the page as plain text (also when the output is piped)
## KEYS
  Up Down PgUp PgDn Home End   move          Enter  open the page under the bar     q Esc   back, then quit
  /  search the index (names and summaries)  n   next hit                          Tab  next group
  In a page: Up Down PgUp PgDn Space  scroll,  / search the page, n next hit,  q Esc  back to the index.
## DESCRIPTION
One page for each command of the kernel, each part of the shell language and each program in /bin, written by hand
next to the code (apps/man/core). A test fails when a program has no page. From the desktop: Nova menu > Manual.
## EXAMPLES
  man ls          man -k network          man -p ping | more
## SEE ALSO
help, sh" },
Page { name: "ver", group: System, summary: "show the Nova version", body: "\
## SYNOPSIS
  ver
## DESCRIPTION
Prints Nova <major>.<minor>.<n>: the base version (VERSION file) and the number of prompts that built the system so far.
## SEE ALSO
about, uname" },
Page { name: "about", group: System, summary: "about Nova", body: "\
## SYNOPSIS
  about
## SEE ALSO
ver" },
Page { name: "time", group: System, summary: "show the current date and time", body: "\
## SYNOPSIS
  time
## SEE ALSO
date, ntpdate" },
Page { name: "date", group: System, summary: "show the current date", body: "\
## SYNOPSIS
  date
## SEE ALSO
time, ntpdate" },
Page { name: "mem", group: System, summary: "free and total memory", body: "\
## SYNOPSIS
  mem
## SEE ALSO
df, svc" },
Page { name: "color", group: System, summary: "set the text colours of the console", body: "\
## SYNOPSIS
  color <bg><fg>        color none
## DESCRIPTION
Two hexadecimal digits, background then foreground, as in the old DOS: color 1f is white on blue. `color none`
resets. Colours: 0 black 1 blue 2 green 3 cyan 4 red 5 magenta 6 brown 7 grey 8 dark grey 9-f the light ones.
## SEE ALSO
cls, mode" },
Page { name: "cls", group: System, summary: "clear the screen (clear is the same)", body: "\
## SYNOPSIS
  cls
## SEE ALSO
color" },
Page { name: "mode", group: System, summary: "list or switch the screen resolution", body: "\
## SYNOPSIS
  mode                 list the modes of the display, the current one marked
  mode N               switch to mode number N
  mode WxH             switch to that resolution, e.g. mode 1920x1200
  mode default         back to the default
## DESCRIPTION
The choice is saved in /etc/nova.ini for the next boot. The text console follows the new resolution.
## SEE ALSO
gopmodes, color" },
Page { name: "command", group: System, summary: "start a nested command prompt", body: "\
## SYNOPSIS
  command
## DESCRIPTION
A second shell in the same console; exit returns. The desktop's Command Prompt does not need it.
## SEE ALSO
sh, gui" },
Page { name: "reboot", group: System, summary: "restart the machine", body: "\
## SYNOPSIS
  reboot [-f]
## DESCRIPTION
Restarts through PSCI. Files not yet written are synced first. When the disk refuses some of them (it is full),
they are listed and the machine keeps running; -f restarts anyway and loses them.
## SEE ALSO
shutdown, sync" },
Page { name: "shutdown", group: System, summary: "power off", body: "\
## SYNOPSIS
  shutdown [-f]
## DESCRIPTION
Writes cached files, then powers off. Like reboot, refuses while the disk will not take a file, unless -f.
## SEE ALSO
reboot, sync" },
Page { name: "gui", group: System, summary: "open the desktop", body: "\
## SYNOPSIS
  gui
## DESCRIPTION
Starts the desktop session: taskbar along the top, the Nova menu, windows. Needs a display, a keyboard and the
tablet. Nova menu > Exit Nova (or Alt+F4 on the last window's menu) returns to the prompt; the desktop stays loaded,
so the clipboard survives. `make run` boots straight into it (startup=gui in /etc/nova.ini).
## SEE ALSO
terminal, files, man" },
Page { name: "log", group: System, summary: "the kernel log: show, follow, filter, save", body: "\
## SYNOPSIS
  log [-n N] [-l level] [-f facility]     the last N entries (default 20; everything when the output is piped)
  log -c                                  clear the log
  log tail                                the latest entries, then new ones until a key is pressed
  log level                               show the thresholds
  log level <facility|all|default|file> <level>      change one (all: back to the default)
  log save | save-config                  write /var/log/nova.log | write the thresholds into /etc/nova.ini
  log stats
## DESCRIPTION
Levels: critical error warning info debug verbose. Facilities: kernel disk fs exec shell display input gui posix app
(`log level` lists them all). `dmesg` is the same command.
## SEE ALSO
logview, logwin, trace" },
Page { name: "trace", group: System, summary: "the system trace: recent events, streamed to the serial port", body: "\
## SYNOPSIS
  trace [on | off | dump | show]
## DESCRIPTION
A ring of the latest kernel events, also sent out of the serial port, so the machine running the VM can read it when
the screen is stuck. dump prints it, show lists what is traced. See docs/LOGGING.md.
## SEE ALSO
log, sertx" },
Page { name: "mods", group: System, summary: "list the loaded command modules", body: "\
## SYNOPSIS
  mods
## SEE ALSO
help, svc" },
Page { name: "svc", group: System, summary: "list the registered services", body: "\
## SYNOPSIS
  svc
## DESCRIPTION
The resident services (desktop, net) and how many background rounds ran inside programs.
## SEE ALSO
net, netd, gui" },
Page { name: "ps", group: System, summary: "list the running programs", body: "\
## SYNOPSIS
  ps
## SEE ALSO
kill, activity" },
Page { name: "kill", group: System, summary: "end a desktop program", body: "\
## SYNOPSIS
  kill pid...
## DESCRIPTION
Ends programs running as desktop windows (pids from ps).
## SEE ALSO
ps" },
Page { name: "exec", group: System, summary: "run a native ARM64 UEFI program", body: "\
## SYNOPSIS
  exec program.efi [args]        or just the program's name
## DESCRIPTION
Programs are looked up in the current directory and /bin. After a program ends the shell shows [exit 0x..] when the
status is not 0. Ctrl-C stops a program that prints or does file I/O.
## SEE ALSO
sh, which" },
Page { name: "sync", group: Files, summary: "write cached file data to the disk", body: "\
## SYNOPSIS
  sync
## DESCRIPTION
Writes are cached and reach the disk when a command ends; sync does it now. cache=writethrough in /etc/nova.ini
writes at once.

A write that fails (a full disk) is warned about after the command. The file stays in memory and every sync tries
again; sync lists what is still unwritten and ends with status 1.
## SEE ALSO
df" },
Page { name: "df", group: Files, summary: "disk usage summary", body: "\
## SYNOPSIS
  df
## SEE ALSO
du, mem" },
Page { name: "tree", group: Files, summary: "show the directory tree", body: "\
## SYNOPSIS
  tree [directory]
## SEE ALSO
ls, find" },
Page { name: "dir", group: Files, summary: "list the current directory (DOS style)", body: "\
## SYNOPSIS
  dir
## SEE ALSO
ls" },
Page { name: "type", group: Files, summary: "show a file (DOS style)", body: "\
## SYNOPSIS
  type file
## SEE ALSO
cat, more" },
Page { name: "more", group: Files, summary: "show text a page at a time", body: "\
## SYNOPSIS
  more [file]        command | more
## DESCRIPTION
Space or Enter: continue, q: quit.
## SEE ALSO
cat, man" },
Page { name: "ed", group: Editors, summary: "the line editor", body: "\
## SYNOPSIS
  ed [-a] file
## DESCRIPTION
Line at a time: type lines; a line with only a dot saves and ends. -a appends to an existing file.
## SEE ALSO
nano, edit, code" },
Page { name: "calc", group: Tools, summary: "integer arithmetic at the prompt; the Calculator window", body: "\
## SYNOPSIS
  calc a op b          op is + - * / %          Nova menu > Calculator
## DESCRIPTION
At the prompt, integers only; quote the star: calc 6 '*' 7 (the shell also does $((6 * 7))).
The Calculator window takes buttons or keys 0-9 . + - * / = Enter, c / Esc clear, Del clear entry, q sqrt, r 1/x, n +/-, %.
## SEE ALSO
sh, seq" },
Page { name: "ls", group: Files, summary: "list directory contents", body: "\
## SYNOPSIS
  ls [-la1hRd] [path...]
## OPTIONS
  -l  long: size, date, name     -a  also names starting with a dot     -1  one per line (also when piped)
  -h  sizes the human way (with -l)     -R  descend into directories     -d  list a directory itself
## DESCRIPTION
Wildcards * and ? work in the last part of a path. Directories first.
## SEE ALSO
dir, tree, find" },
Page { name: "cp", group: Files, summary: "copy files and directories", body: "\
## SYNOPSIS
  cp [-rv] from... to
## OPTIONS
  -r  copy directories      -v  say what is copied
## SEE ALSO
mv, rm" },
Page { name: "mv", group: Files, summary: "move or rename", body: "\
## SYNOPSIS
  mv [-v] from... to
## SEE ALSO
cp, rm" },
Page { name: "rm", group: Files, summary: "remove files", body: "\
## SYNOPSIS
  rm [-rfv] file...
## OPTIONS
  -r  directories too     -f  no complaint when missing     -v  say what is removed
## SEE ALSO
rmdir, cp" },
Page { name: "mkdir", group: Files, summary: "make directories", body: "\
## SYNOPSIS
  mkdir [-p] directory...
## OPTIONS
  -p  make the parents too, no complaint when it exists
## SEE ALSO
rmdir" },
Page { name: "rmdir", group: Files, summary: "remove empty directories", body: "\
## SYNOPSIS
  rmdir directory...
## SEE ALSO
rm, mkdir" },
Page { name: "touch", group: Files, summary: "create empty files", body: "\
## SYNOPSIS
  touch file...
## SEE ALSO
cat" },
Page { name: "du", group: Files, summary: "disk space used by files and directories", body: "\
## SYNOPSIS
  du [-sh] [path...]
## OPTIONS
  -s  only the total     -h  human readable sizes (default: KiB)
## SEE ALSO
df, ls" },
Page { name: "find", group: Files, summary: "search a directory tree", body: "\
## SYNOPSIS
  find [dir...] [-name pattern] [-type f|d]
## DESCRIPTION
-name takes * and ? (case does not matter, -iname is the same). -type f files only, d directories only.
## EXAMPLES
  find /bin -name 'n*'
## SEE ALSO
ls, grep, tree" },
Page { name: "cmp", group: Files, summary: "compare two files", body: "\
## SYNOPSIS
  cmp file1 file2
## DESCRIPTION
Silent when the files are the same; otherwise says where they first differ. Exit status 1 when they differ.
## SEE ALSO
grep" },
Page { name: "pwd", group: Files, summary: "print the current directory", body: "\
## SYNOPSIS
  pwd
## SEE ALSO
cd" },
Page { name: "which", group: Files, summary: "where a program is", body: "\
## SYNOPSIS
  which program...
## SEE ALSO
exec, ls" },
Page { name: "basename", group: Files, summary: "the last part of a path", body: "\
## SYNOPSIS
  basename path [suffix]
## SEE ALSO
dirname" },
Page { name: "dirname", group: Files, summary: "a path without its last part", body: "\
## SYNOPSIS
  dirname path
## SEE ALSO
basename" },
Page { name: "tee", group: Files, summary: "copy input to files and to the output", body: "\
## SYNOPSIS
  command | tee [-a] file...
## OPTIONS
  -a  append instead of replacing
## SEE ALSO
cat" },
];
