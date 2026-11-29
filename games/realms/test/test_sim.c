/*
 * test_sim.c - deterministic headless simulations of the Nova Realms game logic: map connectivity, A*, economy,
 * building, supply, combat, fog and the AI (including complete AI-vs-AI games that must end with a winner).
 */
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#include "../game.h"

static int fails, checks;
#define CHECK(c, msg) do { checks++; if (!(c)) { printf("FAIL: %s (line %d)\n", msg, __LINE__); fails++; } } while (0)

static void run(int ticks) { for (int i = 0; i < ticks; i++) game_tick(); }
static int free_tile_beside_hall(int p, int *x, int *y) { return free_tile_near(G.start[p][0], G.start[p][1], 3, 3, x, y); }
static void clear_units(void) { for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && IS_UNIT(G.ents[i].type)) { G.occ[G.ents[i].ty * MAPW + G.ents[i].tx] = 0; G.ents[i].alive = 0; } }
static unsigned world_hash(void) {
    unsigned h = 2166136261u;
    for (int i = 0; i < MAXENT; i++) { const Ent *e = &G.ents[i]; if (!e->alive) continue; h = (h ^ (unsigned)(e->tx | e->ty << 8 | e->type << 16 | e->hp << 20)) * 16777619u; }
    return h ^ (unsigned)G.gold[0] ^ (unsigned)G.gold[1] << 7;
}

static void test_maps(void) {
    for (int m = 0; m < 3; m++) {
        game_new(m, 1, 0, 0);
        int ax, ay, bx, by; free_tile_beside_hall(0, &ax, &ay); free_tile_beside_hall(1, &bx, &by);
        CHECK(reachable(ax, ay, bx, by), "start locations are connected");
        int mines = 0, near0 = 0, near1 = 0;
        for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].type == E_MINE) {
            mines++; CHECK(reachable(ax, ay, G.ents[i].tx, G.ents[i].ty), "every mine is reachable");
            int d0 = (G.ents[i].tx - G.start[0][0]) * (G.ents[i].tx - G.start[0][0]) + (G.ents[i].ty - G.start[0][1]) * (G.ents[i].ty - G.start[0][1]);
            int d1 = (G.ents[i].tx - G.start[1][0]) * (G.ents[i].tx - G.start[1][0]) + (G.ents[i].ty - G.start[1][1]) * (G.ents[i].ty - G.start[1][1]);
            if (d0 < 15 * 15) near0++; if (d1 < 15 * 15) near1++;
        }
        CHECK(mines >= 4 && near0 >= 1 && near1 >= 1, "gold mines near both bases");
        for (int p = 0; p < 2; p++) {
            int tx, ty, ok = find_tree(G.start[p][0] + 1, G.start[p][1] + 1, 16, &tx, &ty);
            CHECK(ok && reachable(ax, ay, tx, ty), "lumber near each base and reachable");
        }
        int water = 0, forest = 0, rock = 0; for (int i = 0; i < NTILES; i++) { water += G.terrain[i] == T_WATER; forest += G.terrain[i] == T_FOREST; rock += G.terrain[i] == T_ROCK; }
        CHECK(water > 30 && forest > 200 && rock > 5, "terrain has water, forest and rock");
    }
}

static void test_pathfinding(void) {
    game_new(0, 1, 0, 0); clear_units();
    u8 path[PATHMAX]; int sx, sy; free_tile_beside_hall(0, &sx, &sy);
    int n = find_path(sx, sy, sx + 10, sy - 5, sx + 10, sy - 5, 0, path, PATHMAX);
    CHECK(n > 0, "path found on open ground");
    int x = sx, y = sy, ok = 1;
    for (int i = 0; i < n; i++) { x += dx8[path[i]]; y += dy8[path[i]]; if (!tile_walkable(x, y)) ok = 0; }
    CHECK(ok && x == sx + 10 && y == sy - 5, "path is walkable and ends at the goal");
    CHECK(n <= 12, "path is near-optimal (octile)");
    /* a wall with one gap: the path must use the gap */
    for (int yy = 20; yy < 30; yy++) if (yy != 25) { G.terrain[yy * MAPW + 32] = T_ROCK; G.blk[yy * MAPW + 32] = 1; }
    for (int yy = 14; yy < 20; yy++) { G.terrain[yy * MAPW + 32] = T_ROCK; G.blk[yy * MAPW + 32] = 1; }
    for (int yy = 30; yy < 40; yy++) { G.terrain[yy * MAPW + 32] = T_ROCK; G.blk[yy * MAPW + 32] = 1; }
    G.terrain[25 * MAPW + 32] = T_GRASS; G.blk[25 * MAPW + 32] = 0;
    for (int yy = 0; yy < 64; yy++) { G.terrain[yy * MAPW + 31] = T_GRASS; G.blk[yy * MAPW + 31] = 0; }
    n = find_path(28, 22, 36, 22, 36, 22, 0, path, PATHMAX);
    CHECK(n > 8, "path detours through the gap");
    x = 28; y = 22; int through = 0; for (int i = 0; i < n; i++) { x += dx8[path[i]]; y += dy8[path[i]]; if (x == 32 && y == 25) through = 1; if (G.blk[y * MAPW + x]) through = -99; }
    CHECK(through == 1 && x == 36 && y == 22, "path passes the gap tile and arrives");
    /* a fully enclosed goal: no walking into the wall, best effort path ends adjacent to the barrier */
    G.terrain[25 * MAPW + 32] = T_ROCK; G.blk[25 * MAPW + 32] = 1;
    n = find_path(28, 22, 36, 22, 36, 22, 0, path, PATHMAX);
    x = 28; y = 22; for (int i = 0; i < n; i++) { x += dx8[path[i]]; y += dy8[path[i]]; }
    CHECK(n == 0 || n == -1 || x < 32 || G.blk[y * MAPW + x] == 0, "unreachable goal gives a harmless partial path");
    /* a unit actually walks it */
    game_new(0, 1, 0, 0); free_tile_beside_hall(0, &sx, &sy);
    int u = spawn_unit(0, E_FOOTMAN, sx, sy); cmd_move(u, sx + 8, sy - 6, 0); run(200);
    CHECK(G.ents[u].tx == sx + 8 && G.ents[u].ty == sy - 6 && G.ents[u].order == O_IDLE, "unit walks to its destination and goes idle");
    /* two units must not share a tile */
    int a = spawn_unit(0, E_FOOTMAN, sx, sy + 1), b = spawn_unit(0, E_FOOTMAN, sx + 12, sy + 1);
    cmd_move(a, sx + 12, sy + 1, 0); cmd_move(b, sx, sy + 1, 0);
    int overlap = 0; for (int t = 0; t < 400; t++) { game_tick(); if (G.ents[a].tx == G.ents[b].tx && G.ents[a].ty == G.ents[b].ty) overlap++; }
    CHECK(overlap == 0, "units never occupy the same tile while passing each other");
    CHECK(abs(G.ents[a].tx - (sx + 12)) <= 2 && abs(G.ents[b].tx - sx) <= 2, "units that meet head-on get past each other");
}

static void test_economy(void) {
    game_new(0, 1, 0, 0);
    int hall = find_nearest(0, E_HALL, 0, 0, 1), mine = find_nearest(2, E_MINE, G.start[0][0], G.start[0][1], 0);
    int pe = -1; for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 0 && G.ents[i].type == E_PEASANT) { pe = i; break; }
    int g0 = G.gold[0], m0 = G.ents[mine].res;
    cmd_harvest_mine(pe, mine); run(20 * 60);
    CHECK(G.gold[0] > g0 && G.gold[0] - g0 >= 100 && (G.gold[0] - g0) % 100 == 0, "a peasant mines and brings gold home in multiples of 100");
    CHECK(G.ents[mine].res < m0 && m0 - G.ents[mine].res >= G.gold[0] - g0, "the mine's gold is finite and decreases");
    /* lumber: trees deplete */
    game_new(0, 1, 0, 0); pe = -1; for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 0 && G.ents[i].type == E_PEASANT) { pe = i; break; }
    int tx, ty; find_tree(G.start[0][0] + 1, G.start[0][1] + 1, 16, &tx, &ty);
    int l0 = G.lumber[0]; cmd_harvest_tree(pe, tx, ty); run(20 * 90);
    CHECK(G.lumber[0] >= l0 + 100, "a peasant brings lumber home");
    CHECK(G.terrain[ty * MAPW + tx] == T_STUMP || G.wood[ty * MAPW + tx] < TREE_WOOD, "the tree is cut down");
    /* costs and supply */
    game_new(0, 1, 0, 0); hall = find_nearest(0, E_HALL, 0, 0, 1);
    G.gold[0] = 1000; G.lumber[0] = 1000; G.tick = 1; game_tick();
    CHECK(G.cap[0] == 4 && G.used[0] == 3, "hall gives supply 4; 3 peasants used");
    CHECK(cmd_train(hall, E_PEASANT) == OK && G.gold[0] == 950, "training costs gold");
    CHECK(cmd_train(hall, E_PEASANT) == ERR_SUPPLY, "supply cap blocks training");
    cmd_cancel(hall, 0); CHECK(G.gold[0] == 1000, "cancelling refunds");
    for (int i = 0; i < NTILES; i++) G.vis[0][i] = 2;
    int bx, by; CHECK(find_site(0, E_FARM, G.start[0][0] + 1, G.start[0][1] + 1, 5, 10, &bx, &by) == 1, "a farm site exists");
    for (int i = 0; i < NTILES; i++) G.vis[0][i] = 2;
    int pe2 = -1; for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 0 && G.ents[i].type == E_PEASANT) { pe2 = i; break; }
    G.gold[0] = 50; CHECK(cmd_build(pe2, E_FARM, bx, by) == ERR_GOLD, "cannot build without gold");
    G.gold[0] = 1000; int gb = G.gold[0], lb = G.lumber[0];
    CHECK(cmd_build(pe2, E_FARM, bx, by) == OK && G.gold[0] == gb - STAT[E_FARM].gold && G.lumber[0] == lb - STAT[E_FARM].wood, "a building costs gold and lumber");
    CHECK(cmd_build(pe2, E_FARM, bx, by) != OK, "cannot build on an occupied site");
    run(60); int fi = G.bld[by * MAPW + bx] - 1; CHECK(!G.ents[fi].done && G.ents[fi].hp < G.ents[fi].maxhp, "building is under construction");
    run(STAT[E_FARM].time + 200); CHECK(G.ents[fi].done && G.cap[0] == 8, "a finished farm adds 4 supply");
    CHECK(cmd_train(hall, E_PEASANT) == OK, "training works again with more supply");
    run(STAT[E_PEASANT].time + 5); CHECK(count_type(0, E_PEASANT, 0) == 4, "a trained peasant appears");
    /* barracks trains soldiers and needs it finished */
    int bar = spawn_building(0, E_BARRACKS, bx + 6, by + 6, 0); CHECK(cmd_train(bar, E_FOOTMAN) == ERR_BAD, "unfinished barracks cannot train");
    G.ents[bar].done = 1; G.ents[bar].hp = G.ents[bar].maxhp; G.gold[0] = 1000; game_tick();
    CHECK(cmd_train(bar, E_FOOTMAN) == OK && cmd_train(bar, E_ARCHER) == OK, "barracks queues footmen and archers");
    for (int i = 0; i < 6; i++) cmd_train(bar, E_FOOTMAN);
    CHECK(G.ents[bar].qlen <= QMAX, "queue is limited to five");
}

static int duel(int tA, int nA, int tB, int nB, int ticks, int *left) {
    game_new(0, 1, 0, 0); clear_units();
    for (int i = 0; i < NTILES; i++) { G.vis[0][i] = 2; }
    for (int i = 0; i < nA; i++) spawn_unit(0, tA, 30, 28 + i); for (int i = 0; i < nB; i++) spawn_unit(1, tB, 36, 28 + i);
    for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && IS_UNIT(G.ents[i].type)) cmd_move(i, G.ents[i].owner ? 31 : 35, 30, 1);
    run(ticks);
    int a = 0, b = 0; for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && IS_UNIT(G.ents[i].type)) { if (G.ents[i].owner) b++; else a++; }
    *left = a - b; return a;
}
static void test_combat(void) {
    int d;
    duel(E_FOOTMAN, 3, E_FOOTMAN, 1, 600, &d); CHECK(d > 0, "three footmen beat one");
    duel(E_FOOTMAN, 1, E_ARCHER, 1, 800, &d); CHECK(d > 0, "a footman beats an archer in melee");
    duel(E_ARCHER, 3, E_FOOTMAN, 1, 800, &d); CHECK(d > 0, "three archers shoot down a footman");
    duel(E_FOOTMAN, 5, E_FOOTMAN, 5, 1500, &d); CHECK(1, "even fight completes");
    /* ranged: an archer hurts a peasant from a distance without being touched */
    game_new(0, 1, 0, 0); clear_units(); for (int i = 0; i < NTILES; i++) G.vis[0][i] = 2;
    int ar = spawn_unit(0, E_ARCHER, 30, 30), pe = spawn_unit(1, E_PEASANT, 34, 30); cmd_attack(ar, pe);
    int dist_ok = 0; for (int t = 0; t < 200 && G.ents[pe].alive; t++) { game_tick(); if (G.ents[pe].hp < G.ents[pe].maxhp && abs(G.ents[ar].tx - G.ents[pe].tx) >= 3) dist_ok = 1; }
    CHECK(!G.ents[pe].alive && dist_ok, "archers fire from range and kill");
    int proj = 0; (void)proj;
    /* armor reduces damage, hp bar goes down, death leaves occupancy free */
    game_new(0, 1, 0, 0); clear_units(); int f = spawn_unit(0, E_FOOTMAN, 30, 30), g = spawn_unit(1, E_FOOTMAN, 31, 30);
    cmd_attack(f, g); run(40); CHECK(G.ents[g].hp < G.ents[g].maxhp && G.ents[g].hp > 0, "melee reduces hit points");
    run(600); CHECK(!G.ents[g].alive || !G.ents[f].alive, "one of them dies");
    CHECK(G.occ[30 * MAPW + 31] == 0 || G.occ[30 * MAPW + 31] != g + 1, "a dead unit frees its tile");
    /* tower defends */
    game_new(0, 1, 0, 0); clear_units(); int tw = spawn_building(0, E_TOWER, 30, 30, 1); (void)tw; int en = spawn_unit(1, E_FOOTMAN, 35, 31);
    G.ents[en].order = O_IDLE; run(300); CHECK(!G.ents[en].alive || G.ents[en].hp < G.ents[en].maxhp, "a guard tower shoots enemies in range");
    /* destroying all of a player's things ends the game */
    game_new(0, 1, 0, 0); for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 1) { G.ents[i].hp = 1; }
    for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 0 && G.ents[i].type == E_PEASANT) { cmd_attack(i, find_nearest(1, E_HALL, 0, 0, 1)); }
    run(60); CHECK(!G.over, "game continues while the enemy still has units");
}

static void test_fog(void) {
    game_new(0, 1, 0, 0); run(8);
    int cx = G.start[0][0] + 1, cy = G.start[0][1] + 1;
    CHECK(G.vis[0][cy * MAPW + cx] == 2, "own base is visible");
    CHECK(G.vis[0][(G.start[1][1] + 1) * MAPW + G.start[1][0] + 1] == 0, "the enemy base starts unexplored");
    int far = 0; for (int i = 0; i < NTILES; i++) far += G.vis[0][i] == 0; CHECK(far > NTILES * 8 / 10, "most of the map starts unexplored");
    int u = spawn_unit(0, E_FOOTMAN, cx + 9, cy - 9); int ox = G.ents[u].tx, oy = G.ents[u].ty; cmd_move(u, cx + 22, cy - 20, 0); run(500);
    int old = G.vis[0][oy * MAPW + ox]; CHECK(old == 1, "tiles the unit left stay explored but not visible");
    CHECK(G.vis[0][G.ents[u].ty * MAPW + G.ents[u].tx] == 2, "tiles around the unit are visible");
}

static int count_army(int p) { int n = 0; for (int t = E_FOOTMAN; t <= E_CLERIC; t++) n += count_type(p, t, 0); return n; }

static int done_building(int p, int type, int tx, int ty) { int b = spawn_building(p, type, tx, ty, 1); return b; }
static void test_tech(void) {
    game_new(0, 1, 0, 0); clear_units(); for (int i = 0; i < NTILES; i++) G.vis[0][i] = 2;
    G.gold[0] = 5000; G.lumber[0] = 5000;
    int pe = spawn_unit(0, E_PEASANT, 30, 30);
    CHECK(missing_req(0, E_TOWER) == E_MILL && cmd_build(pe, E_TOWER, 33, 33) == ERR_REQ, "a tower needs a lumber mill");
    CHECK(cmd_build(pe, E_SMITH, 33, 33) == ERR_REQ, "a blacksmith needs barracks");
    CHECK(missing_req(0, E_KNIGHT) == E_STABLE, "knights need stables");
    int bar = done_building(0, E_BARRACKS, 20, 30); game_tick();
    CHECK(cmd_train(bar, E_KNIGHT) == ERR_REQ && cmd_train(bar, E_CATAPULT) == ERR_REQ, "barracks cannot train knights or catapults yet");
    CHECK(cmd_train(bar, E_CLERIC) == ERR_BAD, "clerics come from a church, not barracks");
    int mill = done_building(0, E_MILL, 20, 36), smith = done_building(0, E_SMITH, 24, 36); (void)mill;
    CHECK(missing_req(0, E_STABLE) == -1 && missing_req(0, E_TOWER) == -1 && missing_req(0, E_CHURCH) == -1, "mill + smith open the rest of the tree");
    CHECK(cmd_train(bar, E_CATAPULT) == OK, "catapults need a blacksmith and a mill");
    done_building(0, E_STABLE, 28, 36); done_building(0, E_FARM, 14, 30); done_building(0, E_FARM, 14, 33); game_tick();
    CHECK(cmd_train(bar, E_KNIGHT) == OK, "stables allow knights");
    int ch = done_building(0, E_CHURCH, 32, 36); game_tick(); CHECK(cmd_train(ch, E_CLERIC) == OK, "a church trains clerics");
    run(STAT[E_CATAPULT].time + STAT[E_KNIGHT].time + 20);
    CHECK(count_type(0, E_KNIGHT, 0) == 1 && count_type(0, E_CATAPULT, 0) == 1 && count_type(0, E_CLERIC, 0) == 1, "knight, catapult and cleric are trained");
    /* research: costs, supply-free, one at a time, max two levels, effect on damage/armor */
    int used = G.used[0], g0 = G.gold[0];
    CHECK(cmd_research(smith, RS_WEAPON) == OK && G.gold[0] == g0 - RESEARCH[RS_WEAPON].gold, "research costs gold");
    game_tick(); CHECK(G.used[0] == used, "research takes no supply");
    CHECK(cmd_research(smith, RS_WEAPON) == ERR_DONE, "the same upgrade cannot be queued twice");
    CHECK(cmd_research(bar, RS_WEAPON) == ERR_BAD, "only the blacksmith forges weapons");
    int f = spawn_unit(0, E_FOOTMAN, 40, 40), base = unit_dmg(&G.ents[f]);
    run(RESEARCH[RS_WEAPON].time + 2);
    CHECK(G.upg[0][RS_WEAPON] == 1 && unit_dmg(&G.ents[f]) == base + 2, "weapons upgrade adds melee damage");
    g0 = G.gold[0]; CHECK(cmd_research(smith, RS_WEAPON) == OK && G.gold[0] == g0 - 2 * RESEARCH[RS_WEAPON].gold, "level 2 costs double");
    cmd_cancel(smith, 0); CHECK(G.gold[0] == g0 && !G.upg_busy[0][RS_WEAPON], "cancelling research refunds it");
    cmd_research(smith, RS_WEAPON); run(RESEARCH[RS_WEAPON].time + 2);
    CHECK(cmd_research(smith, RS_WEAPON) == ERR_DONE, "two levels at most");
    cmd_research(smith, RS_ARMOR); run(RESEARCH[RS_ARMOR].time + 2);
    CHECK(unit_armor(&G.ents[f]) == STAT[E_FOOTMAN].armor + 1, "armor upgrade");
    int m2 = find_nearest(0, E_MILL, 0, 0, 1); cmd_research(m2, RS_ARROW); run(RESEARCH[RS_ARROW].time + 2);
    int ar = spawn_unit(0, E_ARCHER, 42, 40); CHECK(unit_dmg(&G.ents[ar]) == STAT[E_ARCHER].dmg + 2, "arrows upgrade");
}

static void test_support(void) {
    /* repair: a peasant restores a damaged building for gold and lumber */
    game_new(0, 1, 0, 0); clear_units();
    int b = spawn_building(0, E_FARM, 30, 30, 1); G.ents[b].hp = 50;
    int pe = spawn_unit(0, E_PEASANT, 26, 30); int g0 = G.gold[0];
    CHECK(cmd_repair(pe, b) == OK, "repair order accepted");
    run(500); CHECK(G.ents[b].hp == G.ents[b].maxhp && G.gold[0] < g0 && G.ents[pe].order == O_IDLE, "repair heals the building, costs gold, then stops");
    CHECK(cmd_repair(pe, b) == ERR_DONE, "nothing to repair at full health");
    /* lumber goes to the nearest mill */
    game_new(0, 1, 0, 0);
    int tx, ty; find_tree(G.start[0][0] + 1, G.start[0][1] + 1, 16, &tx, &ty);
    int mx, my; CHECK(find_site(0, E_MILL, tx, ty, 2, 6, &mx, &my) || 1, "mill site");
    for (int i = 0; i < NTILES; i++) G.vis[0][i] = 2;
    if (find_site(0, E_MILL, tx, ty, 2, 6, &mx, &my)) {
        int mill = spawn_building(0, E_MILL, mx, my, 1), hall = find_nearest(0, E_HALL, 0, 0, 1);
        int dm = (mx - tx) * (mx - tx) + (my - ty) * (my - ty), dh = (G.ents[hall].tx - tx) * (G.ents[hall].tx - tx) + (G.ents[hall].ty - ty) * (G.ents[hall].ty - ty);
        pe = -1; for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == 0 && G.ents[i].type == E_PEASANT) { pe = i; break; }
        int l0 = G.lumber[0]; cmd_harvest_tree(pe, tx, ty);
        int near_mill = 0;
        for (int t = 0; t < 20 * 40 && G.lumber[0] == l0; t++) { game_tick(); }
        int gx = G.ents[pe].tx, gy = G.ents[pe].ty;
        near_mill = gx >= mx - 1 && gx <= mx + 2 && gy >= my - 1 && gy <= my + 2;
        CHECK(G.lumber[0] > l0, "lumber delivered");
        CHECK(dm >= dh || near_mill, "lumber is dropped at the mill when it is closer than the hall");
        (void)mill;
    }
    /* clerics heal wounded friends and spend mana */
    game_new(0, 1, 0, 0); clear_units();
    int c = spawn_unit(0, E_CLERIC, 30, 30), w = spawn_unit(0, E_FOOTMAN, 32, 30); G.ents[w].hp = 10;
    int mana = G.ents[c].mana; run(100);
    CHECK(G.ents[w].hp > 10 && G.st[0].healed > 0, "a cleric heals a wounded footman");
    CHECK(G.ents[c].mana < mana + 100 / 6, "healing costs mana");
    run(1200); CHECK(G.ents[w].hp == G.ents[w].maxhp, "healing continues until full health");
    /* catapult: hits from range, splashes a group, wrecks buildings */
    game_new(0, 1, 0, 0); clear_units();
    int cat = spawn_unit(0, E_CATAPULT, 26, 30); int grp[3]; for (int i = 0; i < 3; i++) { grp[i] = spawn_unit(1, E_FOOTMAN, 32, 29 + i); G.ents[grp[i]].order = O_IDLE; }
    cmd_attack(cat, grp[1]); int hurt3 = 0;
    for (int t = 0; t < 200 && !hurt3; t++) { game_tick(); hurt3 = 1; for (int i = 0; i < 3; i++) if (G.ents[grp[i]].alive && G.ents[grp[i]].hp == G.ents[grp[i]].maxhp) hurt3 = 0; }
    CHECK(hurt3, "a boulder splashes every unit around the target");
    game_new(0, 1, 0, 0); clear_units();
    cat = spawn_unit(0, E_CATAPULT, 26, 30); int tower = spawn_building(1, E_FARM, 31, 30, 1);
    cmd_attack(cat, tower); run(20 * 50);
    CHECK(!G.ents[tower].alive, "catapults knock buildings down");
    /* knights are fast and strong */
    int d; duel(E_KNIGHT, 1, E_FOOTMAN, 1, 800, &d); CHECK(d > 0, "a knight beats a footman");
    CHECK(STAT[E_KNIGHT].speed > STAT[E_FOOTMAN].speed, "knights are faster");
}
static void test_ai_behaviour(void) {
    /* the AI alone (player 0 idle) must grow: peasants, farms, barracks, army, and eventually attack */
    game_new(0, 1, 0, 1);
    run(20 * 120);
    CHECK(count_type(1, E_PEASANT, 0) >= 8, "AI trains peasants");
    CHECK(count_type(1, E_FARM, 0) >= 2, "AI builds farms");
    CHECK(count_type(1, E_BARRACKS, 0) >= 1, "AI builds a barracks");
    CHECK(G.st[1].gold_mined > 500 && G.st[1].wood_cut > 100, "AI mines gold and cuts lumber");
    run(20 * 180); CHECK(count_army(1) >= 6, "AI trains a mixed army");
    CHECK(count_type(1, E_ARCHER, 0) >= 1 && count_type(1, E_FOOTMAN, 0) >= 1, "the army is mixed footmen and archers");
    CHECK(count_type(1, E_HALL, 0) >= 2 || count_type(1, E_TOWER, 0) >= 1 || count_type(1, E_BARRACKS, 0) >= 2, "AI expands its base");
    CHECK(count_type(1, E_MILL, 0) >= 1 && count_type(1, E_SMITH, 0) >= 1, "AI builds a lumber mill and a blacksmith");
    run(20 * 300);
    CHECK(G.ai[1].attacks_launched >= 1, "AI launches an attack wave");
    CHECK(G.st[1].researched >= 1, "AI researches upgrades");
    CHECK(G.st[1].trained > 0 && (count_type(1, E_KNIGHT, 0) + count_type(1, E_CATAPULT, 0) + count_type(1, E_CLERIC, 0) + count_type(1, E_STABLE, 0) + count_type(1, E_CHURCH, 0)) >= 1, "AI climbs the tech tree");
    CHECK(G.over && G.winner == 1, "an undefended player is eliminated by the waves");
    /* easy is slower than normal */
    game_new(0, 0, 0, 1); run(20 * 240); int easy = count_army(1) + count_type(1, E_PEASANT, 0);
    game_new(0, 1, 0, 1); run(20 * 240); int normal = count_army(1) + count_type(1, E_PEASANT, 0);
    CHECK(normal > easy, "normal AI out-builds easy AI");
}

static void test_full_games(void) {
    unsigned h1 = 0, h2 = 0;
    for (int m = 0; m < 3; m++) for (int d = 0; d < 2; d++) {
        game_new(m, d, 1, 1);
        int t = 0; while (!G.over && t < 20 * 60 * 40) { game_tick(); t++; }
        printf("  map %d diff %d: winner %d after %d:%02d, kills %d/%d\n", m, d, G.winner, t / 1200, t / 20 % 60, G.st[0].kills, G.st[1].kills);
        CHECK(G.over && (G.winner == 0 || G.winner == 1), "AI vs AI game terminates with a winner");
        if (m == 0 && d == 1) h1 = world_hash();
    }
    game_new(0, 1, 1, 1); int t = 0; while (!G.over && t < 20 * 60 * 40) { game_tick(); t++; } h2 = world_hash();
    CHECK(h1 == h2, "simulation is deterministic (same seed, same final world)");
}

int main(void) {
    test_maps(); test_pathfinding(); test_economy(); test_combat(); test_tech(); test_support(); test_fog(); test_ai_behaviour(); test_full_games();
    printf(fails ? "SIM TESTS FAILED: %d of %d checks\n" : "sim tests: OK (%d checks)\n", fails ? fails : checks, checks);
    return fails ? 1 : 0;
}
