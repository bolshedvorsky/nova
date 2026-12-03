#ifndef NOVA_UNISTD_H
#define NOVA_UNISTD_H
#include <stddef.h>
#include <sys/types.h>
#include <stdint.h>
#include <setjmp.h>
#ifdef __cplusplus
extern "C" {
#endif
#define STDIN_FILENO  0
#define STDOUT_FILENO 1
#define STDERR_FILENO 2
#define F_OK 0
#define R_OK 4
#define W_OK 2
#define X_OK 1
#define SEEK_SET 0
#define SEEK_CUR 1
#define SEEK_END 2
#define _POSIX_VERSION 200809L
#define _POSIX_VDISABLE 0
#define _POSIX_JOB_CONTROL (-1)
#define _POSIX_SAVED_IDS (-1)
#define _POSIX_NO_TRUNC 1

/* files */
int close(int fd);
ssize_t read(int fd, void *buf, size_t n);          /* console: one edited line per call; pipes: EOF when empty (see README) */
ssize_t write(int fd, const void *buf, size_t n);
off_t lseek(int fd, off_t off, int whence);
int dup(int fd);
int dup2(int fd, int newfd);
int dup3(int fd, int newfd, int flags);
int pipe(int fds[2]);
int pipe2(int fds[2], int flags);
int fsync(int fd);
int fdatasync(int fd);
void sync(void);
int ftruncate(int fd, off_t len);
int truncate(const char *path, off_t len);
int isatty(int fd);
char *ttyname(int fd);
int ttyname_r(int fd, char *buf, size_t n);
int unlink(const char *path);
int rmdir(const char *path);
int access(const char *path, int mode);
int link(const char *from, const char *to);        /* ENOSYS (FAT has no hard links) */
int symlink(const char *target, const char *path); /* ENOSYS */
ssize_t readlink(const char *path, char *buf, size_t n);   /* EINVAL: nothing is a link */
int chown(const char *path, uid_t u, gid_t g);     /* accepted */
int fchown(int fd, uid_t u, gid_t g);
int lchown(const char *path, uid_t u, gid_t g);
long pathconf(const char *path, int name);
long fpathconf(int fd, int name);
ssize_t pread(int fd, void *buf, size_t n, off_t off);
ssize_t pwrite(int fd, const void *buf, size_t n, off_t off);

/* directories */
char *getcwd(char *buf, size_t n);                  /* a program starts in the shell's directory; chdir is per program */
int chdir(const char *path);
int fchdir(int fd);
char *getwd(char *buf);

/* processes (single process: see README) */
pid_t getpid(void);                                  /* 1 */
pid_t getppid(void);                                 /* 0 */
pid_t getpgrp(void);
pid_t getpgid(pid_t pid);
int setpgid(pid_t pid, pid_t pgid);                  /* accepted */
pid_t setsid(void);
pid_t getsid(pid_t pid);
uid_t getuid(void); uid_t geteuid(void); gid_t getgid(void); gid_t getegid(void);   /* all 0 */
int setuid(uid_t u); int setgid(gid_t g); int seteuid(uid_t u); int setegid(gid_t g);
int getgroups(int n, gid_t *list);
char *getlogin(void);                                /* "root" */
int getlogin_r(char *buf, size_t n);
int gethostname(char *buf, size_t n);                /* "nova" */
int sethostname(const char *name, size_t n);
int nice(int inc);
pid_t fork(void);                                    /* -1, ENOSYS: use vfork(), posix_spawn() or system() */
int execv(const char *path, char *const argv[]);     /* run the program, then exit with its status (never returns on success) */
int execve(const char *path, char *const argv[], char *const envp[]);
int execvp(const char *file, char *const argv[]);
int execvpe(const char *file, char *const argv[], char *const envp[]);
int execl(const char *path, const char *arg, ...);
int execlp(const char *file, const char *arg, ...);
int execle(const char *path, const char *arg, ...);
void _exit(int status) __attribute__((noreturn));
void _Exit(int status) __attribute__((noreturn));
/* vfork(): returns 0 in the "child"; when the child calls exec*() or _exit() the program runs / the status is recorded and
 * vfork() returns again in the "parent" with the child's pid. A macro (it needs setjmp in the caller's frame). */
int __nova_vfork_begin(void);
long long *__nova_vfork_jmpbuf(void);
pid_t __nova_vfork_result(void);
#define vfork() (__nova_vfork_begin() ? (pid_t)-1 : (setjmp(__nova_vfork_jmpbuf()) ? __nova_vfork_result() : (pid_t)0))
int getentropy(void *buf, size_t len);
unsigned alarm(unsigned seconds);                    /* SIGALRM, delivered when the program sleeps or yields */
int pause(void);                                     /* EINTR immediately (nothing could ever wake it) */

/* time */
unsigned sleep(unsigned seconds);
int usleep(useconds_t usec);

/* misc */
long sysconf(int name);
size_t confstr(int name, char *buf, size_t n);
int getpagesize(void);
char *getpass(const char *prompt);
int brk(void *addr);                                 /* ENOMEM (use malloc) */
void *sbrk(intptr_t inc);
#define _SC_ARG_MAX          0
#define _SC_CHILD_MAX        1
#define _SC_CLK_TCK          2
#define _SC_NGROUPS_MAX      3
#define _SC_OPEN_MAX         4
#define _SC_PAGESIZE         30
#define _SC_PAGE_SIZE        _SC_PAGESIZE
#define _SC_JOB_CONTROL      7
#define _SC_SAVED_IDS        8
#define _SC_VERSION          29
#define _SC_LINE_MAX         43
#define _SC_HOST_NAME_MAX    180
#define _SC_LOGIN_NAME_MAX   71
#define _SC_TTY_NAME_MAX     72
#define _SC_NPROCESSORS_CONF 83
#define _SC_NPROCESSORS_ONLN 84
#define _SC_PHYS_PAGES       85
#define _SC_AVPHYS_PAGES     86
#define _SC_STREAM_MAX       5
#define _SC_TZNAME_MAX       6
#define _SC_ATEXIT_MAX       87
#define _SC_IOV_MAX          60
#define _SC_SYMLOOP_MAX      173
#define _SC_MONOTONIC_CLOCK  149
#define _SC_TIMERS           11
#define _PC_LINK_MAX         0
#define _PC_MAX_CANON        1
#define _PC_MAX_INPUT        2
#define _PC_NAME_MAX         3
#define _PC_PATH_MAX         4
#define _PC_PIPE_BUF         5
#define _PC_CHOWN_RESTRICTED 6
#define _PC_NO_TRUNC         7
#define _PC_VDISABLE         8
#define _CS_PATH             0

/* getopt */
extern char *optarg;
extern int optind, opterr, optopt;
int getopt(int argc, char *const argv[], const char *optstring);   /* permutes like GNU unless optstring starts with '+' */

/* environment (also in <stdlib.h>) */
extern char **environ;
#ifdef __cplusplus
}
#endif
#endif
