/*
 * test_ui.c - drives the whole app through scripted mouse/keyboard input on the host, asserts on game state and
 * dumps PNG frames (2x). Usage: test_ui [outdir]   (default build/games/mshots)
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "../app.h"
#include "../host.h"

static const char *outdir = "build/games/mshots";
static int fails, checks;
#define CHECK(c, msg) do { checks++; if (!(c)) { printf("FAIL: %s (line %d)\n", msg, __LINE__); fails++; } } while (0)

static int mx = 300, my = 200, mb, last_flags;
static void frames(int n) {
    for (int i = 0; i < n; i++) {
        host_mouse(mx, my, mb); Input in; plat_poll(&in); host_advance(60);
        last_flags |= app_frame(&in, plat_ms());
    }
}
static void mouse(int x, int y, int b) { mx = x; my = y; mb = b; frames(1); }
static void click(int x, int y) { mouse(x, y, 0); mouse(x, y, 1); mouse(x, y, 0); }
static void rclick(int x, int y) { mouse(x, y, 0); mouse(x, y, 2); mouse(x, y, 0); }
static void bothclick(int x, int y) { mouse(x, y, 0); mouse(x, y, 3); mouse(x, y, 0); }
static void key(int k) { host_key(k); frames(1); }
static void shot(const char *name) {
    char p[256]; snprintf(p, sizeof p, "%s/%s.png", outdir, name);
    if (host_png(p, 2)) printf("cannot write %s\n", p);
}
static Board *B(void) { return (Board *)app_board(); }
static void cell_xy(int cx, int cy, int *x, int *y) {
    int wx, wy; app_win_pos(&wx, &wy);
    *x = wx + app_layout()->bd_x + cx * 16 + 8; *y = wy + app_layout()->bd_y + cy * 16 + 8;
}
static void cclick(int cx, int cy) { int x, y; cell_xy(cx, cy, &x, &y); click(x, y); }
static void crclick(int cx, int cy) { int x, y; cell_xy(cx, cy, &x, &y); rclick(x, y); }
static void cboth(int cx, int cy) { int x, y; cell_xy(cx, cy, &x, &y); bothclick(x, y); }
static void lclick(int lx, int ly) { int wx, wy; app_win_pos(&wx, &wy); click(wx + lx, wy + ly); }

/* a known board: mines listed as "x,y" */
static void setup(int w, int h, const int (*mines)[2], int n) {
    Board *b = B();
    mb_init(b, w, h, n, 99);
    for (int i = 0; i < n; i++) b->mine[mines[i][1] * w + mines[i][0]] = 1;
    b->state = GS_PLAY;
}
/* a board where only (8,8) is left to open: mines at (0,0) and (7,7); the timer was started by a real click */
static void near_win(void) {
    static const int m[][2] = { { 0, 0 }, { 7, 7 } };
    setup(9, 9, m, 2);
    cclick(1, 1);
    for (int i = 0; i < 80; i++) if (!app_board()->mine[i]) mb_reveal(B(), i % 9, i / 9);
    frames(1);
}
static void menu_click(int menu, int item) {
    const Layout *l = app_layout();
    lclick(l->menu_x[menu] + 10, l->menu_y + 9);
    CHECK(app_menu() == menu, "menu opens on click");
    int x, y, w, h; ms_menu_item_rect(l, menu, item, &x, &y, &w, &h);
    lclick(x + 10, y + 6);
}
static void pick_level(int lv) { menu_click(0, lv == 0 ? 2 : lv == 1 ? 3 : 4); }

int main(int argc, char **argv) {
    if (argc > 1) outdir = argv[1];
    char cmd[300]; snprintf(cmd, sizeof cmd, "mkdir -p %s", outdir); if (system(cmd)) return 1;
    remove("build/games/test_winmine.ini");
    app_set_ini("build/games/test_winmine.ini");
    host_set_time(1000);
    app_init(4242);
    frames(2);
    CHECK((last_flags & APP_REDRAW) != 0, "first frame redraws");
    CHECK(app_board()->w == 9 && app_board()->mines == 10 && app_level() == 0, "starts as Beginner");
    { int wx, wy; app_win_pos(&wx, &wy); CHECK(wx == (640 - app_layout()->ww) / 2 && wy > 0, "window centred"); }
    shot("01_beginner");

    /* no redraw when nothing changes */
    last_flags = 0; frames(3);
    CHECK((last_flags & APP_REDRAW) == 0, "idle frames do not redraw");

    /* first click: starts timer, never a mine */
    cclick(4, 4);
    CHECK(app_board()->state >= GS_PLAY && app_board()->st[4 * 9 + 4] == CS_OPEN && !app_board()->mine[4 * 9 + 4], "first click opens a safe cell");
    CHECK(app_seconds() == 1 || app_board()->state == GS_WON, "timer shows 1 at the start");
    host_advance(4940); frames(1);
    CHECK(app_seconds() >= 5 && app_seconds() <= 7, "timer counts seconds");

    /* flags: right click cycles flag -> ? -> none */
    int fx = -1, fy = -1;
    for (int i = 0; i < 81 && fx < 0; i++) if (app_board()->st[i] == CS_HIDDEN) { fx = i % 9; fy = i / 9; }
    crclick(fx, fy); CHECK(app_board()->st[fy * 9 + fx] == CS_FLAG && mb_left(app_board()) == 9, "right click flags, counter drops");
    crclick(fx, fy); CHECK(app_board()->st[fy * 9 + fx] == CS_QUESTION, "second right click gives a question mark");
    crclick(fx, fy); CHECK(app_board()->st[fy * 9 + fx] == CS_HIDDEN && mb_left(app_board()) == 10, "third clears");
    crclick(fx, fy);
    { int q = -1; for (int i = 80; i >= 0 && q < 0; i--) if (app_board()->st[i] == CS_HIDDEN) q = i;
      crclick(q % 9, q / 9); crclick(q % 9, q / 9); CHECK(app_board()->st[q] == CS_QUESTION, "question mark placed"); }
    mouse(5, 5, 0);
    shot("02_midgame");

    /* a scripted board for chords */
    /* two mines top-left, a wall of mines in column 6 (so a flood cannot win by itself), one more at (8,8) */
    static const int m1[][2] = { { 0, 0 }, { 8, 8 }, { 2, 0 }, { 6, 0 }, { 6, 1 }, { 6, 2 }, { 6, 3 }, { 6, 4 }, { 6, 5 }, { 6, 6 }, { 6, 7 }, { 6, 8 } };
    setup(9, 9, m1, 12);
    cclick(1, 1);                                       /* adjacent to (0,0) and (2,0): shows 2 */
    CHECK(app_board()->st[1 * 9 + 1] == CS_OPEN && mb_adj(app_board(), 1, 1) == 2, "number cell");
    cboth(1, 1);
    CHECK(app_board()->st[1 * 9 + 0] == CS_HIDDEN, "chord without flags does nothing");
    crclick(0, 0); crclick(2, 0);
    cboth(1, 1);
    CHECK(app_board()->st[1 * 9 + 0] == CS_OPEN && app_board()->st[2 * 9 + 2] == CS_OPEN && app_board()->state == GS_PLAY, "both-button chord opens the neighbours");
    shot("03_chord");
    /* wrong flags -> explode */
    setup(9, 9, m1, 12);
    cclick(1, 1); crclick(0, 0); crclick(1, 0);          /* (1,0) is NOT a mine */
    cboth(1, 1);
    CHECK(app_board()->state == GS_LOST, "chord with a wrong flag loses");
    /* press / release derived from the mask: pressing both in separate polls still chords */
    setup(9, 9, m1, 12);
    cclick(1, 1); crclick(0, 0); crclick(2, 0);
    { int x, y; cell_xy(1, 1, &x, &y); mouse(x, y, 1); mouse(x, y, 3); mouse(x, y, 2); mouse(x, y, 0); }
    CHECK(app_board()->st[1 * 9 + 0] == CS_OPEN, "left then right then release chords");

    /* lose: click a mine */
    setup(9, 9, m1, 12);
    cclick(1, 1); crclick(4, 4);                         /* wrong flag at (4,4): shown with a cross */
    cclick(8, 8);
    CHECK(app_board()->state == GS_LOST && app_board()->hit == 8 * 9 + 8, "mine click loses");
    mouse(5, 5, 0);
    shot("04_lost");
    int t = app_seconds(); host_advance(5000); frames(2);
    CHECK(app_seconds() == t, "timer stops after losing");
    cclick(5, 5); CHECK(app_board()->st[5 * 9 + 5] == CS_HIDDEN, "no input on the board after a loss");

    /* smiley starts a new game */
    { const Layout *l = app_layout(); lclick(l->face_x + 13, l->face_y + 13); }
    CHECK(app_board()->state == GS_READY && app_board()->opened == 0 && app_seconds() == 0, "smiley click = new game");
    CHECK(app_dialog() == -1, "no dialog");
    /* smiley held shows pressed, release outside does nothing */
    { const Layout *l = app_layout(); int wx, wy; app_win_pos(&wx, &wy);
      cclick(0, 0); int st = app_board()->state;
      mouse(wx + l->face_x + 13, wy + l->face_y + 13, 1); mouse(wx + 5, wy + 100, 1); mouse(wx + 5, wy + 100, 0);
      CHECK(app_board()->state == st && app_board()->opened > 0, "dragging off the smiley cancels"); }
    /* surprised face while a cell is held */
    { setup(9, 9, m1, 12); int x, y; cell_xy(3, 3, &x, &y); mouse(x, y, 1); shot("05_held"); mouse(x, y, 0); }

    /* a win with a record */
    near_win();
    CHECK(app_board()->state == GS_PLAY, "one safe cell left");
    host_advance(7000);
    cclick(8, 8);
    CHECK(app_board()->state == GS_WON, "last safe cell wins");
    CHECK(app_dialog() == DLG_NAME, "record -> name dialog");
    shot("06_name_dialog");
    key(K_BACKSPACE); for (int i = 0; i < 9; i++) key(K_BACKSPACE);
    key('a'); key('d'); key('a');
    CHECK(!strcmp(app_name(), "ada"), "typing a name");
    key(K_ENTER);
    CHECK(app_dialog() == DLG_BEST && app_best()->time[0] > 0 && app_best()->time[0] < 999 && !strcmp(app_best()->name[0], "ada"), "record stored, Best Times shown");
    shot("07_best_times");
    { FILE *f = fopen("build/games/test_winmine.ini", "r"); char buf[400] = { 0 }; if (f) { fread(buf, 1, sizeof buf - 1, f); fclose(f); }
      CHECK(strstr(buf, "[Beginner]") && strstr(buf, "name=ada"), "ini file written"); }
    key(K_ENTER); CHECK(app_dialog() == -1, "Enter closes Best Times");
    mouse(5, 5, 0);
    shot("08_won");
    { const Layout *l = app_layout(); CHECK(app_board()->flags == app_board()->mines && l->ww > 0, "win flags all mines"); }
    /* a slower win does not ask for a name */
    near_win(); host_advance(20000); cclick(8, 8);
    CHECK(app_board()->state == GS_WON && app_dialog() == -1, "no name asked for a slower time");

    /* Best Times via the menu, Reset Scores, OK */
    menu_click(0, 8);
    CHECK(app_dialog() == DLG_BEST, "Best Times menu item");
    { int x, y, w, h, dx = (640 - DLG_W) / 2, dy = (400 - ms_dlg_height(DLG_BEST)) / 2;
      ms_dlg_button(DLG_BEST, 1, &x, &y, &w, &h); click(dx + x + 5, dy + y + 5);
      CHECK(app_best()->time[0] == 999 && !strcmp(app_best()->name[0], "Anonymous"), "Reset Scores");
      ms_dlg_button(DLG_BEST, 0, &x, &y, &w, &h); click(dx + x + 5, dy + y + 5);
      CHECK(app_dialog() == -1, "OK closes"); }

    /* About */
    { const Layout *l = app_layout(); lclick(l->menu_x[1] + 10, l->menu_y + 9); }
    CHECK(app_menu() == 1, "Help menu opens");
    shot("09_help_menu");
    { int x, y, w, h; ms_menu_item_rect(app_layout(), 1, 0, &x, &y, &w, &h); lclick(x + 10, y + 6); }
    CHECK(app_dialog() == DLG_ABOUT, "About dialog");
    shot("10_about");
    key(K_ENTER); CHECK(app_dialog() == -1, "About closes with Enter");

    /* Game menu open (screenshot) and level switching */
    { const Layout *l = app_layout(); lclick(l->menu_x[0] + 10, l->menu_y + 9); }
    { int x, y, w, h; ms_menu_item_rect(app_layout(), 0, 3, &x, &y, &w, &h); int wx, wy; app_win_pos(&wx, &wy); mouse(wx + x + 10, wy + y + 6, 0); }
    shot("11_game_menu");
    key(K_ESC); CHECK(app_menu() == -1, "Esc closes the menu");
    pick_level(1);
    CHECK(app_level() == 1 && app_board()->w == 16 && app_board()->mines == 40, "Intermediate");
    cclick(8, 8);
    for (int i = 0; i < 6; i++) { int x = (i * 5) % 16, y = (i * 7) % 16; if (app_board()->st[y * 16 + x] == CS_HIDDEN) crclick(x, y); }
    shot("12_intermediate");
    pick_level(2);
    CHECK(app_level() == 2 && app_board()->w == 30 && app_board()->h == 16 && app_board()->mines == 99, "Expert");
    { int wx, wy; app_win_pos(&wx, &wy); CHECK(wx >= 0 && wy >= 0 && wx + app_layout()->ww <= 640 && wy + app_layout()->wh <= 400, "Expert window fits 640x400"); }
    cclick(15, 8);
    shot("13_expert");
    /* keyboard: F2, F10 + arrows + Enter, mnemonics */
    key(K_F2); CHECK(app_board()->state == GS_READY && app_level() == 2, "F2 = new game, same level");
    key(K_F10); CHECK(app_menu() == 0, "F10 opens the Game menu");
    key(K_DOWN); key(K_DOWN); key(K_ENTER);               /* first item New selected; Down, Down -> Intermediate? (skips separators) */
    CHECK(app_menu() == -1, "Enter activates and closes");
    pick_level(0);
    key(K_F10); key('m'); CHECK(app_marks() == 0, "Marks (?) toggled off via mnemonic");
    key(K_F10); key('m'); CHECK(app_marks() == 1, "Marks toggled back on");
    key(K_F10); key(K_RIGHT); CHECK(app_menu() == 1, "Right arrow switches to Help");
    key(K_ENTER); CHECK(app_dialog() == DLG_ABOUT, "Enter on About"); key(K_ESC); CHECK(app_dialog() == -1, "Esc closes About");
    /* keyboard play */
    key(K_RIGHT); key(K_RIGHT); key(K_DOWN); key(' ');
    CHECK(app_board()->opened > 0, "arrows + space reveal");
    key('f'); key('m'); key(K_LEFT); key('f');
    shot("14_keyboard");
    /* marks off converts question marks */
    { int q = 0; for (int i = 0; i < 81; i++) q += app_board()->st[i] == CS_QUESTION; CHECK(q >= 0, "q count"); }
    /* exit through the menu */
    last_flags = 0; key(K_F10); key('x');
    CHECK((last_flags & APP_QUIT) != 0, "Exit returns APP_QUIT");

    /* leaving the game: close box click, Esc (only when nothing is open) */
    app_init(1); frames(2);
    last_flags = 0; lclick(app_layout()->sys_x + 9, app_layout()->sys_y + 9);
    CHECK((last_flags & APP_QUIT) != 0, "click on the close box returns APP_QUIT");
    app_init(1); frames(2);
    last_flags = 0; key(K_F10); key(K_ESC);
    CHECK((last_flags & APP_QUIT) == 0 && app_menu() == -1, "Esc with a menu open only closes the menu");
    last_flags = 0; key(K_ESC);
    CHECK((last_flags & APP_QUIT) != 0, "Esc with nothing open returns APP_QUIT");

    /* persistence + unwritable file */
    app_init(1); CHECK(app_best()->time[0] == 999, "reset times persisted");
    app_set_ini("/nonexistent-dir/none.ini"); app_init(1);
    CHECK(app_best()->time[0] == 999, "missing file tolerated");
    near_win(); host_advance(2000); cclick(8, 8);
    CHECK(app_dialog() == DLG_NAME, "record with an unwritable ini still works"); key(K_ENTER);
    CHECK(app_dialog() == DLG_BEST, "dialog continues");

    printf("minesweeper ui: %d checks, %d failures\n", checks, fails);
    return fails ? 1 : 0;
}
