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
static int scmp(const char *a, const char *b) { while (*a && *a == *b) a++, b++; return (u8)*a - (u8)*b; }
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

/* ---------- file list ---------- */
static int idx[MAXFILES], nfiles;

static void rebuild(void) {
    nfiles = 0;
    for (int i = 0; i < MAXFILES; i++) if (files[i].used) {
        int j = nfiles++;
        while (j > 0 && scmp(files[idx[j - 1]].name, files[i].name) > 0) { idx[j] = idx[j - 1]; j--; }
        idx[j] = i;
    }
}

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

static char msg[80];

static void draw_all(File *cur, int sel, int top) {
    int lw = cols / 2, rw = cols - lw, nvis = rows - 4;
    char buf[256], title[48] = "Quick view";
    if (cur) { scpy(title, "View: ", 48); scpy(title + 6, cur->name, 40); }
    frame(0, 0, lw, 1, "Files");
    frame(lw, 0, rw, 1, title);
    int inner = lw - 2;
    for (int r = 0; r < nvis; r++) {
        int i = top + r, n = 0;
        if (i < nfiles) {
            File *f = &files[idx[i]];
            for (int k = 0; k < inner && k < 255; k++) buf[k] = ' ';
            scpy(buf + 1, f->name, 24); buf[1 + slen(f->name)] = ' ';
            char num[24]; int nl = fmt(num, f->len);
            int at = inner - 1 - nl; if (at < 26) at = 26;
            for (int k = 0; k < nl; k++) buf[at + k] = num[k];
            n = at + nl; if (n > 255) n = 255;
        }
        prow(0, 1 + r, lw, buf, n, i < nfiles && i == sel);
    }
    const char *p = cur ? cur->data : 0, *end = cur ? cur->data + cur->len : 0;
    for (int r = 0; r < nvis; r++) {
        int n = 0;
        if (p && p < end) {
            n = line_len(p, end); if (n > rw - 2) n = rw - 2;
            prow(lw, 1 + r, rw, p, n, 0);
            while (p < end && *p != '\n') p++;
            p++;
        } else prow(lw, 1 + r, rw, "", 0, 0);
    }
    frame(0, rows - 3, lw, 0, 0);
    frame(lw, rows - 3, rw, 0, 0);

    /* status line */
    if (msg[0]) line(0, rows - 2, cols - 1, A_MSG, msg);
    else {
        char s[120]; int k = 0;
        if (cur) { scpy(s, cur->name, 30); k = slen(s); s[k++] = ' '; s[k++] = ' '; k += fmt(s + k, cur->len); scpy(s + k, " bytes", 8); }
        else scpy(s, "(no files - press F7 to create one)", 120);
        line(0, rows - 2, cols - 1, A_STAT, s);
    }

    /* function key bar */
    static const char *fl[10] = {"Help", "", "View", "Edit", "Copy", "RenMov", "NewFile", "Delete", "Run", "Quit"};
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
            for (int i = 0; i < elen; i++) f->data[i] = eb[i];
            f->len = (UINTN)elen; f->data[elen] = 0;
            scpy(em, disk_save(f) ? "[saved]" : "[DISK WRITE FAILED]", 40); mod = 0;
        } else if (sc == K_ESC) {
            if (!mod) break;
            line(0, rows - 1, cols - 1, A_PROMPT, "Save changes? y = save, n = discard, Esc = keep editing");
            u16 s2; CHAR16 c2 = os_readkey(&s2);
            if (c2 == 'y' || c2 == 'Y') {
                for (int i = 0; i < elen; i++) f->data[i] = eb[i];
                f->len = (UINTN)elen; f->data[elen] = 0; disk_save(f); break;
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
        "  Up/Down PgUp/PgDn Home/End   move the selection bar",
        "  Enter                        run a .c file, view anything else",
        "  F3  (v)  View    full-screen viewer (Esc closes)",
        "  F4  (e)  Edit    full-screen editor: F2 saves, Esc exits",
        "  F5  (c)  Copy    copy the file under a new name",
        "  F6  (r)  RenMov  rename the file",
        "  F7  (n)  NewFile create a file and open it in the editor",
        "  F8  (d)  Delete  delete the file (asks first)",
        "  F9  (x)  Run     compile and run a C program",
        "  F10 (q)  Quit    back to the shell (Esc also quits)",
        "",
        "  Letters in () work as shortcuts - handy when F-keys need the Fn key.",
        "  All changes are written to the disk immediately.",
        "  The disk is flat: it has files but no sub-directories yet.",
        "",
        "  Press any key to return.",
    };
    for (int i = 0; i < (int)(sizeof t / sizeof t[0]) && i + 1 < rows - 1; i++) line(0, 1 + i, cols - 1, 0x07, t[i]);
    u16 sc; os_readkey(&sc);
    os_clear();
}

/* ---------- main loop ---------- */
void nc_main(void) {
    os_size(&cols, &rows);
    if (cols > 200) cols = 200;
    if (cols < 60 || rows < 12) { puts_("screen too small for nc (need 60x12)\n"); return; }
    int sel = 0, top = 0;
    char want[24] = "";
    msg[0] = 0;
    os_cursor(0); os_clear();
    for (;;) {
        rebuild();
        if (want[0]) { for (int i = 0; i < nfiles; i++) if (!scmp(files[idx[i]].name, want)) sel = i; want[0] = 0; }
        int nvis = rows - 4;
        if (sel >= nfiles) sel = nfiles - 1;
        if (sel < 0) sel = 0;
        if (sel < top) top = sel;
        if (sel >= top + nvis) top = sel - nvis + 1;
        File *cur = nfiles ? &files[idx[sel]] : 0;
        draw_all(cur, sel, top);
        msg[0] = 0;

        u16 sc; CHAR16 c = os_readkey(&sc);
        int act = 0;
        if (sc == K_UP) sel--; else if (sc == K_DOWN) sel++;
        else if (sc == K_PGUP) sel -= nvis; else if (sc == K_PGDN) sel += nvis;
        else if (sc == K_HOME) sel = 0; else if (sc == K_END) sel = nfiles - 1;
        else if (sc == K_F1) act = 'h'; else if (sc == K_F3) act = 'v'; else if (sc == K_F4) act = 'e';
        else if (sc == K_F5) act = 'c'; else if (sc == K_F6) act = 'r'; else if (sc == K_F7) act = 'n';
        else if (sc == K_F8) act = 'd'; else if (sc == K_F9) act = 'x';
        else if (sc == K_F10 || sc == K_ESC) act = 'q';
        else if (c == 13) act = cur && ends_c(cur->name) ? 'x' : 'v';
        else if (c >= 'A' && c <= 'Z') act = c + 32;
        else if (c >= 'a' && c <= 'z') act = c;

        if (act == 'q') break;
        if (act == 'h') { help(); continue; }
        if (act == 'n') {
            char nm[24] = "";
            if (prompt("New file name: ", nm, 24)) {
                File *f = fs_create(nm);
                if (!f) scpy(msg, "cannot create file (disk full or name too long)", 80);
                else { disk_save(f); scpy(want, nm, 24); edit(f); }
            }
            continue;
        }
        if (!cur) continue;
        if (act == 'v') view(cur);
        else if (act == 'e') edit(cur);
        else if (act == 'x') run_file(cur);
        else if (act == 'd') {
            char q[60]; scpy(q, "Delete ", 10); scpy(q + 7, cur->name, 30);
            if (confirm(q)) { scpy(msg, "deleted ", 10); scpy(msg + 8, cur->name, 30); fs_remove(cur); }
        } else if (act == 'c' || act == 'r') {
            char nm[24]; scpy(nm, cur->name, 24);
            if (prompt(act == 'c' ? "Copy to: " : "Rename to: ", nm, 24)) {
                if (!scmp(nm, cur->name)) scpy(msg, "same name - nothing done", 80);
                else if (fs_find(nm)) scpy(msg, "a file with that name already exists", 80);
                else {
                    File *d = fs_create(nm);
                    if (!d) scpy(msg, "cannot create file (disk full or name too long)", 80);
                    else {
                        for (UINTN i = 0; i < cur->len; i++) d->data[i] = cur->data[i];
                        d->len = cur->len; d->data[d->len] = 0;
                        if (!disk_save(d)) scpy(msg, "warning: could not write to disk", 80);
                        else scpy(msg, act == 'c' ? "copied" : "renamed", 80);
                        if (act == 'r') fs_remove(cur);
                        scpy(want, nm, 24);
                    }
                }
            }
        }
    }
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
