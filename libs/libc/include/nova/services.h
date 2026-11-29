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
 * Paths are absolute, '/'-separated ("/apps/hello", "/" is the root of the boot volume); the kernel also accepts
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

#define NOVA_SERVICES_VERSION 3        /* 2: added `gui` (the GUI service, nova/gui.h); 3: added `pointer` */

struct NovaGui;

/* GUID 4e6f7661-5365-7276-a10b-4e6f76615376  ("NovaSrv" in the bytes) */
#define NOVA_SERVICES_GUID_INIT { 0x4e6f7661u, 0x5365, 0x7276, { 0xa1, 0x0b, 0x4e, 0x6f, 0x76, 0x61, 0x53, 0x76 } }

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
} NovaServices;

#endif
