/*
 * nova/services.h - the "Nova services" protocol: how a native program talks to the kernel.
 *
 * Native programs are separate EFI images; they cannot call kernel functions directly. At boot the kernel installs
 * a custom UEFI protocol on a new handle (InstallProtocolInterface). The interface is the NovaServices struct below.
 * A program finds it with LocateProtocol (boot-services slot 37) and the GUID NOVA_SERVICES_GUID_INIT:
 *
 *     NovaServices *svc;  LocateProtocol(&guid, NULL, (void **)&svc);
 *
 * libs/libc does this in crt0 (see nova_services()); everything here is also usable directly from raw UEFI code.
 *
 * Versioning: `version` is bumped on incompatible changes; `size` is the byte size of the struct as the kernel built
 * it. New functions are only ever appended, so a program checks `offsetof(NovaServices, fn) < svc->size` before
 * calling a function added after version 1. Every function returns 0 / a count on success and -errno on failure
 * (errno numbers as in libs/libc/include/errno.h) unless noted.
 *
 * Paths are absolute, '/'-separated ("/bin/hello", "/" is the root of the boot volume); the kernel also accepts
 * relative ones (resolved against the shell directory). The header uses only plain C types, so the kernel (which has
 * no libc) and the C library include the very same file.
 *
 * Contexts: a program starts with a *context* (current directory + environment). For programs started from the shell
 * this is a snapshot of the shell's directory and `set` variables; for programs started with spawn()/run_command()
 * it is whatever the parent passed. The program reads it with get_context(). The context is a COPY: a program's
 * chdir()/setenv() never change the shell. The shell_* functions below act on the live shell state on purpose.
 */
#ifndef NOVA_SERVICES_H
#define NOVA_SERVICES_H

#define NOVA_SERVICES_VERSION 9        /* 2: added `gui` (the GUI service, nova/gui.h); 3: added `pointer`; 4: the log functions; 5: acct; 6: standard streams; 7: entropy; 8: other cores; 9: resident services */

struct NovaGui;

/* One kernel log record (see nova/log.h): 128 bytes, the kernel's ring-buffer entry as it is. `seq` numbers the entries
 * from 0 in the order they were written; `ms` is milliseconds since Nova started; level 0 critical .. 5 verbose. */
#define NOVA_LOG_TEXT 112
typedef struct NovaLogEntry {
    unsigned long long seq;
    unsigned int ms;
    unsigned char facility, level;
    unsigned short len;
    char text[NOVA_LOG_TEXT];
} NovaLogEntry;

/* GUID 4e6f7661-5365-7276-a10b-4e6f76615376  ("NovaSrv" in the bytes) */
#define NOVA_SERVICES_GUID_INIT { 0x4e6f7661u, 0x5365, 0x7276, { 0xa1, 0x0b, 0x4e, 0x6f, 0x76, 0x61, 0x53, 0x76 } }

/* One part of a job for another processor core (version 8). */
typedef void (*NovaJobFn)(void *arg, unsigned int part, unsigned int parts);

/* Background work of a resident image, called by the kernel while it waits (version 9, idle_add). */
typedef void (*NovaIdleFn)(void);

typedef struct NovaServices {
    unsigned int version;                 /* NOVA_SERVICES_VERSION */
    unsigned int size;                    /* sizeof(NovaServices) in the kernel that installed it */

    /* The context this program was started with: cwd = "/a/b", env = "NAME=value\0NAME=value\0\0".
     * Returns 0, or -ERANGE (names/values are truncated to what fits). */
    int (*get_context)(char *cwd, unsigned long long cwdmax, char *env, unsigned long long envmax);

    /* Run a shell command line synchronously through the kernel's dos_exec (pipes, > redirection, batch files, built-in
     * commands, native programs). `cwd`/`env` (either may be NULL = the shell's own) give the command's context for the
     * duration of the call; `input` (may be NULL) is fed as the command's standard input like the left side of a pipe;
     * if `out` is not NULL the console output (also of native programs, stdout+stderr merged, '\r' removed) is captured
     * into out[outmax] and its length stored in *outlen, else it goes to the screen. Returns the command's exit status
     * 0..255 (127 = command not found). */
    int (*run_command)(const char *line, const char *cwd, const char *env, const char *input, unsigned long long inlen,
                       char *out, unsigned long long outmax, unsigned long long *outlen);

    /* The live shell state (these DO change the shell). cwd_get returns "/a/b"; cwd_set needs an existing directory. */
    int (*shell_getcwd)(char *buf, unsigned long long max);
    int (*shell_chdir)(const char *path);
    /* environment: -1 if unset, else the value length. shell_setenv with value NULL or "" removes the variable. */
    int (*shell_getenv)(const char *name, char *value, unsigned long long max);
    int (*shell_setenv)(const char *name, const char *value);
    int (*shell_environ)(char *block, unsigned long long max);   /* "NAME=value\0...\0\0"; returns its size */

    /* Files were created/changed/deleted on the disk behind the kernel's back (every program writes through UEFI
     * directly): load files and directories that exist on disk but not in the RAM store, reload ones whose size or
     * modification time changed, drop entries whose disk file vanished. The kernel also does this after every exec. */
    void (*disk_rescan)(void);

    /* Start a native program (.efi, extension optional) and wait for it. `cmdline` is the program's command line
     * (argv[0] first, like the shell builds it). `cwd`/`env` as for run_command (NULL = the shell's). With `out` set the
     * program's console output is captured as above. Returns 0 when it ran, with the exit status in *status (the value
     * main returned / exit() was given, as the firmware reports it); -ENOENT if there is no such program, -ENOEXEC if
     * the firmware refused to load it (*status = firmware error code). */
    int (*spawn)(const char *path, const char *cmdline, const char *cwd, const char *env,
                 char *out, unsigned long long outmax, unsigned long long *outlen, unsigned long long *status);

    unsigned long long (*ms)(void);       /* monotonic milliseconds since power-on */

    /* Version 2: the GUI service (windows, pointer, keyboard focus; see nova/gui.h). Its functions work only while a
     * desktop session (the `gui` command) is running. Check offsetof(NovaServices, gui) < size before reading it. */
    struct NovaGui *gui;

    /* Version 3: the latest absolute pointer state of the kernel-driven USB tablet (see nova/pointer.h): x, y in
     * 0..32767 across the whole screen, buttons bit0 left / bit1 right / bit2 middle. Returns 1 when a tablet has
     * reported, 0 when there is none (then use the firmware's pointer protocols). */
    int (*pointer)(unsigned int *x, unsigned int *y, unsigned int *buttons);

    /* Version 4: the kernel log (nova/log.h wraps these). Facility names: "kernel", "disk", ... "app" (see log_facility).
     * log_write: add a message (unknown or NULL facility = "app"); level 0 critical .. 5 verbose; 0 / -EINVAL.
     * log_read: copy up to `max` entries with seq >= cursor into buf and store the cursor to continue with in *next;
     *   entries overwritten before they were read are skipped (the first seq returned shows the gap). Returns the count.
     * log_get_level / log_set_level: the threshold of a facility; NULL, "" or "default" is the global default, "all" (set
     *   only) sets the default and clears every facility's own setting. Get returns the level or -EINVAL.
     * log_facility: name of facility number i, NULL past the last (facility ids are the entries' `facility` field).
     * log_clear: forget every entry written so far (cursors stay valid; the sequence numbers go on). */
    int (*log_write)(const char *facility, int level, const char *msg);
    int (*log_read)(unsigned long long cursor, NovaLogEntry *buf, unsigned int max, unsigned long long *next);
    int (*log_get_level)(const char *facility);
    int (*log_set_level)(const char *facility, int level);
    const char *(*log_facility)(unsigned int index);
    void (*log_clear)(void);

    /* version 5: resource accounting for the Activity Monitor. acct: the calling program reports `bytes` of traffic of one
     * kind (0 disk read, 1 disk write, 2 network received, 3 network sent); the kernel adds it to the running task. */
    void (*acct)(unsigned int kind, unsigned long long bytes);

    /* version 6: the calling program's standard streams. read_stdin: copy up to `max` bytes of the text piped into the
     * program, starting at `offset`; returns the number copied (0 at the end) or -1 when nothing is piped in.
     * stdout_captured: 1 when the output goes to a pipe, a file or a caller instead of the screen. */
    long long (*read_stdin)(unsigned long long offset, char *buf, unsigned long long max);
    int (*stdout_captured)(void);

    /* version 7: fill buf with len random bytes. 0: the generator has a hardware seed; 1: seeded from timing only (not
     * for secrets); -EINVAL for a bad buffer. */
    int (*entropy)(void *buf, unsigned long long len);

    /* version 8: the other processor cores. They only compute: a job function must not call the firmware, any of these
     * services or anything that allocates or prints.
     * cores: processor cores that can be used, core 0 included.
     * job_start: run fn(arg, part, parts) for every part < parts on the other cores; returns at once. 0, -ENOSYS (one
     * core), -EINVAL, or -EBUSY while another job is open. fn and arg must stay valid until job_poll says it is over.
     * job_poll: 0 running, 1 finished, -EFAULT a part crashed or was cancelled. Call it until it is not 0.
     * core_busy_us: microseconds core number `core` has spent running parts since the boot. */
    unsigned int (*cores)(void);
    int (*job_start)(NovaJobFn fn, void *arg, unsigned int parts);
    int (*job_poll)(void);
    unsigned long long (*core_busy_us)(unsigned int core);

    /* version 9: resident services. A resident image (a boot service driver such as /bin/netd, which stays in memory
     * after its entry point returns) offers a table of functions under a name; programs find it by that name. `svc`
     * lists them.
     * service_register: 0, -EEXIST when the name is taken, -EINVAL for an empty name or a NULL table.
     * service_lookup: the table registered under `name` and its version in *version (may be NULL); NULL when none.
     * idle_add: the kernel calls fn while it waits (for a key at the prompt, in the desktop's input loop, in `sleep`),
     * at most every 10 ms and never from a firmware callback, so fn may call the firmware and these services but must
     * return quickly. 0, -ENOSPC (8 hooks), -EINVAL. A resident image uses it to do background work. */
    int (*service_register)(const char *name, unsigned int version, const void *table);
    const void *(*service_lookup)(const char *name, unsigned int *version);
    int (*idle_add)(NovaIdleFn fn);
} NovaServices;

#endif
