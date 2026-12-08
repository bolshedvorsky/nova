//! Manual pages, part 2: text tools, network tools, editors, desktop programs, games and developer tools.
use crate::{Group::*, Page};

pub const PAGES: &[Page] = &[
Page { name: "cat", group: Text, summary: "show files, or join them", body: "\
## SYNOPSIS
  cat [-n] [file...]
## OPTIONS
  -n  number the lines
## DESCRIPTION
No file (or -): the piped text.
## SEE ALSO
more, head, tail, type" },
Page { name: "head", group: Text, summary: "the first lines", body: "\
## SYNOPSIS
  head [-n N | -N] [file...]
## DESCRIPTION
Ten lines by default. With several files each is introduced by ==> name <==.
## SEE ALSO
tail, cat" },
Page { name: "tail", group: Text, summary: "the last lines", body: "\
## SYNOPSIS
  tail [-n N | -N] [file...]
## SEE ALSO
head, log" },
Page { name: "grep", group: Text, summary: "search for lines that match a pattern", body: "\
## SYNOPSIS
  grep [-ivnclrF] pattern [file...]
## OPTIONS
  -i  ignore case        -v  lines that do not match      -n  line numbers
  -c  only count         -l  only the names of files      -r  descend into directories
  -F  the pattern is plain text
## DESCRIPTION
Patterns know . * ^ $ and [..]. Exit status 0 when something matched, 1 when nothing did.
## EXAMPLES
  grep -in main *.rs | head -5
## SEE ALSO
find, sort, wc" },
Page { name: "wc", group: Text, summary: "count lines, words and bytes", body: "\
## SYNOPSIS
  wc [-lwc] [file...]
## SEE ALSO
grep, cat" },
Page { name: "sort", group: Text, summary: "sort lines", body: "\
## SYNOPSIS
  sort [-rnuf] [file...]
## OPTIONS
  -r  reverse     -n  by the number at the start of the line     -u  drop repeats     -f  ignore case
## SEE ALSO
uniq, cut" },
Page { name: "uniq", group: Text, summary: "report or omit repeated lines", body: "\
## SYNOPSIS
  uniq [-cdu] [file...]
## OPTIONS
  -c  count     -d  only the repeated lines     -u  only the lines that are not repeated
## DESCRIPTION
Compares neighbouring lines: sort first.
## SEE ALSO
sort" },
Page { name: "cut", group: Text, summary: "pick fields or characters from lines", body: "\
## SYNOPSIS
  cut -f list [-d char] [file...]       cut -c list [file...]
## DESCRIPTION
A list is numbers and ranges counted from 1: 1,3-5,7-. The default delimiter is a tab.
## SEE ALSO
tr, sort" },
Page { name: "tr", group: Text, summary: "translate or delete characters (piped text)", body: "\
## SYNOPSIS
  command | tr set1 set2         command | tr -d set1
## DESCRIPTION
Sets may use ranges: echo hello | tr a-z A-Z
## SEE ALSO
cut, rev" },
Page { name: "nl", group: Text, summary: "number the lines", body: "\
## SYNOPSIS
  nl [file...]
## SEE ALSO
cat" },
Page { name: "rev", group: Text, summary: "reverse each line", body: "\
## SYNOPSIS
  rev [file...]
## SEE ALSO
tr" },
Page { name: "seq", group: Text, summary: "print a sequence of numbers", body: "\
## SYNOPSIS
  seq [first [step]] last
## EXAMPLES
  seq 5          seq 10 -3 1
## SEE ALSO
sh" },
Page { name: "sleep", group: Text, summary: "wait", body: "\
## SYNOPSIS
  sleep seconds
## SEE ALSO
sh" },
Page { name: "uname", group: Text, summary: "the name of the system", body: "\
## SYNOPSIS
  uname [-a | -m]
## SEE ALSO
ver" },
Page { name: "xxd", group: Text, summary: "hex dump", body: "\
## SYNOPSIS
  xxd [file...]
## DESCRIPTION
Sixteen bytes a line: offset, hex, characters.
## SEE ALSO
cat, cmp" },
Page { name: "net", group: Network, summary: "the network interface: address, ping, up and down", body: "\
## SYNOPSIS
  net [status]               the interface: address, router, DNS, lease, counters (the devices when it is down)
  net up | dhcp              load the service if needed and get an address by DHCP
  net down                   give the address up and the device back to the firmware
  net ping [a.b.c.d] [n]     ping (default: the router, 4 times)
  net devices                the network devices the firmware offers
## DESCRIPTION
The user side of the resident network service, netd. The other tools (ping, wget...) bring the network up by
themselves. Details: docs/NETWORK.md.
## SEE ALSO
netd, ifconfig, ping" },
Page { name: "netd", group: Network, summary: "the resident network service", body: "\
## SYNOPSIS
  netd
## DESCRIPTION
Started once (net up does it): the image stays in memory, owns the first network device, keeps the address, the ARP
cache and the counters between programs, and answers ARP and pings while the kernel waits, even during a game. A
second start says `already loaded`. Connections nobody has used for 30 s are reset (a program stopped with Ctrl-C).
## SEE ALSO
net, svc" },
Page { name: "ifconfig", group: Network, summary: "the interface and its addresses", body: "\
## SYNOPSIS
  ifconfig [up | down]
## DESCRIPTION
Shows the address, mask, router, DNS server, lease and counters as Unix does. up asks for an address, down gives it up.
## SEE ALSO
net, arp, netstat" },
Page { name: "ping", group: Network, summary: "send echo requests to a host", body: "\
## SYNOPSIS
  ping [-c count] host
## DESCRIPTION
host is a name or a dotted address. One request a second (default 4), with round-trip times and the loss at the end.
Exit status 0 when something answered.
## EXAMPLES
  ping -c 3 example.com
## SEE ALSO
traceroute, net" },
Page { name: "arp", group: Network, summary: "the neighbours whose hardware address is known", body: "\
## SYNOPSIS
  arp
## SEE ALSO
ifconfig, netstat" },
Page { name: "netstat", group: Network, summary: "TCP connections and interface counters", body: "\
## SYNOPSIS
  netstat
## DESCRIPTION
One line for each of the (at most eight) TCP connections: local and foreign address, state, bytes waiting; then the
frame counters.
## SEE ALSO
ifconfig, nc, wget" },
Page { name: "host", group: Network, summary: "the addresses of a name (DNS)", body: "\
## SYNOPSIS
  host name
## DESCRIPTION
Asks the DNS server the network gave (A records, IPv4). The network service keeps an answer for as long as it says
(at most an hour); net down forgets them.
## SEE ALSO
ping, wget" },
Page { name: "traceroute", group: Network, summary: "the routers on the way to a host", body: "\
## SYNOPSIS
  traceroute host
## DESCRIPTION
Echo requests of growing lifetime; every router that answers is a hop. The addresses show your own network: think
before you paste the output anywhere.
## SEE ALSO
ping" },
Page { name: "ntpdate", group: Network, summary: "ask a time server for the time", body: "\
## SYNOPSIS
  ntpdate [server]
## DESCRIPTION
Default server pool.ntp.org. Query only: the clock is shown, not set.
## SEE ALSO
time, date" },
Page { name: "wget", group: Network, summary: "fetch a file over HTTP or HTTPS", body: "\
## SYNOPSIS
  wget [-k] [-c cafile] [-O file] http[s]://host[:port]/path
## OPTIONS
  -O file    save under this name (default: the last part of the address)
  -O -       print instead of saving
  -c cafile  the trusted root certificates, PEM (default /etc/ssl/cacert.pem)
  -k         for HTTPS: do not check the server's certificate
## DESCRIPTION
Follows up to five redirections. The download is kept in memory (32 MB at most) and written at the end. Says which
step failed: connecting, sending, receiving.
HTTPS is TLS 1.3, or 1.2 for older servers (AES-128-GCM), written for Nova. The server must show a certificate chain that leads to one of
the trusted roots, is valid now (the real-time clock is used) and names the host, and it must sign the handshake with
that certificate's key (ECDSA P-256/P-384, RSA). make-disk.sh installs the Mac's root certificates as
/etc/ssl/cacert.pem. A host given as an IP address cannot match a certificate's names. With -k nothing is checked:
do not send anything secret that way.
## SEE ALSO
nc, httpd, host" },
Page { name: "nc", group: Network, summary: "a TCP connection: connect to a port, or wait for one", body: "\
## SYNOPSIS
  nc [-w seconds] [-i file] [-o file] host port
  nc -l [-w seconds] [-i file] [-o file] port
## DESCRIPTION
Connects (or, with -l, listens on the port and takes the first connection, waiting up to a minute). What is piped in
is sent; what comes back is printed until the other side closes or is silent for the -w time (default 5 s). One
connection, no typing interactively.
Pipes and the console carry text only, so for binary data use -i file (send this file instead of the input) and -o file
(save what arrives instead of printing it).
## EXAMPLES
  echo hello | nc 192.168.64.1 8000
  cat request.txt | nc example.com 80
  nc -l 9000                     (then, on the Mac: echo hi | nc <Nova's address> 9000)
  nc -l -o /tmp/up 9000          save a file the Mac sends
  nc -i big.bin 192.168.64.1 8002   send a file
## SEE ALSO
wget, httpd, netstat" },
Page { name: "httpd", group: Network, summary: "a small web server for a directory", body: "\
## SYNOPSIS
  httpd [-p port] [directory]
## DESCRIPTION
Serves the files below the directory (default: the current one) on a port (default 8080), one connection at a time,
HTTP/1.0, GET and HEAD. A directory shows its index.html, or a listing. Paths that try to leave the directory are
refused. Every request is printed. Ctrl-C stops it. Open http://<Nova's address>:8080/ from the Mac (ifconfig shows
the address).
## SEE ALSO
nc, wget, netstat" },
Page { name: "edit", group: Editors, summary: "full-screen text editor (blue)", body: "\
## SYNOPSIS
  edit [file]
## KEYS
  Ctrl-S save   Ctrl-Q / Esc quit   Ctrl-F find   Ctrl-N next   Ctrl-G go to line   Ctrl-K / Ctrl-U cut / paste line
  Ctrl-L line numbers   Ctrl-Z undo   F12 redo   F1 every key
## DESCRIPTION
Nova menu > Text Editor opens it in a window. A new file is created by its first save. Files up to 256 KB.
## SEE ALSO
nano, code, ed" },
Page { name: "nano", group: Editors, summary: "full-screen text editor (nano keys)", body: "\
## SYNOPSIS
  nano [file]
## KEYS
  ^G help   ^O write out   ^X exit   ^W where is   ^\\ replace   ^K cut line   ^U paste   ^C position   ^R insert a file
  ^_ go to line   ^Y / ^V page up / down   ^A / ^E line start / end   Ctrl-Z undo   F12 redo
## SEE ALSO
edit, code, ed" },
Page { name: "code", group: Editors, summary: "the code editor, with a Run button for Rust programs", body: "\
## SYNOPSIS
  code [file.rs]
## DESCRIPTION
A desktop window: syntax colours, line numbers, output panel. Run (F5 / Ctrl-R) saves, builds with nrc and runs;
Build is F6 / Ctrl-B. Find Ctrl-F, go to line Ctrl-G, comment Ctrl-T, undo/redo Ctrl-Z / Ctrl-Y, F1 help, Ctrl-Q quit.
## SEE ALSO
nrc, edit" },
Page { name: "terminal", group: Desktop, summary: "the Command Prompt window of the desktop", body: "\
## SYNOPSIS
  Nova menu > Command Prompt
## DESCRIPTION
Any shell command; the output is captured into the window. Up/Down history, line editing, PgUp/PgDn scrollback, Esc
clears the line, exit closes. Editors, games and the nested prompt take the whole screen and the desktop comes back.
Ctrl-V or right click > Paste; right click > Copy All.
## SEE ALSO
sh, gui" },
Page { name: "files", group: Desktop, summary: "the file manager window", body: "\
## SYNOPSIS
  Nova menu > Files
## KEYS
  Enter / double click open   Backspace up   F2 rename   Del delete   Ctrl-N new file   Ctrl-X / C / V cut, copy, paste
  F5 refresh   a letter jumps to the next name
## DESCRIPTION
Folder tree on the left, Name / Size / Type columns (click a header to sort). .efi programs run, other files open in
the editor, .rs files in the code editor.
## SEE ALSO
ls, cp, mv" },
Page { name: "clock", group: Desktop, summary: "the Clock window", body: "\
## SYNOPSIS
  Nova menu > Clock
## SEE ALSO
time" },
Page { name: "activity", group: Desktop, summary: "the Activity Monitor: CPU, memory, disk and network per program", body: "\
## SYNOPSIS
  Nova menu > Activity Monitor
## DESCRIPTION
Tabs CPU, Memory, Disk and Network (keys 1-4). The Network tab shows bytes received and sent by each program, with
rates and a graph; background traffic (answering pings) is the kernel's. Click a header to sort.
## SEE ALSO
ps, cores, net" },
Page { name: "logwin", group: Desktop, summary: "the Log Console window", body: "\
## SYNOPSIS
  Nova menu > Log Console
## DESCRIPTION
The kernel log with scrollback and a level and facility filter. Keys 1-6 level, f / F facility, Space follow.
## SEE ALSO
log, logview" },
Page { name: "logview", group: Desktop, summary: "full-screen kernel log viewer", body: "\
## SYNOPSIS
  logview
## KEYS
  Up Down PgUp PgDn Home End   Space follow   1-6 level   f / F facility   / search   n / N next   c clear   q quit
## SEE ALSO
log, logwin" },
Page { name: "desktop", group: Desktop, summary: "the window manager (resident)", body: "\
## DESCRIPTION
Not run by hand: gui calls it. Windows have minimise, maximise and close buttons, the taskbar has a button per window,
Alt+F4 closes the active window and Alt+Space opens its system menu.
## SEE ALSO
gui" },
Page { name: "realms", group: Games, summary: "Nova Realms, a real-time strategy game", body: "\
## SYNOPSIS
  realms
## KEYS
  Mouse: left click selects, drag a box selects a group (9 at most), right click orders (move, attack, harvest, repair)
  B build menu (H hall, F farm, R barracks, L lumber mill, S blacksmith, T tower, K stables, C church)
  M move   A attack-move   S stop   R repair   arrows or screen edges scroll   Space jump to the last attack
  P pause   F10 or Esc menu
## SEE ALSO
winmine, doom" },
Page { name: "winmine", group: Games, summary: "Minesweeper", body: "\
## SYNOPSIS
  winmine
## KEYS
  Left click opens a cell, right click cycles flag / ? / none, both buttons (or middle) on a number chords, the smiley
  starts a new game. Keyboard: arrows move a cursor, Space / Enter reveal, F flag, M question mark, C chord, F2 new
  game, F10 menu, Ctrl-Q quit.
## SEE ALSO
realms" },
Page { name: "doom", group: Games, summary: "Doom (the doomgeneric port, with Freedoom)", body: "\
## SYNOPSIS
  doom [engine options]
## KEYS
  arrows move and turn   z / f / Ctrl fire   Space use   x run   , . strafe   1-7 weapons   Tab map   Esc menu
## DESCRIPTION
Extra arguments go to the game: doom -skill 4 -warp 1 1. Needs /usr/share/games/freedoom1.wad.
## SEE ALSO
realms" },
Page { name: "diablo", group: Games, summary: "Diablo (Devilution port)", body: "\
## SYNOPSIS
  diablo
## DESCRIPTION
DevilutionX on Nova's SDL back end. Needs DIABDAT.MPQ (yours) or the free shareware data. Mouse to move and act, Esc
for the game menu. No sound. See docs/GAMES.md.
## SEE ALSO
doom" },
Page { name: "nrc", group: Developer, summary: "the Rust-subset compiler (self-hosting)", body: "\
## SYNOPSIS
  nrc [--no-rt] [-r rt.rs] [--extern name=lib.rs] prog.rs [-o out.efi]
## DESCRIPTION
Compiles a program in the Rust subset described in docs/NRC.md to a UEFI program. foo.rs becomes foo.efi next to
it. The code editor's Run button uses it.
## EXAMPLES
  nrc /usr/src/nrc/examples/fib.rs -o fib.efi && ./fib.efi
## SEE ALSO
code, hello" },
Page { name: "hello", group: Developer, summary: "the first Nova program: prints its arguments", body: "\
## SYNOPSIS
  hello [arg...]
## DESCRIPTION
Proves the toolchain: prints argc and argv and exits with 0x2b, so the shell shows [exit 0x2b].
## SEE ALSO
systest, nrc" },
Page { name: "systest", group: Developer, summary: "conformance checks of the firmware and kernel", body: "\
## SYNOPSIS
  systest
## DESCRIPTION
Runs every check in a scratch directory rtest_d (removed again). Exit 0 only when all pass. Run it twice.
## SEE ALSO
crash, hello" },
Page { name: "crash", group: Developer, summary: "fault on purpose, to test that the kernel carries on", body: "\
## SYNOPSIS
  crash read | write | jump | undef | abort | panic | null | kernel | leak
  crash spin [seconds]
## DESCRIPTION
Each makes the program fault; the kernel ends it and goes on. leak takes memory, a file and a timer first. spin computes
without calling the kernel (Ctrl-C stops it). kernel writes into the kernel's code.
## SEE ALSO
systest, cores" },
Page { name: "cores", group: Developer, summary: "the processor cores and what they do", body: "\
## SYNOPSIS
  cores               how many, and primes counted on one core and on all of them
  cores load [S]      keep every core computing for S seconds (default 10)
  cores crash         a part writes to address 0 on another core: the job fails, the system goes on
## SEE ALSO
activity" },
Page { name: "probe", group: Developer, summary: "report the display, USB devices and pointer reports", body: "\
## SYNOPSIS
  probe [serial [take]]
## DESCRIPTION
Prints the graphics mode, the USB interfaces the firmware found, raw reports of the tablet for 8 s (move the mouse),
and the pointer devices before and after connect all.
## SEE ALSO
gopmodes" },
Page { name: "gopmodes", group: Developer, summary: "list or switch the firmware's graphics modes", body: "\
## SYNOPSIS
  gopmodes [n]
## DESCRIPTION
Lists the modes, the current one marked; with n switches (then cls).
## SEE ALSO
mode" },
Page { name: "sertx", group: Developer, summary: "send piped text out of the serial port", body: "\
## SYNOPSIS
  echo text | sertx
## DESCRIPTION
Also prints it. The machine running the VM reads what happens inside as it happens (the smoke test does).
## SEE ALSO
trace" },
];
