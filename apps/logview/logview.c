/*
 * logview - the text-mode log console: a full-screen, scrollable view of the kernel log with live follow, level and facility
 * filters, search and clear. The log itself comes from the kernel through the services protocol (libs/logmodel); drawing
 * and keys use libs/tui, so the host tests run this very file against a fake screen and a fake kernel log.
 *
 *   Up Down PgUp PgDn Home End   move (End = latest entry and follow)     Left Right   scroll sideways
 *   Space   follow new entries on / off     1..6   show critical .. everything     f / F   next / previous facility
 *   /       search                          n / N  next / previous match            c      clear the kernel log
 *   q  Esc  F10   quit
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <nova/log.h>
#include "tui.h"
#include "logview.h"
#include "logmodel.h"

#define A_HEAD 0x1F        /* white on blue */
#define A_FOOT 0x70        /* black on grey */
#define A_SEL  0x70
#define A_HIT  0x1F

static LogModel M;
static int cols, rows;
static int sel, top, hoff, follow = 1;
static char note[80];                      /* one-line message shown in the header until the next key */

static UINTN level_attr(int lvl) {
    switch (lvl) { case 0: return 0x4F; case 1: return 0x0C; case 2: return 0x0E; case 3: return 0x07; case 4: return 0x0B; default: return 0x08; }
}

/* Write s at (0,row), padded or cut to the screen width (the last column stays free: writing it would scroll the console). */
static void put_row(int row, const char *s, int skip, UINTN attr) {
    static CHAR16 buf[512];
    int w = cols - 1 < 510 ? cols - 1 : 510, n = (int)strlen(s), i = 0;
    for (; i < w; i++) buf[i] = skip + i < n ? (CHAR16)(unsigned char)s[skip + i] : ' ';
    buf[w] = 0;
    os_color(attr); os_goto(0, row); os_draw(buf);
}

static const char *fac_label(void) { return M.fac < 0 ? "all" : lm_fac_name(&M, M.fac); }

static void draw(void) {
    char line[256]; int vr = rows - 2;
    if (follow && M.nvis) sel = M.nvis - 1;
    if (sel >= M.nvis) sel = M.nvis - 1;
    if (sel < 0) sel = 0;
    if (follow) top = M.nvis > vr ? M.nvis - vr : 0;
    else if (sel < top) top = sel;
    else if (sel >= top + vr) top = sel - vr + 1;
    snprintf(line, sizeof line, " Nova log   level: %s   facility: %s   %s   %d of %d entries%s%s",
             nova_log_level_name(M.maxlvl), fac_label(), follow ? "FOLLOW" : "paused", M.nvis, M.n, M.lost ? "   (some lost)" : "", note[0] ? "   " : "");
    if (note[0]) { size_t l = strlen(line); snprintf(line + l, sizeof line - l, "%s", note); }
    put_row(0, line, 0, A_HEAD);
    for (int r = 0; r < vr; r++) {
        int i = top + r;
        if (i >= M.nvis) { put_row(1 + r, "", 0, 0x07); continue; }
        const NovaLogEntry *e = &M.e[M.vis[i]];
        lm_line(&M, e, line, sizeof line);
        UINTN a = level_attr(e->level);
        if (M.search[0] && lm_match(&M, e)) a = A_HIT;
        if (!follow && i == sel) a = A_SEL;
        put_row(1 + r, line, hoff, a);
    }
    put_row(rows - 1, " 1-6 level  f/F facility  / search  n/N next  Space follow  c clear  q quit", 0, A_FOOT);
}

static void filters_changed(void) {
    lm_refilter(&M);
    if (sel >= M.nvis) sel = M.nvis - 1;
    if (sel < 0) sel = 0;
}

/* "/": read the text on the bottom row. Returns 1 if Enter ended it. */
static int prompt_search(void) {
    char t[48]; int n = 0;
    snprintf(t, sizeof t, "%s", M.search); n = (int)strlen(t);
    for (;;) {
        char line[80]; snprintf(line, sizeof line, " Search: %s_", t);
        put_row(rows - 1, line, 0, A_FOOT);
        u16 sc; CHAR16 c = os_readkey(&sc);
        if (c == '\r' || c == '\n') { snprintf(M.search, sizeof M.search, "%s", t); return 1; }
        if (sc == TK_ESC) return 0;
        if (c == 8) { if (n) t[--n] = 0; continue; }
        if (c >= 32 && c < 127 && n < 40) { t[n++] = (char)c; t[n] = 0; }
    }
}

static void goto_match(int dir) {
    int cur = follow ? M.nvis : sel;                                  /* following: search backwards from the end */
    int i = lm_find(&M, dir > 0 && follow ? -1 : cur, dir);
    if (i < 0) i = lm_find(&M, dir > 0 ? -1 : M.nvis, dir);           /* wrap around */
    if (i < 0) { snprintf(note, sizeof note, "not found: %s", M.search); return; }
    follow = 0; sel = i;
}

/* Returns 1 to quit. */
static int on_key(u16 sc, CHAR16 c) {
    int vr = rows - 2;
    note[0] = 0;
    if (c == 'q' || c == 'Q' || sc == TK_ESC || sc == TK_F10) return 1;
    if (sc == TK_UP) { follow = 0; sel--; }
    else if (sc == TK_DOWN) { follow = 0; sel++; }
    else if (sc == TK_PGUP) { follow = 0; sel -= vr - 1; }
    else if (sc == TK_PGDN) { follow = 0; sel += vr - 1; }
    else if (sc == TK_HOME) { follow = 0; sel = 0; }
    else if (sc == TK_END) { follow = 1; sel = M.nvis - 1; }
    else if (sc == TK_LEFT) { hoff -= 8; if (hoff < 0) hoff = 0; }
    else if (sc == TK_RIGHT) { hoff += 8; }
    else if (c == ' ') follow = !follow;
    else if (c >= '1' && c <= '6') { M.maxlvl = c - '1'; filters_changed(); }
    else if (c == 'f') { M.fac = M.fac + 1 >= M.nfac ? -1 : M.fac + 1; filters_changed(); }
    else if (c == 'F') { M.fac = M.fac < 0 ? M.nfac - 1 : M.fac - 1; filters_changed(); }
    else if (c == '/') { if (prompt_search() && M.search[0]) goto_match(1); }
    else if (c == 'n') goto_match(1);
    else if (c == 'N') goto_match(-1);
    else if (c == 'c' || c == 'C') { lm_clear(&M); sel = top = 0; snprintf(note, sizeof note, "log cleared"); }
    if (M.nvis && sel >= M.nvis) sel = M.nvis - 1;
    if (sel < 0) sel = 0;
    return 0;
}

int logview_main(int argc, char **argv) {
    (void)argc; (void)argv;
    nova_log_ident("logview");
    if (lm_init(&M) != 0) { printf("logview: out of memory\n"); return 1; }
    if (nova_log_facility(0) == NULL) { printf("logview: this kernel has no log service (needs Nova services version 4)\n"); lm_free(&M); return 1; }
    os_size(&cols, &rows);
    if (cols < 40 || rows < 6) { printf("screen too small for logview (need 40x6)\n"); lm_free(&M); return 1; }
    os_cursor(0); os_clear();
    lm_refilter(&M);
    int dirty = 1;
    for (;;) {
        int c0 = cols, r0 = rows;
        os_size(&cols, &rows);
        if (c0 != cols || r0 != rows) { os_clear(); dirty = 1; }
        if (lm_poll(&M) > 0) dirty = 1;
        if (dirty) { draw(); dirty = 0; }
        u16 sc; CHAR16 c;
        if (os_key_poll(&sc, &c)) {
            if (on_key(sc, c)) break;
            dirty = 1;
        } else usleep(50000);
    }
    os_color(0x07); os_clear(); os_cursor(1);
    lm_free(&M);
    return 0;
}
