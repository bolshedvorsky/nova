/*
 * Nova Commander (nc) - a Norton-Commander-style file manager, the standalone program /apps/nc.efi.
 *
 *   left panel : files on disk          right panel : quick view of the selected file
 *   F3 view  F4 edit  F5 copy  F6 rename  F7 new  F8 delete  F9 run  F10 quit
 *   (letters v e c r n d x q also work, for keyboards where F-keys need Fn)
 *
 * Everything on the disk goes through the C library's POSIX calls: directories are listed with opendir/readdir/stat,
 * files are copied/moved/deleted with open/read/write/rename/unlink/rmdir/mkdir. Names are case-insensitive, like
 * the FAT volume. The editor (F4) and programs (F9) are started with posix_spawn / system and the screen is redrawn
 * afterwards. The screen and keyboard come from libs/tui.
 */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
#include <nova/log.h>
#include "tui.h"
#include "nc.h"

extern char **environ;

#define A_PANEL 0x1B   /* light cyan on blue  */
#define A_SEL   0x30   /* black on cyan       */
#define A_BAR   0x30
#define A_NUM   0x07
#define A_TEXT  0x1F   /* white on blue       */
#define A_HEAD  0x30
#define A_PROMPT 0x70
#define A_MSG   0x0E
#define A_STAT  0x07

#define PATHMAX 260             /* absolute paths (the firmware's limit) */
#define NAMEMAX 128             /* one name in a listing: longer ones are not shown */
#define MAXENT  512             /* entries listed per directory */
#define FILESZ  (256 * 1024)    /* the viewer and the editor handle files up to this size (as before) */
#define QMAX    16384           /* bytes of a file read for the quick-view panel */

enum { K_UP = TK_UP, K_DOWN = TK_DOWN, K_RIGHT = TK_RIGHT, K_LEFT = TK_LEFT, K_HOME = TK_HOME, K_END = TK_END, K_DEL = TK_DEL,
       K_PGUP = TK_PGUP, K_PGDN = TK_PGDN, K_F1 = TK_F1, K_F2, K_F3, K_F4, K_F5, K_F6, K_F7, K_F8, K_F9, K_F10 = TK_F10,
       K_ESC = TK_ESC };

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

/* ---------- paths: always absolute ("/", "/apps", "/a/b"), '/'-separated ---------- */
static const char *base_of(const char *path) {
    const char *b = path;
    for (; *path; path++) if (*path == '/') b = path + 1;
    return b;
}

static void parent_of(const char *path, char *out) {      /* "/a/b" -> "/a", "/a" -> "/", "/" -> "/" */
    int n = slen(path);
    while (n > 0 && path[n - 1] != '/') n--;
    if (n > 1) n--;
    for (int i = 0; i < n; i++) out[i] = path[i];
    out[n] = 0;
}

static void join_path(const char *dir, const char *name, char *out) {
    int n = slen(dir);
    scpy(out, dir, PATHMAX);
    if (n > 1 && n < PATHMAX - 1) out[n++] = '/';
    else if (n == 0) out[n++] = '/';
    scpy(out + n, name, PATHMAX - n);
}

static int is_sep(char c) { return c == '/' || c == '\\'; }

/* `in` (typed by the user, '/' or '\' separated, may be relative to `dir`) -> an absolute path; 0 if it does not fit */
static int norm_path(const char *dir, const char *in, char *out) {
    char t[PATHMAX * 2]; int n = 0;
    if (is_sep(*in)) t[0] = 0; else { scpy(t, dir, sizeof t); n = slen(t); if (n == 1) { n = 0; t[0] = 0; } }
    while (*in) {
        while (is_sep(*in)) in++;
        if (!*in) break;
        char comp[PATHMAX]; int c = 0;
        while (*in && !is_sep(*in)) { if (c >= PATHMAX - 1) return 0; comp[c++] = *in++; }
        comp[c] = 0;
        if (!strcmp(comp, ".")) continue;
        if (!strcmp(comp, "..")) { while (n > 0 && t[n - 1] != '/') n--; if (n > 0) n--; t[n] = 0; continue; }
        if (n + 1 + c >= PATHMAX) return 0;
        t[n++] = '/';
        for (int i = 0; i < c; i++) t[n++] = comp[i];
        t[n] = 0;
    }
    if (!n) { out[0] = '/'; out[1] = 0; } else scpy(out, t, PATHMAX);
    return 1;
}

static int is_inside(const char *path, const char *dir) {        /* path == dir or path under dir (case-insensitive) */
    int n = slen(dir);
    if (n == 1) return 1;                                         /* everything is inside the root */
    for (int i = 0; i < n; i++) if (lowc(path[i]) != lowc(dir[i])) return 0;
    return path[n] == 0 || path[n] == '/';
}

static int stat_of(const char *path, struct stat *st) { return stat(path, st) == 0; }
static int exists(const char *path) { struct stat st; return stat_of(path, &st); }
static int is_dir_path(const char *path) { struct stat st; return stat_of(path, &st) && S_ISDIR(st.st_mode); }

/* ---------- panels ---------- */
typedef struct { char name[NAMEMAX]; int isdir, up; u64 size; } Ent;     /* up = the ".." entry */
typedef struct { char cwd[PATHMAX]; int sel, top, quick, n; Ent e[MAXENT + 1]; } Panel;
static Panel P[2];
static int act;                                       /* active panel */

static int ends_with(const char *n, const char *ext) {   /* case-insensitive suffix test, ext includes the dot */
    int l = slen(n), k = slen(ext);
    return l > k && scmp(n + l - k, ext) == 0;
}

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

/* directories first, then files, each sorted by name (case-insensitive) */
static int ent_cmp(const void *pa, const void *pb) {
    const Ent *a = pa, *b = pb;
    if (a->isdir != b->isdir) return b->isdir - a->isdir;
    return scmp(a->name, b->name);
}

/* Fill a panel's entry list from the disk: ".." first (except at the root), then the sorted entries. A new directory
 * handle is opened every time: only a fresh handle starts at the first entry. */
static void build(Panel *p) {
    while (!is_dir_path(p->cwd) && p->cwd[1]) parent_of(p->cwd, p->cwd);   /* the directory vanished: go up */
    p->n = 0;
    if (p->cwd[1]) { Ent *u = &p->e[p->n++]; u->name[0] = 0; u->up = 1; u->isdir = 1; u->size = 0; }
    int start = p->n;
    DIR *d = opendir(p->cwd);
    for (struct dirent *de; d && p->n < MAXENT && (de = readdir(d)); ) {
        if (!strcmp(de->d_name, ".") || !strcmp(de->d_name, "..") || slen(de->d_name) >= NAMEMAX) continue;
        Ent *e = &p->e[p->n++];
        char full[PATHMAX]; struct stat st;
        scpy(e->name, de->d_name, NAMEMAX); e->up = 0;
        join_path(p->cwd, e->name, full);
        if (stat_of(full, &st)) { e->isdir = S_ISDIR(st.st_mode) != 0; e->size = e->isdir ? 0 : (u64)st.st_size; }
        else { e->isdir = de->d_type == DT_DIR; e->size = 0; }
    }
    if (d) closedir(d);
    qsort(p->e + start, (size_t)(p->n - start), sizeof(Ent), ent_cmp);
    if (p->sel >= p->n) p->sel = p->n - 1;
    if (p->sel < 0) p->sel = 0;
}

static Ent *cur_ent(Panel *p) { return p->n ? &p->e[p->sel] : 0; }
static Ent *cur_file(Panel *p) { Ent *e = cur_ent(p); return e && !e->up ? e : 0; }
static void ent_path(Panel *p, const Ent *e, char *out) { join_path(p->cwd, e->name, out); }

static char msg[80];

static void draw_list(Panel *p, int pi, int x, int w, int nvis) {
    char buf[256]; int inner = w - 2;
    for (int r = 0; r < nvis; r++) {
        int i = p->top + r, n = 0;
        if (i < p->n) {
            Ent *e = &p->e[i];
            for (int k = 0; k < inner && k < 255; k++) buf[k] = ' ';
            const char *nm = e->up ? ".." : e->name;
            const char *right = e->up ? "<UP-DIR>" : (e->isdir ? "<DIR>" : 0);
            char num[24]; int rl;
            if (right) rl = slen(right); else rl = fmt(num, e->size);
            int at = inner - 1 - rl; if (at < 14) at = 14;
            scpy(buf + 1, nm, at - 2); buf[1 + slen(nm) > at - 1 ? at - 1 : 1 + slen(nm)] = ' ';
            for (int k = 0; k < rl; k++) buf[at + k] = right ? right[k] : num[k];
            n = at + rl; if (n > 255) n = 255;
        }
        prow(x, 1 + r, w, buf, n, pi == act && i == p->sel && i < p->n);
    }
}

/* the quick-view panel shows the start of the selected file: it is read once and cached until the next rebuild */
static char qpath[PATHMAX], qbuf[QMAX + 1];
static int qlen, qkind, qvalid;                       /* qkind: 0 text file, 1 directory, 2 too large to load */
static void quick_load(const char *path, const Ent *e) {
    if (qvalid && !strcmp(qpath, path)) return;
    qvalid = 1; scpy(qpath, path, PATHMAX); qlen = 0; qbuf[0] = 0;
    if (e->isdir) { qkind = 1; return; }
    if (e->size > FILESZ) { qkind = 2; return; }
    qkind = 0;
    int fd = open(path, O_RDONLY);
    if (fd < 0) return;
    for (ssize_t r; qlen < QMAX && (r = read(fd, qbuf + qlen, (size_t)(QMAX - qlen))) > 0; ) qlen += (int)r;
    close(fd);
    qbuf[qlen] = 0;
}

static void draw_quick(Panel *src, int x, int w, int nvis) {
    Ent *cur = cur_file(src);
    char path[PATHMAX];
    if (cur) { ent_path(src, cur, path); quick_load(path, cur); }
    const char *p = cur && qkind == 0 ? qbuf : 0, *end = qbuf + qlen;
    for (int r = 0; r < nvis; r++) {
        if (p && p < end) {
            int n = line_len(p, end); if (n > w - 2) n = w - 2;
            prow(x, 1 + r, w, p, n, 0);
            while (p < end && *p != '\n') p++;
            p++;
        } else if (r == 0 && cur && qkind == 1) prow(x, 1 + r, w, " (directory)", 12, 0);
        else if (r == 0 && cur && qkind == 2) prow(x, 1 + r, w, " (large file - not loaded)", 26, 0);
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
            Ent *q = cur_file(&P[1 - pi]);
            scpy(title, "View: ", 8); if (q) scpy(title + 6, q->name, 40);
            frame(x, 0, w, 1, title);
            draw_quick(&P[1 - pi], x, w, nvis);
        } else {
            scpy(title, p->cwd, PATHMAX);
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
            scpy(s, ce->name, 40); k = slen(s); s[k++] = ' '; s[k++] = ' ';
            if (ce->isdir) scpy(s + k, "<DIR>", 8); else { k += fmt(s + k, ce->size); scpy(s + k, " bytes", 8); }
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
        char t[PATHMAX + 80]; scpy(t, label, 60); int k = slen(t);
        scpy(t + k, buf, PATHMAX + 10); k = slen(t); t[k] = '_'; t[k + 1] = 0;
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

/* ---------- reading a file for the viewer ---------- */
/* The whole file (up to FILESZ) into a malloc'ed buffer, NUL terminated; NULL if it cannot be read. */
static char *read_all(const char *path, int *n) {
    char *d = malloc(FILESZ + 1);
    int fd = d ? open(path, O_RDONLY) : -1, got = 0;
    if (fd < 0) { free(d); return 0; }
    for (ssize_t r; got < FILESZ && (r = read(fd, d + got, (size_t)(FILESZ - got))) > 0; ) got += (int)r;
    close(fd);
    d[got] = 0; *n = got;
    return d;
}

/* ---------- full-screen viewer ---------- */
static void view(const char *path) {
    int n = 0; char *data = read_all(path, &n);
    if (!data) { scpy(msg, "cannot read that file", 80); return; }
    int top = 0, nl = 0, nrows = rows - 2;
    for (int i = 0; i < n; i++) if (data[i] == '\n') nl++;
    if (n && data[n - 1] != '\n') nl++;
    os_clear();
    for (;;) {
        char h[100]; int k;
        scpy(h, "  View: ", 12); scpy(h + 8, base_of(path), 30); k = slen(h);
        scpy(h + k, "   line ", 10); k = slen(h); k += fmt(h + k, (u64)top + 1); h[k++] = '/'; fmt(h + k, (u64)nl);
        line(0, 0, cols, A_HEAD, h);
        const char *end = data + n, *p = line_at(data, n, top);
        for (int r = 0; r < nrows; r++) {
            if (p < end) {
                int ln = line_len(p, end); linen(0, 1 + r, cols, A_TEXT, p, ln);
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
    free(data);
    os_clear();
}

/* ---------- other programs ---------- */
static void wait_key(const char *text) {
    os_reset_color(); fputs(text, stdout); fflush(stdout);
    u16 sc; os_readkey(&sc);
}

/* Start a program on the shared console and wait: a name without a directory is looked up on the PATH (/apps). */
static int spawn_wait(const char *prog, char *const argv[]) {
    pid_t pid; int st = 0;
    fflush(stdout);
    int rc = strchr(prog, '/') ? posix_spawn(&pid, prog, 0, 0, argv, environ) : posix_spawnp(&pid, prog, 0, 0, argv, environ);
    if (rc) return -1;
    if (waitpid(pid, &st, 0) < 0) return -1;
    return WEXITSTATUS(st);
}

/* F4: the editor is its own program (/apps/edit.efi) */
static void edit_path(const char *path) {
    char *argv[3] = { "edit", (char *)path, 0 };
    os_cursor(1);
    if (spawn_wait("edit", argv) < 0) scpy(msg, "cannot start the editor (edit.efi is not on the PATH)", 80);
    os_reset_color(); os_cursor(0); os_clear();
}

/* F9 / Enter: run a .c file (the shell's `run`), a native program, or a batch file, in the file's own directory */
static void run_file(const char *path, const char *dir) {
    const char *name = base_of(path);
    char saved[PATHMAX], cmd[PATHMAX + 8];
    os_clear(); os_goto(0, 0); os_color(0x0F); os_cursor(1);
    printf("Running %s  (Ctrl-C / Esc stops)\n\n", name); fflush(stdout);
    if (!getcwd(saved, sizeof saved)) saved[0] = 0;
    if (chdir(dir) != 0) { printf("cannot enter %s\n", dir); }
    int r;
    if (ends_with(name, ".efi")) { char *argv[2] = { (char *)path, 0 }; r = spawn_wait(path, argv); }
    else {
        scpy(cmd, ends_with(name, ".bat") ? "" : "run ", 8); scpy(cmd + slen(cmd), name, PATHMAX);
        fflush(stdout);
        int ws = system(cmd);
        r = WEXITSTATUS(ws);
    }
    if (saved[0]) chdir(saved);
    os_color(A_MSG); printf("\n[exit %d]\n", r);
    wait_key("\nPress any key to return to the commander...");
    os_cursor(0); os_clear();
}

static void help(void) {
    os_clear(); os_cursor(0);
    line(0, 0, cols, A_HEAD, "  Nova Commander - help");
    static const char *t[] = {
        "",
        "  Up/Down PgUp/PgDn Home/End   move the selection bar;  Tab switches panel",
        "  Enter / Backspace            open a directory / go up one level",
        "  p                            show a preview of the selected file in the other panel",
        "  Enter                        run a .c, .efi or .bat file, view anything else",
        "  F3  (v)  View    full-screen viewer (Esc closes)",
        "  F4  (e)  Edit    full-screen editor: F2 saves, Esc exits",
        "  F2  (n)  NewFile create a file in this panel's directory and edit it",
        "  F5  (c)  Copy    copy file or directory to the other panel's directory (or type a path)",
        "  F6  (r)  RenMov  move or rename (directories too)",
        "  F7  (m)  MkDir   create a directory",
        "  F8  (d)  Delete  delete a file or an empty directory (asks first)",
        "  F9  (x)  Run     run a C program, a native .efi program or a batch file",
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

/* ---------- copy / move / delete: files and whole directory trees ---------- */
/* Copy one file; never overwrites (O_EXCL), a half-written copy is removed again. */
static int copy_file(const char *src, const char *dst) {
    static char buf[16384];
    int in = open(src, O_RDONLY);
    if (in < 0) return 0;
    int out = open(dst, O_WRONLY | O_CREAT | O_EXCL, 0644), ok = out >= 0;
    for (ssize_t r; ok && (r = read(in, buf, sizeof buf)) > 0; ) {
        for (ssize_t off = 0; ok && off < r; ) {
            ssize_t w = write(out, buf + off, (size_t)(r - off));
            if (w <= 0) ok = 0; else off += w;
        }
    }
    close(in);
    if (out >= 0 && close(out) != 0) ok = 0;
    if (!ok && out >= 0) unlink(dst);
    return ok;
}

#define MAXDEPTH 12
static int copy_tree(const char *src, const char *dst, int depth) {
    struct stat st;
    if (depth >= MAXDEPTH || !stat_of(src, &st)) return 0;
    if (!S_ISDIR(st.st_mode)) return copy_file(src, dst);
    if (mkdir(dst, 0755) != 0) return 0;
    DIR *d = opendir(src); int ok = d != 0;
    for (struct dirent *de; d && (de = readdir(d)); ) {
        if (!strcmp(de->d_name, ".") || !strcmp(de->d_name, "..")) continue;
        char cs[PATHMAX], cd[PATHMAX];
        join_path(src, de->d_name, cs); join_path(dst, de->d_name, cd);
        if (!copy_tree(cs, cd, depth + 1)) ok = 0;
    }
    if (d) closedir(d);
    return ok;
}

/* The first real entry of a directory (a fresh handle every time, so deleting while listing cannot skip anything). */
static int first_entry(const char *dir, char *name) {
    DIR *d = opendir(dir); int found = 0;
    for (struct dirent *de; d && !found && (de = readdir(d)); )
        if (strcmp(de->d_name, ".") && strcmp(de->d_name, "..")) { scpy(name, de->d_name, NAMEMAX); found = 1; }
    if (d) closedir(d);
    return found;
}
static int remove_tree(const char *path, int depth) {
    struct stat st; char name[NAMEMAX], child[PATHMAX];
    if (depth >= MAXDEPTH || !stat_of(path, &st)) return 0;
    if (!S_ISDIR(st.st_mode)) return unlink(path) == 0;
    while (first_entry(path, name)) {
        join_path(path, name, child);
        if (!remove_tree(child, depth + 1)) return 0;
    }
    return rmdir(path) == 0;
}

/* Rename that only changes the letter case ("Notes" -> "NOTES"): the volume treats both as one name, so go through a temporary name. */
static int case_rename(const char *src, const char *dst) {
    char tmp[PATHMAX];
    scpy(tmp, src, PATHMAX - 8); scpy(tmp + slen(tmp), ".nctmp", 8);
    if (exists(tmp) || rename(src, tmp) != 0) return 0;
    if (rename(tmp, dst) != 0) { rename(tmp, src); return 0; }
    return 1;
}

/* Move: rename when the volume allows it, else copy the tree and delete the original (only if every part was copied). */
static int move_path(const char *src, const char *dst) {
    if (rename(src, dst) == 0) return 1;
    if (!copy_tree(src, dst, 0)) return 0;
    return remove_tree(src, 0);
}

/* ---------- main loop ---------- */
/* ask for a destination (prefilled with the other panel's directory) and work out the final path */
static int ask_dest(const char *label, const char *srcabs, char *dstabs) {
    char in[PATHMAX]; scpy(in, P[1 - act].cwd, PATHMAX);
    if (!prompt(label, in, PATHMAX)) return 0;
    char r[PATHMAX];
    if (!norm_path(P[act].cwd, in, r)) { scpy(msg, "invalid path", 80); return 0; }
    if (is_dir_path(r)) join_path(r, base_of(srcabs), dstabs); else scpy(dstabs, r, PATHMAX);
    return 1;
}

static void go_up(Panel *p, char *left) {
    scpy(left, base_of(p->cwd), PATHMAX);
    parent_of(p->cwd, p->cwd);
}

/* F5 / F6 on the selected entry */
static void copy_or_move(int copy, const char *src, char *want) {
    char dst[PATHMAX];
    if (!ask_dest(copy ? "Copy to: " : "Move/rename to: ", src, dst)) return;
    int same = !scmp(src, dst);                                   /* the same entry, only the letter case differs */
    if (sexact(src, dst) || (same && copy)) { scpy(msg, "same name - nothing done", 80); return; }
    if (!same && exists(dst)) { scpy(msg, "destination already exists", 80); return; }
    int ok;
    if (same) ok = !is_dir_path(src) && case_rename(src, dst);
    else if (is_inside(dst, src) && is_dir_path(src)) ok = 0;     /* a directory into itself */
    else ok = copy ? copy_tree(src, dst, 0) : move_path(src, dst);
    if (!ok) { scpy(msg, "failed (bad destination, or a directory into itself)", 80); NLOG_ERROR("nc: %s %s -> %s failed", copy ? "copy" : "move", src, dst); }
    else { NLOG_INFO("nc: %s %s -> %s", copy ? "copied" : "moved", src, dst); scpy(msg, copy ? "copied" : "moved", 80); if (!copy) scpy(want, base_of(dst), PATHMAX); }
}

/* F8 */
static void delete_entry(Panel *pa, const Ent *cur) {
    char q[PATHMAX + 12], path[PATHMAX];
    scpy(q, cur->isdir ? "Delete directory " : "Delete ", 20); scpy(q + slen(q), cur->name, 40);
    if (!confirm(q)) return;
    ent_path(pa, cur, path);
    if (cur->isdir ? rmdir(path) == 0 : unlink(path) == 0) { NLOG_INFO("nc: deleted %s", path); scpy(msg, "deleted ", 10); scpy(msg + 8, cur->name, 40); }
    else { NLOG_ERROR("nc: cannot delete %s", path); scpy(msg, cur->isdir ? "directory is not empty" : "cannot delete that file", 80); }
}

/* F2: create an empty file in the active panel's directory and edit it */
static void new_file(Panel *pa, char *want) {
    char nm[PATHMAX] = "", path[PATHMAX];
    if (!prompt("New file name: ", nm, PATHMAX)) return;
    join_path(pa->cwd, nm, path);
    int fd = is_dir_path(path) ? -1 : open(path, O_WRONLY | O_CREAT, 0644);
    if (fd < 0) { NLOG_ERROR("nc: cannot create %s", path); scpy(msg, "cannot create file (bad name or disk full)", 80); return; }
    close(fd);
    scpy(want, nm, PATHMAX);
    edit_path(path);
}

/* F7 */
static void make_dir(Panel *pa, char *want) {
    char nm[PATHMAX] = "", path[PATHMAX];
    if (!prompt("Make directory: ", nm, PATHMAX)) return;
    join_path(pa->cwd, nm, path);
    if (exists(path) || mkdir(path, 0755) != 0) { NLOG_ERROR("nc: cannot create directory %s", path); scpy(msg, "cannot create directory (exists, bad name or disk full)", 80); }
    else { NLOG_INFO("nc: created directory %s", path); scpy(want, nm, PATHMAX); }
}

/* `nc [directory]`: both panels start in the directory (default: the current one) */
int nc_main(int argc, char **argv) {
    os_size(&cols, &rows);
    if (cols > 200) cols = 200;
    if (cols < 60 || rows < 12) { printf("screen too small for nc (need 60x12)\n"); return 1; }
    char start[PATHMAX];
    if (!getcwd(start, sizeof start)) scpy(start, "/", PATHMAX);
    if (argc > 1) { char t[PATHMAX]; if (norm_path(start, argv[1], t) && is_dir_path(t)) scpy(start, t, PATHMAX); }
    for (int i = 0; i < 2; i++) { scpy(P[i].cwd, start, PATHMAX); P[i].sel = P[i].top = P[i].quick = 0; }
    act = 0;
    NLOG_INFO("nc: started in %s", start);
    char want[PATHMAX] = "";
    int need_build = 1;                                            /* the disk is only read again after something may have changed */
    msg[0] = 0;
    os_cursor(0); os_clear();
    for (;;) {
        int nvis = rows - 4;
        if (need_build) { for (int i = 0; i < 2; i++) build(&P[i]); qvalid = 0; need_build = 0; }
        for (int i = 0; i < 2; i++) {
            if (i == act && want[0]) { for (int k = 0; k < P[i].n; k++) if (!P[i].e[k].up && !scmp(P[i].e[k].name, want)) P[i].sel = k; want[0] = 0; }
            if (P[i].sel < P[i].top) P[i].top = P[i].sel;
            if (P[i].sel >= P[i].top + nvis) P[i].top = P[i].sel - nvis + 1;
        }
        Panel *pa = &P[act];
        draw_all();
        msg[0] = 0;
        Ent *ce = cur_ent(pa); Ent *cur = cur_file(pa);

        u16 sc; CHAR16 c = os_readkey(&sc);
        int a = 0;
        if (sc == K_UP) pa->sel--; else if (sc == K_DOWN) pa->sel++;
        else if (sc == K_PGUP) pa->sel -= nvis; else if (sc == K_PGDN) pa->sel += nvis;
        else if (sc == K_HOME) pa->sel = 0; else if (sc == K_END) pa->sel = pa->n - 1;
        else if (c == 9) act ^= 1;                                  /* Tab: switch panel */
        else if (c == 8) { if (pa->cwd[1]) { go_up(pa, want); pa->sel = pa->top = 0; need_build = 1; } }
        else if (sc == K_F1) a = 'h'; else if (sc == K_F2) a = 'n'; else if (sc == K_F3) a = 'v'; else if (sc == K_F4) a = 'e';
        else if (sc == K_F5) a = 'c'; else if (sc == K_F6) a = 'r'; else if (sc == K_F7) a = 'm'; else if (sc == K_F8) a = 'd';
        else if (sc == K_F9) a = 'x'; else if (sc == K_F10 || sc == K_ESC) a = 'q';
        else if (c == 13) {
            if (ce && ce->up) { go_up(pa, want); pa->sel = pa->top = 0; need_build = 1; }
            else if (cur && cur->isdir) { char t[PATHMAX]; ent_path(pa, cur, t); scpy(pa->cwd, t, PATHMAX); pa->sel = pa->top = 0; need_build = 1; }
            else a = cur && (ends_with(cur->name, ".c") || ends_with(cur->name, ".efi") || ends_with(cur->name, ".bat")) ? 'x' : 'v';
        }
        else if (c >= 'A' && c <= 'Z') a = c + 32;
        else if (c >= 'a' && c <= 'z') a = c;

        if (a == 'q') break;
        if (a == 'h') { help(); continue; }
        if (a == 'p') { P[1 - act].quick ^= 1; continue; }
        if (a == 'n') { new_file(pa, want); need_build = 1; continue; }
        if (a == 'm') { make_dir(pa, want); need_build = 1; continue; }
        if (!cur) continue;
        char path[PATHMAX]; ent_path(pa, cur, path);
        if (a == 'v' || a == 'e' || a == 'x') {
            if (cur->isdir) { scpy(msg, "that is a directory - press Enter to open it", 80); continue; }
            if (cur->size > FILESZ && a != 'x') { scpy(msg, "large file: it can be run (F9) or deleted, not viewed or edited", 80); continue; }
            if (a == 'v') view(path); else if (a == 'e') edit_path(path); else run_file(path, pa->cwd);
            need_build = 1;
        }
        else if (a == 'd') { delete_entry(pa, cur); need_build = 1; }
        else if (a == 'c' || a == 'r') {
            copy_or_move(a == 'c', path, want);
            need_build = 1;
        }
    }
    os_reset_color(); os_cursor(1); os_clear();
    return 0;
}
