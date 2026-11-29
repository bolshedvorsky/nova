#include "os.h"
#include "fs.h"
#include "klog.h"

File files[MAXFILES];
static char big_stub[2];                      /* data of big files: writable, always empty */
static char cwd[PATHMAX];

static UINTN len_(const char *s) { UINTN n = 0; while (s[n]) n++; return n; }
static int   eq_(const char *a, const char *b) { while (*a && *a == *b) a++, b++; return *a == *b; }
static void  cpy_(char *d, const char *s, int max) { int i = 0; while (s[i] && i < max - 1) { d[i] = s[i]; i++; } d[i] = 0; }
static int   lowc_(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
static int   eqi_(const char *a, const char *b) { while (*a && lowc_(*a) == lowc_(*b)) a++, b++; return lowc_(*a) == lowc_(*b); }
static int   issep(char c) { return c == '/' || c == '\\'; }

/* ---------------------------------------------------------------- paths */
const char *fs_cwd(void) { return cwd; }
void fs_setcwd_abs(const char *abs) { cpy_(cwd, abs, PATHMAX); }

const char *fs_base(const char *abs) {
    const char *b = abs;
    for (; *abs; abs++) if (*abs == '/') b = abs + 1;
    return b;
}

/* Normalise `in` (relative to the cwd unless it starts with a separator) into `out`. */
/* Rewrite each path prefix in `t` with the exact case of the stored entry (same length, in place). */
static void canonicalize(char *t) {
    for (int end = 0; ; end++) {
        if (t[end] == '/' || t[end] == 0) {
            for (int i = 0; i < MAXFILES; i++) {
                File *f = &files[i];
                if (!f->used || (int)len_(f->name) != end) continue;
                int same = 1;
                for (int k = 0; k < end; k++) if (lowc_(f->name[k]) != lowc_(t[k])) { same = 0; break; }
                if (same) { for (int k = 0; k < end; k++) t[k] = f->name[k]; break; }
            }
            if (!t[end]) break;
        }
    }
}

static int resolve_ex(const char *in, char *out, int canon) {
    char t[PATHMAX * 2]; int n = 0;
    if (issep(*in)) { t[0] = 0; }
    else { cpy_(t, cwd, sizeof t); n = (int)len_(t); }
    while (*in) {
        while (issep(*in)) in++;
        if (!*in) break;
        char comp[PATHMAX]; int c = 0;
        while (*in && !issep(*in)) { if (c >= PATHMAX - 1) return 0; comp[c++] = *in++; }
        comp[c] = 0;
        if (eq_(comp, ".")) continue;
        if (eq_(comp, "..")) {                         /* drop the last component (stay at root) */
            while (n > 0 && t[n - 1] != '/') n--;
            if (n > 0) n--;
            t[n] = 0; continue;
        }
        if (n > 0) t[n++] = '/';
        if (n + c >= PATHMAX) return 0;
        for (int i = 0; i < c; i++) t[n++] = comp[i];
        t[n] = 0;
    }
    if (canon) canonicalize(t);
    cpy_(out, t, PATHMAX);
    return 1;
}
int fs_resolve(const char *in, char *out) { return resolve_ex(in, out, 1); }
int fs_resolve_raw(const char *in, char *out) { return resolve_ex(in, out, 0); }

/* is `f` directly inside directory `dir`? */
int fs_parent_is(const File *f, const char *dir) {
    const char *b = fs_base(f->name);
    int plen = (int)(b - f->name); if (plen > 0) plen--;     /* drop the '/' */
    int dlen = (int)len_(dir);
    if (plen != dlen) return 0;
    for (int i = 0; i < dlen; i++) if (f->name[i] != dir[i]) return 0;
    return 1;
}

int fs_dir_empty(const char *dir) {
    for (int i = 0; i < MAXFILES; i++) if (files[i].used && fs_parent_is(&files[i], dir)) return 0;
    return 1;
}

/* ---------------------------------------------------------------- lookup / create */
File *fs_find_abs(const char *abs) {
    for (int i = 0; i < MAXFILES; i++) if (files[i].used && eqi_(files[i].name, abs)) return &files[i];
    return NULL;
}
File *fs_find(const char *name) {
    char a[PATHMAX];
    if (!fs_resolve(name, a)) return NULL;
    return fs_find_abs(a);
}

File *fs_create_abs(const char *abs, int isdir) {
    if (!abs[0]) return NULL;
    File *f = fs_find_abs(abs);
    if (f) return f->isdir == isdir ? f : NULL;
    const char *b = fs_base(abs);
    if (b != abs) {                                       /* parent must exist and be a directory */
        char par[PATHMAX]; int pl = (int)(b - abs) - 1;
        for (int i = 0; i < pl; i++) par[i] = abs[i];
        par[pl] = 0;
        File *pf = fs_find_abs(par);
        if (!pf || !pf->isdir) return NULL;
    }
    if (!b[0] || len_(abs) >= PATHMAX) return NULL;
    for (int i = 0; i < MAXFILES; i++) if (!files[i].used) {
        f = &files[i]; f->used = 1; f->isdir = isdir; f->len = 0; f->cap = 0; f->data = NULL; f->big = 0; f->disksize = 0; f->mtime = 0;
        if (!isdir) {
            f->data = os_alloc(256);
            if (!f->data) { f->used = 0; klog_err(KF_FS, "out of memory creating /%s", abs); return NULL; }
            f->cap = 256; f->data[0] = 0;
        }
        cpy_(f->name, abs, PATHMAX);
        klog_debug(KF_FS, "created %s /%s", isdir ? "directory" : "file", abs);
        return f;
    }
    klog_warn(KF_FS, "file table full (%d entries): cannot create /%s", MAXFILES, abs);
    return NULL;
}

File *fs_create_big(const char *abs, UINTN size) {
    File *f = fs_create_abs(abs, 0);
    if (!f) return NULL;
    if (f->data && !f->big) os_free(f->data);
    f->data = big_stub; big_stub[0] = 0; f->len = 0; f->cap = 0; f->big = 1; f->disksize = size;
    return f;
}

File *fs_create(const char *name) {
    char a[PATHMAX];
    if (!fs_resolve(name, a)) return NULL;
    return fs_create_abs(a, 0);
}

File *fs_mkdir(const char *name) {
    char a[PATHMAX];
    if (!fs_resolve(name, a) || fs_find_abs(a)) return NULL;
    File *f = fs_create_abs(a, 1);
    if (f) disk_mkdir(a);
    return f;
}

int fs_chdir(const char *path) {
    char a[PATHMAX];
    if (!fs_resolve(path, a)) return 0;
    if (a[0]) { File *f = fs_find_abs(a); if (!f || !f->isdir) return 0; }
    cpy_(cwd, a, PATHMAX);
    return 1;
}

int fs_reserve(File *f, UINTN need) {
    if (need > FILESZ || f->big) return 0;
    if (f->data && need + 1 <= f->cap) return 1;
    UINTN cap = f->cap ? f->cap * 2 : 256;
    if (cap < need + 1) cap = need + 1;
    if (cap > FILESZ + 1) cap = FILESZ + 1;
    char *nd = os_alloc(cap);
    if (!nd) { klog_err(KF_FS, "out of memory growing /%s to %u bytes", f->name, (unsigned)cap); return 0; }
    UINTN keep = f->data ? f->len : 0;
    for (UINTN i = 0; i < keep; i++) nd[i] = f->data[i];
    nd[keep] = 0;
    if (f->data) os_free(f->data);
    f->data = nd; f->cap = cap;
    return 1;
}

void fs_put(File *f, const char *text) {
    UINTN n = len_(text);
    if (!fs_reserve(f, f->len + n)) { puts_("file full\n"); return; }
    for (UINTN i = 0; i < n; i++) f->data[f->len + i] = text[i];
    f->len += n; f->data[f->len] = 0;
}

/* ---------------------------------------------------------------- delete / copy / move */
void fs_drop(File *f) {
    f->used = 0;
    if (f->data && !f->big) os_free(f->data);
    f->data = NULL; f->cap = 0; f->len = 0; f->big = 0; f->disksize = 0; f->mtime = 0;
}

void fs_remove(File *f) {
    char n[PATHMAX]; cpy_(n, f->name, PATHMAX);
    f->used = 0;
    if (f->data && !f->big) os_free(f->data);
    f->data = NULL; f->cap = 0; f->len = 0; f->big = 0; f->disksize = 0;
    disk_delete(n);
}

int fs_rmdir(File *f) {
    if (!f->isdir || !fs_dir_empty(f->name)) return 0;
    fs_remove(f);
    return 1;
}

/* children lists of the directories being copied/moved, used as a stack (the lists are disjoint) */
static char kidpool[MAXFILES][PATHMAX];
static int  kidtop;

static int is_inside(const char *path, const char *dir) {        /* path == dir or path under dir */
    UINTN n = len_(dir);
    for (UINTN i = 0; i < n; i++) if (path[i] != dir[i]) return 0;
    return path[n] == 0 || path[n] == '/';
}

static int tree_op(const char *src, const char *dst, int move, int depth) {
    File *f = fs_find_abs(src);
    if (!f || depth >= 12 || eq_(src, dst) || f->big) return 0;           /* big files cannot be copied or moved */
    File *same = fs_find_abs(dst);
    if (same == f) {                                      /* only the letter case changes: rename in place */
        if (f->isdir) return 0;
        char old[PATHMAX]; cpy_(old, f->name, PATHMAX);
        disk_delete(old);
        cpy_(f->name, dst, PATHMAX);
        return disk_save(f);
    }
    if (!f->isdir) {
        File *d = fs_create_abs(dst, 0);
        if (!d) return 0;
        if (!fs_reserve(d, f->len)) return 0;
        for (UINTN i = 0; i < f->len; i++) d->data[i] = f->data[i];
        d->len = f->len; d->data[d->len] = 0;
        if (!disk_save(d)) return 0;
        if (move) fs_remove(f);
        return 1;
    }
    if (is_inside(dst, src)) return 0;                              /* a directory into itself */
    if (!fs_create_abs(dst, 1)) return 0;
    disk_mkdir(dst);
    int base = kidtop, ok = 1;
    for (int i = 0; i < MAXFILES; i++) if (files[i].used && fs_parent_is(&files[i], src)) {
        if (kidtop >= MAXFILES) { ok = 0; break; }
        cpy_(kidpool[kidtop++], files[i].name, PATHMAX);
    }
    int end = kidtop;
    for (int k = base; k < end; k++) {
        char child[PATHMAX]; UINTN dl = len_(dst);
        cpy_(child, dst, PATHMAX);
        if (dl) child[dl++] = '/';
        cpy_(child + dl, fs_base(kidpool[k]), PATHMAX - (int)dl);
        if (!tree_op(kidpool[k], child, move, depth + 1)) ok = 0;
    }
    kidtop = base;
    if (move && ok) { File *sd = fs_find_abs(src); if (sd) fs_remove(sd); }
    return ok;
}
int fs_copy(const char *src, const char *dst) { return tree_op(src, dst, 0, 0); }
int fs_move(const char *src, const char *dst) { return tree_op(src, dst, 1, 0); }
