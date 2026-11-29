/* Two fake GUI clients for the window-service tests (tests/host_gui.c links them as testa / testb).
 *   Alpha (the shell client): red window; 'b' starts Beta, 'c' runs a console command, 'q' quits.
 *   Beta: blue resizable window that paints a dot where the left button goes down; 'g' opens an exclusive full-screen
 *         window ("Game", green) which Esc closes again.
 * Every event they receive is logged as "[Alpha] ..." so the tests can check routing, focus and ordering. */
#include <stdio.h>
#include <string.h>
#include "gfx.h"
#include "guicli.h"

static void fill(NovaGui *g, int win, u32 c, const char *label) {
    NovaGuiSurface s; g->get_surface(win, &s);
    gfx_target(s.pixels, s.width, s.height, s.stride);
    gfx_rect(0, 0, s.width, s.height, c);
    gfx_text_bold(6, 6, label, C_WHITE);
    gfx_box(0, 0, s.width, s.height, C_BLACK);
    g->present(win, 0, 0, 0, 0);
}

static void log_event(const char *who, const NovaGuiEvent *e) {
    switch (e->type) {
    case NGUI_EV_KEY: printf("[%s] key scan=%d char=%d\n", who, e->a, e->b); break;
    case NGUI_EV_MOUSE: printf("[%s] mouse %d,%d buttons=%d\n", who, e->a, e->b, e->c); break;
    case NGUI_EV_BUTTON: printf("[%s] button %d,%d now=%d changed=%d\n", who, e->a, e->b, e->c, e->d); break;
    case NGUI_EV_FOCUS: printf("[%s] focus %s\n", who, e->a ? "gained" : "lost"); break;
    case NGUI_EV_CLOSE: printf("[%s] close request\n", who); break;
    case NGUI_EV_RESIZE: printf("[%s] resize %dx%d\n", who, e->a, e->b); break;
    default: break;
    }
}

int testa_main(int argc, char **argv) {
    (void)argc; (void)argv;
    NovaGui *g = gui_get();
    int win = g->create_window("Alpha", 200, 120, 0);
    g->move_window(win, 20, 50);
    fill(g, win, C_RED, "Alpha");
    for (;;) {
        NovaGuiEvent e;
        int r = g->wait_event(&e, -1);
        if (r <= 0) break;
        log_event("Alpha", &e);
        if (e.type == NGUI_EV_CLOSE) break;
        if (e.type == NGUI_EV_KEY && e.b == 'q') break;
        if (e.type == NGUI_EV_KEY && e.b == 'b') printf("[Alpha] launch Beta -> %d\n", g->launch("/apps/testb", "testb", NGUI_LAUNCH_SINGLE));
        if (e.type == NGUI_EV_KEY && e.b == 'c') printf("[Alpha] console status %d\n", g->run_console("echo hello"));
        if (e.type == NGUI_EV_FOCUS) fill(g, win, e.a ? C_RED : C_DRED, "Alpha");
    }
    g->destroy_window(win);
    return 0;
}

int testb_main(int argc, char **argv) {
    (void)argc; (void)argv;
    NovaGui *g = gui_get();
    int win = g->create_window("Beta", 180, 100, NGUI_WF_RESIZABLE), game = 0;
    g->move_window(win, 120, 90);
    fill(g, win, C_BLUE, "Beta");
    for (;;) {
        NovaGuiEvent e;
        int r = g->wait_event(&e, 100);
        if (r < 0) break;
        if (r == 0) continue;
        log_event(e.win == game && game ? "Game" : "Beta", &e);
        if (e.type == NGUI_EV_CLOSE && e.win == win) break;
        if (e.type == NGUI_EV_RESIZE) fill(g, e.win, C_BLUE, "Beta");
        if (e.type == NGUI_EV_BUTTON && e.win == win && (e.d & 1) && (e.c & 1)) {
            NovaGuiSurface s; g->get_surface(win, &s);
            gfx_target(s.pixels, s.width, s.height, s.stride);
            gfx_disc(e.a, e.b, 4, C_YELLOW); g->present(win, 0, 0, 0, 0);
        }
        if (e.type == NGUI_EV_KEY && e.win == win && e.b == 'g' && !game) {
            game = g->create_window("Game", 640, 400, NGUI_WF_FULLSCREEN);
            fill(g, game, C_GREEN, "Game: full screen, Esc to leave");
        } else if (e.type == NGUI_EV_KEY && game && e.win == game && e.a == 0x17) { g->destroy_window(game); game = 0; }
    }
    if (game) g->destroy_window(game);
    g->destroy_window(win);
    return 0;
}
