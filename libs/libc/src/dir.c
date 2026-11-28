/* Directory streams on top of directory descriptors (fd.c), plus scandir/alphasort/versionsort and glob. */
#include <ctype.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <fnmatch.h>
#include <glob.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#include "posix.h"

struct NOVA_DIR { int fd; long pos; struct dirent ent; };

DIR *fdopendir(int fd) {
    if (!__nova_fd_isdir(fd)) { if (errno != EBADF) errno = ENOTDIR; return NULL; }
    DIR *d = calloc(1, sizeof *d);
    if (!d) { errno = ENOMEM; return NULL; }
    d->fd = fd;
    return d;
}
DIR *opendir(const char *path) {
    int fd = open(path, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    if (fd < 0) return NULL;
    DIR *d = fdopendir(fd);
    if (!d) { int e = errno; close(fd); errno = e; }
    return d;
}
int closedir(DIR *d) {
    if (!d) { errno = EBADF; return -1; }
    int rc = close(d->fd);
    free(d);
    return rc;
}
int dirfd(DIR *d) { return d ? d->fd : (errno = EINVAL, -1); }

struct dirent *readdir(DIR *d) {
    int isdir = 0;
    int rc = __nova_fd_readdir(d->fd, d->ent.d_name, sizeof d->ent.d_name, &isdir);
    if (rc <= 0) return NULL;                                  /* end of directory leaves errno alone */
    d->ent.d_type = isdir ? DT_DIR : DT_REG;
    d->ent.d_ino = (ino_t)(++d->pos);                          /* no inode numbers on FAT: a running number */
    return &d->ent;
}
int readdir_r(DIR *d, struct dirent *entry, struct dirent **result) {
    int saved = errno; errno = 0;
    struct dirent *e = readdir(d);
    int err = errno; errno = saved;
    if (e) *entry = *e;
    *result = e ? entry : NULL;
    return err;
}
void rewinddir(DIR *d) { __nova_fd_rewinddir(d->fd); d->pos = 0; }
long telldir(DIR *d) { return d->pos; }
void seekdir(DIR *d, long pos) {
    rewinddir(d);
    while (d->pos < pos && readdir(d)) {}
}

/* ------------------------------------------------------------------ scandir */
int alphasort(const struct dirent **a, const struct dirent **b) { return strcoll((*a)->d_name, (*b)->d_name); }

static int verscmp(const char *a, const char *b) {            /* "file9" < "file10" */
    while (*a && *b) {
        if (isdigit((unsigned char)*a) && isdigit((unsigned char)*b)) {
            while (*a == '0') a++;
            while (*b == '0') b++;
            const char *ea = a, *eb = b;
            while (isdigit((unsigned char)*ea)) ea++;
            while (isdigit((unsigned char)*eb)) eb++;
            if ((ea - a) != (eb - b)) return (ea - a) < (eb - b) ? -1 : 1;
            int c = strncmp(a, b, (size_t)(ea - a));
            if (c) return c;
            a = ea; b = eb;
        } else {
            if (*a != *b) return (unsigned char)*a - (unsigned char)*b;
            a++; b++;
        }
    }
    return (unsigned char)*a - (unsigned char)*b;
}
int versionsort(const struct dirent **a, const struct dirent **b) { return verscmp((*a)->d_name, (*b)->d_name); }

int scandir(const char *path, struct dirent ***list, int (*filter)(const struct dirent *),
            int (*compar)(const struct dirent **, const struct dirent **)) {
    DIR *d = opendir(path);
    if (!d) return -1;
    struct dirent **v = NULL; size_t n = 0, cap = 0;
    struct dirent *e;
    errno = 0;
    while ((e = readdir(d))) {
        if (filter && !filter(e)) continue;
        if (n == cap) {
            size_t nc = cap ? cap * 2 : 16;
            struct dirent **nv = realloc(v, nc * sizeof *v);
            if (!nv) goto nomem;
            v = nv; cap = nc;
        }
        struct dirent *copy = malloc(sizeof *copy);
        if (!copy) goto nomem;
        *copy = *e;
        v[n++] = copy;
    }
    closedir(d);
    if (compar && n > 1) qsort(v, n, sizeof *v, (int (*)(const void *, const void *))compar);
    if (!v) v = malloc(sizeof *v);                              /* an empty result is still a valid (freeable) array */
    *list = v;
    return (int)n;
nomem:
    while (n) free(v[--n]);
    free(v); closedir(d);
    errno = ENOMEM;
    return -1;
}

/* ------------------------------------------------------------------ glob */
typedef struct { char **v; size_t n, cap; } Vec;
static int vpush(Vec *a, char *s) {
    if (a->n == a->cap) {
        size_t nc = a->cap ? a->cap * 2 : 8;
        char **nv = realloc(a->v, nc * sizeof *nv);
        if (!nv) return -1;
        a->v = nv; a->cap = nc;
    }
    a->v[a->n++] = s;
    return 0;
}
static void vfree(Vec *a) { while (a->n) free(a->v[--a->n]); free(a->v); a->v = NULL; a->cap = 0; }

static int has_magic(const char *c, int noescape) {
    for (; *c; c++) {
        if (*c == '\\' && !noescape && c[1]) { c++; continue; }
        if (*c == '*' || *c == '?' || *c == '[') return 1;
    }
    return 0;
}
static char *unescape(const char *c, size_t n, int noescape) {
    char *r = malloc(n + 1);
    if (!r) return NULL;
    size_t o = 0;
    for (size_t i = 0; i < n; i++) { if (c[i] == '\\' && !noescape && i + 1 < n) i++; r[o++] = c[i]; }
    r[o] = 0;
    return r;
}
static char *join(const char *dir, const char *name) {
    size_t dl = strlen(dir), nl = strlen(name);
    char *r = malloc(dl + nl + 2);
    if (!r) return NULL;
    memcpy(r, dir, dl);
    if (dl && dir[dl - 1] != '/') r[dl++] = '/';
    memcpy(r + dl, name, nl + 1);
    return r;
}
static int cmp_str(const void *a, const void *b) { return strcmp(*(char *const *)a, *(char *const *)b); }

int glob(const char *pattern, int flags, int (*errfunc)(const char *, int), glob_t *g) {
    int noesc = (flags & GLOB_NOESCAPE) != 0;
    Vec cur = { 0 }, next = { 0 };
    const char *p = pattern;
    char *start = strdup(*p == '/' ? "/" : "");
    if (!start || vpush(&cur, start) < 0) { free(start); return GLOB_NOSPACE; }
    while (*p == '/') p++;
    int trailing_slash = 0;
    while (*p) {
        const char *c = p;
        while (*p && *p != '/') p++;
        size_t cl = (size_t)(p - c);
        int last;
        while (*p == '/') p++;
        last = !*p;
        trailing_slash = last && p > c + cl;
        char *comp = malloc(cl + 1);
        if (!comp) { vfree(&cur); return GLOB_NOSPACE; }
        memcpy(comp, c, cl); comp[cl] = 0;
        next.n = 0;
        if (!has_magic(comp, noesc)) {
            char *lit = unescape(comp, cl, noesc);
            for (size_t i = 0; lit && i < cur.n; i++) {
                char *j = join(cur.v[i], lit);
                if (!j || vpush(&next, j) < 0) { free(j); free(lit); free(comp); vfree(&cur); vfree(&next); return GLOB_NOSPACE; }
            }
            free(lit);
            if (!lit && cur.n) { free(comp); vfree(&cur); vfree(&next); return GLOB_NOSPACE; }
        } else {
            int fl = FNM_PERIOD | (noesc ? FNM_NOESCAPE : 0);
            if (flags & GLOB_PERIOD) fl &= ~FNM_PERIOD;
            for (size_t i = 0; i < cur.n; i++) {
                DIR *d = opendir(cur.v[i][0] ? cur.v[i] : ".");
                if (!d) {
                    if (errno != ENOENT && errno != ENOTDIR && ((flags & GLOB_ERR) || (errfunc && errfunc(cur.v[i], errno)))) {
                        free(comp); vfree(&cur); vfree(&next); return GLOB_ABORTED;
                    }
                    continue;
                }
                struct dirent *e;
                while ((e = readdir(d))) {
                    if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) { if (comp[0] != '.') continue; }
                    if (fnmatch(comp, e->d_name, fl)) continue;
                    if (!last && e->d_type != DT_DIR) continue;
                    char *j = join(cur.v[i], e->d_name);
                    if (!j || vpush(&next, j) < 0) { free(j); closedir(d); free(comp); vfree(&cur); vfree(&next); return GLOB_NOSPACE; }
                }
                closedir(d);
            }
        }
        free(comp);
        for (size_t i = 0; i < cur.n; i++) free(cur.v[i]);
        Vec t = cur; cur = next; next = t;                      /* cur = this level's results */
        if (!cur.n) break;
    }
    free(next.v);
    /* keep what exists (literal components were only joined), mark directories */
    Vec out = { 0 };
    for (size_t i = 0; i < cur.n; i++) {
        struct stat st;
        if (stat(cur.v[i][0] ? cur.v[i] : ".", &st) < 0 || (trailing_slash && !S_ISDIR(st.st_mode))) { free(cur.v[i]); continue; }
        if ((flags & GLOB_MARK || trailing_slash) && S_ISDIR(st.st_mode)) {
            size_t l = strlen(cur.v[i]);
            if (!l || cur.v[i][l - 1] != '/') {
                char *m = realloc(cur.v[i], l + 2);
                if (!m) { free(cur.v[i]); continue; }
                m[l] = '/'; m[l + 1] = 0; cur.v[i] = m;
            }
        }
        vpush(&out, cur.v[i]);
    }
    free(cur.v);
    if (!out.n) {
        free(out.v);
        if (!(flags & GLOB_NOCHECK)) return GLOB_NOMATCH;
        char *s = strdup(pattern);
        if (!s || vpush(&out, s) < 0) return GLOB_NOSPACE;
    } else if (!(flags & GLOB_NOSORT)) qsort(out.v, out.n, sizeof *out.v, cmp_str);
    /* store into g (GLOB_APPEND adds to the previous result; GLOB_DOOFFS leaves gl_offs NULL slots in front) */
    size_t offs = (flags & GLOB_DOOFFS) ? g->gl_offs : 0;
    size_t old = (flags & GLOB_APPEND) ? g->gl_pathc : 0;
    char **nv = realloc((flags & GLOB_APPEND) ? g->gl_pathv : NULL, (offs + old + out.n + 1) * sizeof *nv);
    if (!nv) { vfree(&out); return GLOB_NOSPACE; }
    if (!(flags & GLOB_APPEND)) for (size_t i = 0; i < offs; i++) nv[i] = NULL;
    for (size_t i = 0; i < out.n; i++) nv[offs + old + i] = out.v[i];
    nv[offs + old + out.n] = NULL;
    g->gl_pathv = nv; g->gl_pathc = old + out.n; g->gl_offs = offs;
    free(out.v);
    return 0;
}

void globfree(glob_t *g) {
    if (!g->gl_pathv) return;
    for (size_t i = 0; i < g->gl_pathc; i++) free(g->gl_pathv[g->gl_offs + i]);
    free(g->gl_pathv);
    g->gl_pathv = NULL; g->gl_pathc = 0;
}
