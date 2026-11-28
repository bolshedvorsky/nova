/*
 * Paths: the program's current directory, name resolution, chdir/getcwd/realpath, basename/dirname, fnmatch.
 * The kernel's shell keeps its own current directory; a program gets a copy at start (crt0 -> __nova_cwd_init) and
 * resolves every relative name itself, so chdir() affects only the running program.
 */
#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <fnmatch.h>
#include <libgen.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#include "posix.h"

char __nova_cwd[PATH_MAX] = "/";

/* "a/./b/../c" relative to the cwd -> "/a/c". '\\' counts as '/'. Components are never looked up (no symlinks). */
int __nova_abspath(const char *in, char *out) {
    char tmp[2 * PATH_MAX + 2];
    size_t n = 0;
    if (!in) { errno = EFAULT; return -1; }
    if (!*in) { errno = ENOENT; return -1; }
    if (in[0] != '/' && in[0] != '\\') {
        n = strlen(__nova_cwd);
        memcpy(tmp, __nova_cwd, n);
        tmp[n++] = '/';
    }
    size_t li = strlen(in);
    if (n + li >= sizeof tmp) { errno = ENAMETOOLONG; return -1; }
    memcpy(tmp + n, in, li + 1);
    size_t o = 0;                                          /* out holds "/a/b" without a trailing slash */
    const char *p = tmp;
    while (*p) {
        while (*p == '/' || *p == '\\') p++;
        if (!*p) break;
        const char *c = p;
        while (*p && *p != '/' && *p != '\\') p++;
        size_t cl = (size_t)(p - c);
        if (cl == 1 && c[0] == '.') continue;
        if (cl == 2 && c[0] == '.' && c[1] == '.') { while (o > 0 && out[o - 1] != '/') o--; if (o > 0) o--; continue; }
        if (cl > NAME_MAX) { errno = ENAMETOOLONG; return -1; }
        if (o + 1 + cl >= PATH_MAX) { errno = ENAMETOOLONG; return -1; }
        out[o++] = '/';
        memcpy(out + o, c, cl); o += cl;
    }
    if (o == 0) out[o++] = '/';
    out[o] = 0;
    return 0;
}

void __nova_cwd_init(const char *abs) {
    char t[PATH_MAX];
    if (abs && *abs && __nova_abspath(abs, t) == 0) strcpy(__nova_cwd, t);
}

char *getcwd(char *buf, size_t n) {
    size_t l = strlen(__nova_cwd);
    if (!buf) {                                            /* GNU/BSD extension: allocate */
        buf = malloc(n > l ? n : l + 1);
        if (!buf) { errno = ENOMEM; return NULL; }
    } else if (n == 0) { errno = EINVAL; return NULL; }
    else if (n < l + 1) { errno = ERANGE; return NULL; }
    memcpy(buf, __nova_cwd, l + 1);
    return buf;
}
char *getwd(char *buf) { return getcwd(buf, PATH_MAX); }

int chdir(const char *path) {
    char abs[PATH_MAX]; struct stat st;
    if (!path) { errno = EFAULT; return -1; }
    if (__nova_abspath(path, abs) < 0) return -1;
    if (stat(abs, &st) < 0) return -1;
    if (!S_ISDIR(st.st_mode)) { errno = ENOTDIR; return -1; }
    strcpy(__nova_cwd, abs);
    setenv("PWD", abs, 1);
    return 0;
}
int fchdir(int fd) {
    errno = 0;
    if (!__nova_fd_isdir(fd)) { if (!errno) errno = ENOTDIR; return -1; }      /* EBADF is set by the lookup */
    return chdir(__nova_fd_path(fd));
}

char *realpath(const char *path, char *resolved) {
    char abs[PATH_MAX]; struct stat st;
    if (!path) { errno = EINVAL; return NULL; }
    if (__nova_abspath(path, abs) < 0 || stat(abs, &st) < 0) return NULL;
    if (!resolved && !(resolved = malloc(strlen(abs) + 1))) { errno = ENOMEM; return NULL; }
    strcpy(resolved, abs);
    return resolved;
}

/* ------------------------------------------------------------------ basename / dirname (POSIX semantics) */
char *basename(char *path) {
    static char dot[] = ".", slash[] = "/";
    if (!path || !*path) return dot;
    size_t n = strlen(path);
    while (n > 1 && path[n - 1] == '/') path[--n] = 0;
    if (n == 1 && path[0] == '/') return slash;
    char *s = strrchr(path, '/');
    return s ? s + 1 : path;
}
char *dirname(char *path) {
    static char dot[] = ".", slash[] = "/";
    if (!path || !*path) return dot;
    size_t n = strlen(path);
    while (n > 1 && path[n - 1] == '/') n--;               /* trailing slashes */
    while (n > 0 && path[n - 1] != '/') n--;               /* the last component */
    if (n == 0) return dot;
    while (n > 1 && path[n - 1] == '/') n--;               /* the slashes before it */
    if (n == 1 && path[0] == '/') return slash;
    path[n] = 0;
    return path;
}

/* ------------------------------------------------------------------ fnmatch */
static int fold(int c, int flags) { return (flags & FNM_CASEFOLD) ? tolower(c) : c; }

/* [...] at p (just after '['): returns 1/0 for match / no match and advances *pp past ']'; -1 if there is no closing ']' */
static int bracket(const char **pp, int c, int flags) {
    const char *p = *pp;
    int neg = 0, ok = 0, first = 1;
    if (*p == '!' || *p == '^') { neg = 1; p++; }
    for (;; first = 0) {
        if (!*p) return -1;
        if (*p == ']' && !first) { p++; break; }
        int lo;
        if (*p == '[' && p[1] == ':') {                    /* [:class:] */
            const char *e = strstr(p + 2, ":]");
            if (e) {
                char name[16]; size_t l = (size_t)(e - (p + 2));
                if (l < sizeof name) {
                    memcpy(name, p + 2, l); name[l] = 0;
                    static const struct { const char *n; int (*f)(int); } cls[] = {
                        { "alpha", isalpha }, { "digit", isdigit }, { "alnum", isalnum }, { "upper", isupper }, { "lower", islower },
                        { "space", isspace }, { "blank", isblank }, { "punct", ispunct }, { "print", isprint }, { "graph", isgraph },
                        { "cntrl", iscntrl }, { "xdigit", isxdigit } };
                    int known = 0;
                    for (unsigned i = 0; i < sizeof cls / sizeof *cls; i++) if (!strcmp(cls[i].n, name)) {
                        known = 1;
                        if (cls[i].f((unsigned char)c) || ((flags & FNM_CASEFOLD) && (cls[i].f(tolower(c)) || cls[i].f(toupper(c))))) ok = 1;
                    }
                    if (known) { p = e + 2; continue; }
                }
            }
        }
        if (*p == '\\' && !(flags & FNM_NOESCAPE) && p[1]) p++;
        lo = (unsigned char)*p++;
        int hi = lo;
        if (*p == '-' && p[1] && p[1] != ']') {            /* a range */
            p++;
            if (*p == '\\' && !(flags & FNM_NOESCAPE) && p[1]) p++;
            hi = (unsigned char)*p++;
        }
        int cc = fold(c, flags);
        if ((cc >= fold(lo, flags) && cc <= fold(hi, flags)) || (c >= lo && c <= hi)) ok = 1;
    }
    *pp = p;
    return ok != neg;
}

static int fm(const char *p, const char *s, const char *base, int flags) {
    for (;;) {
        int lead = s == base || ((flags & FNM_PATHNAME) && s[-1] == '/');            /* start of a name: leading-period rules */
        switch (*p) {
        case 0:
            return (!*s || ((flags & FNM_LEADING_DIR) && *s == '/')) ? 0 : FNM_NOMATCH;
        case '?':
            if (!*s || ((flags & FNM_PATHNAME) && *s == '/') || ((flags & FNM_PERIOD) && lead && *s == '.')) return FNM_NOMATCH;
            p++; s++; break;
        case '*': {
            while (*p == '*') p++;
            if ((flags & FNM_PERIOD) && lead && *s == '.') return FNM_NOMATCH;
            if (!*p) return ((flags & FNM_PATHNAME) && strchr(s, '/') && !(flags & FNM_LEADING_DIR)) ? FNM_NOMATCH : 0;
            for (const char *t = s; ; t++) {
                if (fm(p, t, base, flags) == 0) return 0;
                if (!*t || ((flags & FNM_PATHNAME) && *t == '/')) break;
            }
            return FNM_NOMATCH;
        }
        case '[': {
            if (!*s || ((flags & FNM_PATHNAME) && *s == '/') || ((flags & FNM_PERIOD) && lead && *s == '.')) return FNM_NOMATCH;
            const char *q = p + 1;
            int r = bracket(&q, (unsigned char)*s, flags);
            if (r < 0) { if (*s != '[') return FNM_NOMATCH; p++; s++; break; }       /* no closing ]: a literal '[' */
            if (!r) return FNM_NOMATCH;
            p = q; s++; break;
        }
        case '\\':
            if (!(flags & FNM_NOESCAPE) && p[1]) p++;
            /* fall through */
        default:
            if (fold((unsigned char)*p, flags) != fold((unsigned char)*s, flags)) return FNM_NOMATCH;
            p++; s++; break;
        }
    }
}
int fnmatch(const char *pattern, const char *string, int flags) { return fm(pattern, string, string, flags); }
