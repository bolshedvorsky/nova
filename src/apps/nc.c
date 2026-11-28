/*
 * MiniOS Commander (nc) - a Norton-Commander-style file manager.
 *
 *   left panel : files on disk          right panel : quick view of the selected file
 *   F3 view  F4 edit  F5 copy  F6 rename  F7 new  F8 delete  F9 run  F10 quit
 *   (letters v e c r n d x q also work, for keyboards where F-keys need Fn)
 */
#include "os.h"
#include "fs.h"
#include "cc.h"
#include "nc.h"
#include "cmd.h"

#define A_PANEL 0x1B   /* light cyan on blue  */
#define A_SEL   0x30   /* black on cyan       */
#define A_BAR   0x30
#define A_NUM   0x07
#define A_TEXT  0x1F   /* white on blue       */
#define A_HEAD  0x30
#define A_PROMPT 0x70
#define A_MSG   0x0E
#define A_STAT  0x07

enum { K_UP = 1, K_DOWN = 2, K_RIGHT = 3, K_LEFT = 4, K_HOME = 5, K_END = 6, K_DEL = 8,
       K_PGUP = 9, K_PGDN = 10, K_F1 = 11, K_F2, K_F3, K_F4, K_F5, K_F6, K_F7, K_F8, K_F9, K_F10 = 20,
       K_ESC = 0x17 };

static int cols, rows;
static CHAR16 lb[256];

/* ---------- small helpers ---------- */
static int slen(const char *s) { int n = 0; while (s[n]) n++; return n; }
static int lowc(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
static int scmp(const char *a, const char *b) { while (*a && lowc(*a) == lowc(*b)) a++, b++; return lowc((u8)*a) - lowc((u8)*b); }   /* names are case-insensitive, like the disk */
static int sexact(const char *a, const char *b) { while (*a && *a == *b) a++, b++; return *a == *b; }
static void scpy(char *d, const char *s, int max) { int i = 0; while (s[i] && i < max - 1) { d[i] = s[i]; i++; } d[i] = 0; }
static int fmt(char *b, u64 n) {
    char t[24]; int i = 0, k = 0;
    do { t[i++] = '0' + n % 10; n /= 10; } while (n);
    while (i) b[k++] = t[--i];
    b[k] = 0; return k;
}
static CHAR16 vis(u8 c) { return (c >= 32 && c < 127) ? c : (c == '\t' ? ' ' : '.'); }

/* draw exactly w cells at (x,y): first n chars of s, padded with spaces */
static void linen(int x, int y, int w, UINTN attr, const char *s, int n) {
    if (w > 250) w = 250;
    if (w <= 0) return;
    for (int i = 0; i < w; i++) lb[i] = i < n ? vis((u8)s[i]) : ' ';
    lb[w] = 0;
    os_goto(x, y); os_color(attr); os_draw(lb);
}
static void line(int x, int y, int w, UINTN attr, const char *s) { linen(x, y, w, attr, s, slen(s)); }

/* ---------- panel drawing ---------- */
static void frame(int x, int y, int w, int top, const char *title) {
    if (w > 250) w = 250;
    lb[0] = top ? 0x2554 : 0x255A;
    for (int i = 1; i < w - 1; i++) lb[i] = 0x2550;
    lb[w - 1] = top ? 0x2557 : 0x255D;
    lb[w] = 0;
    if (title) {
        int i = 2; lb[i++] = ' ';
        for (int k = 0; title[k] && i < w - 3; k++) lb[i++] = vis((u8)title[k]);
        lb[i] = ' ';
    }
    os_goto(x, y); os_color(A_PANEL); os_draw(lb);
}

static void prow(int x, int y, int w, const char *s, int n, int hl) {
    if (w > 250) w = 250;
    lb[0] = 0x2551;
    for (int i = 1; i < w - 1; i++) lb[i] = (i - 1 < n) ? vis((u8)s[i - 1]) : ' ';
    lb[w - 1] = 0x2551; lb[w] = 0;
    os_goto(x, y); os_color(A_PANEL); os_draw(lb);
    if (hl) {
        lb[w - 1] = 0;
        os_goto(x + 1, y); os_color(A_SEL); os_draw(lb + 1);
    }
}

/* ---------- panels ---------- */
typedef struct { File *f; int up; } Ent;              /* up = the ".." entry */
typedef struct { char cwd[PATHMAX]; int sel, top, quick, n; Ent e[MAXFILES + 1]; } Panel;
static Panel P[2];
static int act;                                       /* active panel */

static int ends_c(const char *n) { int l = slen(n); return l > 2 && n[l - 2] == '.' && n[l - 1] == 'c'; }

static const char *line_at(const char *d, int len, int ln) {
    const char *p = d, *e = d + len;
    while (ln > 0 && p < e) { if (*p++ == '\n') ln--; }
    return p;
}
static int line_len(const char *p, const char *end) {
    int n = 0;
    while (p + n < end && p[n] != '\n') n++;
    if (n && p[n - 1] == '\r') n--;
    return n;
}

static void parent_of(const char *path, char *out) {
    int n = slen(path);
    while (n > 0 && path[n - 1] != '/') n--;
    if (n > 0) n--;
    for (int i = 0; i < n; i++) out[i] = path[i];
    out[n] = 0;
}

/* rebuild a panel's entry list: ".." first, then directories, then files, each sorted by name */
static void build(Panel *p) {
    while (p->cwd[0] && !(fs_find_abs(p->cwd) && fs_find_abs(p->cwd)->isdir)) parent_of(p->cwd, p->cwd);   /* dir vanished */
    p->n = 0;
    if (p->cwd[0]) { p->e[p->n].f = 0; p->e[p->n].up = 1; p->n++; }
    for (int pass = 0; pass < 2; pass++) {
        int start = p->n;
        for (int i = 0; i < MAXFILES; i++) {
            File *f = &files[i];
            if (!f->used || f->isdir != (pass == 0) || !fs_parent_is(f, p->cwd)) continue;
            int j = p->n++;
            while (j > start && scmp(fs_base(p->e[j - 1].f->name), fs_base(f->name)) > 0) { p->e[j] = p->e[j - 1]; j--; }
            p->e[j].f = f; p->e[j].up = 0;
        }
    }
    if (p->sel >= p->n) p->sel = p->n - 1;
    if (p->sel < 0) p->sel = 0;
}

static Ent *cur_ent(Panel *p) { return p->n ? &p->e[p->sel] : 0; }
static File *cur_file(Panel *p) { Ent *e = cur_ent(p); return e && !e->up ? e->f : 0; }

static char msg[80];

static void draw_list(Panel *p, int pi, int x, int w, int nvis) {
    char buf[256]; int inner = w - 2;
    for (int r = 0; r < nvis; r++) {
        int i = p->top + r, n = 0;
        if (i < p->n) {
            Ent *e = &p->e[i];
            for (int k = 0; k < inner && k < 255; k++) buf[k] = ' ';
            const char *nm = e->up ? ".." : fs_base(e->f->name);
            const char *right = e->up ? "<UP-DIR>" : (e->f->isdir ? "<DIR>" : 0);
            char num[24]; int rl;
            if (right) rl = slen(right); else rl = fmt(num, e->f->len);
            int at = inner - 1 - rl; if (at < 14) at = 14;
            scpy(buf + 1, nm, at - 2); buf[1 + slen(nm) > at - 1 ? at - 1 : 1 + slen(nm)] = ' ';
            for (int k = 0; k < rl; k++) buf[at + k] = right ? right[k] : num[k];
            n = at + rl; if (n > 255) n = 255;
        }
        prow(x, 1 + r, w, buf, n, pi == act && i == p->sel && i < p->n);
    }
}

static void draw_quick(File *cur, int x, int w, int nvis) {
    const char *p = cur && !cur->isdir ? cur->data : 0, *end = cur ? cur->data + cur->len : 0;
    for (int r = 0; r < nvis; r++) {
        if (p && p < end) {
            int n = line_len(p, end); if (n > w - 2) n = w - 2;
            prow(x, 1 + r, w, p, n, 0);
            while (p < end && *p != '\n') p++;
            p++;
        } else if (r == 0 && cur && cur->isdir) prow(x, 1 + r, w, " (directory)", 12, 0);
        else prow(x, 1 + r, w, "", 0, 0);
    }
}

static void draw_all(void) {
    int lw = cols / 2, rw = cols - lw, nvis = rows - 4;
    for (int pi = 0; pi < 2; pi++) {
        Panel *p = &P[pi];
        int x = pi ? lw : 0, w = pi ? rw : lw;
        char title[PATHMAX + 12];
        if (p->quick) {
            File *q = cur_file(&P[1 - pi]);
            scpy(title, "View: ", 8); if (q) scpy(title + 6, fs_base(q->name), 40);
            frame(x, 0, w, 1, title);
            draw_quick(q, x, w, nvis);
        } else {
            title[0] = '/'; scpy(title + 1, p->cwd, PATHMAX);
            frame(x, 0, w, 1, title);
            draw_list(p, pi, x, w, nvis);
        }
        frame(x, rows - 3, w, 0, 0);
    }
    /* status line */
    Ent *ce = cur_ent(&P[act]);
    if (msg[0]) line(0, rows - 2, cols - 1, A_MSG, msg);
    else {
        char s[120]; int k = 0;
        if (ce && !ce->up) {
            scpy(s, fs_base(ce->f->name), 40); k = slen(s); s[k++] = ' '; s[k++] = ' ';
            if (ce->f->isdir) scpy(s + k, "<DIR>", 8); else { k += fmt(s + k, ce->f->len); scpy(s + k, " bytes", 8); }
        } else scpy(s, ce ? "up one directory" : "(empty)", 120);
        line(0, rows - 2, cols - 1, A_STAT, s);
    }
    static const char *fl[10] = {"Help", "NewFile", "View", "Edit", "Copy", "RenMov", "MkDir", "Delete", "Run", "Quit"};
    int sw = cols / 10;
    for (int i = 0; i < 10; i++) {
        int x = i * sw, w = (i == 9) ? cols - 1 - x : sw;
        char d[3]; int dl = fmt(d, i + 1);
        linen(x, rows - 1, dl, A_NUM, d, dl);
        linen(x + dl, rows - 1, w - dl, A_BAR, fl[i], slen(fl[i]));
    }
}

/* ---------- bottom-line dialogs ---------- */
static int prompt(const char *label, char *buf, int max) {
    int len = slen(buf);
    for (;;) {
        char t[160]; scpy(t, label, 60); int k = slen(t);
        scpy(t + k, buf, 90); k = slen(t); t[k] = '_'; t[k + 1] = 0;
        line(0, rows - 2, cols - 1, A_PROMPT, t);
        u16 sc; CHAR16 c = os_readkey(&sc);
        if (sc == K_ESC) return 0;
        if (c == 13) { if (len) return 1; continue; }
        if (c == 8) { if (len) buf[--len] = 0; continue; }
        if (c > 32 && c < 127 && len < max - 1 && c != '/' && c != '\\' && c != ':' && c != '*' && c != '?'
            && c != '"' && c != '<' && c != '>' && c != '|') { buf[len++] = (char)c; buf[len] = 0; }
    }
}

static int confirm(const char *q) {
    char t[100]; scpy(t, q, 90); int k = slen(t); scpy(t + k, " (y/n)", 8);
    line(0, rows - 2, cols - 1, A_PROMPT, t);
    u16 sc; CHAR16 c = os_readkey(&sc);
    return c == 'y' || c == 'Y';
}

/* ---------- full-screen viewer ---------- */
static void view(File *f) {
    int top = 0, nl = 0, nrows = rows - 2;
    for (UINTN i = 0; i < f->len; i++) if (f->data[i] == '\n') nl++;
    if (f->len && f->data[f->len - 1] != '\n') nl++;
    os_clear();
    for (;;) {
        char h[100]; int k;
        scpy(h, "  View: ", 12); scpy(h + 8, f->name, 30); k = slen(h);
        scpy(h + k, "   line ", 10); k = slen(h); k += fmt(h + k, top + 1); h[k++] = '/'; fmt(h + k, nl);
        line(0, 0, cols, A_HEAD, h);
        const char *end = f->data + f->len, *p = line_at(f->data, f->len, top);
        for (int r = 0; r < nrows; r++) {
            if (p < end) {
                int n = line_len(p, end); linen(0, 1 + r, cols, A_TEXT, p, n);
                while (p < end && *p != '\n') p++;
                p++;
            } else line(0, 1 + r, cols, A_TEXT, "");
        }
        line(0, rows - 1, cols - 1, A_BAR, " Up/Down/PgUp/PgDn/Home/End scroll    Esc, F3 or F10 closes");
        u16 sc; CHAR16 c = os_readkey(&sc);
        int maxtop = nl > nrows ? nl - nrows : 0;
        if (sc == K_ESC || sc == K_F3 || sc == K_F10 || c == 'q') break;
        if (sc == K_UP) top--; else if (sc == K_DOWN) top++;
        else if (sc == K_PGUP) top -= nrows - 1; else if (sc == K_PGDN) top += nrows - 1;
        else if (sc == K_HOME) top = 0; else if (sc == K_END) top = maxtop;
        if (top > maxtop) top = maxtop;
        if (top < 0) top = 0;
    }
    os_clear();
}

/* ---------- full-screen editor ---------- */
static char eb[FILESZ + 1];
static int elen;

static void edit(File *f) {
    int cur = 0, top = 0, mod = 0, nrows = rows - 2;
    char em[40] = "";
    elen = (int)f->len;
    for (int i = 0; i < elen; i++) eb[i] = f->data[i];
    os_clear();
    for (;;) {
        int ln = 0, ls = 0;
        for (int i = 0; i < cur; i++) if (eb[i] == '\n') { ln++; ls = i + 1; }
        int col = cur - ls;
        if (ln < top) top = ln;
        if (ln >= top + nrows) top = ln - nrows + 1;
        int hs = col >= cols - 1 ? col - (cols - 2) : 0;

        char h[100]; int k;
        scpy(h, "  Edit: ", 12); scpy(h + 8, f->name, 30); k = slen(h);
        if (mod) { scpy(h + k, " [modified]", 14); k = slen(h); }
        scpy(h + k, "   Ln ", 8); k = slen(h); k += fmt(h + k, ln + 1);
        scpy(h + k, ", Col ", 8); k = slen(h); fmt(h + k, col + 1);
        line(0, 0, cols, A_HEAD, h);

        const char *p = line_at(eb, elen, top), *end = eb + elen;
        for (int r = 0; r < nrows; r++) {
            if (p <= end) {
                int n = 0; while (p + n < end && p[n] != '\n') n++;
                int dn = n > hs ? n - hs : 0;
                linen(0, 1 + r, cols, A_TEXT, p + (n > hs ? hs : n), dn);
                p += n; if (p < end) p++; else p = end + 1;
            } else line(0, 1 + r, cols, A_TEXT, "");
        }
        char ft[100] = " F2 Save   Esc Exit   arrows/Home/End/PgUp/PgDn move   ";
        scpy(ft + slen(ft), em, 40);
        line(0, rows - 1, cols - 1, A_BAR, ft);
        os_goto(col - hs, 1 + ln - top); os_cursor(1);
        em[0] = 0;

        u16 sc; CHAR16 c = os_readkey(&sc);
        if (sc == K_F2) {
            if (!fs_reserve(f, (UINTN)elen)) scpy(em, "[OUT OF MEMORY]", 40);
            else {
                for (int i = 0; i < elen; i++) f->data[i] = eb[i];
                f->len = (UINTN)elen; f->data[elen] = 0;
                scpy(em, disk_save(f) ? "[saved]" : "[DISK WRITE FAILED]", 40); mod = 0;
            }
        } else if (sc == K_ESC) {
            if (!mod) break;
            line(0, rows - 1, cols - 1, A_PROMPT, "Save changes? y = save, n = discard, Esc = keep editing");
            u16 s2; CHAR16 c2 = os_readkey(&s2);
            if (c2 == 'y' || c2 == 'Y') {
                if (fs_reserve(f, (UINTN)elen)) {
                    for (int i = 0; i < elen; i++) f->data[i] = eb[i];
                    f->len = (UINTN)elen; f->data[elen] = 0; disk_save(f); break;
                }
            }
            if (c2 == 'n' || c2 == 'N') break;
        } else if (sc == K_LEFT) { if (cur > 0) cur--; }
        else if (sc == K_RIGHT) { if (cur < elen) cur++; }
        else if (sc == K_HOME) cur = ls;
        else if (sc == K_END) { while (cur < elen && eb[cur] != '\n') cur++; }
        else if (sc == K_UP || sc == K_PGUP) {
            for (int rep = sc == K_PGUP ? nrows - 1 : 1; rep > 0; rep--) {
                int l2 = 0, s2 = 0, cc;
                for (int i = 0; i < cur; i++) if (eb[i] == '\n') { l2++; s2 = i + 1; }
                if (l2 == 0) break;
                cc = cur - s2;
                int ps = s2 - 1; while (ps > 0 && eb[ps - 1] != '\n') ps--;
                int plen = s2 - 1 - ps;
                cur = ps + (cc < plen ? cc : plen);
            }
        } else if (sc == K_DOWN || sc == K_PGDN) {
            for (int rep = sc == K_PGDN ? nrows - 1 : 1; rep > 0; rep--) {
                int s2 = 0, e = cur;
                for (int i = 0; i < cur; i++) if (eb[i] == '\n') s2 = i + 1;
                int cc = cur - s2;
                while (e < elen && eb[e] != '\n') e++;
                if (e >= elen) break;
                int ns = e + 1, ne = ns; while (ne < elen && eb[ne] != '\n') ne++;
                cur = ns + (cc < ne - ns ? cc : ne - ns);
            }
        } else if (sc == K_DEL) {
            if (cur < elen) { for (int i = cur; i < elen - 1; i++) eb[i] = eb[i + 1]; elen--; mod = 1; }
        } else if (c == 8) {
            if (cur > 0) { for (int i = cur - 1; i < elen - 1; i++) eb[i] = eb[i + 1]; elen--; cur--; mod = 1; }
        } else if (c == 13 || c == 9 || (c >= 32 && c < 127)) {
            int n = c == 9 ? 4 : 1;
            if (elen + n > FILESZ) { scpy(em, "[file full]", 40); continue; }
            for (int i = elen - 1; i >= cur; i--) eb[i + n] = eb[i];
            for (int i = 0; i < n; i++) eb[cur + i] = c == 13 ? '\n' : c == 9 ? ' ' : (char)c;
            elen += n; cur += n; mod = 1;
        }
    }
    os_cursor(0);
    os_clear();
}

/* ---------- other screens ---------- */
static void run_file(File *f) {
    os_clear(); os_goto(0, 0); os_color(0x0F); os_cursor(1);
    puts_("Running "); puts_(f->name); puts_("  (Ctrl-C / Esc stops)\n\n");
    if (cc_compile(f->data) == 0) {
        long long r = cc_run();
        os_color(A_MSG); puts_("\n[exit "); if (r < 0) { putc16('-'); r = -r; } putnum((u64)r); puts_("]\n");
    }
    os_reset_color(); puts_("\nPress any key to return to the commander...");
    u16 sc; os_readkey(&sc);
    os_cursor(0); os_clear();
}

static void help(void) {
    os_clear(); os_cursor(0);
    line(0, 0, cols, A_HEAD, "  MiniOS Commander - help");
    static const char *t[] = {
        "",
        "  Up/Down PgUp/PgDn Home/End   move the selection bar;  Tab switches panel",
        "  Enter / Backspace            open a directory / go up one level",
        "  p                            show a preview of the selected file in the other panel",
        "  Enter                        run a .c file, view anything else",
        "  F3  (v)  View    full-screen viewer (Esc closes)",
        "  F4  (e)  Edit    full-screen editor: F2 saves, Esc exits",
        "  F2  (n)  NewFile create a file in this panel's directory and edit it",
        "  F5  (c)  Copy    copy file or directory to the other panel's directory (or type a path)",
        "  F6  (r)  RenMov  move or rename (directories too)",
        "  F7  (m)  MkDir   create a directory",
        "  F8  (d)  Delete  delete a file or an empty directory (asks first)",
        "  F9  (x)  Run     compile and run a C program",
        "  F10 (q)  Quit    back to the shell (Esc also quits)",
        "",
        "  Letters in () work as shortcuts - handy when F-keys need the Fn key.",
        "  All changes are written to the disk immediately.",
        "",
        "  Press any key to return.",
    };
    for (int i = 0; i < (int)(sizeof t / sizeof t[0]) && i + 1 < rows - 1; i++) line(0, 1 + i, cols - 1, 0x07, t[i]);
    u16 sc; os_readkey(&sc);
    os_clear();
}

/* ---------- main loop ---------- */
static void join_path(const char *dir, const char *name, char *out) {
    int n = slen(dir);
    scpy(out, dir, PATHMAX);
    if (n) out[n++] = '/';
    scpy(out + n, name, PATHMAX - n);
}

/* ask for a destination (prefilled with the other panel's directory) and work out the final path */
static int ask_dest(const char *label, const char *srcabs, char *dstabs) {
    char in[PATHMAX]; in[0] = '/'; scpy(in + 1, P[1 - act].cwd, PATHMAX - 1);
    if (!prompt(label, in, PATHMAX)) return 0;
    char r[PATHMAX];
    if (!fs_resolve(in, r)) { scpy(msg, "invalid path", 80); return 0; }
    File *d = fs_find_abs(r);
    if (!r[0] || (d && d->isdir)) join_path(r, fs_base(srcabs), dstabs); else scpy(dstabs, r, PATHMAX);
    return 1;
}

static void go_up(Panel *p, char *left) {
    scpy(left, fs_base(p->cwd), PATHMAX);
    parent_of(p->cwd, p->cwd);
}

void nc_main(void) {
    os_size(&cols, &rows);
    if (cols > 200) cols = 200;
    if (cols < 60 || rows < 12) { puts_("screen too small for nc (need 60x12)\n"); return; }
    char saved[PATHMAX]; scpy(saved, fs_cwd(), PATHMAX);
    for (int i = 0; i < 2; i++) { scpy(P[i].cwd, saved, PATHMAX); P[i].sel = P[i].top = P[i].quick = 0; }
    act = 0;
    char want[PATHMAX] = "";
    msg[0] = 0;
    os_cursor(0); os_clear();
    for (;;) {
        int nvis = rows - 4;
        for (int i = 0; i < 2; i++) {
            build(&P[i]);
            if (i == act && want[0]) { for (int k = 0; k < P[i].n; k++) if (!P[i].e[k].up && !scmp(fs_base(P[i].e[k].f->name), want)) P[i].sel = k; want[0] = 0; }
            if (P[i].sel < P[i].top) P[i].top = P[i].sel;
            if (P[i].sel >= P[i].top + nvis) P[i].top = P[i].sel - nvis + 1;
        }
        Panel *pa = &P[act];
        fs_setcwd_abs(pa->cwd);                    /* names typed in dialogs are relative to the active panel */
        draw_all();
        msg[0] = 0;
        Ent *ce = cur_ent(pa); File *cur = cur_file(pa);

        u16 sc; CHAR16 c = os_readkey(&sc);
        int a = 0;
        if (sc == K_UP) pa->sel--; else if (sc == K_DOWN) pa->sel++;
        else if (sc == K_PGUP) pa->sel -= nvis; else if (sc == K_PGDN) pa->sel += nvis;
        else if (sc == K_HOME) pa->sel = 0; else if (sc == K_END) pa->sel = pa->n - 1;
        else if (c == 9) act ^= 1;                                  /* Tab: switch panel */
        else if (c == 8) { if (pa->cwd[0]) { go_up(pa, want); pa->sel = pa->top = 0; } }
        else if (sc == K_F1) a = 'h'; else if (sc == K_F2) a = 'n'; else if (sc == K_F3) a = 'v'; else if (sc == K_F4) a = 'e';
        else if (sc == K_F5) a = 'c'; else if (sc == K_F6) a = 'r'; else if (sc == K_F7) a = 'm'; else if (sc == K_F8) a = 'd';
        else if (sc == K_F9) a = 'x'; else if (sc == K_F10 || sc == K_ESC) a = 'q';
        else if (c == 13) {
            if (ce && ce->up) { go_up(pa, want); pa->sel = pa->top = 0; }
            else if (cur && cur->isdir) { scpy(pa->cwd, cur->name, PATHMAX); pa->sel = pa->top = 0; }
            else a = cur && ends_c(cur->name) ? 'x' : 'v';
        }
        else if (c >= 'A' && c <= 'Z') a = c + 32;
        else if (c >= 'a' && c <= 'z') a = c;

        if (a == 'q') break;
        if (a == 'h') { help(); continue; }
        if (a == 'p') { P[1 - act].quick ^= 1; continue; }
        if (a == 'n') {
            char nm[PATHMAX] = "";
            if (prompt("New file name: ", nm, PATHMAX)) {
                File *f = fs_create(nm);
                if (!f) scpy(msg, "cannot create file (bad name or disk full)", 80);
                else { disk_save(f); scpy(want, fs_base(f->name), PATHMAX); edit(f); }
            }
            continue;
        }
        if (a == 'm') {
            char nm[PATHMAX] = "";
            if (prompt("Make directory: ", nm, PATHMAX)) {
                File *d = fs_mkdir(nm);
                if (!d) scpy(msg, "cannot create directory (exists, bad name or disk full)", 80);
                else scpy(want, fs_base(d->name), PATHMAX);
            }
            continue;
        }
        if (!cur) continue;
        if (a == 'v' || a == 'e' || a == 'x') {
            if (cur->isdir) { scpy(msg, "that is a directory - press Enter to open it", 80); continue; }
            if (a == 'v') view(cur); else if (a == 'e') edit(cur); else run_file(cur);
        }
        else if (a == 'd') {
            char q[PATHMAX + 12]; scpy(q, cur->isdir ? "Delete directory " : "Delete ", 20); scpy(q + slen(q), fs_base(cur->name), 40);
            if (confirm(q)) {
                char nm[PATHMAX]; scpy(nm, fs_base(cur->name), PATHMAX);
                if (cur->isdir) { if (fs_rmdir(cur)) { scpy(msg, "deleted ", 10); scpy(msg + 8, nm, 40); } else scpy(msg, "directory is not empty", 80); }
                else { fs_remove(cur); scpy(msg, "deleted ", 10); scpy(msg + 8, nm, 40); }
            }
        } else if (a == 'c' || a == 'r') {
            char src[PATHMAX], dst[PATHMAX]; scpy(src, cur->name, PATHMAX);
            if (ask_dest(a == 'c' ? "Copy to: " : "Move/rename to: ", src, dst)) {
                if (sexact(src, dst)) scpy(msg, "same name - nothing done", 80);
                else if (fs_find_abs(dst) && fs_find_abs(dst) != fs_find_abs(src)) scpy(msg, "destination already exists", 80);
                else if (!(a == 'c' ? fs_copy(src, dst) : fs_move(src, dst))) scpy(msg, "failed (bad destination, or a directory into itself)", 80);
                else { scpy(msg, a == 'c' ? "copied" : "moved", 80); if (a == 'r') scpy(want, fs_base(dst), PATHMAX); }
            }
        }
    }
    fs_setcwd_abs(saved);
    os_reset_color(); os_cursor(1); os_clear();
}

static void c_nc(const char *a) { (void)a; nc_main(); }
void nc_init(void) {
    static const Command cmds[] = {
        { "nc", "Files", "nc", "full-screen file manager (MiniOS Commander)", c_nc },
        { 0 }
    };
    cmd_register_all(cmds);
}
