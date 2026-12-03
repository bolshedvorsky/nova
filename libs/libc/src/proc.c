/*
 * The process model. Nova runs one native program at a time, so "processes" are emulated on top of the kernel's
 * services protocol: starting another program means running it to completion (synchronously) and recording its exit
 * status for wait/waitpid.
 *
 *   system, popen          run a shell command line (kernel dos_exec: built-ins, pipes, batch files, programs)
 *   posix_spawn[p]         run a native program; fds 1/2 file actions are honoured by capturing its console output
 *   exec*                  run the program, then end this program with its status ("replace the image")
 *   vfork()                a macro around setjmp: returns 0 in the "child"; when the child calls exec*() or _exit()
 *                          the program is run / the status is recorded and vfork() returns again with the child's pid
 *   fork()                 ENOSYS
 *
 * If this program's stdout (fd 1) is not the console (pipe, file, dup2), the output of a program it starts is captured
 * and written to that descriptor; stdin of a started program is always the keyboard.
 */
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <setjmp.h>
#include <signal.h>
#include <spawn.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
#include <nova/services.h>
#include <nova/uefi.h>
#include "file.h"
#include "internal.h"
#include "posix.h"

#define CAPMAX (256 * 1024)                 /* captured output per command (the kernel's pipe buffers are this big) */
#define ENVMAX 16384
#define CMDMAX 2000

/* ---------------------------------------------------------------- children (finished programs awaiting wait()) */
static struct { pid_t pid; int status; } kids[CHILD_MAX];
static pid_t next_pid = 2;                  /* this program is pid 1 */

static pid_t record_child(int status) {
    for (int i = 0; i < CHILD_MAX; i++) if (!kids[i].pid) { kids[i].pid = next_pid; kids[i].status = status; return next_pid++; }
    kids[0].pid = next_pid; kids[0].status = status;       /* table full: the oldest unreaped child is forgotten */
    return next_pid++;
}
pid_t waitpid(pid_t pid, int *status, int options) {
    (void)options;                          /* every child has already finished: WNOHANG never has to say "not yet" */
    int best = -1;
    for (int i = 0; i < CHILD_MAX; i++) {
        if (!kids[i].pid) continue;
        if (pid > 0 && kids[i].pid != pid) continue;
        if (best < 0 || kids[i].pid < kids[best].pid) best = i;
    }
    if (best < 0) { errno = ECHILD; return -1; }
    pid_t r = kids[best].pid;
    if (status) *status = kids[best].status;
    kids[best].pid = 0;
    return r;
}
pid_t wait(int *status) { return waitpid(-1, status, 0); }

#define W_EXITED(code) (((code) & 0xff) << 8)
#define W_SIGNALED(sig) ((sig) & 0x7f)

/* the exit code a program's EFI status stands for: main's return / exit(n), as the firmware reports it */
static int status_to_code(unsigned long long st) {
    if ((st >> 63) && (st >> 32) != 0xFFFFFFFFu) return 126;          /* a firmware error, not an exit status */
    return (int)(st & 0xFF);
}

/* ---------------------------------------------------------------- vfork */
static int vfork_active;
static long long vfork_jb[24];
static pid_t vfork_pid;
static void *vfork_snap;                    /* the parent's descriptors, restored when the child ends */
int __nova_vfork_begin(void) {
    if (vfork_active) { errno = EAGAIN; return 1; }
    vfork_snap = __nova_fd_snapshot();
    if (!vfork_snap) { errno = ENOMEM; return 1; }
    vfork_active = 1;
    return 0;
}
long long *__nova_vfork_jmpbuf(void) { return vfork_jb; }
pid_t __nova_vfork_result(void) { return vfork_pid; }
int __nova_in_vfork(void) { return vfork_active; }
static void vfork_return(int wstatus) __attribute__((noreturn));
static void vfork_return(int wstatus) {
    __nova_fd_restore(vfork_snap); vfork_snap = NULL;           /* the child's dup2/open/chdir were its own */
    vfork_pid = record_child(wstatus);
    vfork_active = 0;
    longjmp(vfork_jb, 1);
}

void _exit(int status) {
    if (vfork_active) vfork_return(W_EXITED(status));
    __nova_fd_closeall();
    ((EFI_STATUS (*)(EFI_HANDLE, EFI_STATUS, u64, void *))nova_st->bs->fn[BS_EXIT])(nova_image, (EFI_STATUS)(long long)status, 0, NULL);
    for (;;) __asm__ volatile("brk #2");           /* Exit refused (an older desktop program): the kernel abandons us */
}
void _Exit(int status) { _exit(status); }

void __nova_proc_killed(int sig) {
    if (vfork_active) vfork_return(W_SIGNALED(sig));
    fprintf(stderr, "%s\n", strsignal(sig));
    _exit(128 + sig);
}

pid_t fork(void) { errno = ENOSYS; return -1; }       /* use vfork(), posix_spawn() or system() */
pid_t getpid(void) { return 1; }
pid_t getppid(void) { return 0; }
pid_t getpgrp(void) { return 1; }
pid_t getpgid(pid_t pid) { (void)pid; return 1; }
int setpgid(pid_t pid, pid_t pgid) { (void)pid; (void)pgid; return 0; }
pid_t setsid(void) { return 1; }
pid_t getsid(pid_t pid) { (void)pid; return 1; }

/* ---------------------------------------------------------------- running things */
static NovaServices *need_services(void) {
    NovaServices *s = __nova_services();
    if (!s) errno = ENOSYS;
    return s;
}

/* "a b" -> "\"a b\"" ; arguments are split again by the child's crt0 on blanks, with "double quotes" grouping */
static int build_cmdline(char *out, size_t max, char *const argv[]) {
    size_t n = 0;
    for (int i = 0; argv && argv[i]; i++) {
        const char *a = argv[i];
        int quote = !*a || strpbrk(a, " \t\"") != NULL;
        size_t l = strlen(a);
        if (n + l + 4 > max) return -1;
        if (n) out[n++] = ' ';
        if (quote) out[n++] = '"';
        for (size_t k = 0; k < l; k++) out[n++] = a[k] == '"' ? '\'' : a[k];            /* a quote cannot be passed: becomes ' */
        if (quote) out[n++] = '"';
    }
    out[n] = 0;
    return 0;
}

static int want_capture(void) { int e = errno; int t = isatty(1); errno = e; return !t && fcntl(1, F_GETFL) >= 0; }

/* forward captured output to descriptor fd */
static void forward(int fd, const char *buf, size_t n) {
    size_t done = 0;
    while (done < n) { ssize_t w = write(fd, buf + done, n - done); if (w <= 0) break; done += (size_t)w; }
}

/* Is `abs` a runnable program? Tries abs, then abs + ".efi". Fills `out` with the winning path. */
static int program_exists(const char *path, char *out) {
    char abs[PATH_MAX + 8]; struct stat st;
    if (__nova_abspath(path, abs) < 0) return errno;
    size_t l = strlen(abs);
    if (stat(abs, &st) == 0 && S_ISREG(st.st_mode)) { strcpy(out, abs); return 0; }
    if (l + 4 < sizeof abs && (l < 4 || strcasecmp(abs + l - 4, ".efi"))) {
        strcpy(abs + l, ".efi");
        if (stat(abs, &st) == 0 && S_ISREG(st.st_mode)) { strcpy(out, abs); return 0; }
    }
    return ENOENT;
}
/* execvp-style lookup of `file` (PATH separators ':' and ';') */
static int find_program(const char *file, int use_path, char *out) {
    if (!*file) return ENOENT;
    if (!use_path || strchr(file, '/') || strchr(file, '\\')) return program_exists(file, out);
    const char *path = getenv("PATH");
    if (!path) path = "/bin:/";
    int err = ENOENT;
    while (*path) {
        size_t l = strcspn(path, ":;");
        char cand[PATH_MAX + 8];
        if (l + 1 + strlen(file) + 1 < sizeof cand) {
            memcpy(cand, l ? path : ".", l ? l : 1);
            size_t cl = l ? l : 1;
            cand[cl++] = '/';
            strcpy(cand + cl, file);
            int e = program_exists(cand, out);
            if (!e) return 0;
            if (e != ENOENT) err = e;
        }
        path += l; if (*path) path++;
    }
    return err;
}

/* Run the native program `abs` to completion. capture: collect its console output into a malloc'd buffer. */
static int run_program(const char *abs, char *const argv[], char *const envp[], int capture, char **out, size_t *outlen, int *code) {
    NovaServices *s = need_services();
    char cmd[CMDMAX + 1], *envb = NULL, *cap = NULL;
    unsigned long long st = 0, got = 0;
    if (!s) return ENOSYS;
    if (build_cmdline(cmd, sizeof cmd, argv) < 0) return E2BIG;
    envb = malloc(ENVMAX);
    if (!envb || !__nova_env_block(envb, ENVMAX, envp)) { free(envb); return E2BIG; }
    if (capture && !(cap = malloc(CAPMAX))) capture = 0;
    fflush(NULL);
    int rc = s->spawn(abs, cmd, __nova_cwd, envb, capture ? cap : NULL, CAPMAX, &got, &st);
    free(envb);
    if (rc < 0) { free(cap); return -rc == ENOEXEC ? ENOEXEC : -rc; }
    *code = status_to_code(st);
    if (out) { *out = cap; *outlen = (size_t)got; } else free(cap);
    return 0;
}

/* ---------------------------------------------------------------- exec */
int execve(const char *path, char *const argv[], char *const envp[]) {
    char abs[PATH_MAX + 8]; int code = 0, e;
    if (!path || !argv) { errno = EFAULT; return -1; }
    if ((e = program_exists(path, abs))) { errno = e; return -1; }
    char *cap = NULL; size_t n = 0;
    int cp = want_capture();
    if ((e = run_program(abs, argv, envp, cp, cp ? &cap : NULL, &n, &code))) { errno = e; return -1; }
    if (cap) { forward(1, cap, n); free(cap); }
    if (vfork_active) vfork_return(W_EXITED(code));             /* the child "ran" and ended: back to the parent */
    fflush(NULL);                                               /* the program that called exec is replaced by the new one: it ends */
    _exit(code);
}
int execv(const char *path, char *const argv[]) { return execve(path, argv, environ); }
int execvpe(const char *file, char *const argv[], char *const envp[]) {
    char abs[PATH_MAX + 8]; int e = find_program(file, 1, abs);
    if (e) { errno = e; return -1; }
    return execve(abs, argv, envp);
}
int execvp(const char *file, char *const argv[]) { return execvpe(file, argv, environ); }

static int collect(va_list ap, const char *arg0, char **argv, int max) {       /* ... , (char *)NULL [, envp] */
    int n = 0;
    argv[n++] = (char *)arg0;
    while (arg0 && n < max - 1) { char *a = va_arg(ap, char *); argv[n++] = a; if (!a) break; }
    if (n >= max - 1 && argv[n - 1]) { argv[n - 1] = NULL; return -1; }
    return n;
}
int execl(const char *path, const char *arg, ...) {
    char *argv[65]; va_list ap; va_start(ap, arg);
    int n = collect(ap, arg, argv, 65); va_end(ap);
    if (n < 0) { errno = E2BIG; return -1; }
    return execv(path, argv);
}
int execlp(const char *file, const char *arg, ...) {
    char *argv[65]; va_list ap; va_start(ap, arg);
    int n = collect(ap, arg, argv, 65); va_end(ap);
    if (n < 0) { errno = E2BIG; return -1; }
    return execvp(file, argv);
}
int execle(const char *path, const char *arg, ...) {
    char *argv[65]; va_list ap; va_start(ap, arg);
    int n = collect(ap, arg, argv, 65);
    char *const *envp = va_arg(ap, char *const *);
    va_end(ap);
    if (n < 0) { errno = E2BIG; return -1; }
    return execve(path, argv, envp);
}

/* ---------------------------------------------------------------- posix_spawn */
int posix_spawn_file_actions_init(posix_spawn_file_actions_t *fa) { fa->n = 0; return 0; }
int posix_spawn_file_actions_destroy(posix_spawn_file_actions_t *fa) { fa->n = 0; return 0; }
static int add_action(posix_spawn_file_actions_t *fa, int op, int fd, int newfd, int oflag, const char *path) {
    if (fd < 0) return EBADF;
    if (fa->n >= NOVA_SPAWN_MAXACT) return ENOMEM;
    if (path && strlen(path) >= sizeof fa->a[0].path) return ENAMETOOLONG;
    fa->a[fa->n].op = op; fa->a[fa->n].fd = fd; fa->a[fa->n].newfd = newfd; fa->a[fa->n].oflag = oflag;
    if (path) strcpy(fa->a[fa->n].path, path);
    fa->n++;
    return 0;
}
int posix_spawn_file_actions_addclose(posix_spawn_file_actions_t *fa, int fd) { return add_action(fa, 0, fd, -1, 0, NULL); }
int posix_spawn_file_actions_adddup2(posix_spawn_file_actions_t *fa, int fd, int newfd) { return newfd < 0 ? EBADF : add_action(fa, 1, fd, newfd, 0, NULL); }
int posix_spawn_file_actions_addopen(posix_spawn_file_actions_t *fa, int fd, const char *path, int oflag, mode_t mode) {
    (void)mode;
    return add_action(fa, 2, fd, -1, oflag, path);
}
int posix_spawnattr_init(posix_spawnattr_t *a) { a->flags = 0; return 0; }
int posix_spawnattr_destroy(posix_spawnattr_t *a) { (void)a; return 0; }
int posix_spawnattr_setflags(posix_spawnattr_t *a, short flags) { a->flags = flags; return 0; }
int posix_spawnattr_getflags(const posix_spawnattr_t *a, short *flags) { *flags = (short)a->flags; return 0; }
int posix_spawnattr_setsigmask(posix_spawnattr_t *a, const sigset_t *m) { (void)a; (void)m; return 0; }
int posix_spawnattr_setsigdefault(posix_spawnattr_t *a, const sigset_t *m) { (void)a; (void)m; return 0; }
int posix_spawnattr_setpgroup(posix_spawnattr_t *a, pid_t p) { (void)a; (void)p; return 0; }

static int spawn_common(pid_t *pid, const char *file, int use_path, const posix_spawn_file_actions_t *fa, char *const argv[], char *const envp[]) {
    char abs[PATH_MAX + 8]; int code = 0, e;
    if ((e = find_program(file, use_path, abs))) return e;
    /* where do fds 1 and 2 of the child lead? -2 = the console, -1 = closed (output dropped), >= 0 = a parent descriptor */
    int target[3] = { -2, -2, -2 }, opened[NOVA_SPAWN_MAXACT], nopened = 0;
    if (!isatty(1)) target[1] = 1;                                   /* inherit our own redirection */
    if (!isatty(2)) target[2] = 2;
    errno = 0;
    for (int i = 0; fa && i < fa->n; i++) {
        int fd = fa->a[i].fd;
        switch (fa->a[i].op) {
        case 0: if (fd == 1 || fd == 2) target[fd] = -1; break;
        case 1: {
            int nf = fa->a[i].newfd;
            if (fcntl(fd, F_GETFL) < 0 && fd > 2) { e = EBADF; goto fail; }
            if (nf == 1 || nf == 2) target[nf] = fd <= 2 ? target[fd] : fd;
            break;
        }
        case 2:
            if (fd == 1 || fd == 2) {
                int nfd = open(fa->a[i].path, fa->a[i].oflag, 0644);
                if (nfd < 0) { e = errno; goto fail; }
                opened[nopened++] = nfd; target[fd] = nfd;
            }
            break;
        }
    }
    int sink = target[1] != -2 ? target[1] : target[2];             /* stdout and stderr share one capture */
    char *cap = NULL; size_t n = 0;
    e = run_program(abs, argv, envp, sink != -2, sink != -2 ? &cap : NULL, &n, &code);
    if (!e && cap && sink >= 0) forward(sink, cap, n);
    free(cap);
    for (int i = 0; i < nopened; i++) close(opened[i]);
    if (e) return e;
    pid_t p = record_child(W_EXITED(code));
    if (pid) *pid = p;
    return 0;
fail:
    for (int i = 0; i < nopened; i++) close(opened[i]);
    return e;
}
int posix_spawn(pid_t *pid, const char *path, const posix_spawn_file_actions_t *fa, const posix_spawnattr_t *attr,
                char *const argv[], char *const envp[]) { (void)attr; return spawn_common(pid, path, 0, fa, argv, envp ? envp : environ); }
int posix_spawnp(pid_t *pid, const char *file, const posix_spawn_file_actions_t *fa, const posix_spawnattr_t *attr,
                 char *const argv[], char *const envp[]) { (void)attr; return spawn_common(pid, file, 1, fa, argv, envp ? envp : environ); }

/* ---------------------------------------------------------------- system / popen */
/* Run a shell command line; returns the wait status, or -1 with errno. in/inlen: text for its standard input. */
static int shell_run(const char *line, const char *in, size_t inlen, char **out, size_t *outlen) {
    NovaServices *s = need_services();
    char *envb, *cap = NULL;
    unsigned long long got = 0;
    if (!s) return -1;
    envb = malloc(ENVMAX);
    if (!envb || !__nova_env_block(envb, ENVMAX, NULL)) { free(envb); errno = E2BIG; return -1; }
    if (out && !(cap = malloc(CAPMAX))) { free(envb); errno = ENOMEM; return -1; }
    fflush(NULL);
    int code = s->run_command(line, __nova_cwd, envb, in, inlen, cap, CAPMAX, &got);
    free(envb);
    if (out) { *out = cap; *outlen = (size_t)got; }
    return W_EXITED(code);
}

int system(const char *cmd) {
    if (!cmd) return __nova_services() ? 1 : 0;                 /* is there a command processor? */
    int cp = want_capture();
    char *cap = NULL; size_t n = 0;
    int r = shell_run(cmd, NULL, 0, cp ? &cap : NULL, &n);
    if (cap) { forward(1, cap, n); free(cap); }
    return r;
}

FILE *popen(const char *cmd, const char *mode) {
    int rd = mode && mode[0] == 'r', wr = mode && mode[0] == 'w';
    if (!cmd || (!rd && !wr)) { errno = EINVAL; return NULL; }
    int p[2];
    if (pipe(p) < 0) return NULL;
    FILE *f;
    if (rd) {                                                    /* run now, hand out the captured output */
        char *cap = NULL; size_t n = 0;
        int ws = shell_run(cmd, NULL, 0, &cap, &n);
        if (ws < 0) { close(p[0]); close(p[1]); return NULL; }
        forward(p[1], cap, n);
        free(cap);
        close(p[1]);
        f = fdopen(p[0], "r");
        if (!f) { close(p[0]); return NULL; }
        f->popen_status = 1; f->popen_pid = record_child(ws);
        return f;
    }
    f = fdopen(p[1], "w");                                       /* "w": collect the input, run the command at pclose */
    if (!f) { close(p[0]); close(p[1]); return NULL; }
    f->popen_status = 2; f->popen_fd = p[0]; f->popen_cmd = strdup(cmd);
    return f;
}

int pclose(FILE *f) {
    if (!f || !f->popen_status) { errno = EINVAL; return -1; }
    int ws = 0;
    if (f->popen_status == 2) {
        fflush(f);
        long long avail = __nova_fd_pipe_pending(f->popen_fd);
        char *in = avail > 0 ? malloc((size_t)avail) : NULL;
        size_t got = 0;
        if (in) { ssize_t r = read(f->popen_fd, in, (size_t)avail); got = r > 0 ? (size_t)r : 0; }
        char *cap = NULL; size_t n = 0;
        int cp = want_capture();
        ws = shell_run(f->popen_cmd, in ? in : "", got, cp ? &cap : NULL, &n);
        if (cap) { forward(1, cap, n); free(cap); }
        free(in);
        close(f->popen_fd);
        free(f->popen_cmd);
    } else {
        for (int i = 0; i < CHILD_MAX; i++) if (kids[i].pid == f->popen_pid) { ws = kids[i].status; kids[i].pid = 0; }
    }
    f->popen_status = 0;
    __nova_fclose_plain(f);
    return ws;
}
