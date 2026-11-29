/*
 * Nova text editors - full screen, standalone programs /apps/edit.efi and /apps/nano.efi (also started by nc with F4).
 * The files are read and written through the C library's POSIX calls (open/read/write/stat); the screen and the
 * keyboard come from libs/tui.
 *
 * Two key styles share one core (buffer, undo history, search, clipboard):
 *
 *   edit  (blue)   Ctrl-S save   Ctrl-Q quit   Ctrl-F find   Ctrl-N next   Ctrl-G go to line
 *                  Ctrl-K cut line   Ctrl-U paste   Ctrl-L line numbers   F1 help, F2..F8 as the bar shows
 *   nano  (black)  the familiar nano keys: ^G help  ^O write out  ^X exit  ^W where is  ^K cut  ^U paste
 *                  ^C cur pos  ^R read file  ^\ replace  ^_ go to line  ^Y/^V page up/down  and a two-line key bar
 *
 *   both: Ctrl-Z undo, F12 redo, Ctrl-A / Ctrl-E line start / end, arrows, Home, End, PgUp, PgDn, Del, Backspace;
 *   Enter keeps the indentation of the current line; Tab inserts 4 spaces.
 */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#include <nova/log.h>
#include "tui.h"
#include "edit.h"

#define FILESZ  (256 * 1024)   /* max bytes per file (the same limit the old in-kernel store had) */
#define PATHMAX 260

enum { K_UP = TK_UP, K_DOWN = TK_DOWN, K_RIGHT = TK_RIGHT, K_LEFT = TK_LEFT, K_HOME = TK_HOME, K_END = TK_END, K_DEL = TK_DEL,
       K_PGUP = TK_PGUP, K_PGDN = TK_PGDN, K_F1 = TK_F1, K_F2, K_F3, K_F4, K_F5, K_F6, K_F7, K_F8, K_F9, K_F10 = TK_F10,
       K_F11 = TK_F11, K_F12 = TK_F12, K_ESC = TK_ESC };
enum { A_NONE, A_SAVE, A_WRITEOUT, A_QUIT, A_FIND, A_NEXT, A_GOTO, A_CUT, A_PASTE, A_NUMS, A_HELP, A_UNDO, A_REDO,
       A_READ, A_REPLACE, A_CURPOS, A_PGUP, A_PGDN, A_DELCH, A_LEFT, A_RIGHT, A_UP, A_DOWN, A_HOME, A_END, A_REFRESH };

#define C_TEXT 0x1F    /* edit style: white on blue  */
#define C_NUM  0x13
#define C_HEAD 0x30
#define C_BAR  0x30
#define C_KEY  0x07
#define C_ASK  0x70
#define C_INV  0x70    /* nano's inverse video */
#define C_PLAIN 0x0F

#define MAXOPS 4096
#define POOLSZ (192 * 1024)
#define CLIPSZ 16384

static int cols, rows;
static CHAR16 lb[256];

static int slen(const char *s) { int n = 0; while (s[n]) n++; return n; }
static void scpy(char *d, const char *s, int max) { int i = 0; while (s[i] && i < max - 1) { d[i] = s[i]; i++; } d[i] = 0; }
static int lowc(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
static int fmt(char *b, u64 n) {
    char t[24]; int i = 0, k = 0;
    do { t[i++] = '0' + n % 10; n /= 10; } while (i < 23 && n);
    while (i) b[k++] = t[--i];
    b[k] = 0; return k;
}
static int is_ctrl(CHAR16 c, char letter) { return c == (CHAR16)(letter - 'a' + 1); }

/* draw exactly w cells at (x,y): first n chars of s, padded with spaces */
static void put(int x, int y, int w, UINTN attr, const char *s, int n) {
    if (w > 250) w = 250;
    if (w <= 0) return;
    for (int i = 0; i < w; i++) {
        u8 c = (u8)s[i];
        lb[i] = i < n ? (c >= 32 && c < 127 ? c : (c == '\t' ? ' ' : '.')) : ' ';
    }
    lb[w] = 0;
    os_goto(x, y); os_color(attr); os_draw(lb);
}

/* ---------------------------------------------------------------- editor state */
static char fname[PATHMAX];        /* the file being edited, as the user typed it (changes on "write out" to a new name) */
static int  disklen;               /* bytes in that file on the disk (0 for one that does not exist yet) */
static char *b; static int len;    /* the text, NUL terminated */
static int cur, top, nums, nano, modified, ask_row, last_cut;
static char msg[96], find_str[64];
static char clip[CLIPSZ]; static int cliplen;

/* ---------------------------------------------------------------- undo history
 * Every change is logged as an insertion or deletion with the text involved, so undo/redo just replay them
 * backwards/forwards. Typed characters and runs of Delete/Backspace merge into one entry. */
typedef struct { int pos, len, kind, cb, ca, off; } Op;     /* kind 0 = inserted text, 1 = deleted text */
static Op *ops; static char *pool;
static int nops, opn, saved_opn, poolused;

static void hist_add(int kind, int pos, const char *t, int n, int cb, int ca, int merge) {
    if (opn < nops) { nops = opn; poolused = opn ? ops[opn - 1].off + ops[opn - 1].len : 0; }   /* a new edit drops the redo tail */
    if (merge && opn > 0) {
        Op *o = &ops[opn - 1];
        if (kind == 0 && o->kind == 0 && o->pos + o->len == pos && o->len + n <= 64 && poolused + n <= POOLSZ) {
            for (int i = 0; i < n; i++) pool[poolused + i] = t[i];
            poolused += n; o->len += n; o->ca = ca; return;
        }
        if (kind == 1 && o->kind == 1 && o->len + n <= 64 && poolused + n <= POOLSZ) {
            if (o->pos == pos) {                                         /* Delete key: next char goes after */
                for (int i = 0; i < n; i++) pool[o->off + o->len + i] = t[i];
                poolused += n; o->len += n; o->ca = ca; return;
            }
            if (pos + n == o->pos) {                                     /* Backspace: previous char goes in front */
                for (int i = o->len - 1; i >= 0; i--) pool[o->off + n + i] = pool[o->off + i];
                for (int i = 0; i < n; i++) pool[o->off + i] = t[i];
                o->pos = pos; o->len += n; poolused += n; o->ca = ca; return;
            }
        }
    }
    if (n > POOLSZ) { nops = opn = poolused = 0; saved_opn = -1; return; }        /* too big to remember */
    if (nops >= MAXOPS || poolused + n > POOLSZ) { nops = opn = poolused = 0; saved_opn = -1; }   /* history full: start over */
    Op *o = &ops[nops];
    o->pos = pos; o->len = n; o->kind = kind; o->cb = cb; o->ca = ca; o->off = poolused;
    for (int i = 0; i < n; i++) pool[poolused + i] = t[i];
    poolused += n; nops++; opn = nops;
}

static void raw_ins(int pos, const char *t, int n) {
    for (int i = len; i >= pos; i--) b[i + n] = b[i];
    for (int i = 0; i < n; i++) b[pos + i] = t[i];
    len += n;
}
static void raw_del(int pos, int n) {
    for (int i = pos; i <= len - n; i++) b[i] = b[i + n];
    len -= n;
}
static int do_ins(int pos, const char *t, int n, int cb, int merge) {
    if (len + n > FILESZ) { scpy(msg, "File is too big", sizeof msg); return 0; }
    raw_ins(pos, t, n);
    hist_add(0, pos, t, n, cb, pos + n, merge);
    return 1;
}
static void do_del(int pos, int n, int cb, int ca, int merge) {
    hist_add(1, pos, b + pos, n, cb, ca, merge);                    /* log the text before it disappears */
    raw_del(pos, n);
}
static int undo_one(void) {
    if (opn == 0) return 0;
    Op *o = &ops[--opn];
    if (o->kind == 0) raw_del(o->pos, o->len); else raw_ins(o->pos, pool + o->off, o->len);
    cur = o->cb; return 1;
}
static int redo_one(void) {
    if (opn >= nops) return 0;
    Op *o = &ops[opn++];
    if (o->kind == 0) raw_ins(o->pos, pool + o->off, o->len); else raw_del(o->pos, o->len);
    cur = o->ca; return 1;
}

/* ---------------------------------------------------------------- helpers */
static int count_lines(void) {
    int n = 0;
    for (int i = 0; i < len; i++) if (b[i] == '\n') n++;
    if (len && b[len - 1] != '\n') n++;
    return n;
}
static void say(const char *a, int n, const char *z) {            /* "Read 12 lines" style message */
    int k = 0;
    if (a) { scpy(msg, a, 40); k = slen(msg); }
    if (n >= 0) k += fmt(msg + k, (u64)n);
    if (z) scpy(msg + k, z, (int)sizeof msg - k);
}

static int ask(const char *label, char *buf, int max) {            /* one-line input on the prompt row */
    int n = slen(buf);
    for (;;) {
        char t[200]; scpy(t, label, 70); int k = slen(t);
        scpy(t + k, buf, 120); k = slen(t); t[k] = '_'; t[k + 1] = 0;
        put(0, ask_row, cols - 1, nano ? C_INV : C_ASK, t, slen(t));
        u16 sc; CHAR16 c = os_readkey(&sc);
        if (sc == K_ESC || c == 3 || is_ctrl(c, 'c')) return 0;
        if (c == 13) return 1;
        if (c == 8) { if (n) buf[--n] = 0; continue; }
        if (c >= 32 && c < 127 && n < max - 1) { buf[n++] = (char)c; buf[n] = 0; }
    }
}

/* y / n / (a) / cancel on the prompt row. Returns 'y', 'n', 'a' or 0. */
static int yesno(const char *q, int allow_all) {
    put(0, ask_row, cols - 1, nano ? C_INV : C_ASK, q, slen(q));
    for (;;) {
        u16 sc; CHAR16 c = os_readkey(&sc);
        if (c == 'y' || c == 'Y') return 'y';
        if (c == 'n' || c == 'N') return 'n';
        if (allow_all && (c == 'a' || c == 'A')) return 'a';
        if (sc == K_ESC || c == 3) return 0;
    }
}

static int find_pos(const char *pat, int from, int to) {            /* case-insensitive forward search in [from,to) */
    int pl = slen(pat);
    if (!pl) return -1;
    for (int i = from; i + pl <= len && i < to; i++) {
        int j = 0; while (j < pl && lowc(b[i + j]) == lowc(pat[j])) j++;
        if (j == pl) return i;
    }
    return -1;
}

/* ---------------------------------------------------------------- files (POSIX) */
/* Names are case-insensitive on the FAT volume: "Notes.TXT" and "notes.txt" are the same file. */
static int same_name(const char *a, const char *b) {
    while (*a && lowc((u8)*a) == lowc((u8)*b)) a++, b++;
    return lowc((u8)*a) == lowc((u8)*b);
}

/* does the directory a new file would be created in exist? (a bare name goes to the current directory) */
static int parent_ok(const char *path) {
    char d[PATHMAX]; struct stat st;
    scpy(d, path, PATHMAX);
    int n = slen(d);
    while (n > 0 && d[n - 1] != '/' && d[n - 1] != '\\') n--;
    if (n == 0) return 1;
    if (n > 1) n--;                                                  /* drop the separator (but keep a lone "/") */
    d[n] = 0;
    return stat(d, &st) == 0 && S_ISDIR(st.st_mode);
}

enum { R_OK_ = 0, R_MISSING, R_DIR, R_BIG, R_ERROR };
/* Read a whole file into dst (room for FILESZ bytes), its length in *n. Missing / directory / too big / read error are told apart. */
static int slurp(const char *path, char *dst, int *n) {
    struct stat st;
    *n = 0;
    if (stat(path, &st) != 0) return errno == ENOENT ? R_MISSING : R_ERROR;
    if (S_ISDIR(st.st_mode)) return R_DIR;
    if (st.st_size > FILESZ) return R_BIG;
    int fd = open(path, O_RDONLY);
    if (fd < 0) return R_ERROR;
    int got = 0, rc = R_OK_;
    while (got < FILESZ) {
        ssize_t r = read(fd, dst + got, (size_t)(FILESZ - got));
        if (r < 0) { rc = R_ERROR; break; }
        if (r == 0) break;
        got += (int)r;
    }
    close(fd);
    *n = got;
    return rc;
}

/* Write the buffer to `path` (created if missing, replaced otherwise). */
static int store(const char *path) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644), ok = fd >= 0;
    for (int off = 0; ok && off < len; ) {
        ssize_t w = write(fd, b + off, (size_t)(len - off));
        if (w <= 0) ok = 0; else off += (int)w;
    }
    if (fd >= 0 && close(fd) != 0) ok = 0;
    if (!ok) { scpy(msg, "DISK WRITE FAILED", sizeof msg); NLOG_ERROR("edit: writing %s failed (errno %d)", path, errno); return 0; }
    NLOG_INFO("edit: saved %s (%d bytes)", path, len);
    saved_opn = opn;
    disklen = len;
    return 1;
}

/* nano's "File Name to Write": may save under a new name (and keep editing that one). Returns 1 if written. */
static int write_out(void) {
    char name[PATHMAX]; struct stat st;
    scpy(name, fname, PATHMAX);
    if (!ask("File Name to Write: ", name, PATHMAX) || !name[0]) { scpy(msg, "Cancelled", sizeof msg); return 0; }
    int exists = stat(name, &st) == 0;
    if (exists && S_ISDIR(st.st_mode)) { scpy(msg, "Cannot write to a directory", sizeof msg); return 0; }
    if (exists && !same_name(name, fname)) {
        int a = yesno("File exists, OVERWRITE ?  (y/n)", 0);
        if (a != 'y') { scpy(msg, "Cancelled", sizeof msg); return 0; }
    }
    if (!exists && !parent_ok(name)) { scpy(msg, "Cannot create that file", sizeof msg); return 0; }
    if (exists && st.st_size > FILESZ) { scpy(msg, "That is a large file: not overwritten", sizeof msg); return 0; }
    if (!store(name)) return 0;
    scpy(fname, name, PATHMAX);
    say("Wrote ", count_lines(), " lines");
    return 1;
}

/* ---------------------------------------------------------------- drawing */
static int text_rows(void) { return nano ? rows - 4 : rows - 2; }

static void fill3(char *out, int w, const char *l, const char *c, const char *r) {   /* left / centre / right text on one line */
    int ln = slen(l), cn = slen(c), rn = slen(r);
    for (int i = 0; i < w; i++) out[i] = ' ';
    out[w] = 0;
    for (int i = 0; i < ln && i < w; i++) out[i] = l[i];
    int cx = (w - cn) / 2; if (cx < ln + 1) cx = ln + 1;
    for (int i = 0; i < cn && cx + i < w; i++) out[cx + i] = c[i];
    for (int i = 0; i < rn && w - rn + i >= 0; i++) out[w - rn + i] = r[i];
}

static const char *const NK1[6][2] = { {"^G", "Help"}, {"^O", "Write Out"}, {"^W", "Where Is"}, {"^K", "Cut"}, {"^C", "Cur Pos"}, {"^Z", "Undo"} };
static const char *const NK2[6][2] = { {"^X", "Exit"}, {"^R", "Read File"}, {"^\\", "Replace"}, {"^U", "Paste"}, {"^_", "Go To Line"}, {"^V", "Next Page"} };

static void draw(void) {
    int ln = 0, ls = 0, total = 1;
    for (int i = 0; i < len; i++) if (b[i] == '\n') { total++; if (i < cur) { ln++; ls = i + 1; } }
    int col = cur - ls, nrows = text_rows();
    if (ln < top) top = ln;
    if (ln >= top + nrows) top = ln - nrows + 1;
    char tn[16]; int gut = (!nano && nums) ? fmt(tn, (u64)total) + 1 : 0;
    int tw = cols - gut, hs = col >= tw - 1 ? col - (tw - 2) : 0;
    UINTN tattr = nano ? C_PLAIN : C_TEXT;

    /* header */
    char h[260], l[64], c[PATHMAX + 4], r[24];
    if (nano) {
        scpy(l, "  Nova nano 1.0", 64);
        scpy(c, len == 0 && !disklen && !modified ? "New Buffer" : fname, PATHMAX);
        scpy(r, modified ? "Modified  " : "", 24);
        fill3(h, cols, l, c, r);
        put(0, 0, cols, C_INV, h, cols);
    } else {
        int k; scpy(h, " ", 4); scpy(h + 1, fname, 60); k = slen(h);
        if (modified) { scpy(h + k, " [modified]", 14); k = slen(h); }
        scpy(h + k, "   Ln ", 8); k = slen(h); k += fmt(h + k, (u64)ln + 1); h[k++] = '/'; k += fmt(h + k, (u64)total);
        scpy(h + k, "  Col ", 8); k = slen(h); fmt(h + k, (u64)col + 1);
        put(0, 0, cols, C_HEAD, h, slen(h));
        if (msg[0]) { int ml = slen(msg); put(cols - ml - 2, 0, ml + 2, 0x3E, msg, ml); }
    }

    /* text */
    const char *p = b; int skip = top;
    while (skip > 0 && p < b + len) { if (*p++ == '\n') skip--; }
    const char *end = b + len;
    for (int rr = 0; rr < nrows; rr++) {
        int y = 1 + rr;
        if (p <= end) {
            int n = 0; while (p + n < end && p[n] != '\n') n++;
            if (gut) {
                char t[16]; int tl = fmt(t, (u64)top + rr + 1); char g[16]; int pad = gut - 1 - tl, q = 0;
                while (pad-- > 0) g[q++] = ' ';
                for (int i = 0; i < tl; i++) g[q++] = t[i];
                g[q++] = ' '; g[q] = 0;
                put(0, y, gut, C_NUM, g, q);
            }
            int dn = n > hs ? n - hs : 0;
            put(gut, y, tw, tattr, p + (n > hs ? hs : n), dn);
            p += n; if (p < end) p++; else p = end + 1;
        } else { if (gut) put(0, y, gut, C_NUM, "", 0); put(gut, y, tw, tattr, "", 0); }
    }

    if (nano) {
        /* status message row + the two-line key bar */
        int sr = rows - 3;
        put(0, sr, cols, 0x07, "", 0);
        if (msg[0]) { char t[110]; scpy(t, "[ ", 4); scpy(t + 2, msg, 100); int k = slen(t); t[k++] = ' '; t[k++] = ']'; t[k] = 0; put((cols - k) / 2, sr, k, C_INV, t, k); }
        int cw = cols / 6;
        for (int row = 0; row < 2; row++) for (int i = 0; i < 6; i++) {
            const char *const *e = row ? NK2[i] : NK1[i];
            int x = i * cw, kl = slen(e[0]);
            put(x, rows - 2 + row, kl, C_INV, e[0], kl);
            put(x + kl, rows - 2 + row, (i == 5 ? cols - 1 - x : cw) - kl, 0x07, " ", 0);
            put(x + kl + 1, rows - 2 + row, (i == 5 ? cols - 1 - x : cw) - kl - 1, 0x07, e[1], slen(e[1]));
        }
    } else {
        static const char *fl[10] = {"Help", "Save", "FindNxt", "Find", "Goto", "CutLine", "Paste", "Numbers", "Undo", "Quit"};
        int sw = cols / 10;
        for (int i = 0; i < 10; i++) {
            int x = i * sw, w = (i == 9) ? cols - 1 - x : sw;
            char d[3]; int dl = fmt(d, (u64)i + 1);
            put(x, rows - 1, dl, C_KEY, d, dl);
            put(x + dl, rows - 1, w - dl, C_BAR, fl[i], slen(fl[i]));
        }
    }
    os_goto(gut + col - hs, 1 + ln - top); os_cursor(1);
}

static void help_screen(void) {
    os_clear();
    static const char *tn[] = {
        " Nova nano - main shortcuts", "",
        "  ^G  this help               ^X  exit (asks to save)        ^O  write out (save, or save as)",
        "  ^R  read (insert) a file    ^W  where is (search)          ^\\  replace (y/n/a per match)",
        "  ^K  cut line (repeat to collect several lines)             ^U  paste the cut lines",
        "  ^C  show cursor position    ^_  go to line (Ctrl-/ on some keyboards)",
        "  ^Z  undo                    F12 redo                       ^A / ^E  start / end of line",
        "  ^Y / ^V  page up / down     ^D  delete char                ^B ^F ^P ^N  move like the arrows",
        "  Enter keeps indentation; Tab inserts 4 spaces. F1 = help, F2 = exit, F3 = write out, F5 = read file,",
        "  F6 = where is, F7 / F8 = page up / down, F9 = cut, F10 = paste, F11 = cursor position.", "",
        "  Press any key to return." };
    static const char *te[] = {
        " Nova editor - keys", "",
        "  Ctrl-S / F2   save                Ctrl-Q / F10 / Esc   quit (asks if modified)",
        "  Ctrl-F / F4   find                Ctrl-N / F3          find next (wraps around)",
        "  Ctrl-G / F5   go to line          Ctrl-L / F8          toggle line numbers",
        "  Ctrl-K / F6   cut line            Ctrl-U / F7          paste the cut line(s)",
        "  Ctrl-Z / F9   undo                F12                  redo",
        "  Ctrl-A / Ctrl-E   start / end of line",
        "  arrows, Home, End, PgUp, PgDn, Delete, Backspace",
        "  Enter keeps the indentation of the line; Tab inserts 4 spaces.", "",
        "  Press any key to return." };
    const char **t = nano ? tn : te;
    int n = nano ? (int)(sizeof tn / sizeof tn[0]) : (int)(sizeof te / sizeof te[0]);
    for (int i = 0; i < n && i < rows - 1; i++) put(0, i, cols - 1, i ? 0x07 : (nano ? C_INV : C_HEAD), t[i], slen(t[i]));
    u16 sc; os_readkey(&sc);
    os_clear();
}

/* ---------------------------------------------------------------- the editor */
/* Run the editor on `name` (a new file when it does not exist yet). Returns 1 if the file was saved, -1 if it could not start. */
static int run(const char *name, int style_nano) {
    struct stat st;
    os_size(&cols, &rows);
    if (cols > 200) cols = 200;
    if (cols < 40 || rows < 10) { printf("screen too small for the editor (need 40x10)\n"); return -1; }
    int is_new = stat(name, &st) != 0;
    b = malloc(FILESZ + 2); ops = malloc(MAXOPS * sizeof(Op)); pool = malloc(POOLSZ);
    if (!b || !ops || !pool) { free(b); free(ops); free(pool); printf("out of memory\n"); return -1; }
    int rc = is_new ? R_OK_ : slurp(name, b, &len);
    if (is_new) len = 0;
    if (rc != R_OK_) NLOG_ERROR("edit: cannot open %s (%s)", name, rc == R_DIR ? "a directory" : rc == R_BIG ? "too large" : "read error");
    if (rc == R_DIR) { printf("that is a directory\n"); free(b); free(ops); free(pool); return -1; }
    if (rc == R_BIG) { printf("that file is too large to edit\n"); free(b); free(ops); free(pool); return -1; }
    if (rc != R_OK_) { printf("cannot read that file\n"); free(b); free(ops); free(pool); return -1; }
    if (is_new && !parent_ok(name)) {
        NLOG_ERROR("edit: cannot create %s (missing directory or bad name)", name);
        printf("cannot create file (bad name, missing directory, or disk full)\n");
        free(b); free(ops); free(pool); return -1;
    }
    NLOG_INFO("%s: editing %s (%s, %d bytes)", style_nano ? "nano" : "edit", name, is_new ? "new file" : "existing", len);
    scpy(fname, name, PATHMAX); disklen = len; nano = style_nano;
    cur = top = nums = 0; modified = 0; last_cut = 0; cliplen = 0;
    nops = opn = saved_opn = poolused = 0;
    ask_row = nano ? rows - 3 : rows - 1;
    b[len] = 0;
    msg[0] = 0;
    if (nano) { if (is_new) scpy(msg, "New File", sizeof msg); else say("Read ", count_lines(), len == 1 ? " line" : " lines"); }
    int saved_once = 0;
    os_clear(); os_cursor(1);

    for (;;) {
        modified = opn != saved_opn;
        draw();
        msg[0] = 0;

        u16 sc; CHAR16 c = os_readkey(&sc);
        int act = A_NONE;
        if (sc == K_F1) act = A_HELP;
        else if (sc == K_F12) act = A_REDO;
        else if (sc == K_F11) act = nano ? A_CURPOS : A_NONE;
        else if (nano) {
            if (sc == K_F2) act = A_QUIT; else if (sc == K_F3) act = A_WRITEOUT; else if (sc == K_F5) act = A_READ;
            else if (sc == K_F6) act = A_FIND; else if (sc == K_F7) act = A_PGUP; else if (sc == K_F8) act = A_PGDN;
            else if (sc == K_F9) act = A_CUT; else if (sc == K_F10) act = A_PASTE;
            else if (is_ctrl(c, 'g')) act = A_HELP; else if (is_ctrl(c, 'x')) act = A_QUIT; else if (is_ctrl(c, 'o')) act = A_WRITEOUT;
            else if (is_ctrl(c, 'w')) act = A_FIND; else if (is_ctrl(c, 'k')) act = A_CUT; else if (is_ctrl(c, 'u')) act = A_PASTE;
            else if (is_ctrl(c, 'c')) act = A_CURPOS; else if (is_ctrl(c, 'r')) act = A_READ; else if (c == 28) act = A_REPLACE;
            else if (c == 31) act = A_GOTO; else if (is_ctrl(c, 'y')) act = A_PGUP; else if (is_ctrl(c, 'v')) act = A_PGDN;
            else if (is_ctrl(c, 'd')) act = A_DELCH; else if (is_ctrl(c, 'z')) act = A_UNDO; else if (is_ctrl(c, 'l')) act = A_REFRESH;
            else if (is_ctrl(c, 'b')) act = A_LEFT; else if (is_ctrl(c, 'f')) act = A_RIGHT;
            else if (is_ctrl(c, 'p')) act = A_UP; else if (is_ctrl(c, 'n')) act = A_DOWN;
        } else {
            if (sc == K_F2) act = A_SAVE; else if (sc == K_F3) act = A_NEXT; else if (sc == K_F4) act = A_FIND;
            else if (sc == K_F5) act = A_GOTO; else if (sc == K_F6) act = A_CUT; else if (sc == K_F7) act = A_PASTE;
            else if (sc == K_F8) act = A_NUMS; else if (sc == K_F9) act = A_UNDO; else if (sc == K_F10 || sc == K_ESC) act = A_QUIT;
            else if (is_ctrl(c, 's')) act = A_SAVE; else if (is_ctrl(c, 'q')) act = A_QUIT; else if (is_ctrl(c, 'f')) act = A_FIND;
            else if (is_ctrl(c, 'n')) act = A_NEXT; else if (is_ctrl(c, 'g')) act = A_GOTO; else if (is_ctrl(c, 'k')) act = A_CUT;
            else if (is_ctrl(c, 'u')) act = A_PASTE; else if (is_ctrl(c, 'l')) act = A_NUMS; else if (is_ctrl(c, 'z')) act = A_UNDO;
        }
        if (act == A_NONE) {                                         /* movement keys are common to both styles */
            if (sc == K_LEFT) act = A_LEFT; else if (sc == K_RIGHT) act = A_RIGHT; else if (sc == K_UP) act = A_UP;
            else if (sc == K_DOWN) act = A_DOWN; else if (sc == K_PGUP) act = A_PGUP; else if (sc == K_PGDN) act = A_PGDN;
            else if (sc == K_HOME || is_ctrl(c, 'a')) act = A_HOME; else if (sc == K_END || is_ctrl(c, 'e')) act = A_END;
            else if (sc == K_DEL) act = A_DELCH;
        }

        int ls = 0, le;                                              /* the current line */
        for (int i = 0; i < cur; i++) if (b[i] == '\n') ls = i + 1;
        le = cur; while (le < len && b[le] != '\n') le++;
        int nrows = text_rows();
        int was_cut = act == A_CUT;

        switch (act) {
        case A_HELP: help_screen(); break;
        case A_REFRESH: os_clear(); break;
        case A_UNDO: if (undo_one()) scpy(msg, "Undid edit", sizeof msg); else scpy(msg, "Nothing to undo", sizeof msg); break;
        case A_REDO: if (redo_one()) scpy(msg, "Redid edit", sizeof msg); else scpy(msg, "Nothing to redo", sizeof msg); break;
        case A_SAVE:
            if (store(fname)) { scpy(msg, "saved", sizeof msg); saved_once = 1; }
            break;
        case A_WRITEOUT: if (write_out()) saved_once = 1; break;
        case A_QUIT: {
            if (opn == saved_opn) goto done;
            int a = yesno(nano ? "Save modified buffer?  (Answering \"No\" will DISCARD changes.)   Y Yes   N No   ^C Cancel"
                               : "Save changes?  y = save   n = discard   Esc = keep editing", 0);
            if (a == 'n') goto done;
            if (a == 'y') {
                if (nano) { if (write_out()) { saved_once = 1; goto done; } }
                else if (store(fname)) { saved_once = 1; goto done; }
            }
            break;
        }
        case A_FIND: case A_NEXT: {
            if (act == A_FIND) {
                char t[64]; scpy(t, find_str, 64);
                if (!ask(nano ? "Search: " : "Find: ", t, 64)) { scpy(msg, "Cancelled", sizeof msg); break; }
                if (t[0]) scpy(find_str, t, 64);
            }
            if (!find_str[0]) break;
            int hit = find_pos(find_str, cur + 1, len), wrapped = 0;
            if (hit < 0) { hit = find_pos(find_str, 0, cur + 1); wrapped = 1; }
            if (hit >= 0) { cur = hit; scpy(msg, wrapped ? "Search Wrapped" : "found", sizeof msg); }
            else { scpy(msg, "\"", sizeof msg); scpy(msg + 1, find_str, 40); int k = slen(msg); scpy(msg + k, "\" not found", (int)sizeof msg - k); }
            break;
        }
        case A_REPLACE: {
            char pat[64] = "", rep[64] = "";
            if (!ask("Search (to replace): ", pat, 64) || !pat[0]) { scpy(msg, "Cancelled", sizeof msg); break; }
            if (!ask("Replace with: ", rep, 64)) { scpy(msg, "Cancelled", sizeof msg); break; }
            scpy(find_str, pat, 64);
            int pl = slen(pat), rl = slen(rep), from = cur, count = 0, all = 0;
            for (;;) {
                int hit = find_pos(pat, from, len);
                if (hit < 0) break;
                cur = hit;
                if (!all) {
                    draw();
                    int a = yesno("Replace this instance?   Y Yes   N No   A All   ^C Cancel", 1);
                    if (!a) break;
                    if (a == 'n') { from = hit + 1; continue; }
                    if (a == 'a') all = 1;
                }
                do_del(hit, pl, hit, hit, 0);
                if (rl && !do_ins(hit, rep, rl, hit, 0)) break;
                from = hit + rl; count++; cur = from;
            }
            say("Replaced ", count, count == 1 ? " occurrence" : " occurrences");
            break;
        }
        case A_GOTO: {
            char num[24] = "";
            if (ask(nano ? "Enter line number: " : "Go to line: ", num, 24)) {
                int want = 0; for (int i = 0; num[i] >= '0' && num[i] <= '9'; i++) want = want * 10 + (num[i] - '0');
                if (want < 1) want = 1;
                int pos = 0, l = 1;
                while (l < want && pos < len) { if (b[pos++] == '\n') l++; }
                cur = pos;
            }
            break;
        }
        case A_READ: {
            char name[PATHMAX] = "";
            if (!ask("File to insert: ", name, PATHMAX) || !name[0]) { scpy(msg, "Cancelled", sizeof msg); break; }
            char *data = malloc(FILESZ + 1); int n = 0;
            if (!data) { scpy(msg, "Out of memory", sizeof msg); break; }
            if (slurp(name, data, &n) != R_OK_) { scpy(msg, "Error reading ", sizeof msg); scpy(msg + 14, name, 60); free(data); break; }
            if (do_ins(cur, data, n, cur, 0)) { cur += n; int lines = 0; for (int i = 0; i < n; i++) if (data[i] == '\n') lines++; say("Read ", lines, " lines"); }
            free(data);
            break;
        }
        case A_CURPOS: {
            int ln = 0, total = 1, col, lastcol;
            for (int i = 0; i < len; i++) if (b[i] == '\n') total++;
            for (int i = 0; i < cur; i++) if (b[i] == '\n') ln++;
            col = cur - ls + 1; lastcol = le - ls + 1;
            int k = 0; msg[0] = 0;
            scpy(msg, "line ", 8); k = slen(msg); k += fmt(msg + k, (u64)ln + 1); msg[k++] = '/'; k += fmt(msg + k, (u64)total);
            scpy(msg + k, " (", 4); k = slen(msg); k += fmt(msg + k, (u64)(ln + 1) * 100 / (u64)total); scpy(msg + k, "%), col ", 12); k = slen(msg);
            k += fmt(msg + k, (u64)col); msg[k++] = '/'; k += fmt(msg + k, (u64)lastcol);
            scpy(msg + k, ", char ", 10); k = slen(msg); k += fmt(msg + k, (u64)cur + 1); msg[k++] = '/'; k += fmt(msg + k, (u64)len + 1); msg[k] = 0;
            break;
        }
        case A_NUMS: nums = !nums; break;
        case A_CUT: {
            int e = le < len ? le + 1 : le;                          /* the whole line including its newline */
            if (e > ls) {
                if (!last_cut) cliplen = 0;                          /* consecutive cuts collect into one clipboard */
                for (int i = ls; i < e && cliplen < CLIPSZ; i++) clip[cliplen++] = b[i];
                do_del(ls, e - ls, cur, ls, 0);
                cur = ls > len ? len : ls;
            }
            break;
        }
        case A_PASTE:
            if (cliplen) { if (do_ins(ls, clip, cliplen, cur, 0)) cur = ls + cliplen; }
            break;
        case A_LEFT: if (cur > 0) cur--; break;
        case A_RIGHT: if (cur < len) cur++; break;
        case A_HOME: cur = ls; break;
        case A_END: cur = le; break;
        case A_UP: case A_PGUP:
            for (int rep = act == A_PGUP ? nrows - 1 : 1; rep > 0; rep--) {
                int s2 = 0, cc;
                for (int i = 0; i < cur; i++) if (b[i] == '\n') s2 = i + 1;
                if (s2 == 0) break;
                cc = cur - s2;
                int ps = s2 - 1; while (ps > 0 && b[ps - 1] != '\n') ps--;
                int pl2 = s2 - 1 - ps;
                cur = ps + (cc < pl2 ? cc : pl2);
            }
            break;
        case A_DOWN: case A_PGDN:
            for (int rep = act == A_PGDN ? nrows - 1 : 1; rep > 0; rep--) {
                int s2 = 0, e = cur;
                for (int i = 0; i < cur; i++) if (b[i] == '\n') s2 = i + 1;
                int cc = cur - s2;
                while (e < len && b[e] != '\n') e++;
                if (e >= len) break;
                int ns = e + 1, ne = ns; while (ne < len && b[ne] != '\n') ne++;
                cur = ns + (cc < ne - ns ? cc : ne - ns);
            }
            break;
        case A_DELCH: if (cur < len) do_del(cur, 1, cur, cur, 1); break;
        default:
            if (c == 8) { if (cur > 0) { do_del(cur - 1, 1, cur, cur - 1, 1); cur--; } }
            else if (c == 13) {                                      /* newline + same indentation */
                char ins[80]; int n = 0;
                ins[n++] = '\n';
                for (int i = ls; i < cur && b[i] == ' ' && n < 70; i++) ins[n++] = ' ';
                if (do_ins(cur, ins, n, cur, 0)) cur += n;
            } else if (c == 9) { if (do_ins(cur, "    ", 4, cur, 0)) cur += 4; }
            else if (c >= 32 && c < 127) { char ch = (char)c; if (do_ins(cur, &ch, 1, cur, 1)) cur++; }
            break;
        }
        last_cut = was_cut;
        if (cur < 0) cur = 0;
        if (cur > len) cur = len;
    }
done:
    free(b); free(ops); free(pool);
    os_cursor(0); os_reset_color(); os_clear();
    return saved_once;
}

/* ---------------------------------------------------------------- the programs */
/* edit <file> / nano <file>: the two commands are this same code with a different default key style. */
int edit_main(int argc, char **argv, int style_nano) {
    if (argc < 2 || !argv[1][0]) {
        fputs(style_nano ? "usage: nano <file>      (^O writes out, ^X exits, ^G shows help)\n"
                         : "usage: edit <file>      (Ctrl-S saves, Ctrl-Q quits, F1 shows all keys)\n", stdout);
        return 1;
    }
    char name[PATHMAX]; scpy(name, argv[1], PATHMAX);
    struct stat st;
    if (stat(name, &st) == 0 && S_ISDIR(st.st_mode)) { fputs("that is a directory\n", stdout); return 1; }
    /* a new file is only created by its first save: one that is never saved leaves nothing behind */
    return run(name, style_nano) < 0 ? 1 : 0;
}
