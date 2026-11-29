/*
 * logwin.efi - the Log Console as a desktop window, a client of the GUI service. It shows the kernel log (fetched through the
 * services protocol by libs/logmodel, polled while the desktop runs) with a scrollback, a level filter and a facility filter.
 *
 *   Mouse: [Level] [Facility] buttons (left = next, right = previous), [Follow] check box, [Clear], click the scroll bar
 *          above / below the thumb to page.
 *   Keys:  1..6 level, f / F facility, Space follow, c clear, Up Down PgUp PgDn Home End scroll (End = follow), Esc close.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <nova/log.h>
#include "gfx.h"
#include "guicli.h"
#include "logmodel.h"

#define CW 560                           /* initial client size */
#define CH 300
#define ROW_H 9
#define BAR_H 22                         /* toolbar */
#define STAT_H 12
#define SB_W 12

static LogModel M;
static NovaGui *gui;
static int win, dirty = 1, follow = 1, top;
static int W = CW, H = CH;

typedef struct { int x, y, w, h; } Rect;
static Rect b_level, b_fac, b_follow, b_clear;

static int rows_visible(void) { int r = (H - BAR_H - STAT_H - 4) / ROW_H; return r < 1 ? 1 : r; }
static int inside(Rect r, int x, int y) { return x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h; }

static u32 level_fg(int lvl) {
    switch (lvl) { case 0: return C_WHITE; case 1: return C_RED; case 2: return 0x906000; case 3: return C_BLACK; case 4: return C_TEAL; default: return C_DGRAY; }
}

static void clamp_top(void) {
    int r = rows_visible(), max = M.nvis > r ? M.nvis - r : 0;
    if (follow) top = max;
    if (top > max) top = max;
    if (top < 0) top = 0;
}

static void button(Rect r, const char *label, int down) {
    gfx_button(r.x, r.y, r.w, r.h, down);
    gfx_text_clip(r.x + 6 + down, r.y + 5 + down, r.w - 8, label, C_BLACK);
}

static void draw(const NovaGuiSurface *sf) {
    char t[160];
    gfx_target(sf->pixels, sf->width, sf->height, sf->stride);
    W = sf->width; H = sf->height;
    gfx_rect(0, 0, W, H, C_GRAY);
    clamp_top();
    b_level = (Rect){ 4, 3, 112, 16 }; b_fac = (Rect){ 120, 3, 124, 16 }; b_follow = (Rect){ 248, 3, 78, 16 }; b_clear = (Rect){ 330, 3, 48, 16 };
    snprintf(t, sizeof t, "Level: %s", nova_log_level_name(M.maxlvl)); button(b_level, t, 0);
    snprintf(t, sizeof t, "Facility: %s", M.fac < 0 ? "all" : lm_fac_name(&M, M.fac)); button(b_fac, t, 0);
    button(b_follow, follow ? "[x] Follow" : "[ ] Follow", 0);
    button(b_clear, "Clear", 0);
    int ly = BAR_H, lh = H - BAR_H - STAT_H, lw = W - SB_W - 4;
    gfx_sunken(2, ly, lw, lh, C_WHITE);
    int r = rows_visible();
    for (int i = 0; i < r && top + i < M.nvis; i++) {
        const NovaLogEntry *e = &M.e[M.vis[top + i]];
        int y = ly + 3 + i * ROW_H;
        lm_line(&M, e, t, sizeof t);
        if (e->level == 0) gfx_rect(3, y - 1, lw - 2, ROW_H, C_DRED);
        gfx_text_clip(5, y, lw - 6, t, level_fg(e->level));
    }
    /* scroll bar: track, thumb */
    int tx = W - SB_W - 2, tl = lh;
    gfx_sunken(tx, ly, SB_W, tl, C_GRAY);
    if (M.nvis > r) {
        int th = tl * r / M.nvis; if (th < 8) th = 8;
        int span = tl - th, max = M.nvis - r, ty = ly + (max ? span * top / max : 0);
        gfx_button(tx, ty, SB_W, th, 0);
    }
    snprintf(t, sizeof t, "%d of %d entries%s%s", M.nvis, M.n, M.lost ? "  (some lost)" : "", follow ? "  - following" : "");
    gfx_text(6, H - STAT_H + 3, t, C_BLACK);
}

static void filters_changed(void) { lm_refilter(&M); dirty = 1; }

static void scroll_by(int d) { follow = 0; top += d; clamp_top(); dirty = 1; }

static void on_key(int sc, int c) {
    int r = rows_visible();
    if (sc == 1) scroll_by(-1); else if (sc == 2) scroll_by(1);
    else if (sc == 9) scroll_by(-(r - 1)); else if (sc == 10) scroll_by(r - 1);
    else if (sc == 5) { follow = 0; top = 0; dirty = 1; } else if (sc == 6) { follow = 1; dirty = 1; }
    else if (c == ' ') { follow = !follow; dirty = 1; }
    else if (c >= '1' && c <= '6') { M.maxlvl = c - '1'; filters_changed(); }
    else if (c == 'f') { M.fac = M.fac + 1 >= M.nfac ? -1 : M.fac + 1; filters_changed(); }
    else if (c == 'F') { M.fac = M.fac < 0 ? M.nfac - 1 : M.fac - 1; filters_changed(); }
    else if (c == 'c' || c == 'C') { lm_clear(&M); top = 0; dirty = 1; }
}

static void on_click(int x, int y, int right) {
    int dir = right ? -1 : 1;
    if (inside(b_level, x, y)) { M.maxlvl = (M.maxlvl + dir + NOVA_LOG_LEVELS) % NOVA_LOG_LEVELS; filters_changed(); }
    else if (inside(b_fac, x, y)) { M.fac += dir; if (M.fac >= M.nfac) M.fac = -1; if (M.fac < -1) M.fac = M.nfac - 1; filters_changed(); }
    else if (inside(b_follow, x, y)) { follow = !follow; dirty = 1; }
    else if (inside(b_clear, x, y)) { lm_clear(&M); top = 0; dirty = 1; }
    else if (x >= W - SB_W - 2 && y >= BAR_H && y < H - STAT_H) {                   /* the scroll bar: page towards the click */
        int r = rows_visible(), lh = H - BAR_H - STAT_H, th = M.nvis > r ? lh * r / M.nvis : lh;
        if (th < 8) th = 8;
        int max = M.nvis > r ? M.nvis - r : 0, ty = BAR_H + (max ? (lh - th) * top / max : 0);
        if (y < ty) scroll_by(-(r - 1)); else if (y >= ty + th) scroll_by(r - 1);
    }
}

#ifdef NOVA_HOST_TEST
void logwin_test_state(char *out) {
    sprintf(out, "level=%s facility=%s follow=%d shown=%d total=%d top=%d", nova_log_level_name(M.maxlvl),
            M.fac < 0 ? "all" : lm_fac_name(&M, M.fac), follow, M.nvis, M.n, top);
}
#endif

int main(int argc, char **argv) {
    (void)argc; (void)argv;
    gui = gui_get();
    if (!gui) { puts("logwin: the GUI service is not available (start the desktop with `gui`)"); return 1; }
    nova_log_ident("logwin");
    if (lm_init(&M) != 0) { puts("logwin: out of memory"); return 1; }
    if (!nova_log_facility(0)) { puts("logwin: this kernel has no log service"); lm_free(&M); return 1; }
    win = gui->create_window("Log Console", CW, CH, NGUI_WF_RESIZABLE);
    if (win < 0) { puts("logwin: no desktop session (start it with `gui`)"); lm_free(&M); return 1; }
    gui->move_window(win, 40, 30);
    gui->set_icon(win, IC_NOTEPAD);
    lm_refilter(&M);
    NLOG_DEBUG("logwin: window opened, %d entries", M.n);
    for (;;) {
        if (dirty) { NovaGuiSurface sf; gui->get_surface(win, &sf); draw(&sf); gui->present(win, 0, 0, 0, 0); dirty = 0; }
        NovaGuiEvent ev;
        int r = gui->wait_event(&ev, 200);
        if (r < 0) break;
        if (r > 0) {
            if (ev.type == NGUI_EV_CLOSE || (ev.type == NGUI_EV_KEY && ev.a == 0x17)) break;
            if (ev.type == NGUI_EV_KEY) on_key(ev.a, ev.b);
            else if (ev.type == NGUI_EV_BUTTON && (ev.c & ev.d & 1)) on_click(ev.a, ev.b, 0);
            else if (ev.type == NGUI_EV_BUTTON && (ev.c & ev.d & 2)) on_click(ev.a, ev.b, 1);
            else if (ev.type == NGUI_EV_RESIZE || ev.type == NGUI_EV_FOCUS) dirty = 1;
        }
        if (lm_poll(&M) > 0) dirty = 1;
    }
    gui->destroy_window(win);
    lm_free(&M);
    return 0;
}
