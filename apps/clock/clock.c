/* clock.efi: the analogue/digital Clock, a client of the GUI service (one window, redrawn when the second changes). */
#include <stdio.h>
#include "gfx.h"
#include "guicli.h"

#define CW 164                       /* client area (the frame adds 8x26: the classic 172x188 window) */
#define CH 162

static int clk_h, clk_m, clk_s, clk_y, clk_mo, clk_d;

static void two(char *d, int v) { d[0] = (char)('0' + v / 10 % 10); d[1] = (char)('0' + v % 10); }
static int sin60(int i) {                    /* sin(6 degrees * i) * 1000 */
    static const int q[16] = {0,105,208,309,407,500,588,669,743,809,866,914,951,978,995,1000};
    i = ((i % 60) + 60) % 60;
    int quad = i / 15, r = i % 15;
    switch (quad) { case 0: return q[r]; case 1: return q[15 - r]; case 2: return -q[r]; default: return -q[15 - r]; }
}
static void hand(int cx, int cy, int idx, int len, u32 col, int thick) {
    int x = cx + len * sin60(idx) / 1000, y = cy - len * sin60(idx + 15) / 1000;
    gfx_line(cx, cy, x, y, col);
    if (thick) { gfx_line(cx + 1, cy, x + 1, y, col); gfx_line(cx, cy + 1, x, y + 1, col); }
}

/* Read the wall clock; true when the displayed time changed. */
static int refresh(void) {
    int h, m, s, y, mo, d;
    if (!gui_wallclock(&y, &mo, &d, &h, &m, &s)) return 0;
    int changed = s != clk_s || m != clk_m || h != clk_h;
    clk_h = h; clk_m = m; clk_s = s; clk_y = y; clk_mo = mo; clk_d = d;
    return changed;
}

static void draw(const NovaGuiSurface *sf) {
    gfx_target(sf->pixels, sf->width, sf->height, sf->stride);
    int cw = sf->width;
    gfx_rect(0, 0, cw, sf->height, C_WHITE);
    int mx = cw / 2, my = 64;
    for (int i = 0; i < 60; i++) {
        int px = mx + 56 * sin60(i) / 1000, py = my - 56 * sin60(i + 15) / 1000;
        if (i % 15 == 0) gfx_rect(px - 1, py - 1, 3, 3, C_BLACK);
        else if (i % 5 == 0) gfx_rect(px, py, 2, 2, C_BLACK);
        else gfx_rect(px, py, 1, 1, C_DGRAY);
    }
    hand(mx, my, (clk_h % 12) * 5 + clk_m / 12, 30, C_BLACK, 1);
    hand(mx, my, clk_m, 44, C_BLACK, 1);
    hand(mx, my, clk_s, 50, C_RED, 0);
    gfx_rect(mx - 1, my - 1, 3, 3, C_BLACK);
    char t[16], d[16];
    two(t, clk_h); t[2] = ':'; two(t + 3, clk_m); t[5] = ':'; two(t + 6, clk_s); t[8] = 0;
    d[0] = (char)('0' + clk_y / 1000 % 10); d[1] = (char)('0' + clk_y / 100 % 10); two(d + 2, clk_y); d[4] = '-';
    two(d + 5, clk_mo); d[7] = '-'; two(d + 8, clk_d); d[10] = 0;
    gfx_sunken(12, 128, cw - 24, 24, C_WHITE);
    gfx_text_bold((cw - gfx_text_w(t)) / 2, 132, t, C_BLACK);
    gfx_text((cw - gfx_text_w(d)) / 2, 142, d, C_DGRAY);
}

#ifdef NOVA_HOST_TEST
void clock_test_state(char *out) { if (!clk_y) refresh(); sprintf(out, "%02d:%02d:%02d", clk_h, clk_m, clk_s); }
#endif

int main(int argc, char **argv) {
    (void)argc; (void)argv;
    NovaGui *gui = gui_get();
    if (!gui) { puts("clock: the GUI service is not available (start the desktop with `gui`)"); return 1; }
    int win = gui->create_window("Clock", CW, CH, 0);
    if (win < 0) { puts("clock: no desktop session (start it with `gui`)"); return 1; }
    gui->move_window(win, 420, 60);
    gui->set_icon(win, IC_CLOCK);
    refresh();
    int dirty = 1;
    for (;;) {
        if (dirty) { NovaGuiSurface sf; gui->get_surface(win, &sf); draw(&sf); gui->present(win, 0, 0, 0, 0); dirty = 0; }
        NovaGuiEvent ev;
        int r = gui->wait_event(&ev, 200);
        if (r < 0) break;
        if (r > 0) {
            if (ev.type == NGUI_EV_CLOSE || (ev.type == NGUI_EV_KEY && ev.a == 0x17)) break;     /* close gadget, Esc */
            if (ev.type == NGUI_EV_RESIZE || ev.type == NGUI_EV_FOCUS) dirty = 1;
        }
        if (refresh()) dirty = 1;
    }
    gui->destroy_window(win);
    return 0;
}
