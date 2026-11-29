/*
 * DOS-style command layer for Nova.
 *
 *   dos_exec(line)   expands %VAR% / %1, splits pipes (|), handles redirection (> >>),
 *                    runs batch files (.bat), then dispatches to a tool below or to
 *                    shell_builtin() in kernel.c.
 *
 * Tools: dir type copy ren del more find sort wc hex fc set pause rem if goto call
 *        cls ver date chkdsk echo
 */
#include "os.h"
#include "fs.h"
#include "cmd.h"
#include "klog.h"
#include "version.h"

#define CAPSZ FILESZ            /* pipe / redirect buffers */
#define LINE  256

/* ------------------------------------------------------------------ output capture */
static char *cap; static UINTN cap_len, cap_max;
int dos_status;                                  /* exit status of the last command: native program's code, 127 = not found */
int dos_capturing(void) { return cap != NULL; }

void putc16(CHAR16 c) {
    if (cap) { if (cap_len < cap_max - 1) cap[cap_len++] = (char)(c < 128 ? c : '?'); return; }
    console_putc(c);
}
static void outn(const char *d, UINTN n) { for (UINTN i = 0; i < n; i++) putc16((u8)d[i]); }

/* stdin for the command currently running (set when it is the right side of a pipe) */
static const char *in_text; static UINTN in_len; static int has_in;

/* ------------------------------------------------------------------ small helpers */
static int slen(const char *s) { int n = 0; while (s[n]) n++; return n; }
static int lc(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
static int seq(const char *a, const char *b) { while (*a && *a == *b) a++, b++; return *a == *b; }
static int seqi(const char *a, const char *b) { while (*a && lc(*a) == lc(*b)) a++, b++; return lc(*a) == lc(*b); }
static void scpy(char *d, const char *s, int max) { int i = 0; while (s[i] && i < max - 1) { d[i] = s[i]; i++; } d[i] = 0; }
static const char *skipws(const char *s) { while (*s == ' ' || *s == '\t') s++; return s; }
static const char *token(const char *s, char *out, int max) {
    int n = 0; s = skipws(s);
    while (*s && *s != ' ' && *s != '\t') { if (n < max - 1) out[n++] = *s; s++; }
    out[n] = 0; return skipws(s);
}
static void pad(const char *s, int w) { int n = slen(s); puts_(s); for (; n < w; n++) putc16(' '); }
static void numw(u64 v, int w) {
    char t[PATHMAX]; int i = 23; t[i] = 0;
    do { t[--i] = '0' + v % 10; v /= 10; } while (v);
    for (int n = 23 - i; n < w; n++) putc16(' ');
    puts_(t + i);
}
static void puthex(u32 v, int digits) { for (int i = digits - 1; i >= 0; i--) putc16("0123456789ABCDEF"[(v >> (4 * i)) & 15]); }
static void msg(const char *a, const char *b) { puts_(a); puts_(b); putc16('\n'); }

static int wild(const char *p, const char *s) {
    for (;;) {
        if (*p == '*') {
            while (*p == '*') p++;
            if (!*p) return 1;
            for (; *s; s++) if (wild(p, s)) return 1;
            return 0;
        }
        if (!*s) return *p == 0;
        if (*p != '?' && lc(*p) != lc(*s)) return 0;
        p++; s++;
    }
}
static int has_wild(const char *s) { for (; *s; s++) if (*s == '*' || *s == '?') return 1; return 0; }

static File *ffind(const char *n) {
    char a[PATHMAX];
    if (!fs_resolve(n, a)) return NULL;
    File *f = fs_find_abs(a);
    if (f) return f;
    for (int i = 0; i < MAXFILES; i++) if (files[i].used && seqi(files[i].name, a)) return &files[i];
    return NULL;
}
static int split_pat(const char *pat, char *dirabs, char *base) {
    const char *slash = NULL;
    for (const char *c = pat; *c; c++) if (*c == '/' || *c == '\\') slash = c;
    if (!slash) { scpy(dirabs, fs_cwd(), PATHMAX); scpy(base, pat, PATHMAX); }
    else {
        char dp[PATHMAX]; int n = (int)(slash - pat);
        if (n >= PATHMAX - 1) return 0;
        if (n == 0) { dp[0] = '/'; dp[1] = 0; } else { for (int i = 0; i < n; i++) dp[i] = pat[i]; dp[n] = 0; }
        if (!fs_resolve(dp, dirabs)) return 0;
        scpy(base, slash + 1, PATHMAX);
    }
    if (!base[0]) { base[0] = '*'; base[1] = 0; }
    return 1;
}

static int entry_before(const File *a, const File *b) {          /* directories first, then by name */
    if (a->isdir != b->isdir) return a->isdir;
    const char *x = fs_base(a->name), *y = fs_base(b->name);
    while (*x && lc(*x) == lc(*y)) x++, y++;
    return lc(*x) < lc(*y);
}

static int match(const char *pat, File **out, int max) {
    char dir[PATHMAX], base[PATHMAX]; int n = 0;
    if (!split_pat(pat, dir, base)) return 0;
    for (int i = 0; i < MAXFILES && n < max; i++)
        if (files[i].used && fs_parent_is(&files[i], dir) && wild(base, fs_base(files[i].name))) out[n++] = &files[i];
    for (int a = 1; a < n; a++) {
        File *k = out[a]; int b = a - 1;
        while (b >= 0 && entry_before(k, out[b])) { out[b + 1] = out[b]; b--; }
        out[b + 1] = k;
    }
    return n;
}

/* ------------------------------------------------------------------ environment */
#define ENV_N 32
#define ENV_K 32
#define ENV_V 256
static struct { char k[ENV_K]; char v[ENV_V]; } env[ENV_N];
static const char *env_get(const char *k) {
    for (int i = 0; i < ENV_N; i++) if (env[i].k[0] && seqi(env[i].k, k)) return env[i].v;
    return NULL;
}
static void env_set(const char *k, const char *v) {
    for (int i = 0; i < ENV_N; i++) if (env[i].k[0] && seqi(env[i].k, k)) {
        if (*v) scpy(env[i].v, v, ENV_V); else env[i].k[0] = 0;
        return;
    }
    if (!*v) return;
    for (int i = 0; i < ENV_N; i++) if (!env[i].k[0]) {
        scpy(env[i].k, k, ENV_K); for (char *c = env[i].k; *c; c++) *c = (char)(*c >= 'a' && *c <= 'z' ? *c - 32 : *c);
        scpy(env[i].v, v, ENV_V); return;
    }
    puts_("Out of environment space\n");
}

/* Environment for native programs (see nova/services.h): a block of "NAME=value\0" strings ended by an extra NUL.
 * Names are upper-case (DOS style: lookups ignore case). Returns the block size, or -1 if it does not fit. */
int dos_env_export(char *buf, UINTN max) {
    UINTN n = 0;
    for (int i = 0; i < ENV_N; i++) if (env[i].k[0]) {
        UINTN kl = (UINTN)slen(env[i].k), vl = (UINTN)slen(env[i].v);
        if (n + kl + vl + 3 > max) return -1;
        for (UINTN j = 0; j < kl; j++) buf[n++] = env[i].k[j];
        buf[n++] = '=';
        for (UINTN j = 0; j < vl; j++) buf[n++] = env[i].v[j];
        buf[n++] = 0;
    }
    if (n + 1 > max) return -1;
    buf[n++] = 0;
    return (int)n;
}
/* Replace the whole environment by a block in the same format. */
void dos_env_import(const char *block) {
    for (int i = 0; i < ENV_N; i++) env[i].k[0] = 0;
    while (block && *block) {
        char k[ENV_K]; int n = 0;
        while (block[n] && block[n] != '=' && n < ENV_K - 1) { k[n] = block[n]; n++; }
        k[n] = 0;
        const char *eq = block; while (*eq && *eq != '=') eq++;
        const char *v = *eq == '=' ? eq + 1 : eq;
        if (n) env_set(k, v);
        block = v; while (*block) block++;
        block++;
    }
}
int dos_env_get(const char *k, char *v, UINTN max) {
    const char *e = env_get(k);
    if (!e) return -1;
    scpy(v, e, (int)max);
    return slen(v);
}
void dos_env_set(const char *k, const char *v) { env_set(k, v ? v : ""); }

/* ------------------------------------------------------------------ batch state */
static int   bat_depth, batch_abort, goto_req;
static char  goto_lbl[PATHMAX];
static const char *bargv[10];       /* %0..%9 of the running batch file */

static void expand(const char *in, char *out, int max) {
    int o = 0;
    for (; *in && o < max - 1; ) {
        if (*in != '%') { out[o++] = *in++; continue; }
        if (in[1] == '%') { out[o++] = '%'; in += 2; continue; }
        if (in[1] >= '0' && in[1] <= '9' && bat_depth) {
            const char *a = bargv[in[1] - '0'];
            while (a && *a && o < max - 1) out[o++] = *a++;
            in += 2; continue;
        }
        const char *e = in + 1; char name[16]; int n = 0;
        while ((*e >= 'a' && *e <= 'z') || (*e >= 'A' && *e <= 'Z') || (*e >= '0' && *e <= '9') || *e == '_') {
            if (n < 15) name[n++] = *e;
            e++;
        }
        name[n] = 0;
        if (n && *e == '%') {
            const char *v = env_get(name);
            if (v) while (*v && o < max - 1) out[o++] = *v++;
            else if (!bat_depth) { for (const char *c = in; c <= e && o < max - 1; c++) out[o++] = *c; }
            in = e + 1; continue;
        }
        out[o++] = *in++;
    }
    out[o] = 0;
}

static char *find_unquoted(char *s, char ch) {
    int q = 0;
    for (; *s; s++) { if (*s == '"') q = !q; else if (!q && *s == ch) return s; }
    return NULL;
}

/* ------------------------------------------------------------------ input helpers for filters */
static int get_input(const char *arg, const char **d, UINTN *n) {
    char name[PATHMAX]; token(arg, name, PATHMAX);
    if (name[0]) {
        File *f = ffind(name);
        if (!f) { msg("File not found - ", name); return 0; }
        if (f->isdir) { msg("Access denied - ", name); return 0; }
        if (f->big) { msg("File too large for this command - ", name); return 0; }
        *d = f->data; *n = f->len; return 1;
    }
    if (has_in) { *d = in_text; *n = in_len; return 1; }
    puts_("Required parameter missing (give a file name, or pipe data in)\n");
    return 0;
}

/* iterate lines: returns length of the line starting at d[i] (without \n / \r) */
static UINTN llen(const char *d, UINTN i, UINTN n) {
    UINTN e = i; while (e < n && d[e] != '\n') e++;
    if (e > i && d[e - 1] == '\r') return e - i - 1;
    return e - i;
}
static UINTN lnext(const char *d, UINTN i, UINTN n) { while (i < n && d[i] != '\n') i++; return i < n ? i + 1 : n; }

/* ------------------------------------------------------------------ tools */
static void t_dir(const char *args) {
    int wide = 0; char pat[PATHMAX + 4] = "*";
    for (;;) {
        char t[PATHMAX]; const char *r = token(args, t, PATHMAX);
        if (!t[0]) break;
        if (t[0] == '/' && t[1] && !t[2] && (lc(t[1]) == 'w')) wide = 1; else scpy(pat, t, PATHMAX);
        args = r;
    }
    if (!has_wild(pat)) {                                   /* "dir src" lists that directory */
        File *d = ffind(pat);
        if (d && d->isdir) { int l = slen(d->name); scpy(pat, "/", 2); scpy(pat + 1, d->name, PATHMAX); pat[1 + l] = '/'; pat[2 + l] = '*'; pat[3 + l] = 0; }
    }
    char dir[PATHMAX], base[PATHMAX];
    if (!split_pat(pat, dir, base)) { puts_("Invalid path\n"); return; }
    File *list[MAXFILES]; int n = match(pat, list, MAXFILES); u64 total = 0; int nf = 0, nd = 0;
    puts_(" Volume in drive A is NOVA\n Directory of /"); puts_(dir); puts_("\n\n");
    if (!n) { puts_("File not found\n"); return; }
    for (int i = 0; i < n; i++) {
        const char *nm = fs_base(list[i]->name);
        if (list[i]->isdir) nd++; else { nf++; total += fs_size(list[i]); }
        if (wide) { pad(nm, 26); if (i % 3 == 2) putc16('\n'); }
        else { pad(nm, 26); if (list[i]->isdir) puts_("   <DIR>"); else numw(fs_size(list[i]), 8); putc16('\n'); }
    }
    if (wide && n % 3) putc16('\n');
    numw((u64)nf, 9); puts_(" file(s)"); numw(total, 10); puts_(" bytes\n");
    numw((u64)nd, 9); puts_(" dir(s)\n");
}

static void t_type(const char *args) {
    if (!skipws(args)[0]) { const char *d; UINTN n; if (!get_input(args, &d, &n)) return; outn(d, n); if (n && d[n - 1] != '\n') putc16('\n'); return; }
    for (;;) {
        char name[PATHMAX]; args = token(args, name, PATHMAX);
        if (!name[0]) break;
        File *f = ffind(name);
        if (!f) { msg("File not found - ", name); continue; }
        if (f->isdir) { msg("Access denied - ", name); continue; }
        if (f->big) { msg("File too large to display - ", name); continue; }
        outn(f->data, f->len); if (f->len && f->data[f->len - 1] != '\n') putc16('\n');
    }
}

static char tmpbuf[FILESZ + 1];
static void t_copy(const char *args) {
    char src[200], dst[PATHMAX];
    args = token(args, src, 200); token(args, dst, PATHMAX);
    if (!src[0] || !dst[0]) { puts_("Usage: copy file[+file...] newname|directory     (directories: xcopy)\n"); return; }
    UINTN len = 0; char *p = src; char firstname[PATHMAX] = ""; File *sf[16]; int nsf = 0;
    for (;;) {
        char *plus = p; while (*plus && *plus != '+') plus++;
        char part[PATHMAX]; int pl = (int)(plus - p); if (pl > PATHMAX - 1) pl = PATHMAX - 1;
        for (int i = 0; i < pl; i++) part[i] = p[i];
        part[pl] = 0;
        File *f = ffind(part);
        if (!f) { msg("File not found - ", part); return; }
        if (f->isdir) { msg("Is a directory (use xcopy) - ", part); return; }
        if (f->big) { msg("File too large to copy - ", part); return; }
        if (!firstname[0]) scpy(firstname, fs_base(f->name), PATHMAX);
        if (nsf < 16) sf[nsf++] = f;
        if (len + f->len > FILESZ) { puts_("Result too large\n"); return; }
        for (UINTN i = 0; i < f->len; i++) tmpbuf[len + i] = f->data[i];
        len += f->len;
        if (!*plus) break;
        p = plus + 1;
    }
    char dabs[PATHMAX];
    if (!fs_resolve(dst, dabs)) { puts_("Invalid destination\n"); return; }
    File *df = fs_find_abs(dabs);
    if (!dabs[0] || (df && df->isdir)) {                    /* copy into a directory, keep the name */
        int l = slen(dabs);
        if (l) dabs[l++] = '/';
        scpy(dabs + l, firstname, PATHMAX - l);
    }
    File *d = fs_create_abs(dabs, 0);
    if (d && d->big) { puts_("Destination is a large file: not overwritten\n"); return; }
    if (!d) { puts_("Cannot create destination (missing directory, bad name or disk full)\n"); return; }
    for (int i = 0; i < nsf; i++) if (sf[i] == d) { puts_("The file cannot be copied onto itself\n"); return; }
    if (!fs_reserve(d, len)) { puts_("Out of memory\n"); return; }
    for (UINTN i = 0; i < len; i++) d->data[i] = tmpbuf[i];
    d->len = len; d->data[len] = 0;
    if (!disk_save(d)) puts_("Warning: could not write to disk\n");
    puts_("        1 file(s) copied\n");
}

/* Work out where `new` should go for a rename/move/xcopy of `srcabs`. Returns 0 if invalid. */
static int dest_path(const char *srcabs, const char *nw, int sibling_ok, char *out) {
    File *d = ffind(nw);
    if (d && d->isdir) {                                    /* into an existing directory */
        int l = slen(d->name); scpy(out, d->name, PATHMAX);
        if (l) out[l++] = '/';
        scpy(out + l, fs_base(srcabs), PATHMAX - l); return 1;
    }
    int sep = 0; for (const char *c = nw; *c; c++) if (*c == '/' || *c == '\\') sep = 1;
    if (sibling_ok && !sep) {                               /* plain name: stays in the same directory */
        const char *b = fs_base(srcabs); int pl = (int)(b - srcabs);
        for (int i = 0; i < pl; i++) out[i] = srcabs[i];
        scpy(out + pl, nw, PATHMAX - pl); return 1;
    }
    return fs_resolve(nw, out);
}

static void t_ren(const char *args) {
    char a[PATHMAX], b[PATHMAX];
    args = token(args, a, PATHMAX); token(args, b, PATHMAX);
    if (!a[0] || !b[0]) { puts_("Usage: ren old new     (also moves: move file directory)\n"); return; }
    File *f = ffind(a);
    if (!f) { msg("File not found - ", a); return; }
    char src[PATHMAX], dst[PATHMAX]; scpy(src, f->name, PATHMAX);
    if (!dest_path(src, b, 1, dst)) { puts_("Invalid destination\n"); return; }
    File *ex = fs_find_abs(dst);
    if (ex && ex != f) { puts_("Duplicate file name or file not found\n"); return; }
    if (!fs_move(src, dst)) puts_("Cannot rename/move (bad destination, or a directory into itself)\n");
}

static void t_xcopy(const char *args) {
    char a[PATHMAX], b[PATHMAX];
    args = token(args, a, PATHMAX); token(args, b, PATHMAX);
    if (!a[0] || !b[0]) { puts_("Usage: xcopy file|directory destination\n"); return; }
    File *f = ffind(a);
    if (!f) { msg("File not found - ", a); return; }
    char src[PATHMAX], dst[PATHMAX]; scpy(src, f->name, PATHMAX);
    if (!dest_path(src, b, 0, dst)) { puts_("Invalid destination\n"); return; }
    if (!fs_copy(src, dst)) puts_("Cannot copy (bad destination, directory into itself, or disk full)\n");
}

static void t_cd(const char *args) {
    char a[PATHMAX]; token(args, a, PATHMAX);
    if (!a[0]) { puts_("/"); puts_(fs_cwd()); putc16('\n'); return; }
    if (!fs_chdir(a)) puts_("The system cannot find the path specified\n");
}

static void t_md(const char *args) {
    for (;;) {
        char a[PATHMAX]; args = token(args, a, PATHMAX);
        if (!a[0]) break;
        if (!fs_mkdir(a)) msg("Cannot create directory (exists, bad path or disk full) - ", a);
    }
}

static void t_rd(const char *args) {
    for (;;) {
        char a[PATHMAX]; args = token(args, a, PATHMAX);
        if (!a[0]) break;
        File *f = ffind(a);
        if (!f || !f->isdir) { msg("Directory not found - ", a); continue; }
        if (!fs_rmdir(f)) msg("Directory not empty - ", a);
    }
}

static void tree_print(const char *dirabs, int depth) {
    if (depth > 8) return;
    char pat[PATHMAX + 4]; int l = slen(dirabs);
    pat[0] = '/'; scpy(pat + 1, dirabs, PATHMAX); if (l) pat[1 + l++] = '/';
    pat[1 + l] = '*'; pat[2 + l] = 0;
    File *list[MAXFILES]; int n = match(pat, list, MAXFILES);
    for (int i = 0; i < n; i++) {
        for (int k = 0; k < depth; k++) puts_("|   ");
        puts_(i == n - 1 ? "`-- " : "+-- ");
        puts_(fs_base(list[i]->name));
        if (list[i]->isdir) { putc16('/'); putc16('\n'); char sub[PATHMAX]; scpy(sub, list[i]->name, PATHMAX); tree_print(sub, depth + 1); }
        else putc16('\n');
    }
}

static void t_tree(const char *args) {
    char a[PATHMAX]; token(args, a, PATHMAX);
    char dir[PATHMAX];
    if (a[0]) {
        if (!fs_resolve(a, dir)) { msg("Directory not found - ", a); return; }
        if (dir[0]) { File *f = fs_find_abs(dir); if (!f || !f->isdir) { msg("Directory not found - ", a); return; } }
    } else scpy(dir, fs_cwd(), PATHMAX);
    puts_("/"); puts_(dir); putc16('\n');
    tree_print(dir, 0);
}

static void t_del(const char *args) {
    int total = 0;
    for (;;) {
        char pat[PATHMAX]; args = token(args, pat, PATHMAX);
        if (!pat[0]) break;
        File *all[MAXFILES], *list[MAXFILES]; int na = match(pat, all, MAXFILES), n = 0;
        for (int i = 0; i < na; i++) if (!all[i]->isdir) list[n++] = all[i];
        if (!n) { msg(na ? "Not a file (use rd for directories) - " : "File not found - ", pat); continue; }
        if (has_wild(pat)) {
            puts_("All files matching "); puts_(pat); puts_(" will be deleted! Are you sure (Y/N)? ");
            u16 sc; CHAR16 c = os_readkey(&sc); putc16(c); putc16('\n');
            if (c != 'y' && c != 'Y') continue;
        }
        for (int i = 0; i < n; i++) { fs_remove(list[i]); total++; }
    }
    if (total > 1) { numw((u64)total, 8); puts_(" file(s) deleted\n"); }
}

static void more_text(const char *d, UINTN n) {
    if (cap) { outn(d, n); return; }
    int cols, rows; os_size(&cols, &rows);
    int page = rows - 2, lines = 0;
    for (UINTN i = 0; i < n; i++) {
        putc16((u8)d[i]);
        if (d[i] == '\n' && ++lines >= page && i + 1 < n) {
            puts_("-- More -- (space/enter: continue, q: quit)");
            u16 sc; CHAR16 c = os_readkey(&sc);
            puts_("\r                                          \r");
            if (c == 'q' || c == 'Q' || sc == 0x17) return;
            lines = (c == 13) ? page - 1 : 0;
        }
    }
    if (n && d[n - 1] != '\n') putc16('\n');
}

static int contains(const char *l, UINTN n, const char *pat, int pn, int ci) {
    if (pn == 0) return 1;
    for (UINTN i = 0; i + (UINTN)pn <= n; i++) {
        int k = 0;
        while (k < pn && (ci ? lc(l[i + k]) == lc(pat[k]) : l[i + k] == pat[k])) k++;
        if (k == pn) return 1;
    }
    return 0;
}
static void find_in(const char *d, UINTN n, const char *pat, int ci, int nums, int inv, int cnt) {
    u64 count = 0, ln = 0; int pn = slen(pat);
    for (UINTN i = 0; i < n; i = lnext(d, i, n)) {
        UINTN L = llen(d, i, n); ln++;
        if (contains(d + i, L, pat, pn, ci) != inv) {
            count++;
            if (!cnt) { if (nums) { putc16('['); numw(ln, 0); puts_("]"); } outn(d + i, L); putc16('\n'); }
        }
    }
    if (cnt) { numw(count, 0); putc16('\n'); }
}
static void t_find(const char *args) {
    int ci = 0, nums = 0, inv = 0, cnt = 0;
    args = skipws(args);
    while (*args == '/') {
        int f = lc(args[1]);
        if (f == 'i') ci = 1; else if (f == 'n') nums = 1; else if (f == 'v') inv = 1; else if (f == 'c') cnt = 1;
        else { puts_("Invalid switch (use /i /n /v /c)\n"); return; }
        args = skipws(args + 2);
    }
    char pat[64]; int pn = 0;
    if (*args == '"') { args++; while (*args && *args != '"' && pn < 63) pat[pn++] = *args++; if (*args == '"') args++; }
    else while (*args && *args != ' ' && pn < 63) pat[pn++] = *args++;
    pat[pn] = 0; args = skipws(args);
    if (!pn) { puts_("Usage: find [/i] [/n] [/v] [/c] \"text\" [files...]\n"); return; }
    if (!*args) {
        if (!has_in) { puts_("Required parameter missing (give a file name, or pipe data in)\n"); return; }
        find_in(in_text, in_len, pat, ci, nums, inv, cnt); return;
    }
    for (;;) {
        char w[PATHMAX]; args = token(args, w, PATHMAX);
        if (!w[0]) break;
        File *list[MAXFILES]; int n = match(w, list, MAXFILES);
        if (!n) msg("File not found - ", w);
        for (int i = 0; i < n; i++) {
            if (list[i]->isdir || list[i]->big) continue;
            msg("---------- ", list[i]->name);
            find_in(list[i]->data, list[i]->len, pat, ci, nums, inv, cnt);
        }
    }
}

#define MAXSORT 65536
static UINTN s_start[MAXSORT], s_len[MAXSORT];
static int cmp_line(const char *d, int a, int b) {
    UINTN i = 0;
    while (i < s_len[a] && i < s_len[b] && lc(d[s_start[a] + i]) == lc(d[s_start[b] + i])) i++;
    int ca = i < s_len[a] ? lc(d[s_start[a] + i]) : -1, cb = i < s_len[b] ? lc(d[s_start[b] + i]) : -1;
    return ca - cb;
}
static int s_ord[MAXSORT], s_tmp[MAXSORT];
static void msort(const char *d, int lo, int hi, int rev) {           /* merge sort of s_ord[lo,hi) */
    if (hi - lo < 2) return;
    int mid = (lo + hi) / 2;
    msort(d, lo, mid, rev); msort(d, mid, hi, rev);
    int i = lo, j = mid, k = lo;
    while (i < mid && j < hi) {
        int c = cmp_line(d, s_ord[i], s_ord[j]);
        if (rev ? c >= 0 : c <= 0) s_tmp[k++] = s_ord[i++]; else s_tmp[k++] = s_ord[j++];
    }
    while (i < mid) s_tmp[k++] = s_ord[i++];
    while (j < hi) s_tmp[k++] = s_ord[j++];
    for (k = lo; k < hi; k++) s_ord[k] = s_tmp[k];
}

static void t_sort(const char *args) {
    int rev = 0; args = skipws(args);
    if (args[0] == '/' && lc(args[1]) == 'r') { rev = 1; args = skipws(args + 2); }
    const char *d; UINTN n; if (!get_input(args, &d, &n)) return;
    int c = 0;
    for (UINTN i = 0; i < n; i = lnext(d, i, n)) {
        if (c >= MAXSORT) { puts_("SORT: too many lines (limit "); numw(MAXSORT, 0); puts_(")\n"); return; }
        s_start[c] = i; s_len[c] = llen(d, i, n); s_ord[c] = c; c++;
    }
    msort(d, 0, c, rev);
    for (int i = 0; i < c; i++) { outn(d + s_start[s_ord[i]], s_len[s_ord[i]]); putc16('\n'); }
}

static void t_wc(const char *args) {
    const char *d; UINTN n; if (!get_input(args, &d, &n)) return;
    u64 lines = 0, words = 0; int inw = 0;
    for (UINTN i = 0; i < n; i++) {
        if (d[i] == '\n') lines++;
        if (d[i] == ' ' || d[i] == '\n' || d[i] == '\t' || d[i] == '\r') inw = 0; else if (!inw) { inw = 1; words++; }
    }
    if (n && d[n - 1] != '\n') lines++;
    numw(lines, 7); puts_(" lines"); numw(words, 7); puts_(" words"); numw(n, 7); puts_(" bytes\n");
}

static void t_hex(const char *args) {
    const char *d; UINTN n; if (!get_input(args, &d, &n)) return;
    for (UINTN off = 0; off < n; off += 16) {
        puthex((u32)off, n > 0xFFFF ? 8 : 4); puts_("  ");
        for (UINTN i = 0; i < 16; i++) {
            if (off + i < n) { puthex((u8)d[off + i], 2); putc16(' '); } else puts_("   ");
            if (i == 7) putc16(' ');
        }
        puts_(" ");
        for (UINTN i = 0; i < 16 && off + i < n; i++) { u8 c = (u8)d[off + i]; putc16(c >= 32 && c < 127 ? c : '.'); }
        putc16('\n');
    }
}

static void t_fc(const char *args) {
    char an[PATHMAX], bn[PATHMAX];
    args = token(args, an, PATHMAX); token(args, bn, PATHMAX);
    if (!an[0] || !bn[0]) { puts_("Usage: fc file1 file2\n"); return; }
    File *a = ffind(an), *b = ffind(bn);
    if (!a) { msg("File not found - ", an); return; }
    if (!b) { msg("File not found - ", bn); return; }
    if (a->big || b->big) { puts_("File too large to compare\n"); return; }
    puts_("Comparing files "); puts_(a->name); puts_(" and "); puts_(b->name); putc16('\n');
    UINTN ia = 0, ib = 0; u64 ln = 0; int diffs = 0;
    while (ia < a->len || ib < b->len) {
        ln++;
        UINTN la = ia < a->len ? llen(a->data, ia, a->len) : 0, lb = ib < b->len ? llen(b->data, ib, b->len) : 0;
        int same = (ia < a->len) == (ib < b->len) && la == lb;
        for (UINTN k = 0; same && k < la; k++) if (a->data[ia + k] != b->data[ib + k]) same = 0;
        if (!same) {
            if (++diffs > 10) { puts_("(more differences not shown)\n"); break; }
            puts_("***** line "); numw(ln, 0); putc16('\n');
            puts_("  "); puts_(a->name); puts_(": "); if (ia < a->len) outn(a->data + ia, la); else puts_("(end of file)"); putc16('\n');
            puts_("  "); puts_(b->name); puts_(": "); if (ib < b->len) outn(b->data + ib, lb); else puts_("(end of file)"); putc16('\n');
        }
        ia = lnext(a->data, ia, a->len); ib = lnext(b->data, ib, b->len);
    }
    if (!diffs) puts_("FC: no differences encountered\n");
}

static void t_set(const char *args) {
    args = skipws(args);
    if (!*args) { for (int i = 0; i < ENV_N; i++) if (env[i].k[0]) { puts_(env[i].k); putc16('='); puts_(env[i].v); putc16('\n'); } return; }
    char k[ENV_K]; int n = 0;
    while (*args && *args != '=' && n < ENV_K - 1) k[n++] = *args++;
    k[n] = 0;
    if (*args != '=') { const char *v = env_get(k); if (v) { puts_(k); putc16('='); puts_(v); putc16('\n'); } else msg("Environment variable not defined: ", k); return; }
    env_set(k, args + 1);
}

static void t_chkdsk(void) {
    int n = 0, d = 0; u64 bytes = 0;
    for (int i = 0; i < MAXFILES; i++) if (files[i].used) { if (files[i].isdir) d++; else { n++; bytes += fs_size(&files[i]); } }
    puts_(" Nova disk status\n\n");
    numw(bytes, 10); puts_(" bytes in "); numw((u64)n, 0); puts_(" file(s) and "); numw((u64)d, 0); puts_(" dir(s)\n");
    numw((u64)(MAXFILES - n - d), 10); puts_(" entries free of "); numw(MAXFILES, 0); puts_("\n");
    numw(FILESZ, 10); puts_(" bytes max per file\n");
}

static void t_date(void) {
    int y, mo, d, h, mi, s;
    if (!os_time(&y, &mo, &d, &h, &mi, &s)) { puts_("Date unavailable\n"); return; }
    static const char *dn[] = {"Sat", "Sun", "Mon", "Tue", "Wed", "Thu", "Fri"};
    int yy = mo < 3 ? y - 1 : y, m2 = mo < 3 ? mo + 12 : mo;      /* Zeller */
    int w = (d + 13 * (m2 + 1) / 5 + yy % 100 + yy % 100 / 4 + yy / 100 / 4 + 5 * (yy / 100)) % 7;
    puts_("Current date is "); puts_(dn[w]); putc16(' ');
    putnum((u64)y); putc16('-'); putc16('0' + mo / 10); putc16('0' + mo % 10); putc16('-'); putc16('0' + d / 10); putc16('0' + d % 10); putc16('\n');
}

/* ------------------------------------------------------------------ command handlers */
static void exec_cmd(char *cmdline);
static void run_batch(File *f, const char *args);

static void c_more(const char *a)   { const char *d; UINTN n; if (get_input(a, &d, &n)) more_text(d, n); }
static void c_chkdsk(const char *a) { (void)a; t_chkdsk(); }
static void c_date(const char *a)   { (void)a; t_date(); }
static void c_ver(const char *a)    { (void)a; puts_("Nova [Version " NOVA_VERSION ", arm64]  ("); putnum(NOVA_PROMPTS); puts_(" prompts, git " NOVA_GIT ")\n"); }
static void c_cls(const char *a)    { (void)a; if (!cap) os_clear(); }
static void c_rem(const char *a)    { (void)a; }
static void c_pause(const char *a)  { (void)a; puts_("Press any key to continue . . ."); u16 sc; os_readkey(&sc); putc16('\n'); }
static void c_echo(const char *a)   { if (!bat_depth || !(seqi(a, "off") || seqi(a, "on"))) { puts_(a); putc16('\n'); } }
static void c_echodot(const char *a){ puts_(a); putc16('\n'); }
static void c_call(const char *a)   { char l[LINE]; scpy(l, a, LINE); exec_cmd(l); }
static void c_exit(const char *a)   { (void)a; if (bat_depth) batch_abort = 1; }
static void c_goto(const char *a) {
    if (!bat_depth) { puts_("goto only works inside a batch file\n"); return; }
    const char *l = skipws(a); if (*l == ':') l++;
    scpy(goto_lbl, l, PATHMAX); goto_req = 1;
}
static void c_if(const char *args) {
    const char *a = skipws(args); int neg = 0, cond;
    if (lc(a[0]) == 'n' && lc(a[1]) == 'o' && lc(a[2]) == 't' && a[3] == ' ') { neg = 1; a = skipws(a + 3); }
    if (lc(a[0]) == 'e' && lc(a[1]) == 'x' && lc(a[2]) == 'i' && lc(a[3]) == 's' && lc(a[4]) == 't' && a[5] == ' ') {
        char name[PATHMAX]; a = token(a + 5, name, PATHMAX); cond = ffind(name) != NULL;
    } else {
        char l[64], r[64]; int n = 0;
        while (*a && !(a[0] == '=' && a[1] == '=') && n < 63) l[n++] = *a++;
        l[n] = 0; while (n && l[n - 1] == ' ') l[--n] = 0;
        if (!(a[0] == '=' && a[1] == '=')) { puts_("Syntax: if [not] exist FILE cmd | if [not] A==B cmd\n"); return; }
        a = token(a + 2, r, 64);
        cond = seq(l, r);
    }
    if (cond != neg && *a) { char l[LINE]; scpy(l, a, LINE); exec_cmd(l); }
}

void dos_init(void) {
    static const Command cmds[] = {
        { "dir",    "Files",    "dir [/w] [pattern]",       "list files (wildcards * and ?)",            t_dir },
        { "ls",     0, "", "", t_dir },
        { "type",   "Files",    "type <file>...",           "show files",                                t_type },
        { "copy",   "Files",    "copy a[+b...] new",        "copy or join files",                        t_copy },
        { "ren",    "Files",    "ren old new",              "rename a file or directory",                             t_ren },
        { "rename", 0, "", "", t_ren },
        { "del",    "Files",    "del <pattern>...",         "delete files (asks when wildcards used)",   t_del },
        { "erase",  0, "", "", t_del },
        { "rm",     0, "", "", t_del },
        { "cd",     "Files",    "cd [directory]",           "change / show the current directory",       t_cd },
        { "chdir",  0, "", "", t_cd },
        { "md",     "Files",    "md <directory>...",        "make directories",                          t_md },
        { "mkdir",  0, "", "", t_md },
        { "rd",     "Files",    "rd <directory>...",        "remove empty directories",                  t_rd },
        { "rmdir",  0, "", "", t_rd },
        { "tree",   "Files",    "tree [directory]",         "show the directory tree",                   t_tree },
        { "xcopy",  "Files",    "xcopy <src> <dest>",       "copy a file or a whole directory tree",     t_xcopy },
        { "move",   "Files",    "move <src> <dest>",        "move or rename files and directories",      t_ren },
        { "chkdsk", "Files",    "chkdsk",                   "disk usage summary",                        c_chkdsk },
        { "df",     0, "", "", c_chkdsk },
        { "more",   "Filters",  "more [file]",              "show text a page at a time",                c_more },
        { "find",   "Filters",  "find [/i /n /v /c] \"text\" [files]", "search for text",               t_find },
        { "sort",   "Filters",  "sort [/r] [file]",         "sort lines",                                t_sort },
        { "wc",     "Filters",  "wc [file]",                "count lines, words, bytes",                 t_wc },
        { "hex",    "Filters",  "hex [file]",               "hexadecimal dump",                          t_hex },
        { "fc",     "Filters",  "fc file1 file2",           "compare two files line by line",            t_fc },
        { "set",    "Batch",    "set [NAME[=value]]",       "show / set environment variables",          t_set },
        { "echo",   "Batch",    "echo <text>",              "print text (%NAME% is expanded)",           c_echo },
        { "echo.",  0, "", "", c_echodot },
        { "rem",    "Batch",    "rem <comment>",            "comment line in batch files",               c_rem },
        { "pause",  "Batch",    "pause",                    "wait for a key",                            c_pause },
        { "if",     "Batch",    "if [not] exist F cmd | if [not] A==B cmd", "conditional command",       c_if },
        { "goto",   "Batch",    "goto :label",              "jump to a label in a batch file",           c_goto },
        { "call",   "Batch",    "call <batch> [args]",      "run another batch file / command",          c_call },
        { "exit",   "Batch",    "exit",                     "stop the current batch file",               c_exit },
        { "cls",    "System",   "cls",                      "clear the screen",                          c_cls },
        { "ver",    "System",   "ver",                      "show the Nova version",                   c_ver },
        { "date",   "System",   "date",                     "show the current date",                     c_date },
        { 0 }
    };
    cmd_register_all(cmds);
}

/* run one command (no pipes): tokenise, find tool / batch file / builtin */
static void exec_cmd(char *cmdline) {
    dos_status = 0;
    const char *s = skipws(cmdline);
    while (*s == '@') s = skipws(s + 1);
    if (!*s) return;
    char cmd[32]; int n = 0;
    while (*s && *s != ' ' && *s != '\t' && n < 31) {
        if (*s == '/' && n > 0) { cmd[n] = 0; if (cmd_find(cmd)) break; }   /* dir/w  - but src/prog is a path */
        cmd[n++] = (char)lc(*s); s++;
    }
    cmd[n] = 0;
    const char *args = skipws(s);
    if (cmd[0] == ':') return;                         /* batch label */
    char cdarg[PATHMAX];
    if (cmd[0] == 'c' && cmd[1] == 'd' && (cmd[2] == '.' || cmd[2] == '\\')) {   /* DOS: cd.. and cd\ */
        scpy(cdarg, cmd + 2, PATHMAX); cmd[2] = 0; args = cdarg;
    }
    const Command *c = cmd_find(cmd);
    if (c) { c->fn(args); return; }

    /* batch file?  "name" or "name.bat" */
    char bn[32]; scpy(bn, cmd, 28);
    File *bf = ffind(bn);
    if (!(bf && n > 4 && seqi(cmd + n - 4, ".bat"))) {
        int l = slen(bn); bn[l] = '.'; bn[l + 1] = 'b'; bn[l + 2] = 'a'; bn[l + 3] = 't'; bn[l + 4] = 0;
        bf = ffind(bn);
    }
    if (bf) { run_batch(bf, args); return; }

    /* C program?  "name" or "name.c" runs like an executable */
    char pn[32]; scpy(pn, cmd, 28);
    File *pf = (n > 2 && cmd[n - 2] == '.' && cmd[n - 1] == 'c') ? ffind(pn) : NULL;
    if (!pf) { int l = slen(pn); pn[l] = '.'; pn[l + 1] = 'c'; pn[l + 2] = 0; pf = ffind(pn); }
    /* The MiniC runner is a program like any other (/apps/run.efi): rewrite "name" to "run /name.c args" and let the
     * program lookup below find it (current directory first, then the PATH). */
    char runargs[LINE];
    if (pf) {
        int k = 0; runargs[k++] = '/'; scpy(runargs + k, pf->name, LINE - 2); k = slen(runargs);
        if (*args && k < LINE - 2) { runargs[k++] = ' '; scpy(runargs + k, args, LINE - k); }
        scpy(cmd, "run", 32); n = 3; args = runargs;
    }

    /* native program?  "name" or "name.efi" */
    char en[32]; scpy(en, cmd, 28);
    File *ef = (n > 4 && seqi(cmd + n - 4, ".efi")) ? ffind(en) : NULL;
    if (!ef) { int l = slen(en); en[l] = '.'; en[l + 1] = 'e'; en[l + 2] = 'f'; en[l + 3] = 'i'; en[l + 4] = 0; ef = ffind(en); }
    /* PATH lookup (like a Unix shell): for a bare command name, search each directory of the PATH variable
     * (';' or ':' separated, default "/apps") for "name" / "name.efi". Names with a path are never searched. */
    int has_dir = 0;
    for (int i = 0; i < n; i++) if (cmd[i] == '/' || cmd[i] == '\\') has_dir = 1;
    if (!ef && !has_dir) {
        const char *pth = env_get("PATH"); if (!pth) pth = "/apps";
        while (*pth && !ef) {
            char full[PATHMAX]; int dn = 0;
            while (*pth && *pth != ';' && *pth != ':' && dn < PATHMAX - 40) full[dn++] = *pth++;
            if (*pth) pth++;
            if (!dn) continue;
            if (full[dn - 1] != '/') full[dn++] = '/';
            int base = dn;
            for (int i = 0; i < n && dn < PATHMAX - 6; i++) full[dn++] = cmd[i];
            full[dn] = 0; ef = ffind(full);
            if (!ef) { full[dn] = '.'; full[dn + 1] = 'e'; full[dn + 2] = 'f'; full[dn + 3] = 'i'; full[dn + 4] = 0; ef = ffind(full); }
            (void)base;
        }
    }
    if (ef) {
        const Command *x = cmd_find("exec");
        if (x) { char l[LINE]; l[0] = '/'; scpy(l + 1, ef->name, LINE - 1); int k = slen(l); if (*args && k < LINE - 2) { l[k++] = ' '; scpy(l + k, args, LINE - k); } x->fn(l); return; }
    }
    dos_status = 127;
    klog_info(KF_SHELL, "command not found: %s", cmd);
    puts_("Bad command or file name\n");
}

static void run_captured(char *cmd, char *buf, UINTN max, UINTN *outlen) {
    char *oc = cap; UINTN ol = cap_len, om = cap_max;
    cap = buf; cap_len = 0; cap_max = max;
    exec_cmd(cmd);
    *outlen = cap_len;
    cap = oc; cap_len = ol; cap_max = om;
}

static char pipebuf[4][CAPSZ];
static int  pipe_depth;
static char redirbuf[3][CAPSZ];                    /* indexed by nesting: a native program may run `cmd > file` inside `prog > file` */
static int  redir_depth;

static void run_segment(char *seg) {               /* a command with optional > / >> */
    char *gt = find_unquoted(seg, '>');
    if (!gt) { exec_cmd(seg); return; }
    int app = gt[1] == '>';
    *gt = 0;
    char fname[PATHMAX]; token(gt + 1 + app, fname, PATHMAX);
    if (!fname[0]) { puts_("Missing file name after >\n"); return; }
    if (redir_depth >= 3) { puts_("Redirection nested too deeply\n"); return; }
    char *rb = redirbuf[redir_depth];
    UINTN n; redir_depth++; run_captured(seg, rb, CAPSZ, &n); redir_depth--;
    File *f = fs_create(fname);
    if (!f) { puts_("Cannot create output file\n"); return; }
    if (f->big) { puts_("Output file is a large file: not overwritten\n"); return; }
    if (!app) { f->len = 0; f->data[0] = 0; }
    if (!fs_reserve(f, f->len + n)) { puts_("Output too large for a file\n"); n = 0; }
    for (UINTN i = 0; i < n; i++) f->data[f->len + i] = rb[i];
    f->len += n; f->data[f->len] = 0;
    if (!disk_save(f)) puts_("Warning: could not write to disk\n");
}

static void exec_line(char *line) {                 /* pipes */
    char *bar = find_unquoted(line, '|');
    if (!bar) { run_segment(line); return; }
    if (pipe_depth >= 3) { puts_("Pipe too deep\n"); return; }
    *bar = 0;
    UINTN n; run_captured(line, pipebuf[pipe_depth], CAPSZ, &n);   /* left side, output captured */
    const char *oi = in_text; UINTN ol = in_len; int oh = has_in;
    in_text = pipebuf[pipe_depth]; in_len = n; has_in = 1;
    pipe_depth++;
    exec_line(bar + 1);
    pipe_depth--;
    in_text = oi; in_len = ol; has_in = oh;
}

void dos_exec(const char *raw) {
    char line[LINE];
    expand(raw, line, LINE);
    exec_line(line);
}

/* Run a command line for a native program (nova/services.h run_command): optional stdin text (like the right side of a
 * pipe), output captured into out[outmax] when out != NULL (else it goes to the console). The command runs in a clean
 * batch/pipe context so it cannot disturb the command line that started the program. */
void dos_exec_ex(const char *raw, const char *in, UINTN inlen, char *out, UINTN outmax, UINTN *outlen) {
    char *oc = cap; UINTN ol = cap_len, om = cap_max;
    const char *oi = in_text; UINTN oil = in_len; int oh = has_in;
    int od = bat_depth, oa = batch_abort, og = goto_req;
    cap = out; cap_len = 0; cap_max = outmax;
    has_in = in != NULL; in_text = in; in_len = inlen;
    bat_depth = 0; batch_abort = 0; goto_req = 0;
    dos_exec(raw);
    if (outlen) *outlen = out ? cap_len : 0;
    cap = oc; cap_len = ol; cap_max = om;
    in_text = oi; in_len = oil; has_in = oh;
    bat_depth = od; batch_abort = oa; goto_req = og;
}
/* Run C code with the shell's output capture switched on (used to capture a native program's console output). */
void dos_capture(void (*fn)(void *), void *arg, char *out, UINTN outmax, UINTN *outlen) {
    char *oc = cap; UINTN ol = cap_len, om = cap_max;
    cap = out; cap_len = 0; cap_max = outmax;
    fn(arg);
    if (outlen) *outlen = out ? cap_len : 0;
    cap = oc; cap_len = ol; cap_max = om;
}

/* ------------------------------------------------------------------ batch files */
static char bat_args[4][128];

static void run_batch(File *f, const char *args) {
    if (bat_depth >= 4) { puts_("Batch files nested too deeply\n"); return; }
    int d = bat_depth;
    char *b = os_alloc(f->len + 1);                 /* private copy: the batch file may be edited while it runs */
    if (!b) { puts_("Out of memory\n"); return; }
    for (UINTN i = 0; i < f->len; i++) b[i] = f->data[i];
    b[f->len] = 0;
    /* split args into %1..%9 */
    const char *saved[10]; for (int i = 0; i < 10; i++) saved[i] = bargv[i];
    scpy(bat_args[d], args, 128);
    bargv[0] = f->name;
    char *a = bat_args[d]; int k = 1;
    for (int i = 1; i < 10; i++) bargv[i] = "";
    while (*a && k < 10) {
        while (*a == ' ') a++;
        if (!*a) break;
        bargv[k++] = a;
        while (*a && *a != ' ') a++;
        if (*a) *a++ = 0;
    }
    bat_depth++;
    const char *p = b;
    while (*p) {
        char ln[LINE]; int n = 0;
        while (*p && *p != '\n') { if (*p != '\r' && n < LINE - 1) ln[n++] = *p; p++; }
        ln[n] = 0; if (*p) p++;
        const char *t = skipws(ln);
        if (!*t || t[0] == ':' || (t[0] == '@' && t[1] == ':')) continue;
        dos_exec(ln);
        if (os_interrupted()) { puts_("^C\n"); break; }
        if (batch_abort) break;
        if (goto_req) {
            goto_req = 0; int found = 0;
            const char *q = b;
            while (*q) {
                const char *ls = q; while (*q && *q != '\n') q++;
                const char *x = skipws(ls);
                if (*x == ':') {
                    x++; int m = 0; while (goto_lbl[m] && lc(x[m]) == lc(goto_lbl[m])) m++;
                    if (!goto_lbl[m] && (x[m] == 0 || x[m] == ' ' || x[m] == '\r' || x[m] == '\n')) { p = *q ? q + 1 : q; found = 1; break; }
                }
                if (*q) q++;
            }
            if (!found) { msg("Label not found: ", goto_lbl); break; }
        }
    }
    os_free(b);
    bat_depth--; batch_abort = 0;
    for (int i = 0; i < 10; i++) bargv[i] = saved[i];
}
