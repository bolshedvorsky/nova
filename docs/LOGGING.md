# Logging in Nova

Nova has one kernel log: producers (kernel code, programs) write structured entries into a RAM ring buffer; consumers
read them with the `log` shell command, the text viewer `logview`, the desktop window `logwin`, or from `/var/log/nova.log`.
Diagram: [ARCHITECTURE.md](ARCHITECTURE.md), section "Logging".

## Entries, levels, facilities
An entry is `{time since Nova started (ms), facility, level, text}`, 128 bytes, text cut at 111 characters.

| Level | Number | Typical use |
|---|---|---|
| `critical` | 0 | the system cannot continue as intended |
| `error` | 1 | an operation failed (disk write, program refused to load) |
| `warning` | 2 | something odd that was survived |
| `info` | 3 | milestones: boot steps, program start/exit, mode changes (default threshold) |
| `debug` | 4 | details: every file loaded, services calls, windows created |
| `verbose` | 5 | firehose: pointer reports (rate-limited to 4 per second) |

Facilities are separate logs with their own threshold: `kernel` (boot, memory), `disk` (FAT load/rescan/write), `fs`
(RAM store), `exec` (program start/exit, spawn), `shell`, `display` (modes, GOP), `input` (keyboard, USB tablet,
pointer), `gui` (desktop session, clients, windows), `posix` (services protocol), `app` (programs: syslog, `nova_log`).

An entry is kept when its level is at or below its facility's threshold (own setting, else the default; default `info`).

## The ring buffer
`kernel/src/klog.rs`: 1024 slots of 128 bytes (128 KiB), oldest overwritten. Counters: entries written, entries lost
(overwritten, or refused because a firmware callback interrupted a writer). Logging never allocates and never calls the
firmware, so it works from early boot and from the USB tablet transfer callback (raised TPL). The first
`klog::init` call is the first line of the kernel's entry; time zero is that moment.

## The `log` command (alias `dmesg`)
```
log                       the last 20 entries (everything when piped: log | find "disk"); coloured by level
log -n 50 -l warning -f disk     last 50, at least warning, only facility disk
log -c                    clear the buffer
log tail                  show the last 10, then follow until a key is pressed
log level                 show the thresholds
log level disk debug      set one facility;  log level all warning = default + clear every override
log level default info | log level file debug     default threshold | threshold of /var/log/nova.log
log save                  write pending entries to /var/log/nova.log now (also retries after a write error)
log save-config           write the thresholds into /etc/nova.ini
log stats                 buffer fill, lost entries, file sink state
```

## /var/log/nova.log
Entries at or above the file threshold (`log level file`, default `info`) are appended at safe points: after every
shell command, when a program exits, on every critical/error entry (immediately, except inside firmware callbacks),
before `reboot`/`shutdown`, when the desktop ends, and at `log save`. They are batched in a 4 KiB buffer, so one flush is
one write. At boot the previous log is copied to `/var/log/nova.log.1`; a log over 200 000 bytes is rotated the same way. A write
error switches the file sink off (one error entry says so; no recursion) until `log save`. If entries were overwritten
before they were written, the file gets a `-- N log entries lost --` line.
Line format: `[   12.345] I disk     volume loaded: 41 files, 6 directories in 18 ms`.

## /etc/nova.ini
```
loglevel=warning        # default threshold
logfile=debug           # threshold of /var/log/nova.log
log.disk=debug          # one facility
```
Read at boot (after the disk is loaded: entries logged before that use the defaults). Other keys (`resolution=`) are kept
when `log save-config` rewrites the file.

## Viewers
- `/bin/logview.efi` (text mode, `nova-tui`): Up/Down/PgUp/PgDn/Home/End scroll, End or Space = follow, `1`..`6` show
  critical..everything, `f`/`F` facility, `/` search, `n`/`N` next/previous match, `c` clear the kernel log, Left/Right
  scroll sideways, `q`/Esc/F10 quit. Works at any resolution the console supports.
- `/bin/logwin.efi` (desktop, `nova-clients`): window "Log Console" in Program Manager's Accessories: Level and Facility
  buttons (left click next, right click previous), Follow check box, Clear, scroll bar; keys `1`..`6`, `f`/`F`, Space,
  `c`, arrows, Esc. Program Manager also has "Log (text)" which runs logview on the console.
- Each has its own model (`logview-core::model`, `nova-clients::logmodel`: local copy of the log, filters, search, line text).

## Services protocol (version 4)
Appended at the end of `NovaServices` (`nova/services.h`): `log_write(facility, level, msg)`, `log_read(cursor, buf, max,
&next)` (entries with `seq >= cursor`; overwritten ones are skipped, the first `seq` shows the gap), `log_get_level`,
`log_set_level` (NULL/"default" = default, "all" = default + clear overrides), `log_facility(i)`, `log_clear()`.
Check `offsetof(NovaServices, fn) + sizeof fn <= svc->size` before using one.

## From programs (C: Doom and other C programs; Rust programs use `nova_rt::log`)
```c
#include <nova/log.h>
NLOG_INFO("opened %s (%d bytes)", path, n);               // facility app; NLOG_CRITICAL/ERROR/WARNING/INFO/DEBUG/VERBOSE
nova_log("disk", NOVA_LOG_WARNING, "slow write");          // any facility
nova_log_ident("cc");                                      // prefix "cc: " on every message
#include <syslog.h>   openlog("tool", 0, LOG_USER); syslog(LOG_ERR, "failed: %m");
```
syslog mapping: EMERG/ALERT/CRIT -> critical, ERR -> error, WARNING -> warning, NOTICE/INFO -> info, DEBUG -> debug;
`setlogmask`, `LOG_PERROR`, `%m` work. Without the protocol (older kernel) everything is a no-op.

## From the kernel
```rust
klog_info!(Fac::Disk, "loaded {} files in {} ms", n, ms);   // klog_crit!/err!/warn!/info!/debug!/verb!
```
When the level is filtered out nothing is formatted and the arguments are not evaluated. Code that runs in a firmware callback
(the USB tablet transfer) must not flush to disk: `klog` has an atomic busy flag for that (see `kernel/src/klog.rs`).

**Add a facility:** one line in the `facilities!` table in `kernel/src/klog.rs`; it gets
a constant, a threshold, a `/etc/nova.ini` key `log.name`, and shows up in the viewers.

## Reading logs from the VM (screenshot method)
`python3 scripts/utm.py type "log -n 40"` and `utm.py shot` (VM started with `--control`).
The file survives reboots: after `log save`, power off and read `/var/log/nova.log` / `/var/log/nova.log.1` from the disk image, or
`type /var/log/nova.log` in Nova.

## System trace (for hangs)
The log lives in RAM, so a machine that stops responding takes it along. The trace gets it out over the VM's serial port.
It always records the last 1024 events (programs started and ended, keys, Ctrl-C, desktop sessions); nothing is sent
until asked.

| On the Mac | In Nova | What happens |
|---|---|---|
| `scripts/trace.py dump` | `trace dump` | the ring and the last 20 log entries are sent once |
| `scripts/trace.py on` / `off` | `trace on` / `off` | events and log entries are streamed, with a heartbeat each second |
| `scripts/trace.py show` | `trace show` | read what arrived (`disk/nova-trace.log`) / the last 30 events on screen |

The same serial line takes console input, which `scripts/smoke.py` uses: `NTR? type <line>` types a line (at most
118 bytes) and Enter at the console, and `NTR? ctrl-c` raises Ctrl-C. Kernel console readers (the shell) get it;
a program that reads the firmware's input itself does not. There is no password: whoever holds the other end of the
serial line can run commands.

`trace=serial` in `/etc/nova.ini` streams from boot. The Mac's commands work even when Nova takes no keys, as long as
timer callbacks still run. The heartbeat says where to look: `polls` rising with `keys` still means the keyboard delivers
nothing; `waiting=1` means the console sleeps until the firmware signals a key; `pc` is where the processor was last
interrupted (kernel addresses are named from `target/nova-kernel.map`, so use the running build). No heartbeat at all
means callbacks stopped too. Key events contain the characters typed.

Host quirk: some hosts, if the guest writes to the serial port while the Mac disconnects, refuse every later
connection until the VM restarts. `vmclip.py` and `trace.py` therefore ask Nova to be quiet before they disconnect;
another program reading the socket should send `NTR? quiet` first.

## Limits
- 111 characters per entry; 1024 entries in RAM; a firmware callback that interrupts a writer loses its entry (counted).
- Boot messages logged before `/etc/nova.ini` is read (the disk load itself) obey the default thresholds, so boot-time
  `debug` output of the disk loader needs a rebuild with a different default.
- `log -c` and the viewers' clear drop entries for everyone.
