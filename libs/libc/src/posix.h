/*
 * Private header of the POSIX layer. The layer is split so that its logic runs unchanged in the host unit tests:
 *
 *   fd.c, dir.c, path.c, env.c, glob.c ...   pure logic on top of the *backend* below
 *   uefi_fs.c                                 the real backend: UEFI file protocol + text console
 *   tests/host_posix.c                        a fake in-memory backend
 *
 * Backend functions return >= 0 on success or -errno. Paths are absolute and normalised ("/a/b", "/" = volume root).
 */
#ifndef NOVA_POSIX_H
#define NOVA_POSIX_H
#include <stddef.h>
#include <sys/types.h>

struct nova_fsstat { int isdir; unsigned long long size; long long mtime; };

typedef struct nova_backend {
    /* open an existing file or directory; with O_CREAT create a file if missing, with O_CREAT|O_EXCL fail with -EEXIST
     * if it exists. O_TRUNC / O_APPEND / O_DIRECTORY are handled by the fd layer. A directory is only ever opened for
     * reading (-EISDIR otherwise). */
    int (*open)(const char *path, int oflags, void **h, int *isdir);
    int (*close)(void *h);
    long long (*read)(void *h, void *buf, size_t n);                 /* 0 = end of file */
    long long (*write)(void *h, const void *buf, size_t n);
    long long (*seek)(void *h, long long off, int whence);           /* returns the new position */
    int (*sync)(void *h);
    int (*truncate)(void *h, long long len);                         /* also extends (with zeros) */
    int (*fstat)(void *h, struct nova_fsstat *st);
    int (*stat)(const char *path, struct nova_fsstat *st);
    int (*mkdir)(const char *path);                                  /* -EEXIST if present, -ENOENT if the parent is missing */
    int (*unlink)(const char *path);                                 /* files only (-EISDIR) */
    int (*rmdir)(const char *path);                                  /* empty directories only (-ENOTEMPTY, -ENOTDIR) */
    int (*rename)(const char *from, const char *to);                 /* target must not exist (the fd layer removes it first) */
    int (*readdir)(void *h, char *name, size_t max, int *isdir);     /* next entry except "." and ".."; 1 = got one, 0 = end */
    int (*rewinddir)(void *h);
    /* the console behind fds 0/1/2 */
    long long (*con_read)(void *buf, size_t n);                      /* a line-edited line per call, 0 = EOF (Ctrl-D) */
    long long (*con_write)(const void *buf, size_t n);
    int (*con_ready)(void);                                          /* 1 if a read would not wait */
} nova_backend;

extern const nova_backend *__nova_be;        /* uefi_fs.c points it at the real backend; the host tests replace it */

/* path.c: the current directory of this program, and name resolution */
extern char __nova_cwd[];                    /* absolute, normalised, never empty ("/") */
int  __nova_abspath(const char *in, char *out);            /* resolve against cwd, remove . and ..; 0, or -1 with errno */
void __nova_cwd_init(const char *abs);                     /* crt0: the directory the program was started in */

/* fd.c */
void __nova_fd_reset(void);                                 /* host tests: forget every descriptor and start afresh */
void __nova_fd_closeall(void);                              /* at exit: close backend handles */
int  __nova_fd_poll(int fd, int events);                    /* revents (POLLIN/POLLOUT/POLLHUP/POLLNVAL) without waiting */
int  __nova_fd_readdir(int fd, char *name, size_t max, int *isdir);   /* "." and ".." first; 1, 0 at end, -1 + errno */
int  __nova_fd_rewinddir(int fd);
void *__nova_fd_snapshot(void);                             /* vfork: remember the descriptor table and cwd... */
void __nova_fd_restore(void *snap);                         /* ...and put them back when the child is done */
int  __nova_fd_isdir(int fd);                               /* 1 if fd is an open directory */
const char *__nova_fd_path(int fd);                         /* the path it was opened with (absolute), or NULL */
long long __nova_fd_pipe_pending(int fd);                   /* bytes waiting in the pipe behind fd, -1 if not a pipe read end */

/* env.c */
void __nova_env_init(const char *block);                    /* crt0: "NAME=value\0...\0\0" -> environ (+ defaults) */
char *__nova_env_block(char *buf, size_t max, char *const *envp);   /* environ (or envp) -> block; returns buf or NULL if it does not fit */

/* svc.c */
struct NovaServices;
struct NovaServices *__nova_services(void);                 /* NULL if the kernel did not publish the protocol */

/* proc.c */
void __nova_proc_killed(int sig) __attribute__((noreturn));  /* default action of a fatal signal: end the program (or the vfork child) */

/* proc.c */
int __nova_in_vfork(void);                                  /* 1 while a vfork child is running */

/* signal.c */

/* errno.c */
const char *__nova_strerror(int e);                         /* NULL for unknown numbers */
#endif
