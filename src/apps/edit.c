/*
 * MiniOS text editor ("edit") - full screen, used by the shell and by nc (F4).
 *
 *   Ctrl-S / F2  save            Ctrl-Q / F10 / Esc  quit (asks if modified)
 *   Ctrl-F / F4  find            Ctrl-N / F3         find next
 *   Ctrl-G / F5  go to line      Ctrl-L / F8         toggle line numbers
 *   Ctrl-K / F6  cut line        Ctrl-U / F7         paste line
 *   Ctrl-A / Ctrl-E  line start / end     arrows, Home, End, PgUp, PgDn, Del, Backspace
 *   Enter keeps the indentation of the current line; Tab inserts 4 spaces.
 */
#include "os.h"
#include "fs.h"
#include "cmd.h"
#include "edit.h"

enum { K_UP = 1, K_DOWN = 2, K_RIGHT = 3, K_LEFT = 4, K_HOME = 5, K_END = 6, K_DEL = 8,
       K_PGUP = 9, K_PGDN = 10, K_F1 = 11, K_F2, K_F3, K_F4, K_F5, K_F6, K_F7, K_F8, K_F9, K_F10 = 20,
       K_ESC = 0x17 };
enum { A_NONE, A_SAVE, A_QUIT, A_FIND, A_NEXT, A_GOTO, A_CUT, A_PASTE, A_NUMS, A_HELP };

#define C_TEXT 0x1F    /* white on blue  */
#define C_NUM  0x13    /* cyan on blue   */
#define C_HEAD 0x30
#define C_BAR  0x30
#define C_KEY  0x07
#define C_ASK  0x70

static int cols, rows;
static CHAR16 lb[256];

static int slen(const char *s) { int n = 0; while (s[n]) n++; return n; }
static void scpy(char *d, const char *s, int max) { int i = 0; while (s[i] && i < max - 1) { d[i] = s[i]; i++; } d[i] = 0; }
static int lowc(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
static int fmt(char *b, u64 n) {
    char t[24]; int i = 0, k = 0;
    do { t[i++] = '0' + n % 10; n /= 10; } while (n);
    while (i) b[k++] = t[--i];
    b[k] = 0; return k;
}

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

/* one-line input on the bottom row; returns 1 on Enter, 0 on Esc */
static int ask(const char *label, char *buf, int max) {
    int len = slen(buf);
    for (;;) {
        char t[200]; scpy(t, label, 60); int k = slen(t);
        scpy(t + k, buf, 120); k = slen(t); t[k] = '_'; t[k + 1] = 0;
        put(0, rows - 1, cols - 1, C_ASK, t, slen(t));
        u16 sc; CHAR16 c = os_readkey(&sc);
        if (sc == K_ESC) return 0;
        if (c == 13) return 1;
        if (c == 8) { if (len) buf[--len] = 0; continue; }
        if (c >= 32 && c < 127 && len < max - 1) { buf[len++] = (char)c; buf[len] = 0; }
    }
}

static int is_ctrl(CHAR16 c, char letter) { return c == (CHAR16)(letter - 'a' + 1); }

int edit_file(File *f) {
    if (f->big) { puts_("that file is too large to edit\n"); return 0; }
    os_size(&cols, &rows);
    if (cols > 200) cols = 200;
    if (cols < 40 || rows < 8) { puts_("screen too small for the editor (need 40x8)\n"); return 0; }
    char *b = os_alloc(FILESZ + 2);
    if (!b) { puts_("out of memory\n"); return 0; }
    int len = (int)f->len, cur = 0, top = 0, mod = 0, saved = 0, nums = 0;
    for (int i = 0; i < len; i++) b[i] = f->data[i];
    b[len] = 0;
    char msg[64] = "", find[64] = "", clip[1024]; int cliplen = 0;
    os_clear(); os_cursor(1);

    for (;;) {
        /* ---- where is the cursor? ---- */
        int ln = 0, ls = 0, total = 1;
        for (int i = 0; i < len; i++) if (b[i] == '\n') { total++; if (i < cur) { ln++; ls = i + 1; } }
        int col = cur - ls, nrows = rows - 2;
        if (ln < top) top = ln;
        if (ln >= top + nrows) top = ln - nrows + 1;
        char tn[16]; int gut = nums ? fmt(tn, (u64)total) + 1 : 0;
        int tw = cols - gut, hs = col >= tw - 1 ? col - (tw - 2) : 0;

        /* ---- header ---- */
        char h[160]; int k;
        scpy(h, " ", 4); scpy(h + 1, f->name, 60); k = slen(h);
        if (mod) { scpy(h + k, " [modified]", 14); k = slen(h); }
        scpy(h + k, "   Ln ", 8); k = slen(h); k += fmt(h + k, (u64)ln + 1); h[k++] = '/'; k += fmt(h + k, (u64)total);
        scpy(h + k, "  Col ", 8); k = slen(h); k += fmt(h + k, (u64)col + 1);
        put(0, 0, cols, C_HEAD, h, slen(h));
        if (msg[0]) { int ml = slen(msg); put(cols - ml - 2, 0, ml + 2, 0x3E, msg, ml); }

        /* ---- text ---- */
        const char *p = b; int skip = top;
        while (skip > 0 && p < b + len) { if (*p++ == '\n') skip--; }
        const char *end = b + len;
        for (int r = 0; r < nrows; r++) {
            int y = 1 + r;
            if (p <= end) {
                int n = 0; while (p + n < end && p[n] != '\n') n++;
                if (nums) { char t[16]; int tl = fmt(t, (u64)top + r + 1); char g[16]; int pad = gut - 1 - tl, q = 0;
                            while (pad-- > 0) g[q++] = ' '; for (int i = 0; i < tl; i++) g[q++] = t[i]; g[q++] = ' '; g[q] = 0;
                            put(0, y, gut, C_NUM, g, q); }
                int dn = n > hs ? n - hs : 0;
                put(gut, y, tw, C_TEXT, p + (n > hs ? hs : n), dn);
                p += n; if (p < end) p++; else p = end + 1;
            } else { put(0, y, gut, C_NUM, "", 0); put(gut, y, tw, C_TEXT, "", 0); }
        }

        /* ---- key bar ---- */
        static const char *fl[10] = {"Help", "Save", "FindNxt", "Find", "Goto", "CutLine", "Paste", "Numbers", "", "Quit"};
        int sw = cols / 10;
        for (int i = 0; i < 10; i++) {
            int x = i * sw, w = (i == 9) ? cols - 1 - x : sw;
            char d[3]; int dl = fmt(d, (u64)i + 1);
            put(x, rows - 1, dl, C_KEY, d, dl);
            put(x + dl, rows - 1, w - dl, C_BAR, fl[i], slen(fl[i]));
        }
        os_goto(gut + col - hs, 1 + ln - top); os_cursor(1);
        msg[0] = 0;

        /* ---- input ---- */
        u16 sc; CHAR16 c = os_readkey(&sc);
        int act = A_NONE;
        if (sc == K_F1) act = A_HELP; else if (sc == K_F2) act = A_SAVE; else if (sc == K_F3) act = A_NEXT;
        else if (sc == K_F4) act = A_FIND; else if (sc == K_F5) act = A_GOTO; else if (sc == K_F6) act = A_CUT;
        else if (sc == K_F7) act = A_PASTE; else if (sc == K_F8) act = A_NUMS; else if (sc == K_F10 || sc == K_ESC) act = A_QUIT;
        else if (is_ctrl(c, 's')) act = A_SAVE; else if (is_ctrl(c, 'q')) act = A_QUIT; else if (is_ctrl(c, 'f')) act = A_FIND;
        else if (is_ctrl(c, 'n')) act = A_NEXT; else if (is_ctrl(c, 'g')) act = A_GOTO; else if (is_ctrl(c, 'k')) act = A_CUT;
        else if (is_ctrl(c, 'u')) act = A_PASTE; else if (is_ctrl(c, 'l')) act = A_NUMS;

        /* line end of the current line (used by several actions) */
        int le = cur; while (le < len && b[le] != '\n') le++;

        if (act == A_SAVE) {
            if (!fs_reserve(f, (UINTN)len)) scpy(msg, "OUT OF MEMORY", 64);
            else {
                for (int i = 0; i < len; i++) f->data[i] = b[i];
                f->len = (UINTN)len; f->data[len] = 0;
                if (disk_save(f)) { scpy(msg, "saved", 64); mod = 0; saved = 1; } else scpy(msg, "DISK WRITE FAILED", 64);
            }
        } else if (act == A_QUIT) {
            if (!mod) break;
            put(0, rows - 1, cols - 1, C_ASK, "Save changes?  y = save   n = discard   Esc = keep editing", 58);
            u16 s2; CHAR16 c2 = os_readkey(&s2);
            if (c2 == 'y' || c2 == 'Y') {
                if (fs_reserve(f, (UINTN)len)) {
                    for (int i = 0; i < len; i++) f->data[i] = b[i];
                    f->len = (UINTN)len; f->data[len] = 0; saved = disk_save(f); break;
                }
                scpy(msg, "OUT OF MEMORY", 64);
            } else if (c2 == 'n' || c2 == 'N') break;
        } else if (act == A_FIND || act == A_NEXT) {
            if (act == A_FIND && !ask("Find: ", find, 64)) continue;
            int fl2 = slen(find);
            if (!fl2) continue;
            int hit = -1;
            for (int pass = 0; pass < 2 && hit < 0; pass++) {
                int from = pass == 0 ? cur + 1 : 0, to = pass == 0 ? len : cur + 1;
                for (int i = from; i + fl2 <= len && i < to; i++) {
                    int j = 0; while (j < fl2 && lowc(b[i + j]) == lowc(find[j])) j++;
                    if (j == fl2) { hit = i; break; }
                }
            }
            if (hit >= 0) { cur = hit; scpy(msg, "found", 64); } else scpy(msg, "not found", 64);
        } else if (act == A_GOTO) {
            char num[16] = "";
            if (ask("Go to line: ", num, 16)) {
                int want = 0; for (int i = 0; num[i] >= '0' && num[i] <= '9'; i++) want = want * 10 + (num[i] - '0');
                if (want < 1) want = 1;
                int pos = 0, l = 1;
                while (l < want && pos < len) { if (b[pos++] == '\n') l++; }
                cur = pos;
            }
        } else if (act == A_NUMS) nums = !nums;
        else if (act == A_HELP) {
            os_clear();
            static const char *t[] = {
                " MiniOS editor - keys", "",
                "  Ctrl-S / F2   save                Ctrl-Q / F10 / Esc   quit (asks if modified)",
                "  Ctrl-F / F4   find                Ctrl-N / F3          find next (wraps around)",
                "  Ctrl-G / F5   go to line          Ctrl-L / F8          toggle line numbers",
                "  Ctrl-K / F6   cut line            Ctrl-U / F7          paste the cut line",
                "  Ctrl-A / Ctrl-E   start / end of line",
                "  arrows, Home, End, PgUp, PgDn, Delete, Backspace",
                "  Enter keeps the indentation of the line; Tab inserts 4 spaces.", "",
                "  Press any key to return." };
            for (int i = 0; i < (int)(sizeof t / sizeof t[0]) && i < rows - 1; i++) put(0, i, cols - 1, i ? 0x07 : C_HEAD, t[i], slen(t[i]));
            u16 s2; os_readkey(&s2); os_clear();
        } else if (act == A_CUT) {
            int a = ls, e = le < len ? le + 1 : le;                      /* the whole line including its newline */
            if (e > a) {
                cliplen = e - a > 1023 ? 1023 : e - a;
                for (int i = 0; i < cliplen; i++) clip[i] = b[a + i];
                for (int i = e; i <= len; i++) b[i - (e - a)] = b[i];
                len -= e - a; cur = a > len ? len : a; mod = 1;
            }
        } else if (act == A_PASTE) {
            if (cliplen && len + cliplen <= FILESZ) {
                for (int i = len; i >= ls; i--) b[i + cliplen] = b[i];
                for (int i = 0; i < cliplen; i++) b[ls + i] = clip[i];
                len += cliplen; cur = ls + cliplen; mod = 1;
            } else if (cliplen) scpy(msg, "file full", 64);
        }
        else if (sc == K_LEFT) { if (cur > 0) cur--; }
        else if (sc == K_RIGHT) { if (cur < len) cur++; }
        else if (sc == K_HOME || is_ctrl(c, 'a')) cur = ls;
        else if (sc == K_END || is_ctrl(c, 'e')) cur = le;
        else if (sc == K_UP || sc == K_PGUP) {
            for (int rep = sc == K_PGUP ? nrows - 1 : 1; rep > 0; rep--) {
                int s2 = 0, cc;
                for (int i = 0; i < cur; i++) if (b[i] == '\n') s2 = i + 1;
                if (s2 == 0) break;
                cc = cur - s2;
                int ps = s2 - 1; while (ps > 0 && b[ps - 1] != '\n') ps--;
                int pl = s2 - 1 - ps;
                cur = ps + (cc < pl ? cc : pl);
            }
        } else if (sc == K_DOWN || sc == K_PGDN) {
            for (int rep = sc == K_PGDN ? nrows - 1 : 1; rep > 0; rep--) {
                int s2 = 0, e = cur;
                for (int i = 0; i < cur; i++) if (b[i] == '\n') s2 = i + 1;
                int cc = cur - s2;
                while (e < len && b[e] != '\n') e++;
                if (e >= len) break;
                int ns = e + 1, ne = ns; while (ne < len && b[ne] != '\n') ne++;
                cur = ns + (cc < ne - ns ? cc : ne - ns);
            }
        } else if (sc == K_DEL) {
            if (cur < len) { for (int i = cur; i < len; i++) b[i] = b[i + 1]; len--; mod = 1; }
        } else if (c == 8) {
            if (cur > 0) { for (int i = cur - 1; i < len; i++) b[i] = b[i + 1]; len--; cur--; mod = 1; }
        } else if (c == 13 || c == 9 || (c >= 32 && c < 127)) {
            char ins[80]; int n = 0;
            if (c == 13) {                                              /* newline + same indentation */
                ins[n++] = '\n';
                for (int i = ls; i < cur && b[i] == ' ' && n < 70; i++) ins[n++] = ' ';
            } else if (c == 9) { for (int i = 0; i < 4; i++) ins[n++] = ' '; }
            else ins[n++] = (char)c;
            if (len + n > FILESZ) { scpy(msg, "file full", 64); continue; }
            for (int i = len; i >= cur; i--) b[i + n] = b[i];
            for (int i = 0; i < n; i++) b[cur + i] = ins[i];
            len += n; cur += n; mod = 1;
        }
    }
    os_free(b);
    os_cursor(0); os_reset_color(); os_clear();
    return saved;
}

/* ---- the "edit" command ---- */
static void c_edit(const char *args) {
    char name[PATHMAX]; int n = 0;
    while (*args == ' ') args++;
    while (*args && *args != ' ' && n < PATHMAX - 1) name[n++] = *args++;
    name[n] = 0;
    if (!n) { puts_("usage: edit <file>      (Ctrl-S saves, Ctrl-Q quits, F1 shows all keys)\n"); return; }
    File *f = fs_find(name);
    int created = 0;
    if (f && f->isdir) { puts_("that is a directory\n"); return; }
    if (!f) {
        f = fs_create(name);
        if (!f) { puts_("cannot create file (bad name, missing directory, or disk full)\n"); return; }
        created = 1;
    }
    int saved = edit_file(f);
    if (created && !saved && f->len == 0) fs_remove(f);          /* never saved: don't leave an empty file behind */
}

void edit_init(void) {
    static const Command cmds[] = {
        { "edit", "Files", "edit <file>", "full-screen text editor (F1 for keys)", c_edit },
        { 0 }
    };
    cmd_register_all(cmds);
}
