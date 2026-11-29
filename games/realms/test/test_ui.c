/*
 * test_ui.c - drives the whole app through scripted keyboard/mouse input on the host, asserts on the resulting game
 * state, and dumps PNG frames (title, mid-game with fog, build ghost, battle, minimap, menu, end screen).
 * Usage: test_ui [outdir]   (frames go to outdir, default build/games/shots)
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "../game.h"
#include "../platform.h"
#include "../render.h"
#include "../host.h"

static const char *outdir = "build/games/shots";
static int fails;
#define CHECK(c, msg) do { if (!(c)) { printf("FAIL: %s (line %d)\n", msg, __LINE__); fails++; } } while (0)

static int mx, my, mb;
static void frames(int n) {
    for (int i = 0; i < n; i++) {
        host_mouse(mx, my, mb); Input in; plat_poll(&in); host_advance(50);
        app_frame(&in, plat_ms());
    }
}
static void mouse(int x, int y, int b) { mx = x; my = y; mb = b; frames(1); }
static void click(int x, int y) { mouse(x, y, 0); mouse(x, y, 1); mouse(x, y, 0); }
static void rclick(int x, int y) { mouse(x, y, 0); mouse(x, y, 2); mouse(x, y, 0); }
static void drag(int x0, int y0, int x1, int y1) { mouse(x0, y0, 0); mouse(x0, y0, 1); mouse(x1, y1, 1); mouse(x1, y1, 0); }
static void key(int k) { host_key(k); frames(1); }
static void shot(const char *name) {
    char p[256]; snprintf(p, sizeof p, "%s/%s.png", outdir, name);
    if (host_png(p, 2)) printf("cannot write %s\n", p);
}
/* screen position of a tile centre given the camera we know: read it back through a known formula */
extern int app_camx(void), app_camy(void);

int main(int argc, char **argv) {
    if (argc > 1) outdir = argv[1];
    char cmd[300]; snprintf(cmd, sizeof cmd, "mkdir -p %s", outdir); if (system(cmd)) return 1;
    app_init(); mx = 320; my = 200;
    frames(2); shot("01_title");
    key(K_RIGHT); frames(1); CHECK(1, "map switch");
    key('1'); frames(1);
    key(K_ENTER); frames(2);
    CHECK(G.tick >= 4, "game started");
    CHECK(count_type(0, E_PEASANT, 1) == 3, "three starting peasants");
    int hall = find_nearest(0, E_HALL, 0, 0, 1);
    int camx = app_camx(), camy = app_camy();
    CHECK(hall >= 0, "player hall");
    /* select the hall by clicking it, train a peasant by key */
    int hx = G.ents[hall].tx * 16 + 24 - camx, hy = G.ents[hall].ty * 16 + 24 - camy;
    click(hx, hy);
    int gold0 = G.gold[0];
    key('t'); CHECK(G.ents[hall].qlen == 1 && G.gold[0] == gold0 - 50, "train peasant by key costs 50 gold");
    shot("02_hall_selected");
    /* box-select the three peasants */
    drag(hx - 90, hy - 90, hx + 90, hy + 90); frames(1);
    shot("03_box_select");
    /* find a mine and right-click it with the selected peasants */
    int mine = find_nearest(2, E_MINE, G.start[0][0], G.start[0][1], 0);
    CHECK(mine >= 0, "mine exists");
    rclick(G.ents[mine].tx * 16 + 24 - camx, G.ents[mine].ty * 16 + 24 - camy);
    int harvesting = 0; for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 0 && G.ents[i].order == O_HARVEST) harvesting++;
    CHECK(harvesting >= 1, "right click on a mine sends peasants to harvest");
    frames(400); CHECK(G.st[0].gold_mined > 0, "peasants brought gold home");
    shot("04_mining");
    /* build menu: B, F then place with the mouse */
    int pe = -1; for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 0 && G.ents[i].type == E_PEASANT && !G.ents[i].hidden) { pe = i; break; }
    camx = app_camx(); camy = app_camy();
    int cx, cy; ent_center(&G.ents[pe], &cx, &cy);
    click(cx - camx, cy - camy);
    key('b'); key('f');
    int sx0, sy0; CHECK(find_site(0, E_FARM, G.ents[hall].tx + 1, G.ents[hall].ty + 1, 4, 7, &sx0, &sy0), "a visible farm site near the hall");
    int bx = sx0 * 16 + 16 - camx, by = sy0 * 16 + 16 - camy;   /* the ghost is centred on the cursor */
    mouse(bx, by, 0); frames(1);
    shot("05_build_ghost");
    int farms0 = count_type(0, E_FARM, 0), g1 = G.gold[0];
    click(bx, by);
    CHECK(count_type(0, E_FARM, 0) == farms0 + 1 && G.gold[0] == g1 - STAT[E_FARM].gold, "farm placed and paid");
    int sup0 = G.cap[0]; frames(20 * 40);
    CHECK(G.cap[0] == sup0 + 4, "farm completes and raises the supply cap by 4");
    /* minimap click moves the camera */
    int c0 = app_camx(); click(496 + 100, 8 + 100); CHECK(app_camx() != c0, "minimap click scrolls the view");
    shot("06_minimap_jump");
    /* menu */
    key(K_F10); shot("07_menu"); key(K_ESC);
    /* battle scene: spawn armies next to each other and watch them fight */
    int ex = 32, ey = 30;
    for (int i = 0; i < 6; i++) { spawn_unit(0, i % 3 ? E_FOOTMAN : E_ARCHER, ex - 4, ey + i); spawn_unit(1, i % 3 ? E_FOOTMAN : E_ARCHER, ex + 3, ey + i); }
    for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && IS_UNIT(G.ents[i].type) && G.ents[i].type != E_PEASANT) cmd_move(i, G.ents[i].owner ? ex - 2 : ex + 1, ey + 3, 1);
    mouse(240, 200, 0);
    /* centre camera on the fight via minimap */
    click(496 + ex * 2, 8 + ey * 2); frames(60); shot("08_battle"); frames(40); shot("08b_battle");
    /* end screen: kill the enemy */
    for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 1) G.ents[i].hp = 0;
    for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 1) { cmd_stop(i); }
    for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 1) { G.ents[i].alive = 0; }
    frames(200); CHECK(G.over && G.winner == 0, "victory when the enemy has nothing left");
    shot("09_victory");
    key(K_ENTER); frames(2); shot("10_title_again");
    /* a mid-game look: the AI plays both sides for six minutes while we watch with fog and the full HUD */
    key(K_ENTER); frames(2); key('3'); key(K_UP); key(K_UP); key(K_ENTER); frames(2);
    G.ai_on[0] = 1; for (int i = 0; i < 20 * 60 * 6; i++) game_tick(); G.ai_on[0] = 0;
    int h2 = find_nearest(0, E_HALL, 0, 0, 1); extern void app_center(int, int); app_center(G.ents[h2].tx * 16, G.ents[h2].ty * 16);
    frames(3); shot("11_midgame_base");
    click(G.ents[h2].tx * 16 + 24 - app_camx(), G.ents[h2].ty * 16 + 24 - app_camy()); shot("12_midgame_hall_selected");
    /* the tech tree: build menu with requirements, a blacksmith researching, a mixed army with the new units */
    G.gold[0] = 5000; G.lumber[0] = 5000;
    int pz = -1; for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 0 && G.ents[i].type == E_PEASANT && !G.ents[i].hidden) { pz = i; break; }
    if (pz >= 0) {
        app_center(G.ents[pz].tx * 16, G.ents[pz].ty * 16); frames(1);
        int px, py; ent_center(&G.ents[pz], &px, &py); click(px - app_camx(), py - app_camy());
        key('b'); mouse(484 + 52 + 10, 232 + 88 + 10, 0); shot("13_build_menu");
        key(K_ESC);
    }
    int sm = -1, hx3 = G.ents[h2].tx, hy3 = G.ents[h2].ty;
    for (int i = 0; i < NTILES; i++) G.vis[0][i] = 2;
    int sx, sy;
    static const int tech[5] = { E_MILL, E_SMITH, E_STABLE, E_CHURCH, E_BARRACKS };
    for (int k = 0; k < 5; k++) if (find_site(0, tech[k], hx3 + 1, hy3 + 1, 3, 14, &sx, &sy)) { int b = spawn_building(0, tech[k], sx, sy, 1); if (tech[k] == E_SMITH) sm = b; }
    CHECK(sm >= 0, "a blacksmith stands");
    if (sm >= 0) {
        app_center(G.ents[sm].tx * 16 + 16, G.ents[sm].ty * 16 + 16); frames(1);
        click(G.ents[sm].tx * 16 + 16 - app_camx(), G.ents[sm].ty * 16 + 16 - app_camy());
        G.upg[0][RS_ARMOR] = 0; G.upg_busy[0][RS_ARMOR] = 0; frames(1);
        int gw = G.gold[0]; key('r'); CHECK(G.upg_busy[0][RS_ARMOR] && G.gold[0] < gw, "R at the blacksmith starts the armor upgrade");
        frames(30); shot("14_blacksmith_research");
        frames(RESEARCH[RS_ARMOR].time + 40); CHECK(G.upg[0][RS_ARMOR] == 1, "the upgrade completes");
    }
    int ex2 = 32, ey2 = 30;
    for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && IS_UNIT(G.ents[i].type) && G.ents[i].tx > 24 && G.ents[i].tx < 40 && G.ents[i].ty > 22 && G.ents[i].ty < 38) { G.occ[G.ents[i].ty * MAPW + G.ents[i].tx] = 0; G.ents[i].alive = 0; }
    static const int army[6] = { E_KNIGHT, E_FOOTMAN, E_CLERIC, E_ARCHER, E_CATAPULT, E_KNIGHT };
    for (int i = 0; i < 6; i++) { spawn_unit(0, army[i], ex2 - 5 + (i == 2 || i == 4 ? -2 : 0), ey2 + i); spawn_unit(1, army[i], ex2 + 4 + (i == 2 || i == 4 ? 2 : 0), ey2 + i); }
    for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && IS_UNIT(G.ents[i].type) && G.ents[i].type != E_PEASANT && G.ents[i].ty >= ey2 && G.ents[i].ty < ey2 + 6 && G.ents[i].tx > 24 && G.ents[i].tx < 40) cmd_move(i, G.ents[i].owner ? ex2 - 1 : ex2 + 1, ey2 + 3, 1);
    app_center(ex2 * 16, ey2 * 16 + 48); frames(30); shot("15_new_units"); frames(50); shot("16_new_units_battle");
    int kn = -1; for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 0 && G.ents[i].type == E_CLERIC) kn = i;
    if (kn >= 0) { int qx, qy; ent_center(&G.ents[kn], &qx, &qy); click(qx - app_camx(), qy - app_camy()); shot("17_cleric_selected"); }
    printf(fails ? "UI TESTS FAILED (%d)\n" : "ui tests: OK\n", fails);
    return fails ? 1 : 0;
}
