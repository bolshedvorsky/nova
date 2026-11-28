/*
 * DOS-style command layer for MiniOS.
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

#define CAPSZ 8192
#define LINE  256

/* ------------------------------------------------------------------ output capture */
static char *cap; static UINTN cap_len, cap_max;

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
    char t[24]; int i = 23; t[i] = 0;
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
    File *f = fs_find(n);
    if (f) return f;
    for (int i = 0; i < MAXFILES; i++) if (files[i].used && seqi(files[i].name, n)) return &files[i];
    return NULL;
}
static int match(const char *pat, File **out, int max) {
    int n = 0;
    for (int i = 0; i < MAXFILES && n < max; i++) if (files[i].used && wild(pat, files[i].name)) {
        out[n++] = &files[i];
    }
    for (int a = 1; a < n; a++) {                    /* insertion sort, case-insensitive */
        File *k = out[a]; int b = a - 1;
        while (b >= 0) {
            const char *x = out[b]->name, *y = k->name; int cmp = 0;
            while (*x && lc(*x) == lc(*y)) x++, y++;
            cmp = lc(*x) - lc(*y);
            if (cmp <= 0) break;
            out[b + 1] = out[b]; b--;
        }
        out[b + 1] = k;
    }
    return n;
}

/* ------------------------------------------------------------------ environment */
static struct { char k[16]; char v[64]; } env[16];
static const char *env_get(const char *k) {
    for (int i = 0; i < 16; i++) if (env[i].k[0] && seqi(env[i].k, k)) return env[i].v;
    return NULL;
}
static void env_set(const char *k, const char *v) {
    for (int i = 0; i < 16; i++) if (env[i].k[0] && seqi(env[i].k, k)) {
        if (*v) scpy(env[i].v, v, 64); else env[i].k[0] = 0;
        return;
    }
    if (!*v) return;
    for (int i = 0; i < 16; i++) if (!env[i].k[0]) {
        scpy(env[i].k, k, 16); for (char *c = env[i].k; *c; c++) *c = (char)(*c >= 'a' && *c <= 'z' ? *c - 32 : *c);
        scpy(env[i].v, v, 64); return;
    }
    puts_("Out of environment space\n");
}

/* ------------------------------------------------------------------ batch state */
static int   bat_depth, batch_abort, goto_req;
static char  goto_lbl[24];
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
    char name[24]; token(arg, name, 24);
    if (name[0]) {
        File *f = ffind(name);
        if (!f) { msg("File not found - ", name); return 0; }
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
    int wide = 0; char pat[24] = "*";
    for (;;) {
        char t[24]; const char *r = token(args, t, 24);
        if (!t[0]) break;
        if (t[0] == '/') { if (lc(t[1]) == 'w') wide = 1; } else scpy(pat, t, 24);
        args = r;
    }
    File *list[MAXFILES]; int n = match(pat, list, MAXFILES); u64 total = 0;
    puts_(" Volume in drive A is MINIOS\n\n");
    if (!n) { puts_("File not found\n"); return; }
    for (int i = 0; i < n; i++) {
        total += list[i]->len;
        if (wide) { pad(list[i]->name, 26); if (i % 3 == 2) putc16('\n'); }
        else { pad(list[i]->name, 26); numw(list[i]->len, 8); putc16('\n'); }
    }
    if (wide && n % 3) putc16('\n');
    numw((u64)n, 9); puts_(" file(s)"); numw(total, 10); puts_(" bytes\n");
}

static void t_type(const char *args) {
    if (!skipws(args)[0]) { const char *d; UINTN n; if (!get_input(args, &d, &n)) return; outn(d, n); if (n && d[n - 1] != '\n') putc16('\n'); return; }
    for (;;) {
        char name[24]; args = token(args, name, 24);
        if (!name[0]) break;
        File *f = ffind(name);
        if (!f) { msg("File not found - ", name); continue; }
        outn(f->data, f->len); if (f->len && f->data[f->len - 1] != '\n') putc16('\n');
    }
}

static char tmpbuf[FILESZ + 1];
static void t_copy(const char *args) {
    char src[100], dst[24];
    args = token(args, src, 100); token(args, dst, 24);
    if (!src[0] || !dst[0]) { puts_("Usage: copy file[+file...] newname\n"); return; }
    UINTN len = 0; char *p = src;
    for (;;) {
        char *plus = p; while (*plus && *plus != '+') plus++;
        char part[24]; int pl = (int)(plus - p); if (pl > 23) pl = 23;
        for (int i = 0; i < pl; i++) part[i] = p[i];
        part[pl] = 0;
        File *f = ffind(part);
        if (!f) { msg("File not found - ", part); return; }
        if (len + f->len > FILESZ) { puts_("Result too large\n"); return; }
        for (UINTN i = 0; i < f->len; i++) tmpbuf[len + i] = f->data[i];
        len += f->len;
        if (!*plus) break;
        p = plus + 1;
    }
    File *d = fs_create(dst);
    if (!d) { puts_("Cannot create destination (disk full or bad name)\n"); return; }
    for (UINTN i = 0; i < len; i++) d->data[i] = tmpbuf[i];
    d->len = len; d->data[len] = 0;
    if (!disk_save(d)) puts_("Warning: could not write to disk\n");
    puts_("        1 file(s) copied\n");
}

static void t_ren(const char *args) {
    char a[24], b[24];
    args = token(args, a, 24); token(args, b, 24);
    if (!a[0] || !b[0]) { puts_("Usage: ren oldname newname\n"); return; }
    File *f = ffind(a);
    if (!f) { msg("File not found - ", a); return; }
    if (ffind(b)) { puts_("Duplicate file name\n"); return; }
    File *d = fs_create(b);
    if (!d) { puts_("Cannot create new name\n"); return; }
    for (UINTN i = 0; i < f->len; i++) d->data[i] = f->data[i];
    d->len = f->len; d->data[d->len] = 0;
    disk_save(d); fs_remove(f);
}

static void t_del(const char *args) {
    int total = 0;
    for (;;) {
        char pat[24]; args = token(args, pat, 24);
        if (!pat[0]) break;
        File *list[MAXFILES]; int n = match(pat, list, MAXFILES);
        if (!n) { msg("File not found - ", pat); continue; }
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
        char w[24]; args = token(args, w, 24);
        if (!w[0]) break;
        File *list[MAXFILES]; int n = match(w, list, MAXFILES);
        if (!n) msg("File not found - ", w);
        for (int i = 0; i < n; i++) {
            msg("---------- ", list[i]->name);
            find_in(list[i]->data, list[i]->len, pat, ci, nums, inv, cnt);
        }
    }
}

#define MAXSORT 512
static UINTN s_start[MAXSORT], s_len[MAXSORT];
static int cmp_line(const char *d, int a, int b) {
    UINTN i = 0;
    while (i < s_len[a] && i < s_len[b] && lc(d[s_start[a] + i]) == lc(d[s_start[b] + i])) i++;
    int ca = i < s_len[a] ? lc(d[s_start[a] + i]) : -1, cb = i < s_len[b] ? lc(d[s_start[b] + i]) : -1;
    return ca - cb;
}
static void t_sort(const char *args) {
    int rev = 0; args = skipws(args);
    if (args[0] == '/' && lc(args[1]) == 'r') { rev = 1; args = skipws(args + 2); }
    const char *d; UINTN n; if (!get_input(args, &d, &n)) return;
    int c = 0;
    for (UINTN i = 0; i < n && c < MAXSORT; i = lnext(d, i, n)) { s_start[c] = i; s_len[c] = llen(d, i, n); c++; }
    /* bubble sort on (start,len) pairs; at most 512 lines */
    for (int pass = 0; pass < c; pass++) {
        int swapped = 0;
        for (int i = 0; i + 1 < c; i++) {
            int cmp = cmp_line(d, i, i + 1);
            if (rev ? cmp < 0 : cmp > 0) {
                UINTN ts = s_start[i], tl = s_len[i];
                s_start[i] = s_start[i + 1]; s_len[i] = s_len[i + 1];
                s_start[i + 1] = ts; s_len[i + 1] = tl; swapped = 1;
            }
        }
        if (!swapped) break;
    }
    for (int i = 0; i < c; i++) { outn(d + s_start[i], s_len[i]); putc16('\n'); }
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
        puthex((u32)off, 4); puts_("  ");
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
    char an[24], bn[24];
    args = token(args, an, 24); token(args, bn, 24);
    if (!an[0] || !bn[0]) { puts_("Usage: fc file1 file2\n"); return; }
    File *a = ffind(an), *b = ffind(bn);
    if (!a) { msg("File not found - ", an); return; }
    if (!b) { msg("File not found - ", bn); return; }
    msg("Comparing files ", a->name); /* header line */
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
    if (!*args) { for (int i = 0; i < 16; i++) if (env[i].k[0]) { puts_(env[i].k); putc16('='); puts_(env[i].v); putc16('\n'); } return; }
    char k[16]; int n = 0;
    while (*args && *args != '=' && n < 15) k[n++] = *args++;
    k[n] = 0;
    if (*args != '=') { const char *v = env_get(k); if (v) { puts_(k); putc16('='); puts_(v); putc16('\n'); } else msg("Environment variable not defined: ", k); return; }
    env_set(k, args + 1);
}

static void t_chkdsk(void) {
    int n = 0; u64 bytes = 0;
    for (int i = 0; i < MAXFILES; i++) if (files[i].used) { n++; bytes += files[i].len; }
    puts_(" MiniOS disk status\n\n");
    numw(bytes, 10); puts_(" bytes in "); numw((u64)n, 0); puts_(" file(s)\n");
    numw((u64)(MAXFILES - n), 10); puts_(" file slots free of "); numw(MAXFILES, 0); puts_("\n");
    numw((u64)MAXFILES * FILESZ - bytes, 10); puts_(" bytes of space free (max file size "); numw(FILESZ, 0); puts_(")\n");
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
static void c_ver(const char *a)    { (void)a; puts_("MiniOS [Version 0.4, arm64]\n"); }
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
    scpy(goto_lbl, l, 24); goto_req = 1;
}
static void c_if(const char *args) {
    const char *a = skipws(args); int neg = 0, cond;
    if (lc(a[0]) == 'n' && lc(a[1]) == 'o' && lc(a[2]) == 't' && a[3] == ' ') { neg = 1; a = skipws(a + 3); }
    if (lc(a[0]) == 'e' && lc(a[1]) == 'x' && lc(a[2]) == 'i' && lc(a[3]) == 's' && lc(a[4]) == 't' && a[5] == ' ') {
        char name[24]; a = token(a + 5, name, 24); cond = ffind(name) != NULL;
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
        { "ren",    "Files",    "ren old new",              "rename a file",                             t_ren },
        { "rename", 0, "", "", t_ren },
        { "del",    "Files",    "del <pattern>...",         "delete files (asks when wildcards used)",   t_del },
        { "erase",  0, "", "", t_del },
        { "rm",     0, "", "", t_del },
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
        { "ver",    "System",   "ver",                      "show the MiniOS version",                   c_ver },
        { "date",   "System",   "date",                     "show the current date",                     c_date },
        { 0 }
    };
    cmd_register_all(cmds);
}

/* run one command (no pipes): tokenise, find tool / batch file / builtin */
static void exec_cmd(char *cmdline) {
    const char *s = skipws(cmdline);
    while (*s == '@') s = skipws(s + 1);
    if (!*s) return;
    char cmd[32]; int n = 0;
    while (*s && *s != ' ' && *s != '\t' && !(*s == '/' && n > 0) && n < 31) { cmd[n++] = (char)lc(*s); s++; }
    cmd[n] = 0;
    const char *args = skipws(s);
    if (cmd[0] == ':') return;                         /* batch label */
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
    if (pf) { const Command *r = cmd_find("run"); if (r) { r->fn(pf->name); return; } }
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
static char redirbuf[CAPSZ];

static void run_segment(char *seg) {               /* a command with optional > / >> */
    char *gt = find_unquoted(seg, '>');
    if (!gt) { exec_cmd(seg); return; }
    int app = gt[1] == '>';
    *gt = 0;
    char fname[24]; token(gt + 1 + app, fname, 24);
    if (!fname[0]) { puts_("Missing file name after >\n"); return; }
    UINTN n; run_captured(seg, redirbuf, CAPSZ, &n);
    File *f = fs_create(fname);
    if (!f) { puts_("Cannot create output file\n"); return; }
    if (!app) { f->len = 0; f->data[0] = 0; }
    if (f->len + n > FILESZ) { puts_("Output too large for a file\n"); n = FILESZ - f->len; }
    for (UINTN i = 0; i < n; i++) f->data[f->len + i] = redirbuf[i];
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

/* ------------------------------------------------------------------ batch files */
static char bat_buf[4][FILESZ + 1];
static char bat_args[4][128];

static void run_batch(File *f, const char *args) {
    if (bat_depth >= 4) { puts_("Batch files nested too deeply\n"); return; }
    int d = bat_depth;
    char *b = bat_buf[d];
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
    bat_depth--; batch_abort = 0;
    for (int i = 0; i < 10; i++) bargv[i] = saved[i];
}
