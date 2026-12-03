/*
 * File descriptors. A descriptor is an index into a table of OPEN_MAX slots; each slot points to an "open file
 * description" (struct ofd) that dup()/dup2() share, exactly as in POSIX (offset and O_APPEND/O_NONBLOCK are shared,
 * FD_CLOEXEC belongs to the slot). Kinds: console (fds 0/1/2 at start), /dev/null, file, directory, pipe end.
 * Everything that touches storage goes through the backend (posix.h), so this file runs unchanged in the host tests.
 */
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <stdarg.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#include "posix.h"

enum { OF_CON = 1, OF_NULL, OF_FILE, OF_DIR, OF_PIPE };
#define PIPE_START 4096
#define PIPE_MAX   (1024 * 1024)

/* Pipes are in-memory ring buffers shared by a read end and a write end. */
struct pipebuf { unsigned char *buf; size_t cap, head, len; int readers, writers; };

struct ofd {
    int refs, kind, flags;                  /* flags: O_ACCMODE | O_APPEND | O_NONBLOCK */
    void *h;                                /* backend handle (file, directory) */
    struct pipebuf *pipe; int is_wr;        /* pipes: which end */
    char *path;                             /* absolute path (files, directories) */
    long dirpos;                            /* directories: entries returned so far, "." and ".." included */
};
static struct { struct ofd *o; int cloexec; } tab[OPEN_MAX];
static int inited;
static mode_t cur_umask = 022;

static struct ofd *new_ofd(int kind, int flags) {
    struct ofd *o = calloc(1, sizeof *o);
    if (!o) { errno = ENOMEM; return NULL; }
    o->kind = kind; o->flags = flags;
    return o;
}

static void release(struct ofd *o);
static void init(void) {
    if (inited) return;
    inited = 1;
    struct ofd *con = new_ofd(OF_CON, O_RDWR);          /* one description shared by 0, 1 and 2, like a real tty */
    if (!con) return;
    for (int i = 0; i < 3; i++) { tab[i].o = con; con->refs++; }
}

/* Descriptor 0 holds `n` bytes that were piped into the program (`data` from malloc, may be NULL when n is 0): a pipe
 * with no writer left, so it reads to its end, polls as ready and is not a terminal. */
void __nova_stdin_piped(char *data, size_t n) {
    init();
    struct pipebuf *p = calloc(1, sizeof *p);
    struct ofd *r = new_ofd(OF_PIPE, O_RDONLY);
    if (!p || !r) { free(p); free(r); return; }
    p->buf = (unsigned char *)data; p->cap = p->len = n; p->readers = 1;
    r->pipe = p;
    if (tab[0].o) release(tab[0].o);
    tab[0].o = r; r->refs = 1;
}

static void release(struct ofd *o) {
    if (--o->refs > 0) return;
    if ((o->kind == OF_FILE || o->kind == OF_DIR) && o->h) __nova_be->close(o->h);
    if (o->kind == OF_PIPE) {
        struct pipebuf *p = o->pipe;
        if (o->is_wr) p->writers--; else p->readers--;
        if (!p->readers && !p->writers) { free(p->buf); free(p); }
    }
    free(o->path); free(o);
}

void __nova_fd_reset(void) {
    for (int i = 0; i < OPEN_MAX; i++) {
        if (tab[i].o) release(tab[i].o);
        tab[i].o = NULL; tab[i].cloexec = 0;
    }
    inited = 0; cur_umask = 022;
    init();
}
/* vfork emulation: the "child" runs in the caller's memory but must not disturb the parent's descriptors or directory,
 * so vfork takes a snapshot of the table (descriptions are shared, reference counted) and restores it when the child ends. */
struct fdsnap { struct ofd *o[OPEN_MAX]; char cloexec[OPEN_MAX]; char cwd[PATH_MAX]; };
void *__nova_fd_snapshot(void) {
    init();
    struct fdsnap *s = malloc(sizeof *s);
    if (!s) return NULL;
    for (int i = 0; i < OPEN_MAX; i++) { s->o[i] = tab[i].o; s->cloexec[i] = (char)tab[i].cloexec; if (tab[i].o) tab[i].o->refs++; }
    strcpy(s->cwd, __nova_cwd);
    return s;
}
void __nova_fd_restore(void *snap) {
    struct fdsnap *s = snap;
    if (!s) return;
    for (int i = 0; i < OPEN_MAX; i++) {
        if (tab[i].o) release(tab[i].o);
        tab[i].o = s->o[i]; tab[i].cloexec = s->cloexec[i];          /* the snapshot's reference moves into the table */
    }
    strcpy(__nova_cwd, s->cwd);
    free(s);
}

void __nova_fd_closeall(void) { for (int i = 0; i < OPEN_MAX; i++) if (tab[i].o) { release(tab[i].o); tab[i].o = NULL; } }

static struct ofd *get(int fd) {
    init();
    if (fd < 0 || fd >= OPEN_MAX || !tab[fd].o) { errno = EBADF; return NULL; }
    return tab[fd].o;
}
/* lowest free slot >= min; takes a reference to o */
static int install(int min, struct ofd *o, int cloexec) {
    init();
    for (int i = min < 0 ? 0 : min; i < OPEN_MAX; i++) if (!tab[i].o) { tab[i].o = o; tab[i].cloexec = cloexec; o->refs++; return i; }
    errno = EMFILE;
    return -1;
}
static int fail(int e) { errno = e; return -1; }
static int neg(long long rc) { if (rc < 0) { errno = (int)-rc; return 1; } return 0; }

/* ------------------------------------------------------------------ open / close */
int open(const char *path, int flags, ...) {
    char abs[PATH_MAX];
    init();
    if (!path) return fail(EFAULT);
    if (__nova_abspath(path, abs) < 0) return -1;
    int acc = flags & O_ACCMODE;
    if (acc == 3) return fail(EINVAL);
    struct ofd *o = NULL;
    if (!strcmp(abs, "/dev/null")) o = new_ofd(OF_NULL, acc);
    else if (!strcmp(abs, "/dev/tty") || !strcmp(abs, "/dev/console")) o = new_ofd(OF_CON, acc);
    else if (!strcmp(abs, "/dev/stdin")) return dup(0);
    else if (!strcmp(abs, "/dev/stdout")) return dup(1);
    else if (!strcmp(abs, "/dev/stderr")) return dup(2);
    if (o) {
        int fd = install(0, o, (flags & O_CLOEXEC) != 0);
        if (fd < 0) free(o);
        return fd;
    }
    void *h = NULL; int isdir = 0;
    int rc = __nova_be->open(abs, flags, &h, &isdir);
    if (rc < 0) return fail(-rc);
    if (isdir && (acc != O_RDONLY || (flags & O_TRUNC))) { __nova_be->close(h); return fail(EISDIR); }
    if (!isdir && (flags & O_DIRECTORY)) { __nova_be->close(h); return fail(ENOTDIR); }
    if (!isdir && (flags & O_TRUNC) && acc != O_RDONLY && (rc = __nova_be->truncate(h, 0)) < 0) { __nova_be->close(h); return fail(-rc); }
    o = new_ofd(isdir ? OF_DIR : OF_FILE, acc | (flags & (O_APPEND | O_NONBLOCK)));
    if (o) o->path = strdup(abs);
    if (!o || !o->path) { __nova_be->close(h); if (o) free(o); return fail(ENOMEM); }
    o->h = h;
    int fd = install(0, o, (flags & O_CLOEXEC) != 0);
    if (fd < 0) { __nova_be->close(h); free(o->path); free(o); }
    return fd;
}
int creat(const char *path, mode_t mode) { (void)mode; return open(path, O_WRONLY | O_CREAT | O_TRUNC); }

int close(int fd) {
    struct ofd *o = get(fd);
    if (!o) return -1;
    tab[fd].o = NULL; tab[fd].cloexec = 0;
    release(o);
    return 0;
}

/* ------------------------------------------------------------------ pipes */
static int pipe_grow(struct pipebuf *p, size_t need) {
    size_t cap = p->cap ? p->cap : PIPE_START;
    while (cap < p->len + need && cap < PIPE_MAX) cap *= 2;
    if (cap > PIPE_MAX) cap = PIPE_MAX;
    if (cap <= p->cap) return 0;
    unsigned char *nb = malloc(cap);
    if (!nb) return -1;
    for (size_t i = 0; i < p->len; i++) nb[i] = p->buf[(p->head + i) % p->cap];        /* straighten the ring */
    free(p->buf);
    p->buf = nb; p->cap = cap; p->head = 0;
    return 0;
}
static ssize_t pipe_write(struct ofd *o, const void *src, size_t n) {
    struct pipebuf *p = o->pipe;
    if (!p->readers) return fail(EPIPE);                    /* (SIGPIPE is not raised: see README) */
    if (!n) return 0;
    if (p->cap - p->len < n && pipe_grow(p, n) < 0 && p->cap == p->len) return fail(ENOMEM);
    size_t room = p->cap - p->len;
    if (!room) return fail(EAGAIN);                         /* full at PIPE_MAX: nobody could ever drain it */
    if (n > room) n = room;                                 /* short write */
    const unsigned char *s = src;
    for (size_t i = 0; i < n; i++) p->buf[(p->head + p->len + i) % p->cap] = s[i];
    p->len += n;
    return (ssize_t)n;
}
static ssize_t pipe_read(struct ofd *o, void *dst, size_t n) {
    struct pipebuf *p = o->pipe;
    if (!p->len) {
        if (!p->writers) return 0;                          /* end of file */
        if (o->flags & O_NONBLOCK) return fail(EAGAIN);
        return 0;                       /* blocking read of an empty pipe whose writer is this very program: it could never be
                                           filled, so report end of file instead of deadlocking */
    }
    if (n > p->len) n = p->len;
    unsigned char *d = dst;
    for (size_t i = 0; i < n; i++) d[i] = p->buf[(p->head + i) % p->cap];
    p->head = (p->head + n) % p->cap; p->len -= n;
    if (!p->len) p->head = 0;
    return (ssize_t)n;
}

int pipe2(int fds[2], int flags) {
    init();
    struct pipebuf *p = calloc(1, sizeof *p);
    struct ofd *r = new_ofd(OF_PIPE, O_RDONLY | (flags & O_NONBLOCK)), *w = new_ofd(OF_PIPE, O_WRONLY | (flags & O_NONBLOCK));
    if (!p || !r || !w) { free(p); free(r); free(w); return fail(ENOMEM); }
    r->pipe = w->pipe = p; w->is_wr = 1; p->readers = p->writers = 1;
    int cx = (flags & O_CLOEXEC) != 0;
    int fr = install(0, r, cx), fw = fr < 0 ? -1 : install(0, w, cx);
    if (fr < 0 || fw < 0) {
        if (fr >= 0) { tab[fr].o = NULL; r->refs--; }
        free(p); free(r); free(w);
        return -1;
    }
    fds[0] = fr; fds[1] = fw;
    return 0;
}
int pipe(int fds[2]) { return pipe2(fds, 0); }

long long __nova_fd_pipe_pending(int fd) {
    struct ofd *o = get(fd);
    if (!o || o->kind != OF_PIPE || o->is_wr) return -1;
    return (long long)o->pipe->len;
}

/* ------------------------------------------------------------------ read / write / seek */
ssize_t read(int fd, void *buf, size_t n) {
    struct ofd *o = get(fd);
    if (!o) return -1;
    if (!buf && n) return fail(EFAULT);
    if ((o->flags & O_ACCMODE) == O_WRONLY) return fail(EBADF);
    if (n > (size_t)LLONG_MAX) return fail(EINVAL);
    if (!n) return 0;
    long long rc;
    switch (o->kind) {
    case OF_CON: rc = __nova_be->con_read(buf, n); break;
    case OF_NULL: return 0;
    case OF_FILE: rc = __nova_be->read(o->h, buf, n); break;
    case OF_DIR: return fail(EISDIR);
    case OF_PIPE: if (o->is_wr) return fail(EBADF); return pipe_read(o, buf, n);
    default: return fail(EBADF);
    }
    return neg(rc) ? -1 : (ssize_t)rc;
}

ssize_t write(int fd, const void *buf, size_t n) {
    struct ofd *o = get(fd);
    if (!o) return -1;
    if (!buf && n) return fail(EFAULT);
    if ((o->flags & O_ACCMODE) == O_RDONLY) return fail(EBADF);
    if (n > (size_t)LLONG_MAX) return fail(EINVAL);
    if (!n) return 0;
    long long rc;
    switch (o->kind) {
    case OF_CON: rc = __nova_be->con_write(buf, n); break;
    case OF_NULL: return (ssize_t)n;
    case OF_FILE:
        if (o->flags & O_APPEND && neg(__nova_be->seek(o->h, 0, SEEK_END))) return -1;
        rc = __nova_be->write(o->h, buf, n);
        break;
    case OF_DIR: return fail(EBADF);
    case OF_PIPE: if (!o->is_wr) return fail(EBADF); return pipe_write(o, buf, n);
    default: return fail(EBADF);
    }
    return neg(rc) ? -1 : (ssize_t)rc;
}

off_t lseek(int fd, off_t off, int whence) {
    struct ofd *o = get(fd);
    if (!o) return -1;
    if (whence != SEEK_SET && whence != SEEK_CUR && whence != SEEK_END) return fail(EINVAL);
    if (o->kind == OF_DIR) {
        if (whence == SEEK_SET && off == 0) { __nova_fd_rewinddir(fd); return 0; }
        return fail(EINVAL);
    }
    if (o->kind != OF_FILE) return fail(ESPIPE);
    long long rc = __nova_be->seek(o->h, off, whence);
    return neg(rc) ? -1 : (off_t)rc;
}
ssize_t pread(int fd, void *buf, size_t n, off_t off) {
    struct ofd *o = get(fd);
    if (!o) return -1;
    if (o->kind != OF_FILE) return fail(ESPIPE);
    off_t save = lseek(fd, 0, SEEK_CUR);
    if (save < 0 || lseek(fd, off, SEEK_SET) < 0) return -1;
    ssize_t r = read(fd, buf, n);
    int e = errno; lseek(fd, save, SEEK_SET); errno = e;
    return r;
}
ssize_t pwrite(int fd, const void *buf, size_t n, off_t off) {
    struct ofd *o = get(fd);
    if (!o) return -1;
    if (o->kind != OF_FILE) return fail(ESPIPE);
    off_t save = lseek(fd, 0, SEEK_CUR);
    if (save < 0 || lseek(fd, off, SEEK_SET) < 0) return -1;
    ssize_t r = write(fd, buf, n);
    int e = errno; lseek(fd, save, SEEK_SET); errno = e;
    return r;
}

/* ------------------------------------------------------------------ dup / fcntl / isatty */
int dup(int fd) {
    struct ofd *o = get(fd);
    return o ? install(0, o, 0) : -1;
}
int dup2(int fd, int newfd) {
    struct ofd *o = get(fd);
    if (!o) return -1;
    if (newfd < 0 || newfd >= OPEN_MAX) return fail(EBADF);
    if (fd == newfd) return newfd;
    if (tab[newfd].o) release(tab[newfd].o);
    tab[newfd].o = o; tab[newfd].cloexec = 0; o->refs++;
    return newfd;
}
int dup3(int fd, int newfd, int flags) {
    if (fd == newfd) { get(fd); return fail(EINVAL); }
    int r = dup2(fd, newfd);
    if (r >= 0 && (flags & O_CLOEXEC)) tab[newfd].cloexec = 1;
    return r;
}
int fcntl(int fd, int cmd, ...) {
    va_list ap; va_start(ap, cmd);
    int arg = va_arg(ap, int);
    va_end(ap);
    struct ofd *o = get(fd);
    if (!o) return -1;
    switch (cmd) {
    case F_DUPFD: case F_DUPFD_CLOEXEC:
        if (arg < 0 || arg >= OPEN_MAX) return fail(EINVAL);
        return install(arg, o, cmd == F_DUPFD_CLOEXEC);
    case F_GETFD: return tab[fd].cloexec ? FD_CLOEXEC : 0;
    case F_SETFD: tab[fd].cloexec = (arg & FD_CLOEXEC) != 0; return 0;
    case F_GETFL: return o->flags;
    case F_SETFL: o->flags = (o->flags & ~(O_APPEND | O_NONBLOCK)) | (arg & (O_APPEND | O_NONBLOCK)); return 0;
    case F_GETLK: case F_SETLK: case F_SETLKW: return 0;          /* one process: no lock can conflict */
    }
    return fail(EINVAL);
}
int isatty(int fd) {
    struct ofd *o = get(fd);
    if (!o) return 0;
    if (o->kind == OF_CON) return 1;
    errno = ENOTTY;
    return 0;
}
int ttyname_r(int fd, char *buf, size_t n) {
    if (!isatty(fd)) return errno;
    if (n < 13) return ERANGE;
    strcpy(buf, "/dev/console");
    return 0;
}
char *ttyname(int fd) {
    static char name[16];
    return ttyname_r(fd, name, sizeof name) ? NULL : name;
}

int fsync(int fd) {
    struct ofd *o = get(fd);
    if (!o) return -1;
    if (o->kind == OF_FILE) { int rc = __nova_be->sync(o->h); return rc < 0 ? fail(-rc) : 0; }
    if (o->kind == OF_DIR || o->kind == OF_CON || o->kind == OF_NULL) return 0;
    return fail(EINVAL);                                    /* pipes */
}
int fdatasync(int fd) { return fsync(fd); }
void sync(void) {}

int ftruncate(int fd, off_t len) {
    struct ofd *o = get(fd);
    if (!o) return -1;
    if (len < 0) return fail(EINVAL);
    if (o->kind != OF_FILE || (o->flags & O_ACCMODE) == O_RDONLY) return fail(EINVAL);   /* not a regular file / not open for writing */
    int rc = __nova_be->truncate(o->h, len);
    return rc < 0 ? fail(-rc) : 0;
}
int truncate(const char *path, off_t len) {
    int fd = open(path, O_WRONLY);
    if (fd < 0) return -1;
    int rc = ftruncate(fd, len), e = errno;
    close(fd);
    errno = e;
    return rc;
}

/* ------------------------------------------------------------------ stat family */
static unsigned long long hash_path(const char *s) {            /* FNV-1a: a stable synthetic inode number */
    unsigned long long h = 1469598103934665603ULL;
    while (*s) { h ^= (unsigned char)*s++; h *= 1099511628211ULL; }
    return h ? h : 1;
}
static int is_exec_name(const char *p) {                       /* .efi / .bat programs are the "executables" */
    size_t n = strlen(p);
    return n > 4 && (!strcasecmp(p + n - 4, ".efi") || !strcasecmp(p + n - 4, ".bat"));
}
static void fill_stat(struct stat *st, const struct nova_fsstat *fs, const char *path) {
    memset(st, 0, sizeof *st);
    st->st_dev = 1; st->st_ino = hash_path(path);
    st->st_mode = fs->isdir ? S_IFDIR | 0755 : S_IFREG | (is_exec_name(path) ? 0755 : 0644);
    st->st_nlink = fs->isdir ? 2 : 1;
    st->st_size = fs->isdir ? 0 : (off_t)fs->size;
    st->st_blksize = 512; st->st_blocks = (st->st_size + 511) / 512;
    st->st_atime = st->st_mtime = st->st_ctime = (time_t)fs->mtime;
}
int stat(const char *path, struct stat *st) {
    char abs[PATH_MAX]; struct nova_fsstat fs;
    init();
    if (!path || !st) return fail(EFAULT);
    if (__nova_abspath(path, abs) < 0) return -1;
    if (!strncmp(abs, "/dev/", 5) && (!strcmp(abs + 5, "null") || !strcmp(abs + 5, "tty") || !strcmp(abs + 5, "console"))) {
        memset(st, 0, sizeof *st); st->st_mode = S_IFCHR | 0666; st->st_nlink = 1; st->st_rdev = 1; st->st_ino = hash_path(abs);
        return 0;
    }
    int rc = __nova_be->stat(abs, &fs);
    if (rc < 0) return fail(-rc);
    fill_stat(st, &fs, abs);
    return 0;
}
int lstat(const char *path, struct stat *st) { return stat(path, st); }
int fstat(int fd, struct stat *st) {
    struct ofd *o = get(fd);
    struct nova_fsstat fs;
    if (!o) return -1;
    if (!st) return fail(EFAULT);
    if (o->kind == OF_FILE || o->kind == OF_DIR) {
        int rc = __nova_be->fstat(o->h, &fs);
        if (rc < 0) return fail(-rc);
        fill_stat(st, &fs, o->path);
        return 0;
    }
    memset(st, 0, sizeof *st);
    st->st_mode = o->kind == OF_PIPE ? S_IFIFO | 0600 : S_IFCHR | 0620;
    st->st_nlink = 1; st->st_blksize = 4096;
    if (o->kind == OF_PIPE && !o->is_wr) st->st_size = (off_t)o->pipe->len;
    return 0;
}

int access(const char *path, int mode) {
    struct stat st;
    if (stat(path, &st) < 0) return -1;
    if ((mode & X_OK) && !S_ISDIR(st.st_mode) && !(st.st_mode & 0111)) return fail(EACCES);
    return 0;
}

/* ------------------------------------------------------------------ names */
int mkdir(const char *path, mode_t mode) {
    char abs[PATH_MAX];
    (void)mode;
    init();
    if (!path) return fail(EFAULT);
    if (__nova_abspath(path, abs) < 0) return -1;
    if (!strcmp(abs, "/")) return fail(EEXIST);
    int rc = __nova_be->mkdir(abs);
    return rc < 0 ? fail(-rc) : 0;
}
int rmdir(const char *path) {
    char abs[PATH_MAX];
    init();
    if (!path) return fail(EFAULT);
    if (__nova_abspath(path, abs) < 0) return -1;
    if (!strcmp(abs, "/")) return fail(EBUSY);
    if (!strcmp(abs, __nova_cwd)) return fail(EBUSY);
    int rc = __nova_be->rmdir(abs);
    return rc < 0 ? fail(-rc) : 0;
}
int unlink(const char *path) {
    char abs[PATH_MAX];
    init();
    if (!path) return fail(EFAULT);
    if (__nova_abspath(path, abs) < 0) return -1;
    int rc = __nova_be->unlink(abs);
    return rc < 0 ? fail(-rc) : 0;
}
int rename(const char *from, const char *to) {
    char a[PATH_MAX], b[PATH_MAX]; struct nova_fsstat sa, sb;
    init();
    if (!from || !to) return fail(EFAULT);
    if (__nova_abspath(from, a) < 0 || __nova_abspath(to, b) < 0) return -1;
    int rc = __nova_be->stat(a, &sa);
    if (rc < 0) return fail(-rc);
    if (!strcmp(a, "/") || !strcmp(b, "/")) return fail(EBUSY);
    size_t la = strlen(a);
    if (sa.isdir && !strncmp(a, b, la) && b[la] == '/') return fail(EINVAL);         /* into its own subtree */
    if (!strcmp(a, b)) return 0;
    if (__nova_be->stat(b, &sb) >= 0) {                                              /* the target exists: replace it */
        if (!strcasecmp(a, b)) { /* same file, other letter case: rename directly */ }
        else if (sa.isdir && !sb.isdir) return fail(ENOTDIR);
        else if (!sa.isdir && sb.isdir) return fail(EISDIR);
        else if ((rc = sb.isdir ? __nova_be->rmdir(b) : __nova_be->unlink(b)) < 0) return fail(-rc);
    }
    rc = __nova_be->rename(a, b);
    return rc < 0 ? fail(-rc) : 0;
}
int remove(const char *path) {
    struct stat st;
    if (stat(path, &st) < 0) return -1;
    return S_ISDIR(st.st_mode) ? rmdir(path) : unlink(path);
}

/* ------------------------------------------------------------------ directories */
int __nova_fd_isdir(int fd) { struct ofd *o = get(fd); return o && o->kind == OF_DIR; }
const char *__nova_fd_path(int fd) { struct ofd *o = get(fd); return o ? o->path : NULL; }

int __nova_fd_readdir(int fd, char *name, size_t max, int *isdir) {
    struct ofd *o = get(fd);
    if (!o) return -1;
    if (o->kind != OF_DIR) return fail(ENOTDIR);
    if (o->dirpos < 2) {
        const char *n = o->dirpos == 0 ? "." : "..";
        if (strlen(n) + 1 > max) return fail(ERANGE);
        strcpy(name, n); *isdir = 1; o->dirpos++;
        return 1;
    }
    int rc = __nova_be->readdir(o->h, name, max, isdir);
    if (rc < 0) return fail(-rc);
    if (rc > 0) o->dirpos++;
    return rc;
}
int __nova_fd_rewinddir(int fd) {
    struct ofd *o = get(fd);
    if (!o) return -1;
    if (o->kind != OF_DIR) return fail(ENOTDIR);
    o->dirpos = 0;
    int rc = __nova_be->rewinddir(o->h);
    return rc < 0 ? fail(-rc) : 0;
}

/* ------------------------------------------------------------------ readiness (select / poll) */
int __nova_fd_poll(int fd, int events) {
    int r = 0;
    init();
    struct ofd *o = (fd >= 0 && fd < OPEN_MAX) ? tab[fd].o : NULL;
    if (!o) return POLLNVAL;
    int rd = events & (POLLIN | POLLRDNORM), wr = events & (POLLOUT | POLLWRNORM);
    switch (o->kind) {
    case OF_CON: if (rd && __nova_be->con_ready()) r |= POLLIN; if (wr) r |= POLLOUT; break;
    case OF_NULL: case OF_FILE: case OF_DIR: if (rd) r |= POLLIN; if (wr) r |= POLLOUT; break;     /* always ready */
    case OF_PIPE:
        if (!o->is_wr) { if (o->pipe->len) { if (rd) r |= POLLIN; } else if (!o->pipe->writers) r |= POLLHUP | (rd ? POLLIN : 0); }
        else { if (!o->pipe->readers) r |= POLLERR; else if (wr) r |= POLLOUT; }
        break;
    }
    return r;
}

/* ------------------------------------------------------------------ small no-ops */
mode_t umask(mode_t mask) { mode_t old = cur_umask; cur_umask = mask & 0777; return old; }
