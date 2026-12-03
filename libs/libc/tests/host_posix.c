/*
 * Host unit test of the POSIX layer. This file is compiled against Nova's own headers (-nostdinc, libs/libc/include)
 * with tests/libc_rename.h, so open/read/write/stat/opendir/glob/setjmp ... below are the library's own functions
 * (nova_open etc.). The storage under them is a fake in-memory file system plugged in as the backend (posix.h), and
 * the console is a pair of buffers. Called from tests/host_libc.c (nova_posix_tests); returns the number of failures.
 */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <fnmatch.h>
#include <glob.h>
#include <libgen.h>
#include <limits.h>
#include <poll.h>
#include <setjmp.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#include "posix.h"

/* the host's write()/_exit(), bypassing the renamed ones */
extern long host_write(int, const void *, unsigned long) __asm__("_write");

static long checks, fails;
static const char *group;
static void say(const char *fmt, ...) {
    char b[400]; va_list ap; va_start(ap, fmt); int n = vsnprintf(b, sizeof b, fmt, ap); va_end(ap);
    host_write(1, b, (unsigned long)n);
}
#define CHECK(c) do { checks++; if (!(c)) { fails++; if (fails < 40) say("  FAIL %s:%d [%s] %s\n", __FILE__, __LINE__, group, #c); } } while (0)
#define CHECK_ERR(call, e) do { errno = 0; int _r = (int)(call); checks++; if (_r != -1 || errno != (e)) { fails++; if (fails < 40) say("  FAIL %s:%d [%s] %s -> %d errno %d, want errno %d\n", __FILE__, __LINE__, group, #call, _r, errno, (e)); } } while (0)
#define CHECK_STR(a, b) do { checks++; const char *_a = (a), *_b = (b); if (!_a || strcmp(_a, _b)) { fails++; if (fails < 40) say("  FAIL %s:%d [%s] got \"%s\" want \"%s\"\n", __FILE__, __LINE__, group, _a ? _a : "(null)", _b); } } while (0)

/* ================================================================ fake file system backend */
#define NNODES 96
struct fnode { char path[PATH_MAX]; int used, isdir; char *data; size_t len, cap; long long mtime; };
static struct fnode fsn[NNODES];
struct fh { struct fnode *n; long long pos; int dirpos; int writable; };
static int open_handles;

static struct fnode *fnd(const char *p) { for (int i = 0; i < NNODES; i++) if (fsn[i].used && !strcmp(fsn[i].path, p)) return &fsn[i]; return NULL; }
static struct fnode *fnew(const char *p, int isdir) {
    for (int i = 0; i < NNODES; i++) if (!fsn[i].used) { memset(&fsn[i], 0, sizeof fsn[i]); fsn[i].used = 1; fsn[i].isdir = isdir; strcpy(fsn[i].path, p); fsn[i].mtime = 1000 + i; return &fsn[i]; }
    return NULL;
}
static int parent_ok(const char *p, int *err) {            /* the parent of p must exist and be a directory */
    char par[PATH_MAX]; strcpy(par, p);
    char *s = strrchr(par, '/');
    if (s == par) return 1;
    *s = 0;
    struct fnode *n = fnd(par);
    if (!n) { *err = ENOENT; return 0; }
    if (!n->isdir) { *err = ENOTDIR; return 0; }
    return 1;
}
static void fclear(void) { for (int i = 0; i < NNODES; i++) { free(fsn[i].data); fsn[i].data = NULL; fsn[i].used = 0; } }
static void fput(const char *path, const char *content) {
    struct fnode *n = fnew(path, content == NULL);
    if (content) { n->len = strlen(content); n->cap = n->len + 1; n->data = malloc(n->cap); memcpy(n->data, content, n->len); }
}

static int b_open(const char *p, int oflags, void **h, int *isdir) {
    struct fnode *n = fnd(p); int err = 0;
    if (!n) {
        if (!(oflags & O_CREAT)) return -ENOENT;
        if (!parent_ok(p, &err)) return -err;
        n = fnew(p, 0);
        if (!n) return -ENOSPC;
    } else if ((oflags & O_CREAT) && (oflags & O_EXCL)) return -EEXIST;
    if (n->isdir && (oflags & O_ACCMODE) != O_RDONLY) return -EISDIR;
    struct fh *f = calloc(1, sizeof *f);
    f->n = n; f->writable = (oflags & O_ACCMODE) != O_RDONLY;
    open_handles++;
    *h = f; *isdir = n->isdir;
    return 0;
}
static int b_close(void *h) { free(h); open_handles--; return 0; }
static long long b_read(void *h, void *buf, size_t n) {
    struct fh *f = h; struct fnode *x = f->n;
    if ((size_t)f->pos >= x->len) return 0;
    size_t c = x->len - (size_t)f->pos; if (c > n) c = n;
    memcpy(buf, x->data + f->pos, c); f->pos += (long long)c;
    return (long long)c;
}
static int grow(struct fnode *x, size_t need) {
    if (need + 1 <= x->cap) return 0;
    size_t nc = need + 64;
    char *nd = realloc(x->data, nc);
    if (!nd) return -1;
    x->data = nd; x->cap = nc;
    return 0;
}
static long long b_write(void *h, const void *buf, size_t n) {
    struct fh *f = h; struct fnode *x = f->n;
    if (!f->writable) return -EBADF;
    if (grow(x, (size_t)f->pos + n) < 0) return -ENOSPC;
    if ((size_t)f->pos > x->len) memset(x->data + x->len, 0, (size_t)f->pos - x->len);
    memcpy(x->data + f->pos, buf, n);
    f->pos += (long long)n;
    if ((size_t)f->pos > x->len) x->len = (size_t)f->pos;
    x->mtime += 7;
    return (long long)n;
}
static long long b_seek(void *h, long long off, int whence) {
    struct fh *f = h;
    long long t = whence == SEEK_SET ? off : whence == SEEK_CUR ? f->pos + off : (long long)f->n->len + off;
    if (t < 0) return -EINVAL;
    f->pos = t;
    return t;
}
static int b_sync(void *h) { (void)h; return 0; }
static int b_truncate(void *h, long long len) {
    struct fh *f = h; struct fnode *x = f->n;
    if (grow(x, (size_t)len) < 0) return -ENOSPC;
    if ((size_t)len > x->len) memset(x->data + x->len, 0, (size_t)len - x->len);
    x->len = (size_t)len;
    return 0;
}
static void fillst(struct fnode *n, struct nova_fsstat *st) { st->isdir = n->isdir; st->size = n->len; st->mtime = n->mtime; }
static int b_fstat(void *h, struct nova_fsstat *st) { fillst(((struct fh *)h)->n, st); return 0; }
static int b_stat(const char *p, struct nova_fsstat *st) {
    if (!strcmp(p, "/")) { st->isdir = 1; st->size = 0; st->mtime = 5; return 0; }
    struct fnode *n = fnd(p);
    if (!n) { int e = 0; return parent_ok(p, &e) ? -ENOENT : -e; }
    fillst(n, st);
    return 0;
}
static int b_mkdir(const char *p) {
    int err = 0;
    if (fnd(p)) return -EEXIST;
    if (!parent_ok(p, &err)) return -err;
    return fnew(p, 1) ? 0 : -ENOSPC;
}
static int has_children(const char *p) {
    size_t l = strlen(p);
    for (int i = 0; i < NNODES; i++) if (fsn[i].used && !strncmp(fsn[i].path, p, l) && fsn[i].path[l] == '/') return 1;
    return 0;
}
static int b_unlink(const char *p) {
    struct fnode *n = fnd(p);
    if (!n) return -ENOENT;
    if (n->isdir) return -EISDIR;
    free(n->data); n->data = NULL; n->used = 0;
    return 0;
}
static int b_rmdir(const char *p) {
    struct fnode *n = fnd(p);
    if (!n) return -ENOENT;
    if (!n->isdir) return -ENOTDIR;
    if (has_children(p)) return -ENOTEMPTY;
    n->used = 0;
    return 0;
}
static int b_rename(const char *from, const char *to) {
    struct fnode *n = fnd(from); int err = 0;
    if (!n) return -ENOENT;
    if (fnd(to)) return -EEXIST;                               /* the fd layer must have removed it */
    if (!parent_ok(to, &err)) return -err;
    size_t l = strlen(from);
    for (int i = 0; i < NNODES; i++) if (fsn[i].used && fsn[i].path[0] && !strncmp(fsn[i].path, from, l) && (fsn[i].path[l] == '/' || !fsn[i].path[l])) {
        char t[PATH_MAX]; snprintf(t, sizeof t, "%s%s", to, fsn[i].path + l); strcpy(fsn[i].path, t);
    }
    return 0;
}
static int b_readdir(void *h, char *name, size_t max, int *isdir) {
    struct fh *f = h; const char *dir = f->n->path; size_t dl = strlen(dir);
    for (; f->dirpos < NNODES; f->dirpos++) {
        struct fnode *c = &fsn[f->dirpos];
        if (!c->used || strncmp(c->path, dir, dl) || c->path[dl] != '/' || strchr(c->path + dl + 1, '/')) continue;
        if (strlen(c->path + dl + 1) + 1 > max) return -ERANGE;
        strcpy(name, c->path + dl + 1); *isdir = c->isdir; f->dirpos++;
        return 1;
    }
    return 0;
}
static int b_readdir_root(void *h, char *name, size_t max, int *isdir) {      /* the root directory is not a node: use a pseudo handle */
    struct fh *f = h;
    for (; f->dirpos < NNODES; f->dirpos++) {
        struct fnode *c = &fsn[f->dirpos];
        if (!c->used || strchr(c->path + 1, '/')) continue;
        if (strlen(c->path) > max) return -ERANGE;
        strcpy(name, c->path + 1); *isdir = c->isdir; f->dirpos++;
        return 1;
    }
    return 0;
}
static struct fnode root_node = { "", 1, 1, NULL, 0, 0, 5 };
static int b_open_root(const char *p, int oflags, void **h, int *isdir) {
    if (!strcmp(p, "/")) {
        if ((oflags & O_ACCMODE) != O_RDONLY) return -EISDIR;
        struct fh *f = calloc(1, sizeof *f); f->n = &root_node; open_handles++; *h = f; *isdir = 1;
        return 0;
    }
    return b_open(p, oflags, h, isdir);
}
static int b_readdir_all(void *h, char *name, size_t max, int *isdir) {
    return ((struct fh *)h)->n == &root_node ? b_readdir_root(h, name, max, isdir) : b_readdir(h, name, max, isdir);
}
static int b_rewind(void *h) { ((struct fh *)h)->dirpos = 0; return 0; }

static char con_out[8192]; static size_t con_outn;
static const char *con_in = ""; static size_t con_inpos;
static long long b_con_read(void *buf, size_t n) {
    size_t left = strlen(con_in + con_inpos), c = left < n ? left : n;
    memcpy(buf, con_in + con_inpos, c); con_inpos += c;
    return (long long)c;
}
static long long b_con_write(const void *buf, size_t n) {
    if (con_outn + n < sizeof con_out) { memcpy(con_out + con_outn, buf, n); con_outn += n; con_out[con_outn] = 0; }
    return (long long)n;
}
static int b_con_ready(void) { return con_in[con_inpos] != 0; }

static const nova_backend fake_be = {
    b_open_root, b_close, b_read, b_write, b_seek, b_sync, b_truncate, b_fstat, b_stat, b_mkdir, b_unlink, b_rmdir, b_rename,
    b_readdir_all, b_rewind, b_con_read, b_con_write, b_con_ready,
};
const nova_backend *__nova_be = &fake_be;

/* a fresh world: empty file system, root as the current directory, fresh descriptor table */
static void reset(void) {
    __nova_fd_reset();
    fclear();
    strcpy(__nova_cwd, "/");
    con_outn = 0; con_out[0] = 0; con_in = ""; con_inpos = 0;
}

/* ================================================================ tests */
static void t_fd_basic(void) {
    group = "fd basic"; reset();
    CHECK(isatty(0) && isatty(1) && isatty(2));
    errno = 0; CHECK(isatty(5) == 0 && errno == EBADF);       /* 5 is not open */
    CHECK_ERR(open("/nofile", O_RDONLY), ENOENT);
    int fd = open("/a.txt", O_WRONLY | O_CREAT | O_EXCL, 0644);
    CHECK(fd == 3);                                           /* the lowest free descriptor */
    CHECK(write(fd, "hello world", 11) == 11);
    char b[32];
    CHECK_ERR(read(fd, b, 4), EBADF);                         /* write-only */
    CHECK(close(fd) == 0);
    CHECK_ERR(close(fd), EBADF);
    CHECK_ERR(write(fd, "x", 1), EBADF);
    CHECK_ERR(open("/a.txt", O_WRONLY | O_CREAT | O_EXCL), EEXIST);
    fd = open("/a.txt", O_RDONLY);
    CHECK(fd == 3);
    CHECK_ERR(write(fd, "x", 1), EBADF);                      /* read-only */
    CHECK(read(fd, b, 5) == 5 && !memcmp(b, "hello", 5));
    CHECK(lseek(fd, 0, SEEK_CUR) == 5);
    CHECK(lseek(fd, -5, SEEK_END) == 6);
    CHECK(read(fd, b, 32) == 5 && !memcmp(b, "world", 5));
    CHECK(read(fd, b, 32) == 0);                              /* end of file */
    CHECK_ERR(lseek(fd, -1, SEEK_SET), EINVAL);
    CHECK_ERR(lseek(fd, 0, 99), EINVAL);
    CHECK(close(fd) == 0);
    /* append, truncate */
    fd = open("/a.txt", O_WRONLY | O_APPEND);
    CHECK(lseek(fd, 0, SEEK_SET) == 0);
    CHECK(write(fd, "!", 1) == 1);                            /* still goes to the end */
    CHECK(lseek(fd, 0, SEEK_CUR) == 12);
    close(fd);
    fd = open("/a.txt", O_RDWR | O_TRUNC);
    CHECK(fd >= 0 && lseek(fd, 0, SEEK_END) == 0);
    CHECK(write(fd, "abc", 3) == 3 && ftruncate(fd, 10) == 0 && lseek(fd, 0, SEEK_END) == 10);
    CHECK(lseek(fd, 0, SEEK_SET) == 0 && read(fd, b, 10) == 10 && !memcmp(b, "abc\0\0\0\0\0\0\0", 10));
    CHECK(ftruncate(fd, 2) == 0 && lseek(fd, 0, SEEK_END) == 2);
    CHECK_ERR(ftruncate(fd, -1), EINVAL);
    CHECK(fsync(fd) == 0);
    close(fd);
    fd = open("/a.txt", O_RDONLY);
    CHECK_ERR(ftruncate(fd, 1), EINVAL);
    close(fd);
    CHECK(creat("/c.txt", 0644) == 3);
    /* /dev/null, directories, bad arguments */
    int nul = open("/dev/null", O_RDWR);
    CHECK(nul >= 0 && write(nul, "zzz", 3) == 3 && read(nul, b, 3) == 0);
    CHECK_ERR(open("/", O_WRONLY), EISDIR);
    CHECK_ERR(open("/a.txt", O_RDONLY | O_DIRECTORY), ENOTDIR);
    CHECK_ERR(open(NULL, O_RDONLY), EFAULT);
    CHECK_ERR(open("", O_RDONLY), ENOENT);
    CHECK_ERR(open("/a.txt", 3), EINVAL);
    CHECK_ERR(open("/nodir/x", O_CREAT | O_WRONLY), ENOENT);
    CHECK_ERR(open("/a.txt/x", O_CREAT | O_WRONLY), ENOTDIR);
    CHECK_ERR(read(-1, b, 1), EBADF);
    CHECK_ERR(read(OPEN_MAX, b, 1), EBADF);
    int d = open("/", O_RDONLY);
    CHECK(d >= 0);
    CHECK_ERR(read(d, b, 1), EISDIR);
    CHECK_ERR(write(d, b, 1), EBADF);
    /* too many open files, no handle leaks */
    int n = 0, last;
    while ((last = open("/a.txt", O_RDONLY)) >= 0) n++;
    CHECK(errno == EMFILE && n > 40);
    __nova_fd_closeall();
    CHECK(open_handles == 0);
}

static void t_dup_fcntl(void) {
    group = "dup/fcntl"; reset();
    fput("/f", "0123456789");
    int a = open("/f", O_RDONLY), b2 = dup(a);
    char c[8];
    CHECK(a == 3 && b2 == 4);
    CHECK(read(a, c, 4) == 4);
    CHECK(read(b2, c, 2) == 2 && !memcmp(c, "45", 2));        /* the offset is shared */
    CHECK(lseek(b2, 0, SEEK_SET) == 0 && read(a, c, 1) == 1 && c[0] == '0');
    CHECK(dup2(a, 10) == 10 && read(10, c, 1) == 1 && c[0] == '1');
    CHECK(dup2(a, a) == a);
    CHECK_ERR(dup2(99, 5), EBADF);
    CHECK_ERR(dup2(a, 1000), EBADF);
    CHECK_ERR(dup(99), EBADF);
    CHECK(close(a) == 0 && read(b2, c, 1) == 1 && c[0] == '2');          /* the description lives on */
    CHECK(fcntl(b2, F_GETFD) == 0);
    CHECK(fcntl(b2, F_SETFD, FD_CLOEXEC) == 0 && fcntl(b2, F_GETFD) == FD_CLOEXEC);
    CHECK(fcntl(b2, F_DUPFD, 20) == 20 && fcntl(b2, F_DUPFD_CLOEXEC, 30) == 30 && fcntl(30, F_GETFD) == FD_CLOEXEC);
    CHECK(fcntl(20, F_GETFD) == 0);
    CHECK((fcntl(b2, F_GETFL) & O_ACCMODE) == O_RDONLY);
    CHECK(fcntl(b2, F_SETFL, O_NONBLOCK) == 0 && (fcntl(20, F_GETFL) & O_NONBLOCK));     /* flags are shared by dups */
    CHECK_ERR(fcntl(b2, 9999), EINVAL);
    CHECK_ERR(fcntl(99, F_GETFL), EBADF);
    int fd = open("/f", O_RDONLY | O_CLOEXEC);
    CHECK(fcntl(fd, F_GETFD) == FD_CLOEXEC);
    /* dup2 onto stdout redirects it */
    int w = open("/out", O_WRONLY | O_CREAT | O_TRUNC);
    int save = dup(1);
    CHECK(dup2(w, 1) == 1);
    CHECK(write(1, "to file", 7) == 7);
    CHECK(con_outn == 0 && !isatty(1));
    dup2(save, 1);
    CHECK(isatty(1) && write(1, "tty", 3) == 3 && con_outn == 3);
    struct stat st;
    CHECK(stat("/out", &st) == 0 && st.st_size == 7);
    /* vfork's snapshot/restore: whatever the "child" does to descriptors and the cwd is undone */
    {
        fput("/vd", NULL);
        void *snap = __nova_fd_snapshot();
        int extra, closed_fd = open("/f", O_RDONLY);
        CHECK(snap != NULL && closed_fd >= 0);
        close(closed_fd);
        CHECK(dup2(w, 1) == 1 && !isatty(1));
        extra = open("/f", O_RDONLY);
        close(0);
        chdir("/vd");
        __nova_fd_restore(snap);
        CHECK(isatty(0) && isatty(1) && write(1, "back", 4) == 4);
        CHECK_ERR(read(extra, c, 1), EBADF);                      /* opened by the child: gone */
        CHECK_STR(__nova_cwd, "/");
    }
    /* dup3 */
    CHECK_ERR(dup3(w, w, 0), EINVAL);
    CHECK(dup3(w, 40, O_CLOEXEC) == 40 && fcntl(40, F_GETFD) == FD_CLOEXEC);
    /* console read: stdin returns what the backend has */
    con_in = "line one\nline two\n";
    CHECK(read(0, c, 8) == 8 && !memcmp(c, "line one", 8));
    CHECK(__nova_fd_poll(0, POLLIN) & POLLIN);
    CHECK(read(0, c, 8) == 8 && read(0, c, 8) == 2);
    CHECK(read(0, c, 8) == 0);
    CHECK(!(__nova_fd_poll(0, POLLIN) & POLLIN));
}

static void t_pipes(void) {
    group = "pipes"; reset();
    int p[2]; char b[64];
    CHECK(pipe(p) == 0 && p[0] == 3 && p[1] == 4);
    CHECK(isatty(p[0]) == 0 && errno == ENOTTY);
    CHECK(write(p[1], "abc", 3) == 3 && write(p[1], "defg", 4) == 4);
    CHECK(read(p[0], b, 2) == 2 && !memcmp(b, "ab", 2));
    CHECK(__nova_fd_pipe_pending(p[0]) == 5);
    CHECK(read(p[0], b, 64) == 5 && !memcmp(b, "cdefg", 5));        /* a read never returns more than is there */
    CHECK(read(p[0], b, 64) == 0);                                  /* empty, writer is "this program": EOF, not a deadlock */
    fcntl(p[0], F_SETFL, O_NONBLOCK);
    CHECK_ERR(read(p[0], b, 64), EAGAIN);                           /* non-blocking: would block */
    fcntl(p[0], F_SETFL, 0);
    CHECK_ERR(read(p[1], b, 1), EBADF);
    CHECK_ERR(write(p[0], "x", 1), EBADF);
    CHECK_ERR(lseek(p[0], 0, SEEK_SET), ESPIPE);
    CHECK(__nova_fd_poll(p[0], POLLIN) == 0);
    CHECK(__nova_fd_poll(p[1], POLLOUT) == POLLOUT);
    CHECK(write(p[1], "tail", 4) == 4);
    close(p[1]);                                                    /* writer closed: data first, then EOF */
    CHECK(__nova_fd_poll(p[0], POLLIN) & POLLIN);
    CHECK(read(p[0], b, 64) == 4 && !memcmp(b, "tail", 4));
    CHECK(read(p[0], b, 64) == 0);
    CHECK(__nova_fd_poll(p[0], POLLIN) & POLLHUP);
    close(p[0]);
    /* reader closed: EPIPE */
    pipe(p);
    close(p[0]);
    CHECK_ERR(write(p[1], "x", 1), EPIPE);
    CHECK(__nova_fd_poll(p[1], POLLOUT) & POLLERR);
    close(p[1]);
    /* ring buffer wrap-around: many small writes and reads interleaved, checked against a counter */
    pipe(p);
    unsigned wr = 0, rd = 0; int ok = 1;
    for (int round = 0; round < 3000 && ok; round++) {
        unsigned char tmp[300]; int n = 1 + (round * 37) % 290;
        for (int i = 0; i < n; i++) tmp[i] = (unsigned char)(wr + (unsigned)i);
        if (write(p[1], tmp, (size_t)n) != n) ok = 0;
        wr += (unsigned)n;
        int m = 1 + (round * 53) % 310;
        ssize_t got = read(p[0], tmp, (size_t)m);
        for (ssize_t i = 0; i < got; i++) if (tmp[i] != (unsigned char)(rd + (unsigned)i)) ok = 0;
        rd += (unsigned)got;
    }
    CHECK(ok && rd <= wr);
    unsigned left = wr - rd; unsigned char big[4096];
    while (left) { ssize_t got = read(p[0], big, sizeof big); if (got <= 0) break; for (ssize_t i = 0; i < got; i++) if (big[i] != (unsigned char)(rd + (unsigned)i)) ok = 0; rd += (unsigned)got; left -= (unsigned)got; }
    CHECK(ok && rd == wr);
    /* growth: a pipe holds up to 1 MiB, then writes are short and finally EAGAIN */
    unsigned char *chunk = malloc(65536);
    memset(chunk, 0x5A, 65536);
    long total = 0; int stuck = 0;
    for (int i = 0; i < 20; i++) {
        ssize_t w = write(p[1], chunk, 65536);
        if (w < 0) { stuck = errno == EAGAIN; break; }
        total += w;
    }
    CHECK(total == 1024 * 1024 && stuck);
    CHECK(read(p[0], chunk, 65536) == 65536 && write(p[1], chunk, 100) == 100);
    free(chunk);
    close(p[0]); close(p[1]);
    /* pipe2 flags and dup'd ends keep the pipe alive */
    CHECK(pipe2(p, O_CLOEXEC | O_NONBLOCK) == 0 && fcntl(p[0], F_GETFD) == FD_CLOEXEC && (fcntl(p[0], F_GETFL) & O_NONBLOCK));
    int w2 = dup(p[1]);
    close(p[1]);
    CHECK(write(w2, "k", 1) == 1);
    CHECK(read(p[0], b, 0) == 0);                                   /* a zero-length read returns 0 */
    CHECK(read(p[0], b, 8) == 1);
    CHECK_ERR(read(p[0], b, 8), EAGAIN);                            /* a writer (the dup) still exists */
    close(w2);
    CHECK(read(p[0], b, 8) == 0);
    close(p[0]);
    /* a pipe dup2'd onto stdout receives printf-style output */
    pipe(p);
    dup2(p[1], 1);
    CHECK(write(1, "captured", 8) == 8 && con_outn == 0);
    CHECK(read(p[0], b, 64) == 8 && !memcmp(b, "captured", 8));
    __nova_fd_closeall();
    CHECK(open_handles == 0);
}

static void t_stat_names(void) {
    group = "stat/names"; reset();
    fput("/dir", NULL); fput("/dir/f.txt", "12345"); fput("/prog.efi", "MZ"); fput("/sub", NULL);
    struct stat st;
    CHECK(stat("/dir/f.txt", &st) == 0 && S_ISREG(st.st_mode) && st.st_size == 5 && (st.st_mode & 0777) == 0644 && st.st_mtime == 1000 + 1);
    CHECK(st.st_nlink == 1 && st.st_blocks == 1 && st.st_blksize > 0);
    CHECK(stat("/dir", &st) == 0 && S_ISDIR(st.st_mode) && (st.st_mode & 0777) == 0755);
    CHECK(stat("/", &st) == 0 && S_ISDIR(st.st_mode));
    CHECK(stat("/prog.efi", &st) == 0 && (st.st_mode & 0111));
    CHECK(lstat("/dir/f.txt", &st) == 0);
    struct stat st2;
    stat("/dir/f.txt", &st);
    stat("/dir/../dir/./f.txt", &st2);
    CHECK(st.st_ino == st2.st_ino && st.st_ino != 0);                      /* same path -> same inode number */
    CHECK_ERR(stat("/nope", &st), ENOENT);
    CHECK_ERR(stat("/dir/f.txt/x", &st), ENOTDIR);
    CHECK_ERR(stat("/dev/zzz", &st), ENOENT);
    CHECK(stat("/dev/null", &st) == 0 && S_ISCHR(st.st_mode));
    int fd = open("/dir/f.txt", O_RDONLY);
    CHECK(fstat(fd, &st) == 0 && st.st_size == 5 && S_ISREG(st.st_mode));
    CHECK(fstat(0, &st) == 0 && S_ISCHR(st.st_mode));
    int p[2]; pipe(p);
    write(p[1], "xyz", 3);
    CHECK(fstat(p[0], &st) == 0 && S_ISFIFO(st.st_mode) && st.st_size == 3);
    CHECK_ERR(fstat(77, &st), EBADF);
    CHECK(access("/dir/f.txt", F_OK) == 0 && access("/dir/f.txt", R_OK | W_OK) == 0);
    CHECK_ERR(access("/dir/f.txt", X_OK), EACCES);
    CHECK(access("/prog.efi", X_OK) == 0 && access("/dir", X_OK) == 0);
    CHECK_ERR(access("/zip", F_OK), ENOENT);
    /* mkdir / rmdir / unlink */
    CHECK(mkdir("/new", 0755) == 0);
    CHECK_ERR(mkdir("/new", 0755), EEXIST);
    CHECK_ERR(mkdir("/", 0755), EEXIST);
    CHECK_ERR(mkdir("/x/y", 0755), ENOENT);
    CHECK_ERR(mkdir("/dir/f.txt/y", 0755), ENOTDIR);
    CHECK_ERR(rmdir("/dir"), ENOTEMPTY);
    CHECK_ERR(rmdir("/dir/f.txt"), ENOTDIR);
    CHECK_ERR(rmdir("/ghost"), ENOENT);
    CHECK_ERR(rmdir("/"), EBUSY);
    CHECK(rmdir("/new") == 0 && stat("/new", &st) == -1);
    CHECK_ERR(unlink("/dir"), EISDIR);
    CHECK_ERR(unlink("/ghost"), ENOENT);
    CHECK(unlink("/dir/f.txt") == 0 && rmdir("/dir") == 0);
    /* rename */
    fput("/r1", "one"); fput("/r2", "two"); fput("/d1", NULL); fput("/d1/in", "x"); fput("/d2", NULL);
    CHECK(rename("/r1", "/r3") == 0 && access("/r1", F_OK) == -1 && access("/r3", F_OK) == 0);
    CHECK(rename("/r3", "/r2") == 0);                                       /* replaces an existing file */
    fd = open("/r2", O_RDONLY); char b[8]; CHECK(read(fd, b, 8) == 3 && !memcmp(b, "one", 3)); close(fd);
    CHECK(rename("/r2", "/r2") == 0);
    CHECK_ERR(rename("/ghost", "/x"), ENOENT);
    CHECK_ERR(rename("/r2", "/d1"), EISDIR);
    CHECK_ERR(rename("/d1", "/r2"), ENOTDIR);
    CHECK_ERR(rename("/d1", "/d1/sub"), EINVAL);
    CHECK(rename("/d1", "/d2") == 0 && access("/d2/in", F_OK) == 0 && access("/d1", F_OK) == -1);    /* onto an EMPTY directory: replaces it */
    fput("/d1", NULL); fput("/d1/in2", "y");
    CHECK_ERR(rename("/d2", "/d1"), ENOTEMPTY);                             /* onto a non-empty one: refused */
    CHECK(rename("/d2", "/d3") == 0 && access("/d3/in", F_OK) == 0 && access("/d2/in", F_OK) == -1);   /* a directory moves with its content */
    CHECK_ERR(rename("/d3", "/r2/x"), ENOTDIR);
    CHECK_ERR(rename("/r2", "/nodir/x"), ENOENT);
    CHECK(rename("/d3", "/D3") == 0 && access("/D3/in", F_OK) == 0);
    /* remove(): file or directory */
    CHECK(remove("/r2") == 0 && remove("/d1/in2") == 0 && remove("/d1") == 0);
    CHECK_ERR(remove("/ghost"), ENOENT);
    /* truncate by name */
    fput("/t", "abcdef");
    CHECK(truncate("/t", 3) == 0 && stat("/t", &st) == 0 && st.st_size == 3);
    CHECK_ERR(truncate("/ghost", 3), ENOENT);
    CHECK(umask(077) == 022 && umask(022) == 077);
    __nova_fd_closeall();
}

static void t_paths(void) {
    group = "paths"; reset();
    char o[PATH_MAX];
    struct { const char *in, *out; } cases[] = {
        { "/", "/" }, { "/a/b", "/a/b" }, { "//a///b//", "/a/b" }, { "/a/./b/../c", "/a/c" }, { "/..", "/" }, { "/../../x", "/x" },
        { "a", "/a" }, { "./a/../b", "/b" }, { "\\a\\b", "/a/b" }, { "/a/b/..", "/a" }, { "/a/b/../..", "/" }, { "/.", "/" },
        { "/a/..b/.c/...", "/a/..b/.c/..." }, { "x/y/", "/x/y" },
    };
    for (unsigned i = 0; i < sizeof cases / sizeof *cases; i++) { CHECK(__nova_abspath(cases[i].in, o) == 0); CHECK_STR(o, cases[i].out); }
    CHECK_ERR(__nova_abspath("", o), ENOENT);
    CHECK_ERR(__nova_abspath(NULL, o), EFAULT);
    char longp[400]; memset(longp, 'a', 399); longp[399] = 0; longp[0] = '/';
    CHECK_ERR(__nova_abspath(longp, o), ENAMETOOLONG);
    char comp[300]; memset(comp, 'b', 299); comp[299] = 0;
    CHECK_ERR(__nova_abspath(comp, o), ENAMETOOLONG);                         /* a component over NAME_MAX */
    fput("/work", NULL); fput("/work/sub", NULL); fput("/work/sub/file", "data"); fput("/top", "t");
    CHECK(chdir("/work") == 0);
    CHECK_STR(getcwd(o, sizeof o), "/work");
    CHECK(__nova_abspath("sub/file", o) == 0); CHECK_STR(o, "/work/sub/file");
    int fd = open("sub/file", O_RDONLY); CHECK(fd >= 0); close(fd);
    CHECK(chdir("sub") == 0); CHECK_STR(getcwd(o, sizeof o), "/work/sub");
    CHECK(chdir("../..") == 0); CHECK_STR(getcwd(o, sizeof o), "/");
    CHECK_ERR(chdir("/nope"), ENOENT);
    CHECK_ERR(chdir("/top"), ENOTDIR);
    CHECK_STR(getcwd(o, sizeof o), "/");
    chdir("/work/sub");
    CHECK(getcwd(o, 5) == NULL && errno == ERANGE);
    CHECK(getcwd(o, 0) == NULL && errno == EINVAL);
    CHECK(getcwd(o, 11) != NULL);                                                 /* "/work/sub" + NUL fits exactly */
    char *heap = getcwd(NULL, 0); CHECK(heap && !strcmp(heap, "/work/sub")); free(heap);
    CHECK_ERR(rmdir("/work/sub"), EBUSY);                                         /* the current directory */
    unlink("/work/sub/file");
    /* realpath */
    CHECK_STR(realpath("../sub/./", o), "/work/sub");
    CHECK(realpath("../nothing", o) == NULL && errno == ENOENT);
    char *rp = realpath("/work//sub/..", NULL); CHECK(rp && !strcmp(rp, "/work")); free(rp);
    /* fchdir */
    int d = open("/work", O_RDONLY | O_DIRECTORY);
    chdir("/");
    CHECK(fchdir(d) == 0); CHECK_STR(getcwd(o, sizeof o), "/work");
    int f = open("/top", O_RDONLY);
    CHECK_ERR(fchdir(f), ENOTDIR);
    CHECK_ERR(fchdir(66), EBADF);
    __nova_fd_closeall();
    /* basename / dirname (POSIX) */
    struct { const char *in, *base, *dir; } bd[] = {
        { "/usr/lib", "lib", "/usr" }, { "/usr/", "usr", "/" }, { "usr", "usr", "." }, { "/", "/", "/" }, { ".", ".", "." },
        { "..", "..", "." }, { "", ".", "." }, { "//", "/", "/" }, { "a/b/c", "c", "a/b" }, { "/a", "a", "/" }, { "a//b", "b", "a" },
        { "a/b//", "b", "a" }, { "///a///b///", "b", "///a" }, { "dir/", "dir", "." },
    };
    for (unsigned i = 0; i < sizeof bd / sizeof *bd; i++) {
        char t1[64], t2[64]; strcpy(t1, bd[i].in); strcpy(t2, bd[i].in);
        CHECK_STR(basename(t1), bd[i].base);
        CHECK_STR(dirname(t2), bd[i].dir);
    }
    CHECK_STR(basename(NULL), "."); CHECK_STR(dirname(NULL), ".");
}

static int only_c(const struct dirent *e) { size_t l = strlen(e->d_name); return l > 2 && !strcmp(e->d_name + l - 2, ".c"); }
static void t_dirs(void) {
    group = "dirs"; reset();
    fput("/src", NULL); fput("/src/b.c", "1"); fput("/src/a.c", "2"); fput("/src/z.h", "3"); fput("/src/sub", NULL); fput("/src/File10", "x"); fput("/src/File9", "y"); fput("/src/File100", "z");
    DIR *d = opendir("/src");
    CHECK(d != NULL);
    struct dirent *e; char names[16][64]; int types[16], n = 0;
    while ((e = readdir(d)) && n < 16) { strcpy(names[n], e->d_name); types[n++] = e->d_type; }
    CHECK(n == 9 && !strcmp(names[0], ".") && !strcmp(names[1], "..") && types[0] == DT_DIR && types[1] == DT_DIR);
    CHECK(!strcmp(names[2], "b.c") && types[2] == DT_REG && !strcmp(names[5], "sub") && types[5] == DT_DIR);
    CHECK(readdir(d) == NULL);
    long mark = 0;
    rewinddir(d);
    CHECK(readdir(d) && readdir(d) && readdir(d)); mark = telldir(d);
    CHECK(mark == 3);
    struct dirent *x = readdir(d); CHECK(x && !strcmp(x->d_name, "a.c"));
    seekdir(d, mark); x = readdir(d); CHECK(x && !strcmp(x->d_name, "a.c"));
    CHECK(dirfd(d) >= 3);
    struct dirent ent, *res;
    rewinddir(d);
    int cnt = 0; while (readdir_r(d, &ent, &res) == 0 && res) cnt++;
    CHECK(cnt == 9);
    CHECK(closedir(d) == 0);
    CHECK_ERR(closedir(NULL), EBADF);
    CHECK(opendir("/nope") == NULL && errno == ENOENT);
    CHECK(opendir("/src/b.c") == NULL && errno == ENOTDIR);
    CHECK(opendir("") == NULL && errno == ENOENT);
    d = opendir("/");
    n = 0; while ((e = readdir(d))) n++;
    CHECK(n == 3);                                                       /* ".", ".." and "src" */
    closedir(d);
    /* relative to the cwd */
    chdir("/src");
    d = opendir("."); CHECK(d); n = 0; while (readdir(d)) n++; CHECK(n == 9); closedir(d);
    chdir("/");
    /* fdopendir */
    int fd = open("/src", O_RDONLY); d = fdopendir(fd); CHECK(d && dirfd(d) == fd); closedir(d);
    fd = open("/src/b.c", O_RDONLY); CHECK(fdopendir(fd) == NULL && errno == ENOTDIR); close(fd);
    /* scandir + sorting */
    struct dirent **list;
    n = scandir("/src", &list, NULL, alphasort);
    CHECK(n == 9);
    const char *want[] = { ".", "..", "File10", "File100", "File9", "a.c", "b.c", "sub", "z.h" };
    for (int i = 0; i < n && i < 9; i++) CHECK_STR(list[i]->d_name, want[i]);
    for (int i = 0; i < n; i++) free(list[i]);
    free(list);
    n = scandir("/src", &list, only_c, alphasort);
    CHECK(n == 2 && !strcmp(list[0]->d_name, "a.c") && !strcmp(list[1]->d_name, "b.c"));
    for (int i = 0; i < n; i++) free(list[i]);
    free(list);
    n = scandir("/src", &list, NULL, versionsort);
    const char *vwant[] = { ".", "..", "File9", "File10", "File100", "a.c", "b.c", "sub", "z.h" };
    CHECK(n == 9);
    for (int i = 0; i < n && i < 9; i++) CHECK_STR(list[i]->d_name, vwant[i]);
    for (int i = 0; i < n; i++) free(list[i]);
    free(list);
    n = scandir("/src", &list, NULL, NULL);                               /* unsorted: directory order */
    CHECK(n == 9 && !strcmp(list[0]->d_name, ".") && !strcmp(list[2]->d_name, "b.c"));
    for (int i = 0; i < n; i++) free(list[i]);
    free(list);
    CHECK_ERR(scandir("/nope", &list, NULL, alphasort), ENOENT);
    __nova_fd_closeall();
    CHECK(open_handles == 0);
}

static void t_glob(void) {
    group = "glob"; reset();
    fput("/src", NULL); fput("/src/main.c", "1"); fput("/src/util.c", "1"); fput("/src/util.h", "1"); fput("/src/.hidden", "1");
    fput("/src/lib", NULL); fput("/src/lib/a.c", "1"); fput("/src/lib/b.c", "1"); fput("/Makefile", "1"); fput("/README.md", "1");
    glob_t g;
    CHECK(glob("/src/*.c", 0, NULL, &g) == 0 && g.gl_pathc == 2);
    CHECK(g.gl_pathc == 2 && !strcmp(g.gl_pathv[0], "/src/main.c") && !strcmp(g.gl_pathv[1], "/src/util.c") && g.gl_pathv[2] == NULL);
    globfree(&g);
    CHECK(glob("/src/*", 0, NULL, &g) == 0 && g.gl_pathc == 4);              /* .hidden is not matched by * */
    CHECK(!strcmp(g.gl_pathv[0], "/src/lib") && !strcmp(g.gl_pathv[3], "/src/util.h"));
    globfree(&g);
    CHECK(glob("/src/.*", 0, NULL, &g) == 0 && g.gl_pathc >= 1);
    int hid = 0; for (size_t i = 0; i < g.gl_pathc; i++) if (!strcmp(g.gl_pathv[i], "/src/.hidden")) hid = 1;
    CHECK(hid);
    globfree(&g);
    CHECK(glob("/src/*", GLOB_MARK, NULL, &g) == 0 && !strcmp(g.gl_pathv[0], "/src/lib/")); globfree(&g);
    CHECK(glob("/src/*/*.c", 0, NULL, &g) == 0 && g.gl_pathc == 2 && !strcmp(g.gl_pathv[1], "/src/lib/b.c")); globfree(&g);
    CHECK(glob("/*/lib/[ab].c", 0, NULL, &g) == 0 && g.gl_pathc == 2); globfree(&g);
    CHECK(glob("/src/util.?", 0, NULL, &g) == 0 && g.gl_pathc == 2); globfree(&g);
    CHECK(glob("/src/nothing*", 0, NULL, &g) == GLOB_NOMATCH);
    CHECK(glob("/src/nothing*", GLOB_NOCHECK, NULL, &g) == 0 && g.gl_pathc == 1 && !strcmp(g.gl_pathv[0], "/src/nothing*")); globfree(&g);
    CHECK(glob("/Makefile", 0, NULL, &g) == 0 && g.gl_pathc == 1); globfree(&g);          /* no wildcard: existence check */
    CHECK(glob("/Nofile", 0, NULL, &g) == GLOB_NOMATCH);
    CHECK(glob("/src/lib/", 0, NULL, &g) == 0 && g.gl_pathc == 1 && !strcmp(g.gl_pathv[0], "/src/lib/")); globfree(&g);
    CHECK(glob("/src/main.c/", 0, NULL, &g) == GLOB_NOMATCH);
    chdir("/src");
    CHECK(glob("*.h", 0, NULL, &g) == 0 && g.gl_pathc == 1 && !strcmp(g.gl_pathv[0], "util.h")); globfree(&g);   /* relative patterns */
    CHECK(glob("l*/", 0, NULL, &g) == 0 && !strcmp(g.gl_pathv[0], "lib/")); globfree(&g);
    chdir("/");
    CHECK(glob("/src/*.c", 0, NULL, &g) == 0);
    CHECK(glob("/src/*.h", GLOB_APPEND, NULL, &g) == 0 && g.gl_pathc == 3 && !strcmp(g.gl_pathv[2], "/src/util.h"));
    globfree(&g);
    g.gl_offs = 2;
    CHECK(glob("/R*", GLOB_DOOFFS, NULL, &g) == 0 && g.gl_pathv[0] == NULL && g.gl_pathv[1] == NULL && !strcmp(g.gl_pathv[2], "/README.md"));
    globfree(&g);
    CHECK(glob("/src/[mu]*.c", GLOB_NOSORT, NULL, &g) == 0 && g.gl_pathc == 2); globfree(&g);
    CHECK(glob("/src/\\*", 0, NULL, &g) == GLOB_NOMATCH);                                    /* an escaped star is literal */
    CHECK(glob("/src/*", GLOB_ERR, NULL, &g) == 0); globfree(&g);
    __nova_fd_closeall();
    CHECK(open_handles == 0);
}

/* ---- setjmp / longjmp: run natively (Apple Silicon) or on any AArch64 host */
#if defined(__aarch64__)
#define SAVED_X "x19", "x20", "x21", "x22", "x23", "x24", "x25", "x26", "x27", "x28"
#define SAVED_D "d8", "d9", "d10", "d11", "d12", "d13", "d14", "d15"
static __attribute__((noinline)) void clobber_all(void) {
    __asm__ volatile("mov x19, #0x11\n mov x20, #0x12\n mov x21, #0x13\n mov x22, #0x14\n mov x23, #0x15\n mov x24, #0x16\n mov x25, #0x17\n mov x26, #0x18\n"
                     "mov x27, #0x19\n mov x28, #0x1a\n fmov d8, #1.0\n fmov d9, #2.0\n fmov d10, #3.0\n fmov d11, #4.0\n fmov d12, #5.0\n fmov d13, #6.0\n fmov d14, #7.0\n fmov d15, #8.0"
                     ::: SAVED_X, SAVED_D);
}
static __attribute__((noinline)) void jump_from_depth(jmp_buf jb, int depth, int val) {
    volatile char pad[256]; pad[0] = (char)depth; (void)pad;
    if (depth > 0) { jump_from_depth(jb, depth - 1, val); return; }
    clobber_all();
    longjmp(jb, val);
}
static __attribute__((noinline)) int regs_preserved(void) {
    unsigned long long xs[10], ys[10], ds[8], es[8];
    for (int i = 0; i < 10; i++) xs[i] = 0x1111111100000000ULL * (unsigned)(i + 1) + 0xABC0 + (unsigned)i;
    for (int i = 0; i < 8; i++) { double v = 100.5 + i; memcpy(&ds[i], &v, 8); }
    jmp_buf jb;
    __asm__ volatile("ldp x19, x20, [%0]\n ldp x21, x22, [%0, #16]\n ldp x23, x24, [%0, #32]\n ldp x25, x26, [%0, #48]\n ldp x27, x28, [%0, #64]\n"
                     "ldp d8, d9, [%1]\n ldp d10, d11, [%1, #16]\n ldp d12, d13, [%1, #32]\n ldp d14, d15, [%1, #48]\n"
                     :: "r"(xs), "r"(ds) : "memory", SAVED_X, SAVED_D);
    int r = setjmp(jb);
    if (r == 0) { jump_from_depth(jb, 5, 9); return 0; }                 /* never gets here */
    __asm__ volatile("stp x19, x20, [%0]\n stp x21, x22, [%0, #16]\n stp x23, x24, [%0, #32]\n stp x25, x26, [%0, #48]\n stp x27, x28, [%0, #64]\n"
                     "stp d8, d9, [%1]\n stp d10, d11, [%1, #16]\n stp d12, d13, [%1, #32]\n stp d14, d15, [%1, #48]\n"
                     :: "r"(ys), "r"(es) : "memory");
    return r == 9 && !memcmp(xs, ys, sizeof xs) && !memcmp(ds, es, sizeof ds);
}
#endif

/* stubs for what the modules under test use from the parts that are not host-tested (stdio.c, signal.c) */
FILE *stderr;
int fprintf(FILE *f, const char *fmt, ...) { (void)f; (void)fmt; return 0; }
static int sj_sigprocmask_calls;
int sigprocmask(int how, const sigset_t *set, sigset_t *old) { (void)how; (void)set; if (old) *old = 0x55; sj_sigprocmask_calls++; return 0; }

static __attribute__((noinline)) void jump_plain(jmp_buf jb, int depth, int v) { if (depth) jump_plain(jb, depth - 1, v); else longjmp(jb, v); }
static void t_setjmp(void) {
    group = "setjmp"; reset();
    jmp_buf jb;
    volatile int counter = 0;
    int r = setjmp(jb);
    if (r == 0) { counter++; jump_plain(jb, 20, 42); CHECK(0); }
    CHECK(r == 42 && counter == 1);
    volatile int seen0 = 0, seen1 = 0;
    r = setjmp(jb);
    if (r == 0) { seen0 = 1; longjmp(jb, 0); }                       /* longjmp(env, 0) makes setjmp return 1 */
    seen1 = r == 1;
    CHECK(seen0 && seen1);
    volatile int n = 0, total = 0;
    r = setjmp(jb);
    total += r;
    if (n < 5) { n++; longjmp(jb, n); }                              /* loops: setjmp returns 1,2,3,4,5 */
    CHECK(total == 0 + 1 + 2 + 3 + 4 + 5);
    /* _setjmp / _longjmp are the same entry points */
    r = _setjmp(jb);
    if (r == 0) _longjmp(jb, 7);
    CHECK(r == 7);
    /* sigsetjmp saves and restores the mask */
    sigjmp_buf sb;
    sj_sigprocmask_calls = 0;
    r = sigsetjmp(sb, 1);
    if (r == 0) { CHECK(sj_sigprocmask_calls == 1); siglongjmp(sb, 3); }
    CHECK(r == 3 && sj_sigprocmask_calls == 2);                      /* mask saved once, restored once */
    sj_sigprocmask_calls = 0;
    r = sigsetjmp(sb, 0);
    if (r == 0) siglongjmp(sb, 4);
    CHECK(r == 4 && sj_sigprocmask_calls == 0);
#if defined(__aarch64__)
    CHECK(regs_preserved());                                         /* x19-x28 and d8-d15 survive a jump from a deep, clobbering callee */
#endif
}

static void t_poll(void) {
    group = "readiness"; reset();
    fput("/f", "x");
    int fd = open("/f", O_RDWR);
    CHECK(__nova_fd_poll(fd, POLLIN | POLLOUT) == (POLLIN | POLLOUT));
    CHECK(__nova_fd_poll(99, POLLIN) == POLLNVAL);
    CHECK(!(__nova_fd_poll(0, POLLIN) & POLLIN));
    con_in = "k";
    CHECK(__nova_fd_poll(0, POLLIN) & POLLIN);
    CHECK(__nova_fd_poll(1, POLLOUT) == POLLOUT);
    __nova_fd_closeall();
}

static void t_env(void) {
    group = "environment"; reset();
    char blk[] = "PATH=/bin\0TERM=vt\0EMPTY=\0";
    __nova_env_init(blk);
    CHECK_STR(getenv("PATH"), "/bin");
    CHECK_STR(getenv("EMPTY"), "");
    CHECK_STR(getenv("HOME"), "/root");                                  /* defaults */
    CHECK_STR(getenv("PWD"), "/");
    CHECK(getenv("NOPE") == NULL && getenv("PAT") == NULL);
    CHECK(setenv("A", "1", 0) == 0 && setenv("A", "2", 0) == 0);
    CHECK_STR(getenv("A"), "1");
    CHECK(setenv("A", "2", 1) == 0);
    CHECK_STR(getenv("A"), "2");
    CHECK_ERR(setenv("", "x", 1), EINVAL);
    CHECK_ERR(setenv("a=b", "x", 1), EINVAL);
    CHECK(unsetenv("A") == 0 && getenv("A") == NULL && unsetenv("A") == 0);
    static char put[] = "PUT=direct";
    CHECK(putenv(put) == 0); CHECK_STR(getenv("PUT"), "direct");
    put[4] = 'X';
    CHECK_STR(getenv("PUT"), "Xirect");                              /* putenv uses the caller's string */
    CHECK(putenv("PUT") == 0 && getenv("PUT") == NULL);              /* "NAME" alone removes */
    char buf[256];
    CHECK(__nova_env_block(buf, sizeof buf, NULL) == buf);
    CHECK(!strncmp(buf, "PATH=/bin", 10));
    size_t n = 0, entries = 0;
    while (buf[n]) { n += strlen(buf + n) + 1; entries++; }
    CHECK(entries == 6);                                             /* PATH TERM EMPTY HOME TMPDIR PWD */
    CHECK(__nova_env_block(buf, 10, NULL) == NULL);
    char *const custom[] = { "X=1", "Y=2", NULL };
    CHECK(__nova_env_block(buf, sizeof buf, custom) && !strcmp(buf, "X=1") && !strcmp(buf + 4, "Y=2") && buf[8] == 0);
    CHECK(clearenv() == 0 && getenv("PATH") == NULL && environ[0] == NULL);
    for (int i = 0; i < 200; i++) { char k[16]; snprintf(k, sizeof k, "V%d", i); setenv(k, "v", 1); }
    CHECK_STR(getenv("V199"), "v");
    CHECK_STR(getenv("V0"), "v");
}

/* the errno names with Nova's numbers, for the comparison with the host's strerror in host_libc.c */
struct nova_errno_entry { const char *name; int code; };
const struct nova_errno_entry nova_errno_table[] = {
    { "EPERM", EPERM },
    { "ENOENT", ENOENT },
    { "ESRCH", ESRCH },
    { "EINTR", EINTR },
    { "EIO", EIO },
    { "ENXIO", ENXIO },
    { "E2BIG", E2BIG },
    { "ENOEXEC", ENOEXEC },
    { "EBADF", EBADF },
    { "ECHILD", ECHILD },
    { "EAGAIN", EAGAIN },
    { "ENOMEM", ENOMEM },
    { "EACCES", EACCES },
    { "EFAULT", EFAULT },
    { "ENOTBLK", ENOTBLK },
    { "EBUSY", EBUSY },
    { "EEXIST", EEXIST },
    { "EXDEV", EXDEV },
    { "ENODEV", ENODEV },
    { "ENOTDIR", ENOTDIR },
    { "EISDIR", EISDIR },
    { "EINVAL", EINVAL },
    { "ENFILE", ENFILE },
    { "EMFILE", EMFILE },
    { "ENOTTY", ENOTTY },
    { "ETXTBSY", ETXTBSY },
    { "EFBIG", EFBIG },
    { "ENOSPC", ENOSPC },
    { "ESPIPE", ESPIPE },
    { "EROFS", EROFS },
    { "EMLINK", EMLINK },
    { "EPIPE", EPIPE },
    { "EDOM", EDOM },
    { "ERANGE", ERANGE },
    { "EDEADLK", EDEADLK },
    { "ENAMETOOLONG", ENAMETOOLONG },
    { "ENOLCK", ENOLCK },
    { "ENOSYS", ENOSYS },
    { "ENOTEMPTY", ENOTEMPTY },
    { "ELOOP", ELOOP },
    { "ENOMSG", ENOMSG },
    { "EIDRM", EIDRM },
    { "ENOSTR", ENOSTR },
    { "ENODATA", ENODATA },
    { "ETIME", ETIME },
    { "ENOSR", ENOSR },
    { "EREMOTE", EREMOTE },
    { "ENOLINK", ENOLINK },
    { "EPROTO", EPROTO },
    { "EMULTIHOP", EMULTIHOP },
    { "EBADMSG", EBADMSG },
    { "EOVERFLOW", EOVERFLOW },
    { "EILSEQ", EILSEQ },
    { "ENOTSOCK", ENOTSOCK },
    { "EDESTADDRREQ", EDESTADDRREQ },
    { "EMSGSIZE", EMSGSIZE },
    { "EPROTOTYPE", EPROTOTYPE },
    { "ENOPROTOOPT", ENOPROTOOPT },
    { "EPROTONOSUPPORT", EPROTONOSUPPORT },
    { "EOPNOTSUPP", EOPNOTSUPP },
    { "EAFNOSUPPORT", EAFNOSUPPORT },
    { "EADDRINUSE", EADDRINUSE },
    { "EADDRNOTAVAIL", EADDRNOTAVAIL },
    { "ENETDOWN", ENETDOWN },
    { "ENETUNREACH", ENETUNREACH },
    { "ENETRESET", ENETRESET },
    { "ECONNABORTED", ECONNABORTED },
    { "ECONNRESET", ECONNRESET },
    { "ENOBUFS", ENOBUFS },
    { "EISCONN", EISCONN },
    { "ENOTCONN", ENOTCONN },
    { "ESHUTDOWN", ESHUTDOWN },
    { "ETOOMANYREFS", ETOOMANYREFS },
    { "ETIMEDOUT", ETIMEDOUT },
    { "ECONNREFUSED", ECONNREFUSED },
    { "EHOSTDOWN", EHOSTDOWN },
    { "EHOSTUNREACH", EHOSTUNREACH },
    { "EALREADY", EALREADY },
    { "EINPROGRESS", EINPROGRESS },
    { "ESTALE", ESTALE },
    { "EDQUOT", EDQUOT },
    { "ECANCELED", ECANCELED },
    { "EOWNERDEAD", EOWNERDEAD },
    { "ENOTRECOVERABLE", ENOTRECOVERABLE },
};
const int nova_errno_count = 84;


static void t_errno(void) {
    group = "errno table"; reset();
    static const struct { int code; int linux_value; } known[] = {
        { EPERM, 1 }, { ENOENT, 2 }, { EINTR, 4 }, { EIO, 5 }, { EBADF, 9 }, { ECHILD, 10 }, { EAGAIN, 11 }, { ENOMEM, 12 }, { EACCES, 13 },
        { EEXIST, 17 }, { ENOTDIR, 20 }, { EISDIR, 21 }, { EINVAL, 22 }, { EMFILE, 24 }, { ENOSPC, 28 }, { ESPIPE, 29 }, { EROFS, 30 },
        { EPIPE, 32 }, { EDOM, 33 }, { ERANGE, 34 }, { ENAMETOOLONG, 36 }, { ENOSYS, 38 }, { ENOTEMPTY, 39 }, { ELOOP, 40 },
        { EOVERFLOW, 75 }, { EILSEQ, 84 }, { ENOTSUP, 95 }, { ETIMEDOUT, 110 }, { ECANCELED, 125 }, { ENOTRECOVERABLE, 131 }, { EWOULDBLOCK, 11 },
    };
    for (unsigned i = 0; i < sizeof known / sizeof *known; i++) CHECK(known[i].code == known[i].linux_value);
    int named = 0;
    for (int i = 0; i < nova_errno_count; i++) {
        const char *m = strerror(nova_errno_table[i].code);
        CHECK(m && strncmp(m, "Unknown", 7) && *m);
        for (int j = i + 1; j < nova_errno_count; j++) if (nova_errno_table[i].code == nova_errno_table[j].code && strcmp(nova_errno_table[j].name, "EOPNOTSUPP")) CHECK(0);
        named++;
    }
    CHECK(named == nova_errno_count && named > 80);
    CHECK_STR(strerror(0), "Success");
    CHECK_STR(strerror(ENOENT), "No such file or directory");
    CHECK_STR(strerror(-1), "Unknown error -1");
    CHECK_STR(strerror(9999), "Unknown error 9999");
    CHECK_STR(strerror(3), strerror(ESRCH));
    char b[64];
    CHECK(strerror_r(ENOENT, b, sizeof b) == 0); CHECK_STR(b, "No such file or directory");
    CHECK(strerror_r(ENOENT, b, 8) == ERANGE); CHECK_STR(b, "No such");
    CHECK(strerror_r(12345, b, sizeof b) == EINVAL); CHECK_STR(b, "Unknown error 12345");
    CHECK(strerror_r(ENOENT, b, 0) == ERANGE);
    CHECK_STR(strsignal(2), "Interrupt");
    CHECK_STR(strsignal(6), "Aborted");
    CHECK_STR(strsignal(999), "Unknown signal 999");
}

void __nova_stdin_piped(char *data, __SIZE_TYPE__ n);
static void t_piped_stdin(void) {
    group = "piped stdin";
    __nova_fd_reset();
    char *d = malloc(6), buf[16];
    memcpy(d, "piped\n", 6);
    __nova_stdin_piped(d, 6);
    CHECK(!isatty(0) && isatty(1));
    CHECK(read(0, buf, 4) == 4 && read(0, buf + 4, 12) == 2 && !memcmp(buf, "piped\n", 6));
    CHECK(read(0, buf, 4) == 0);
    __nova_stdin_piped(NULL, 0);                           /* an empty pipe is at its end at once */
    CHECK(!isatty(0) && read(0, buf, 4) == 0);
    __nova_fd_reset();
}

int nova_posix_tests(long *total_checks) {
    t_fd_basic(); t_dup_fcntl(); t_pipes(); t_stat_names(); t_paths(); t_dirs(); t_glob(); t_setjmp(); t_poll(); t_env(); t_errno(); t_piped_stdin();
    *total_checks = checks;
    return (int)fails;
}
