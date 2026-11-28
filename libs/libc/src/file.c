/*
 * stdio streams: a buffer (BUFSIZ bytes, shared by reading and writing) over a file descriptor of the POSIX layer
 * (fd.c). fileno()/fdopen() make streams and descriptors interchangeable. Modes: r w a, optionally with + b x e.
 *   r  read an existing file      w  create or truncate      a  create or append      x  with w: fail if it exists
 * Console streams (stdout, stderr, any terminal) are written through immediately; everything else is buffered and
 * flushed by fflush/fclose/exit and before a program is started (system, popen, exec, spawn).
 */
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "file.h"
#include "internal.h"
#include "posix.h"

static FILE *open_list;
extern FILE *stdin, *stdout, *stderr;

static int is_tty(int fd) { int e = errno; int t = isatty(fd); errno = e; return t; }

/* write everything (the descriptor layer may accept less than asked) */
static size_t write_all(int fd, const unsigned char *p, size_t n) {
    size_t done = 0;
    while (done < n) {
        ssize_t w = write(fd, p + done, n - done);
        if (w <= 0) break;
        done += (size_t)w;
    }
    return done;
}

static int flush_w(FILE *f) {
    int rc = 0;
    if (f->bmode != 2) return 0;
    if (f->bpos && write_all(f->fd, f->buf, f->bpos) != f->bpos) { f->flags |= F_ERR; rc = -1; }
    f->bpos = 0; f->bmode = 0;
    return rc;
}
static void drop_r(FILE *f) {
    if (f->bmode != 1) return;
    size_t unread = f->blen - f->bpos;
    if (unread) lseek(f->fd, -(off_t)unread, SEEK_CUR);          /* (fails harmlessly on pipes and the console) */
    f->bpos = f->blen = 0; f->bmode = 0;
}
static long long logical_pos(FILE *f) {
    off_t pos = lseek(f->fd, 0, SEEK_CUR);
    if (pos < 0) return -1;
    if (f->bmode == 1) pos -= (off_t)(f->blen - f->bpos);
    else if (f->bmode == 2) pos += (off_t)f->bpos;
    if (f->ungot >= 0 && pos) pos--;
    return pos;
}

size_t __nova_fread(void *p, size_t n, FILE *f) {
    size_t got = 0; unsigned char *o = p;
    if (f->ungot >= 0 && n) { *o++ = (unsigned char)f->ungot; f->ungot = -1; got++; n--; }
    if (!(f->flags & F_READ)) { f->flags |= F_ERR; errno = EBADF; return got; }
    if (f->bmode == 2) flush_w(f);
    if (!f->buf && !(f->buf = malloc(BUFSIZ))) { f->flags |= F_ERR; errno = ENOMEM; return got; }
    while (n) {
        if (f->bmode == 1 && f->bpos < f->blen) {
            size_t t = f->blen - f->bpos; if (t > n) t = n;
            memcpy(o, f->buf + f->bpos, t);
            f->bpos += t; o += t; got += t; n -= t;
            continue;
        }
        f->bmode = 0; f->bpos = f->blen = 0;
        if (n >= BUFSIZ) {                                       /* big request: straight into the caller's memory */
            ssize_t r = read(f->fd, o, n);
            if (r < 0) { f->flags |= F_ERR; break; }
            if (r == 0) { f->flags |= F_EOF; break; }
            o += r; got += (size_t)r; n -= (size_t)r;
        } else {
            ssize_t r = read(f->fd, f->buf, BUFSIZ);
            if (r < 0) { f->flags |= F_ERR; break; }
            if (r == 0) { f->flags |= F_EOF; break; }
            f->blen = (size_t)r; f->bpos = 0; f->bmode = 1;
        }
    }
    return got;
}

size_t __nova_fwrite(const void *p, size_t n, FILE *f) {
    if (!(f->flags & F_WRITE)) { f->flags |= F_ERR; errno = EBADF; return 0; }
    if (f->bmode == 1) drop_r(f);
    f->ungot = -1;
    int direct = (f->flags & F_UNBUF) || (f->fd >= 0 && f->fd <= 2 && is_tty(f->fd));
    if (!direct && !f->buf) f->buf = malloc(BUFSIZ);
    if (direct || !f->buf || n >= BUFSIZ) {                      /* unbuffered / big write */
        if (flush_w(f)) return 0;
        size_t w = write_all(f->fd, p, n);
        if (w != n) f->flags |= F_ERR;
        return w;
    }
    if (f->bmode == 2 && f->bpos + n > BUFSIZ && flush_w(f)) return 0;
    memcpy(f->buf + f->bpos, p, n);
    f->bpos += n; f->bmode = 2;
    return n;
}

/* ------------------------------------------------------------------ opening and closing */
static int parse_mode(const char *mode, int *oflags, int *fflags) {
    int plus = 0, x = 0, cx = 0, m = mode[0];
    for (const char *q = mode + 1; *q; q++) { if (*q == '+') plus = 1; else if (*q == 'x') x = 1; else if (*q == 'e') cx = 1; }
    if (m != 'r' && m != 'w' && m != 'a') { errno = EINVAL; return -1; }
    int acc = plus ? O_RDWR : (m == 'r' ? O_RDONLY : O_WRONLY);
    *oflags = acc | (m == 'w' ? O_CREAT | O_TRUNC : 0) | (m == 'a' ? O_CREAT | O_APPEND : 0) | (x && m == 'w' ? O_EXCL : 0) | (cx ? O_CLOEXEC : 0);
    *fflags = (m == 'r' || plus ? F_READ : 0) | (m != 'r' || plus ? F_WRITE : 0) | (m == 'a' ? F_APPEND : 0);
    return 0;
}

static FILE *wrap(int fd, int fflags) {
    FILE *f = calloc(1, sizeof *f);
    if (!f) { errno = ENOMEM; return NULL; }
    f->fd = fd; f->flags = fflags; f->ungot = -1;
    f->next = open_list; open_list = f;
    return f;
}

FILE *fopen(const char *path, const char *mode) {
    int of, ff;
    if (parse_mode(mode, &of, &ff) < 0) return NULL;
    int fd = open(path, of);
    if (fd < 0) return NULL;
    FILE *f = wrap(fd, ff);
    if (!f) { int e = errno; close(fd); errno = e; }
    return f;
}

FILE *fdopen(int fd, const char *mode) {
    int of, ff;
    if (parse_mode(mode, &of, &ff) < 0) return NULL;
    int cur = fcntl(fd, F_GETFL);
    if (cur < 0) return NULL;
    int acc = cur & O_ACCMODE;
    if ((acc == O_RDONLY && (ff & F_WRITE)) || (acc == O_WRONLY && (ff & F_READ))) { errno = EINVAL; return NULL; }
    if (ff & F_APPEND) fcntl(fd, F_SETFL, cur | O_APPEND);
    return wrap(fd, ff);
}

int fileno(FILE *f) { if (!f || f->fd < 0) { errno = EBADF; return -1; } return f->fd; }

FILE *freopen(const char *path, const char *mode, FILE *f) {
    int of, ff;
    if (!f) { errno = EBADF; return NULL; }
    fflush(f);
    if (!path) {                                                 /* only change the mode */
        if (parse_mode(mode, &of, &ff) < 0) return NULL;
        f->flags = (f->flags & ~(F_READ | F_WRITE | F_APPEND)) | ff;
        return f;
    }
    if (parse_mode(mode, &of, &ff) < 0) return NULL;
    int nfd = open(path, of);
    if (nfd < 0) { fclose(f); return NULL; }
    if (f->fd >= 0 && f->fd <= 2) { dup2(nfd, f->fd); close(nfd); nfd = f->fd; }      /* keep stdin/stdout/stderr on 0/1/2 */
    else { close(f->fd); }
    f->fd = nfd; f->flags = ff; f->bmode = 0; f->bpos = f->blen = 0; f->ungot = -1;
    return f;
}

int fflush(FILE *f) {
    int rc = 0;
    if (!f) {
        for (FILE *p = open_list; p; p = p->next) if (flush_w(p)) rc = -1;
        if (flush_w(stdout)) rc = -1;
        if (flush_w(stderr)) rc = -1;
        return rc;
    }
    rc = flush_w(f);
    if (f->bmode == 1) drop_r(f);                                /* discard read-ahead so the descriptor offset is the stream's */
    return rc;
}

int __nova_fclose_plain(FILE *f) {
    if (!f) return EOF;
    int rc = flush_w(f);
    if (f->bmode == 1) drop_r(f);
    if (f->fd >= 0 && close(f->fd) < 0) rc = -1;
    f->fd = -1;
    if (f->tmpname) { unlink(f->tmpname); free(f->tmpname); f->tmpname = NULL; }
    if (f == stdin || f == stdout || f == stderr) { f->bpos = f->blen = 0; f->bmode = 0; return rc ? EOF : 0; }
    for (FILE **pp = &open_list; *pp; pp = &(*pp)->next) if (*pp == f) { *pp = f->next; break; }
    free(f->buf); free(f);
    return rc ? EOF : 0;
}
int fclose(FILE *f) {
    if (f && f->popen_status) { errno = EINVAL; return EOF; }    /* a popen stream is closed with pclose */
    return __nova_fclose_plain(f);
}

void __nova_fclose_all(void) {
    while (open_list) {
        FILE *f = open_list;
        if (f->popen_status) { f->popen_status = 0; free(f->popen_cmd); }          /* leave the command unrun */
        __nova_fclose_plain(f);
    }
    fflush(NULL);
}

/* ------------------------------------------------------------------ block I/O and positioning */
size_t fread(void *p, size_t size, size_t n, FILE *f) {
    if (!f || !size || !n) return 0;
    if (n > (size_t)-1 / size) { n = (size_t)-1 / size; }
    return __nova_fread(p, size * n, f) / size;
}
size_t fwrite(const void *p, size_t size, size_t n, FILE *f) {
    if (!f || !size || !n) return 0;
    if (n > (size_t)-1 / size) { n = (size_t)-1 / size; }
    return __nova_fwrite(p, size * n, f) / size;
}

int fseeko(FILE *f, off_t off, int whence) {
    if (!f) { errno = EBADF; return -1; }
    long long target = off;
    if (whence == SEEK_CUR) {
        long long here = logical_pos(f);
        if (here < 0) return -1;
        target = here + off; whence = SEEK_SET;
    } else if (whence != SEEK_SET && whence != SEEK_END) { errno = EINVAL; return -1; }
    flush_w(f);
    f->bpos = f->blen = 0; f->bmode = 0; f->ungot = -1; f->flags &= ~F_EOF;
    return lseek(f->fd, (off_t)target, whence) < 0 ? -1 : 0;
}
int fseek(FILE *f, long off, int whence) { return fseeko(f, off, whence); }
off_t ftello(FILE *f) { return f ? (off_t)logical_pos(f) : (errno = EBADF, -1); }
long ftell(FILE *f) {
    off_t p = ftello(f);
    if (p > LONG_MAX) { errno = EOVERFLOW; return -1; }
    return (long)p;
}
int fgetpos(FILE *f, fpos_t *pos) { long long p = f ? logical_pos(f) : -1; if (p < 0) return -1; *pos = p; return 0; }
int fsetpos(FILE *f, const fpos_t *pos) { return fseeko(f, (off_t)*pos, SEEK_SET); }
void rewind(FILE *f) { fseeko(f, 0, SEEK_SET); if (f) f->flags &= ~F_ERR; }
int feof(FILE *f) { return f && (f->flags & F_EOF) ? 1 : 0; }
int ferror(FILE *f) { return f && (f->flags & F_ERR) ? 1 : 0; }
void clearerr(FILE *f) { if (f) f->flags &= ~(F_EOF | F_ERR); }
