/*
 * game.c - Nova Realms game logic: map generation, A* pathfinding, units/orders, economy, combat, fog.
 * Deterministic: the only randomness is G.rng (xorshift), the only clock is G.tick.
 */
#include "game.h"

Game G;

const i8 dx8[8] = { 0, 1, 1, 1, 0, -1, -1, -1 };
const i8 dy8[8] = { -1, -1, 0, 1, 1, 1, 0, -1 };

/* name[0]=Kingdom name[1]=Marauders   hp arm dmg var rng cd sight spd  gold wood time  w h */
const Stat STAT[E_NTYPES] = {
    { { "Peasant", "Drudge" },           30, 0, 3, 3, 1, 16, 4, 11,  50,  0, 240, 1, 1 },
    { { "Footman", "Reaver" },           60, 2, 6, 4, 1, 14, 5, 12,  80,  0, 300, 1, 1 },
    { { "Archer", "Slinger" },           40, 0, 5, 4, 5, 20, 6, 12,  70, 30, 340, 1, 1 },
    { { "Knight", "Wolf Rider" },        90, 4, 8, 4, 1, 14, 5, 19, 110, 20, 420, 1, 1 },
    { { "Catapult", "Boulder Hurler" }, 110, 0, 22, 12, 7, 64, 6, 7, 120, 150, 520, 1, 1 },
    { { "Cleric", "Shaman" },            40, 0, 3, 3, 1, 18, 6, 11,  80, 10, 380, 1, 1 },
    { { "Town Hall", "Stronghold" },    600, 3, 0, 0, 0,  0, 7,  0, 300, 200, 700, 3, 3 },
    { { "Farm", "Hovel" },              200, 1, 0, 0, 0,  0, 3,  0,  80,  40, 280, 2, 2 },
    { { "Barracks", "War Camp" },       450, 2, 0, 0, 0,  0, 4,  0, 200,  80, 500, 3, 3 },
    { { "Guard Tower", "Watch Spike" }, 250, 3, 9, 5, 7, 22, 8,  0, 120,  60, 400, 2, 2 },
    { { "Lumber Mill", "Sawpit" },      300, 2, 0, 0, 0,  0, 4,  0, 150,  60, 450, 2, 2 },
    { { "Blacksmith", "Forge" },        300, 2, 0, 0, 0,  0, 4,  0, 170,  60, 450, 2, 2 },
    { { "Stables", "Kennels" },         350, 2, 0, 0, 0,  0, 4,  0, 180, 100, 500, 3, 3 },
    { { "Church", "Shrine" },           350, 2, 0, 0, 0,  0, 5,  0, 200, 120, 550, 3, 3 },
    { { "Gold Mine", "Gold Mine" },    9999, 0, 0, 0, 0,  0, 0,  0,   0,   0,   0, 3, 3 },
};

/* upgrades: weapons (+2 melee for footmen and knights), armor (+1 for every unit), arrows (+2 for archers and towers) */
const Research RESEARCH[RS_N] = {
    { "Weapons", 200, 100, 600, E_SMITH },
    { "Armor",   200, 150, 600, E_SMITH },
    { "Arrows",  150, 100, 500, E_MILL },
};

/* tech tree: up to two buildings (finished) a player needs before building or training a type */
static const signed char REQ[E_NTYPES][2] = {
    [E_PEASANT] = { -1, -1 }, [E_FOOTMAN] = { -1, -1 }, [E_ARCHER] = { -1, -1 }, [E_KNIGHT] = { E_STABLE, -1 },
    [E_CATAPULT] = { E_SMITH, E_MILL }, [E_CLERIC] = { -1, -1 },
    [E_HALL] = { -1, -1 }, [E_FARM] = { -1, -1 }, [E_BARRACKS] = { -1, -1 }, [E_TOWER] = { E_MILL, -1 }, [E_MILL] = { -1, -1 },
    [E_SMITH] = { E_BARRACKS, -1 }, [E_STABLE] = { E_SMITH, -1 }, [E_CHURCH] = { E_MILL, -1 }, [E_MINE] = { -1, -1 },
};

/* ------------------------------------------------------------------------------------------ small helpers */
unsigned game_rnd(void) { u32 x = G.rng; x ^= x << 13; x ^= x >> 17; x ^= x << 5; G.rng = x; return x; }
static int iabs(int v) { return v < 0 ? -v : v; }
static int imin(int a, int b) { return a < b ? a : b; }
static int imax(int a, int b) { return a > b ? a : b; }
static int inmap(int x, int y) { return x >= 0 && y >= 0 && x < MAPW && y < MAPH; }
#define TI(x, y) ((y) * MAPW + (x))

const char *ent_name(const Ent *e) { return STAT[e->type].name[e->owner == 1 ? 1 : 0]; }
int train_time(int type) { return STAT[type].time; }
int count_type(int p, int type, int doneonly);
int missing_req(int p, int type) {
    for (int k = 0; k < 2; k++) { int r = REQ[type][k]; if (r >= 0 && count_type(p, r, 1) == 0) return r; }
    return -1;
}
int trainer_of(int type) { return type == E_PEASANT ? E_HALL : type == E_CLERIC ? E_CHURCH : IS_UNIT(type) ? E_BARRACKS : -1; }
int research_cost(int p, int rs, int *gold, int *wood) {
    int lvl = G.upg[p][rs] + 1; if (lvl > UPG_MAX) return 0;
    *gold = RESEARCH[rs].gold * lvl; *wood = RESEARCH[rs].wood * lvl; return lvl;
}
int unit_armor(const Ent *e) { return STAT[e->type].armor + (IS_UNIT(e->type) && e->owner < 2 ? G.upg[e->owner][RS_ARMOR] : 0); }
int unit_dmg(const Ent *e) {
    int d = STAT[e->type].dmg; if (e->owner > 1) return d;
    if (e->type == E_FOOTMAN || e->type == E_KNIGHT) d += 2 * G.upg[e->owner][RS_WEAPON];
    if (e->type == E_ARCHER || e->type == E_TOWER) d += 2 * G.upg[e->owner][RS_ARROW];
    return d;
}
int tile_walkable(int x, int y) { return inmap(x, y) && !G.blk[TI(x, y)]; }
int ent_valid(int idx, u32 uid) { return idx >= 0 && idx < MAXENT && G.ents[idx].alive && G.ents[idx].uid == uid && uid; }

void ent_center(const Ent *e, int *x, int *y) {
    if (IS_BUILDING(e->type)) { *x = e->tx * TILE + e->w * TILE / 2; *y = e->ty * TILE + e->h * TILE / 2; return; }
    int fx = e->tx * TILE + 8, fy = e->ty * TILE + 8;
    if (e->mv && e->plen) {
        int ex = e->nx * TILE + 8, ey = e->ny * TILE + 8;
        fx += (ex - fx) * e->prog / e->plen; fy += (ey - fy) * e->prog / e->plen;
    }
    *x = fx; *y = fy;
}

/* squared gap (in tiles) between a tile and a rectangle; 0 = inside, 1 = side by side, 2 = diagonal */
static int gap2(int x, int y, int x0, int y0, int x1, int y1) {
    int dx = x < x0 ? x0 - x : x > x1 ? x - x1 : 0, dy = y < y0 ? y0 - y : y > y1 ? y - y1 : 0;
    return dx * dx + dy * dy;
}

/* ------------------------------------------------------------------------------------------ map generation */
static void paint(int x, int y, int t) {
    if (!inmap(x, y) || G.bld[TI(x, y)]) return;
    G.terrain[TI(x, y)] = (u8)t; G.wood[TI(x, y)] = t == T_FOREST ? TREE_WOOD : 0;
}
/* a wandering blob of n cells, thickened randomly so it looks organic */
static void blob(int t, int cx, int cy, int n) {
    int x = cx, y = cy;
    for (int i = 0; i < n; i++) {
        paint(x, y, t);
        if (game_rnd() & 1) paint(x + 1, y, t);
        if (!(game_rnd() & 3)) paint(x, y + 1, t);
        int d = game_rnd() & 3;
        x += d == 0 ? 1 : d == 1 ? -1 : 0; y += d == 2 ? 1 : d == 3 ? -1 : 0;
        if (iabs(x - cx) > n / 4 + 3 || iabs(y - cy) > n / 4 + 3) { x = cx; y = cy; }
    }
}
static void clear_disc(int cx, int cy, int r) {
    for (int y = cy - r; y <= cy + r; y++) for (int x = cx - r; x <= cx + r; x++)
        if (inmap(x, y) && (x - cx) * (x - cx) + (y - cy) * (y - cy) <= r * r) paint(x, y, T_GRASS);
}
/* a meandering walkable corridor between two points: guarantees connectivity */
static void carve(int x0, int y0, int x1, int y1) {
    int x = x0, y = y0;
    for (int n = 0; n < 600 && (x != x1 || y != y1); n++) {
        for (int j = -1; j <= 1; j++) for (int i = -1; i <= 1; i++)
            if (iabs(i) + iabs(j) < 2 && inmap(x + i, y + j) && !G.bld[TI(x + i, y + j)]) paint(x + i, y + j, T_GRASS);
        int r = game_rnd() % 10;
        int sx = x1 > x ? 1 : x1 < x ? -1 : 0, sy = y1 > y ? 1 : y1 < y ? -1 : 0;
        if (r < 2) { x += (game_rnd() & 1) ? 1 : -1; } else if (r < 4) { y += (game_rnd() & 1) ? 1 : -1; }
        else if (iabs(x1 - x) > iabs(y1 - y) ? r < 8 : r < 3) x += sx; else y += sy;
        x = imax(2, imin(MAPW - 3, x)); y = imax(2, imin(MAPH - 3, y));
    }
}

static int new_ent(void) {
    for (int i = 0; i < MAXENT; i++) if (!G.ents[i].alive) {
        u32 keep = 0; (void)keep;
        u8 *p = (u8 *)&G.ents[i]; for (unsigned k = 0; k < sizeof(Ent); k++) p[k] = 0;
        G.ents[i].alive = 1; G.ents[i].uid = ++G.next_uid; G.ents[i].born = G.tick;
        return i;
    }
    return -1;
}

int spawn_building(int owner, int type, int tx, int ty, int complete) {
    int i = new_ent(); if (i < 0) return -1;
    Ent *e = &G.ents[i];
    e->type = (u8)type; e->owner = (u8)owner; e->tx = (u8)tx; e->ty = (u8)ty; e->w = (u8)STAT[type].w; e->h = (u8)STAT[type].h;
    e->maxhp = STAT[type].hp; e->hp = complete ? e->maxhp : e->maxhp / 10; e->done = (u8)(complete ? 1 : 0);
    e->cons = (u16)(complete ? 0 : STAT[type].time); e->res = type == E_MINE ? 3000 : 0;
    for (int y = ty; y < ty + e->h; y++) for (int x = tx; x < tx + e->w; x++) { G.bld[TI(x, y)] = (u16)(i + 1); G.blk[TI(x, y)] = 1; }
    return i;
}

int spawn_unit(int owner, int type, int tx, int ty) {
    int fx, fy;
    if (!tile_walkable(tx, ty) || G.occ[TI(tx, ty)]) { if (!free_tile_near(tx, ty, 1, 1, &fx, &fy)) return -1; tx = fx; ty = fy; }
    int i = new_ent(); if (i < 0) return -1;
    Ent *e = &G.ents[i];
    e->type = (u8)type; e->owner = (u8)owner; e->tx = (u8)tx; e->ty = (u8)ty; e->nx = e->tx; e->ny = e->ty;
    e->hp = e->maxhp = STAT[type].hp; e->done = 1; e->face = 4; e->anim = (u8)(game_rnd() & 15); e->mana = type == E_CLERIC ? 50 : 0;
    G.occ[TI(tx, ty)] = (u16)(i + 1);
    return i;
}

static void place_mine(int cx, int cy, int gold) {   /* cx,cy = centre tile of a 3x3 mine on cleared ground */
    clear_disc(cx, cy, 3);
    int i = spawn_building(NEUTRAL, E_MINE, cx - 1, cy - 1, 1);
    if (i >= 0) G.ents[i].res = gold;
}

static int clampi(int v, int lo, int hi) { return v < lo ? lo : v > hi ? hi : v; }

void game_new(int map, int difficulty, int ai0, int ai1) {
    u8 *p = (u8 *)&G; for (unsigned i = 0; i < sizeof(Game); i++) p[i] = 0;
    G.map = map; G.difficulty = difficulty; G.ai_on[0] = (u8)ai0; G.ai_on[1] = (u8)ai1;
    G.rng = 0x9E3779B1u ^ (u32)(map + 1) * 0x85EBCA6Bu; for (int i = 0; i < 8; i++) game_rnd();
    G.winner = -1;
    int hx[2], hy[2];                                    /* hall top-left tiles */
    int nforest = 16, nlake = 2, nrock = 3;
    if (map == 0) { hx[0] = 9; hy[0] = 50; hx[1] = 52; hy[1] = 10; nforest = 16; nlake = 3; nrock = 4; }
    else if (map == 1) { hx[0] = 8; hy[0] = 8; hx[1] = 52; hy[1] = 52; nforest = 12; nlake = 2; nrock = 2; }
    else { hx[0] = 6; hy[0] = 30; hx[1] = 54; hy[1] = 30; nforest = 14; nlake = 4; nrock = 3; }
    for (int i = 0; i < NTILES; i++) { G.terrain[i] = T_GRASS; G.wood[i] = 0; }
    /* scatter features */
    for (int i = 0; i < nforest; i++) blob(T_FOREST, 6 + game_rnd() % 52, 6 + game_rnd() % 52, 30 + game_rnd() % 40);
    for (int i = 0; i < nlake; i++) blob(T_WATER, 10 + game_rnd() % 44, 10 + game_rnd() % 44, 50 + game_rnd() % 60);
    for (int i = 0; i < nrock; i++) blob(T_ROCK, 8 + game_rnd() % 48, 8 + game_rnd() % 48, 24 + game_rnd() % 30);
    if (map == 1) { blob(T_WATER, 32, 32, 260); blob(T_WATER, 28, 36, 80); blob(T_WATER, 37, 28, 80); }
    if (map == 2) for (int y = 4; y < 60; y += 2) { paint(30 + (int)(game_rnd() % 3), y, T_ROCK); paint(32 + (int)(game_rnd() % 3), y, T_ROCK); paint(31, y + 1, T_ROCK); }
    /* bases: cleared ground, gold mines nearby, a forest each side */
    for (int p2 = 0; p2 < 2; p2++) {
        int sxs = hx[p2] < 32 ? 1 : -1, sys = hy[p2] < 32 ? 1 : -1;
        int cx = hx[p2] + 1, cy = hy[p2] + 1;
        G.start[p2][0] = hx[p2]; G.start[p2][1] = hy[p2];
        clear_disc(cx, cy, 8);
        place_mine(clampi(cx + sxs * 7, 5, 58), clampi(cy + sys * 3, 5, 58), 4000);
        place_mine(clampi(cx + sxs * 17, 5, 58), clampi(cy + sys * 14, 5, 58), 2500);
        int bx[3] = { cx + sxs * 2, cx + sxs * 12, cx - sxs * 4 }, by[3] = { cy + sys * 12, cy - sys * 3, cy - sys * 8 };
        for (int k = 0; k < 3; k++) {
            int x = clampi(bx[k], 6, 57), y = clampi(by[k], 6, 57);
            blob(T_FOREST, x, y, 38);
            for (int j = -1; j <= 1; j++) for (int i = -1; i <= 1; i++) paint(x + i, y + j, T_FOREST);
        }
        clear_disc(cx, cy, 6);
    }
    place_mine(32, 20, 2500); place_mine(32, 44, 2500);
    if (map == 1) { G.terrain[0] = T_GRASS; }
    /* connectivity: corridors start -> middle -> start, plus to the central mines */
    carve(hx[0] + 1, hy[0] + 1, 32, 32); carve(32, 32, hx[1] + 1, hy[1] + 1);
    carve(32, 32, 32, 22); carve(32, 32, 32, 42);
    carve(hx[0] + 1, hy[0] + 1, hx[1] + 1, hy[1] + 1);
    /* a rim of forest keeps the world bounded */
    for (int i = 0; i < MAPW; i++) for (int k = 0; k < 2; k++) {
        paint(i, k, T_FOREST); paint(i, MAPH - 1 - k, T_FOREST); paint(k, i, T_FOREST); paint(MAPW - 1 - k, i, T_FOREST);
    }
    for (int p2 = 0; p2 < 2; p2++) {
        int h = spawn_building(p2, E_HALL, hx[p2], hy[p2], 1);
        (void)h;
        G.gold[p2] = 400; G.lumber[p2] = 200;
        int sx = hx[p2] < 32 ? 1 : -1;
        for (int k = 0; k < 3; k++) spawn_unit(p2, E_PEASANT, hx[p2] + 1 + (k - 1) * 1, hy[p2] + (hy[p2] < 32 ? 4 : -2) + (sx > 0 ? 0 : 0));
    }
    /* the mine next to each hall is where its peasants go first */
    G.next_uid += 0;
}

/* ------------------------------------------------------------------------------------------ queries */
int tile_free(int x, int y) { return inmap(x, y) && !G.blk[TI(x, y)] && !G.occ[TI(x, y)]; }

/* nearest free walkable tile around a w x h rectangle (ring search) */
int free_tile_near(int tx, int ty, int w, int h, int *ox, int *oy) {
    for (int r = 1; r <= 14; r++) {
        int best = -1, bx = 0, by = 0;
        for (int y = ty - r; y <= ty + h - 1 + r; y++) for (int x = tx - r; x <= tx + w - 1 + r; x++) {
            if (x > tx - r && x < tx + w - 1 + r && y > ty - r && y < ty + h - 1 + r) continue;   /* ring only */
            if (!tile_free(x, y)) continue;
            int d = (x - tx - w / 2) * (x - tx - w / 2) + (y - ty - h / 2) * (y - ty - h / 2);
            if (best < 0 || d < best) { best = d; bx = x; by = y; }
        }
        if (best >= 0) { *ox = bx; *oy = by; return 1; }
    }
    return 0;
}

int count_type(int p, int type, int doneonly) {
    int n = 0;
    for (int i = 0; i < MAXENT; i++) { const Ent *e = &G.ents[i]; if (e->alive && e->owner == p && e->type == type && (!doneonly || e->done)) n++; }
    return n;
}
int find_nearest(int p, int type, int tx, int ty, int doneonly) {
    int best = -1, bd = 1 << 30;
    for (int i = 0; i < MAXENT; i++) {
        const Ent *e = &G.ents[i];
        if (!e->alive || e->owner != p || e->type != type || (doneonly && !e->done)) continue;
        int d = (e->tx - tx) * (e->tx - tx) + (e->ty - ty) * (e->ty - ty);
        if (d < bd) { bd = d; best = i; }
    }
    return best;
}
/* nearest tree (that has a free neighbour) within a radius of a tile */
int find_tree(int tx, int ty, int radius, int *ox, int *oy) {
    int best = -1;
    for (int y = imax(0, ty - radius); y <= imin(MAPH - 1, ty + radius); y++) for (int x = imax(0, tx - radius); x <= imin(MAPW - 1, tx + radius); x++) {
        if (G.terrain[TI(x, y)] != T_FOREST || G.wood[TI(x, y)] == 0) continue;
        int open = 0;
        for (int d = 0; d < 8 && !open; d++) { int nx = x + dx8[d], ny = y + dy8[d]; if (tile_walkable(nx, ny)) open = 1; }
        if (!open) continue;
        int d2 = (x - tx) * (x - tx) + (y - ty) * (y - ty);
        if (best < 0 || d2 < best) { best = d2; *ox = x; *oy = y; }
    }
    return best >= 0;
}
int supply_used(int p) { return G.used[p]; }
int supply_cap(int p) { return G.cap[p]; }
static void recount(void) {
    for (int p = 0; p < 2; p++) { G.used[p] = 0; G.cap[p] = 0; }
    for (int i = 0; i < MAXENT; i++) {
        const Ent *e = &G.ents[i]; if (!e->alive || e->owner > 1) continue;
        if (IS_UNIT(e->type)) G.used[e->owner]++;
        else { for (int k = 0; k < e->qlen; k++) G.used[e->owner] += e->queue[k] < QR_BASE; if (e->done && (e->type == E_HALL || e->type == E_FARM)) G.cap[e->owner] += 4; }
    }
    for (int p = 0; p < 2; p++) if (G.cap[p] > MAX_SUPPLY) G.cap[p] = MAX_SUPPLY;
}
int player_alive(int p) {
    for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == p) return 1;
    return 0;
}

int can_place(int owner, int type, int tx, int ty) {
    int w = STAT[type].w, h = STAT[type].h;
    if (tx < 1 || ty < 1 || tx + w > MAPW - 1 || ty + h > MAPH - 1) return 0;
    for (int y = ty; y < ty + h; y++) for (int x = tx; x < tx + w; x++) {
        int t = G.terrain[TI(x, y)];
        if ((t != T_GRASS && t != T_STUMP) || G.bld[TI(x, y)] || G.occ[TI(x, y)]) return 0;
        if (owner < 2 && !G.ai_on[owner] && !G.vis[owner][TI(x, y)]) return 0;
    }
    return 1;
}

/* a free building site near (ax,ay) at least minr / at most maxr tiles away, leaving a 1-tile walking margin */
int find_site(int owner, int type, int ax, int ay, int minr, int maxr, int *ox, int *oy) {
    int w = STAT[type].w, h = STAT[type].h, best = -1;
    for (int y = imax(2, ay - maxr); y <= imin(MAPH - 3, ay + maxr); y++) for (int x = imax(2, ax - maxr); x <= imin(MAPW - 3, ax + maxr); x++) {
        int d = (x - ax) * (x - ax) + (y - ay) * (y - ay);
        if (d < minr * minr || d > maxr * maxr || (best >= 0 && d >= best)) continue;
        int ok = can_place(owner, type, x, y);
        for (int j = y - 1; ok && j <= y + h; j++) for (int i = x - 1; ok && i <= x + w; i++) {   /* margin must be walkable terrain, no buildings */
            if (!inmap(i, j)) { ok = 0; break; }
            if (G.bld[TI(i, j)] || G.terrain[TI(i, j)] == T_WATER || G.terrain[TI(i, j)] == T_ROCK) ok = 0;
        }
        if (ok) { best = d; *ox = x; *oy = y; }
    }
    return best >= 0;
}

/* ------------------------------------------------------------------------------------------ A* */
#define HEAPMAX 20000
static u16 a_g[NTILES]; static u32 a_stamp[NTILES], a_closed[NTILES]; static u8 a_dir[NTILES];
static u32 a_cur; static u32 a_heap[HEAPMAX]; static int a_hn;
static void hpush(u32 k) {
    if (a_hn >= HEAPMAX) return;
    int i = a_hn++; while (i > 0 && a_heap[(i - 1) / 2] > k) { a_heap[i] = a_heap[(i - 1) / 2]; i = (i - 1) / 2; } a_heap[i] = k;
}
static u32 hpop(void) {
    u32 top = a_heap[0], last = a_heap[--a_hn]; int i = 0;
    for (;;) {
        int c = 2 * i + 1; if (c >= a_hn) break;
        if (c + 1 < a_hn && a_heap[c + 1] < a_heap[c]) c++;
        if (a_heap[c] >= last) break;
        a_heap[i] = a_heap[c]; i = c;
    }
    if (a_hn > 0) a_heap[i] = last;
    return top;
}
static int octile(int dx, int dy) { return dx > dy ? 10 * dx + 4 * dy : 10 * dy + 4 * dx; }

/* Search from (sx,sy) for any tile whose gap to the rectangle is <= r2.  avoid!=0 treats unit-occupied tiles as walls.
 * Returns number of steps written to out (<= maxout), 0 when already there, -1 when no progress is possible.
 * When the goal is unreachable (or the node limit hits) the path leads to the explored tile closest to it. */
#define NODE_LIMIT 2600
static int astar(int sx, int sy, int x0, int y0, int x1, int y1, int r2, u8 *out, int maxout, int avoid, int self) {
    static u8 tmp[NTILES];
    a_cur++; a_hn = 0;
    int s = TI(sx, sy); a_g[s] = 0; a_stamp[s] = a_cur; a_dir[s] = 255;
    int dx0 = sx < x0 ? x0 - sx : sx > x1 ? sx - x1 : 0, dy0 = sy < y0 ? y0 - sy : sy > y1 ? sy - y1 : 0;
    hpush(((u32)octile(dx0, dy0) << 12) | (u32)s);
    int best = s, bh = octile(dx0, dy0), found = -1, expanded = 0;
    while (a_hn > 0 && expanded < NODE_LIMIT) {
        u32 k = hpop(); int n = (int)(k & 4095);
        if (a_closed[n] == a_cur) continue;
        a_closed[n] = a_cur; expanded++;
        int x = n % MAPW, y = n / MAPW;
        int gx = x < x0 ? x0 - x : x > x1 ? x - x1 : 0, gy = y < y0 ? y0 - y : y > y1 ? y - y1 : 0;
        if (gx * gx + gy * gy <= r2) { found = n; break; }
        int h = octile(gx, gy);
        if (h < bh || (h == bh && a_g[n] < a_g[best])) { bh = h; best = n; }
        for (int d = 0; d < 8; d++) {
            int nx = x + dx8[d], ny = y + dy8[d];
            if (!inmap(nx, ny)) continue;
            int m = TI(nx, ny);
            if (G.blk[m]) continue;
            if (d & 1) { if (G.blk[TI(x + dx8[d], y)] || G.blk[TI(x, y + dy8[d])]) continue; }   /* no corner cutting */
            int hit = ((nx < x0 ? x0 - nx : nx > x1 ? nx - x1 : 0) * (nx < x0 ? x0 - nx : nx > x1 ? nx - x1 : 0) +
                       (ny < y0 ? y0 - ny : ny > y1 ? ny - y1 : 0) * (ny < y0 ? y0 - ny : ny > y1 ? ny - y1 : 0)) <= r2;
            if (avoid && G.occ[m] && G.occ[m] != self + 1 && !hit) continue;
            int ng = a_g[n] + ((d & 1) ? 14 : 10);
            if (a_stamp[m] == a_cur && ng >= a_g[m]) continue;
            a_stamp[m] = a_cur; a_g[m] = (u16)ng; a_dir[m] = (u8)d;
            int mgx = nx < x0 ? x0 - nx : nx > x1 ? nx - x1 : 0, mgy = ny < y0 ? y0 - ny : ny > y1 ? ny - y1 : 0;
            hpush((((u32)ng + (u32)octile(mgx, mgy)) << 12) | (u32)m);
        }
    }
    int end = found >= 0 ? found : best;
    if (end == s) return found >= 0 ? 0 : -1;
    int n = 0, c = end;
    while (c != s && n < NTILES) { int d = a_dir[c]; tmp[n++] = (u8)d; c = TI(c % MAPW - dx8[d], c / MAPW - dy8[d]); }
    int len = imin(n, maxout);
    for (int i = 0; i < len; i++) out[i] = tmp[n - 1 - i];
    return len;
}
int find_path(int sx, int sy, int x0, int y0, int x1, int y1, int r2, u8 *out, int maxout) {
    return astar(sx, sy, x0, y0, x1, y1, r2, out, maxout, 0, -1);
}

/* flood fill over static terrain: can the 8-neighbourhood of (tx,ty) be reached from (sx,sy)? */
int reachable(int sx, int sy, int tx, int ty) {
    static u8 seen[NTILES]; static u16 q[NTILES];
    for (int i = 0; i < NTILES; i++) seen[i] = 0;
    int qh = 0, qt = 0; q[qt++] = (u16)TI(sx, sy); seen[TI(sx, sy)] = 1;
    while (qh < qt) {
        int n = q[qh++], x = n % MAPW, y = n / MAPW;
        for (int d = 0; d < 8; d++) {
            int nx = x + dx8[d], ny = y + dy8[d];
            if (!tile_walkable(nx, ny) || seen[TI(nx, ny)]) continue;
            seen[TI(nx, ny)] = 1; q[qt++] = (u16)TI(nx, ny);
        }
    }
    if (seen[TI(tx, ty)]) return 1;
    for (int d = 0; d < 8; d++) if (inmap(tx + dx8[d], ty + dy8[d]) && seen[TI(tx + dx8[d], ty + dy8[d])]) return 1;
    return 0;
}

/* ------------------------------------------------------------------------------------------ effects, damage, death */
static void fx_add(int kind, int x, int y, int ttl, int owner) {
    for (int i = 0; i < MAXFX; i++) if (!G.fx[i].alive) { Fx *f = &G.fx[i]; f->alive = 1; f->kind = (u8)kind; f->x = x; f->y = y; f->ttl = (u8)ttl; f->owner = (u8)owner; return; }
}

static void unhide(Ent *u) {                       /* leave a mine / construction site */
    if (!u->hidden) return;
    int ox, oy; u->hidden = 0;
    if (!tile_free(u->tx, u->ty) && free_tile_near(u->tx, u->ty, 1, 1, &ox, &oy)) { u->tx = (u8)ox; u->ty = (u8)oy; }
    u->nx = u->tx; u->ny = u->ty; u->mv = 0;
    G.occ[TI(u->tx, u->ty)] = (u16)((u - G.ents) + 1);
}

static void kill_ent(int idx) {
    Ent *e = &G.ents[idx]; int cx, cy; ent_center(e, &cx, &cy);
    if (IS_BUILDING(e->type)) {
        for (int y = e->ty; y < e->ty + e->h; y++) for (int x = e->tx; x < e->tx + e->w; x++) { if (G.bld[TI(x, y)] == idx + 1) { G.bld[TI(x, y)] = 0; G.blk[TI(x, y)] = G.terrain[TI(x, y)] != T_GRASS && G.terrain[TI(x, y)] != T_STUMP; } }
        if (e->builder && ent_valid(e->builder, e->builder_uid)) { Ent *b = &G.ents[e->builder]; unhide(b); b->order = O_IDLE; }
        for (int k = 0; k < 4; k++) fx_add(FX_PUFF, cx + (int)(game_rnd() % (unsigned)(e->w * TILE)) - e->w * 8, cy + (int)(game_rnd() % (unsigned)(e->h * TILE)) - e->h * 8, 10 + k * 3, 0);
    } else {
        if (!e->hidden) { if (G.occ[TI(e->tx, e->ty)] == idx + 1) G.occ[TI(e->tx, e->ty)] = 0; if (G.occ[TI(e->nx, e->ny)] == idx + 1) G.occ[TI(e->nx, e->ny)] = 0; }
        fx_add(FX_CORPSE, cx, cy, 60, e->owner * 16 + e->type);
    }
    e->alive = 0;
}

static void hurt(int tidx, int raw, int attacker) {
    Ent *t = &G.ents[tidx]; if (!t->alive || t->owner == NEUTRAL) return;
    int d = raw - unit_armor(t); if (d < 1) d = 1;
    t->hp -= d; t->flash = 4;
    if (t->owner == 0 && (G.alert_tick == 0 || G.tick - (u32)G.alert_tick > 100)) { G.alert_tick = (int)G.tick; G.alert_x = t->tx; G.alert_y = t->ty; }
    if (t->hp <= 0) {
        if (attacker >= 0 && attacker < 2) G.st[attacker].kills++;
        if (t->owner < 2) G.st[t->owner].lost++;
        kill_ent(tidx);
    }
}

/* ------------------------------------------------------------------------------------------ orders */
static void set_goal(Ent *u, int x0, int y0, int x1, int y1, int r2) {
    if (u->gx0 == x0 && u->gy0 == y0 && u->gx1 == x1 && u->gy1 == y1 && u->gr2 == r2) return;
    u->gx0 = (u8)x0; u->gy0 = (u8)y0; u->gx1 = (u8)x1; u->gy1 = (u8)y1; u->gr2 = (u8)r2; u->pn = u->pp = 0;
}
static void reset_order(Ent *u) {
    unhide(u);
    u->pn = u->pp = 0; u->tuid = 0; u->task = 0; u->wait = 0; u->timer = 0; u->order = O_IDLE;
}
static void goal_rect_of(Ent *u, const Ent *t, int r2) {
    if (IS_BUILDING(t->type)) set_goal(u, t->tx, t->ty, t->tx + t->w - 1, t->ty + t->h - 1, r2);
    else set_goal(u, t->tx, t->ty, t->tx, t->ty, r2);
}

void cmd_stop(int idx) { Ent *u = &G.ents[idx]; if (!u->alive || !IS_UNIT(u->type)) return; reset_order(u); }
void cmd_move(int idx, int tx, int ty, int attackmove) {
    Ent *u = &G.ents[idx]; if (!u->alive || !IS_UNIT(u->type)) return;
    reset_order(u); u->order = attackmove ? O_ATTACKMOVE : O_MOVE;
    u->gx0 = 255; set_goal(u, tx, ty, tx, ty, 0);
}
void cmd_attack(int idx, int target) {
    Ent *u = &G.ents[idx], *t = &G.ents[target]; if (!u->alive || !t->alive || !IS_UNIT(u->type) || t->owner == u->owner || t->owner == NEUTRAL) return;
    reset_order(u); u->order = O_ATTACK; u->tidx = (u16)target; u->tuid = t->uid; u->gx0 = 255;
}
int cmd_harvest_mine(int idx, int mine) {
    Ent *u = &G.ents[idx], *m = &G.ents[mine];
    if (!u->alive || u->type != E_PEASANT || !m->alive || m->type != E_MINE) return ERR_BAD;
    int keep = u->carry && u->carry_type == 0 ? u->carry : 0, ct = u->carry_type;
    reset_order(u); u->order = O_HARVEST; u->rtype = 0; u->tidx = (u16)mine; u->tuid = m->uid; u->gx0 = 255;
    u->carry = (u16)keep; u->carry_type = (u8)ct; u->task = keep ? H_RETURN : H_GOTO;
    if (!keep) { u->carry = 0; }
    return OK;
}
int cmd_harvest_tree(int idx, int tx, int ty) {
    Ent *u = &G.ents[idx];
    if (!u->alive || u->type != E_PEASANT || !inmap(tx, ty) || G.terrain[TI(tx, ty)] != T_FOREST) return ERR_BAD;
    int keep = u->carry && u->carry_type == 1 ? u->carry : 0;
    reset_order(u); u->order = O_HARVEST; u->rtype = 1; u->rx = (u8)tx; u->ry = (u8)ty; u->gx0 = 255;
    u->carry = (u16)keep; u->carry_type = 1; u->task = keep ? H_RETURN : H_GOTO;
    return OK;
}
int cmd_build(int idx, int type, int tx, int ty) {
    Ent *u = &G.ents[idx];
    if (!u->alive || u->type != E_PEASANT || !IS_BUILDING(type) || type == E_MINE) return ERR_BAD;
    int p = u->owner;
    if (missing_req(p, type) >= 0) return ERR_REQ;
    if (G.gold[p] < STAT[type].gold) return ERR_GOLD;
    if (G.lumber[p] < STAT[type].wood) return ERR_WOOD;
    if (!can_place(p, type, tx, ty)) return ERR_SITE;
    int b = spawn_building(p, type, tx, ty, 0); if (b < 0) return ERR_SITE;
    G.gold[p] -= STAT[type].gold; G.lumber[p] -= STAT[type].wood; G.st[p].built++;
    cmd_continue_build(idx, b);
    return OK;
}
int cmd_continue_build(int idx, int bld) {
    Ent *u = &G.ents[idx], *b = &G.ents[bld];
    if (!u->alive || u->type != E_PEASANT || !b->alive || b->done || b->owner != u->owner) return ERR_BAD;
    reset_order(u); u->order = O_BUILD; u->tidx = (u16)bld; u->tuid = b->uid; u->gx0 = 255;
    return OK;
}
int cmd_repair(int idx, int bld) {
    Ent *u = &G.ents[idx], *b = &G.ents[bld];
    if (!u->alive || u->type != E_PEASANT || !b->alive || !IS_BUILDING(b->type) || b->type == E_MINE || !b->done || b->owner != u->owner) return ERR_BAD;
    if (b->hp >= b->maxhp) return ERR_DONE;
    reset_order(u); u->order = O_REPAIR; u->tidx = (u16)bld; u->tuid = b->uid; u->gx0 = 255;
    return OK;
}
int cmd_research(int bidx, int rs) {
    Ent *b = &G.ents[bidx]; if (!b->alive || !b->done || b->owner > 1 || rs < 0 || rs >= RS_N || b->type != RESEARCH[rs].at) return ERR_BAD;
    int p = b->owner, g, w;
    if (G.upg_busy[p][rs] || !research_cost(p, rs, &g, &w)) return ERR_DONE;
    if (b->qlen >= QMAX) return ERR_QUEUE;
    if (G.gold[p] < g) return ERR_GOLD;
    if (G.lumber[p] < w) return ERR_WOOD;
    G.gold[p] -= g; G.lumber[p] -= w; G.upg_busy[p][rs] = 1;
    b->queue[b->qlen++] = (u8)(QR_BASE + rs);
    return OK;
}
int cmd_train(int bidx, int type) {
    Ent *b = &G.ents[bidx]; if (!b->alive || !b->done || b->owner > 1) return ERR_BAD;
    if (!IS_UNIT(type) || trainer_of(type) != b->type) return ERR_BAD;
    int p = b->owner;
    if (missing_req(p, type) >= 0) return ERR_REQ;
    if (b->qlen >= QMAX) return ERR_QUEUE;
    if (G.gold[p] < STAT[type].gold) return ERR_GOLD;
    if (G.lumber[p] < STAT[type].wood) return ERR_WOOD;
    if (G.used[p] >= G.cap[p]) return ERR_SUPPLY;
    G.gold[p] -= STAT[type].gold; G.lumber[p] -= STAT[type].wood;
    b->queue[b->qlen++] = (u8)type; G.used[p]++;
    return OK;
}
void cmd_cancel(int bidx, int slot) {
    Ent *b = &G.ents[bidx]; if (!b->alive || slot < 0 || slot >= b->qlen) return;
    int type = b->queue[slot], p = b->owner;
    if (type >= QR_BASE) { int g, w; G.upg_busy[p][type - QR_BASE] = 0; if (research_cost(p, type - QR_BASE, &g, &w)) { G.gold[p] += g; G.lumber[p] += w; } }
    else { G.gold[p] += STAT[type].gold; G.lumber[p] += STAT[type].wood; }
    for (int i = slot; i < b->qlen - 1; i++) b->queue[i] = b->queue[i + 1];
    b->qlen--; if (slot == 0) b->qprog = 0;
}
void cmd_rally(int bidx, int tx, int ty) {
    Ent *b = &G.ents[bidx]; if (!b->alive || !IS_BUILDING(b->type) || b->type == E_MINE || !inmap(tx, ty)) return;
    b->rtx = (u8)tx; b->rty = (u8)ty;
    int bi = G.bld[TI(tx, ty)];
    if (bi && G.ents[bi - 1].type == E_MINE) b->rkind = R_GOLD;
    else if (G.terrain[TI(tx, ty)] == T_FOREST) b->rkind = R_WOOD;
    else b->rkind = R_MOVE;
}

/* ------------------------------------------------------------------------------------------ movement */
static int face_toward(int dx, int dy) {
    int ax = iabs(dx), ay = iabs(dy);
    if (ay * 2 < ax) return dx > 0 ? 2 : 6;
    if (ax * 2 < ay) return dy > 0 ? 4 : 0;
    return dx > 0 ? (dy > 0 ? 3 : 1) : (dy > 0 ? 5 : 7);
}
static void face_ent(Ent *u, const Ent *t) {
    int cx, cy, tx, ty; ent_center(u, &cx, &cy); ent_center(t, &tx, &ty); u->face = (u8)face_toward(tx - cx, ty - cy);
}

static int step_ok(const Ent *u, int d) {
    int nx = u->tx + dx8[d], ny = u->ty + dy8[d];
    if (!inmap(nx, ny) || G.blk[TI(nx, ny)] || G.occ[TI(nx, ny)]) return 0;
    if ((d & 1) && (G.blk[TI(u->tx + dx8[d], u->ty)] || G.blk[TI(u->tx, u->ty + dy8[d])])) return 0;
    return 1;
}
static void begin_step(Ent *u, int d) {
    u->nx = (u8)(u->tx + dx8[d]); u->ny = (u8)(u->ty + dy8[d]); u->mv = 1; u->prog = 0; u->plen = (u16)((d & 1) ? 181 : 128); u->face = (u8)d;
    G.occ[TI(u->nx, u->ny)] = (u16)((u - G.ents) + 1);
}

static int repath(Ent *u, int avoid) {
    if (G.budget <= 0) return 1;
    G.budget--;
    int n = astar(u->tx, u->ty, u->gx0, u->gy0, u->gx1, u->gy1, u->gr2, u->path, PATHMAX, avoid, (int)(u - G.ents));
    if (n < 0) { u->pn = u->pp = 0; return -1; }
    u->pn = (u8)n; u->pp = 0; return n == 0 ? 0 : 1;
}

/* Asks an idle friendly unit that blocks the way to step aside. */
static void shove(Ent *b) {
    if (b->mv || b->order != O_IDLE || b->hidden) return;
    int d0 = (int)(game_rnd() & 7);
    for (int k = 0; k < 8; k++) { int d = (d0 + k) & 7; if (step_ok(b, d)) { begin_step(b, d); return; } }
}

/* One navigation decision for an idle-between-tiles unit.  Returns 0 arrived, 1 moving/waiting, -1 no way. */
static int nav(Ent *u) {
    if (gap2(u->tx, u->ty, u->gx0, u->gy0, u->gx1, u->gy1) <= u->gr2) return 0;
    if (u->pp >= u->pn) {
        int r = repath(u, 0);
        if (r <= 0) return r;
    }
    int d = u->path[u->pp];
    if (!step_ok(u, d)) {
        u->wait++;
        int nx = u->tx + dx8[d], ny = u->ty + dy8[d];
        if (u->wait == 3 || u->wait == 9) { int r = repath(u, 1); if (r < 0) repath(u, 0); }
        else if (u->wait >= 6 && inmap(nx, ny) && G.occ[TI(nx, ny)]) { Ent *b = &G.ents[G.occ[TI(nx, ny)] - 1]; if (b->owner == u->owner) shove(b); }
        if (u->wait > 40) { u->wait = 0; u->pn = u->pp = 0; return -1; }
        return 1;
    }
    u->wait = 0; u->pp++; begin_step(u, d);
    return 1;
}

static void advance_move(Ent *u) {
    int sp = STAT[u->type].speed;
    u->prog = (u16)(u->prog + sp);
    if (u->prog >= u->plen) {
        int idx = (int)(u - G.ents);
        if (G.occ[TI(u->tx, u->ty)] == idx + 1) G.occ[TI(u->tx, u->ty)] = 0;
        u->tx = u->nx; u->ty = u->ny; u->mv = 0; u->prog = 0;
    }
}

/* ------------------------------------------------------------------------------------------ combat */
static int find_enemy(const Ent *u, int radius) {
    int best = -1, bs = 1 << 30;
    for (int i = 0; i < MAXENT; i++) {
        const Ent *e = &G.ents[i];
        if (!e->alive || e->owner == u->owner || e->owner == NEUTRAL || e->hidden) continue;
        int dx = e->tx - u->tx, dy = e->ty - u->ty, d2 = dx * dx + dy * dy;
        if (IS_BUILDING(e->type)) d2 = gap2(u->tx, u->ty, e->tx, e->ty, e->tx + e->w - 1, e->ty + e->h - 1);
        if (d2 > radius * radius) continue;
        int score = d2 + (IS_BUILDING(e->type) ? (u->type == E_CATAPULT ? 0 : e->type == E_TOWER ? 20 : 80) : (u->type == E_CATAPULT ? 30 : 0)) + (e->type == E_PEASANT ? 24 : 0);
        if (score < bs) { bs = score; best = i; }
    }
    return best;
}

static void shoot(const Ent *from, int kind, int tidx, int dmg) {
    const Ent *t = &G.ents[tidx];
    for (int i = 0; i < MAXPROJ; i++) if (!G.proj[i].alive) {
        Proj *p = &G.proj[i]; int cx, cy, tx, ty; ent_center(from, &cx, &cy); ent_center(t, &tx, &ty);
        p->alive = 1; p->x = cx * 8; p->y = (cy - 4) * 8; p->tx = tx; p->ty = ty; p->tidx = (u16)tidx; p->tuid = t->uid; p->dmg = dmg; p->owner = from->owner; p->kind = (u8)kind;
        return;
    }
}
static void proj_update(void) {
    for (int i = 0; i < MAXPROJ; i++) {
        Proj *p = &G.proj[i]; if (!p->alive) continue;
        if (ent_valid(p->tidx, p->tuid)) ent_center(&G.ents[p->tidx], &p->tx, &p->ty);
        int dx = p->tx * 8 - p->x, dy = p->ty * 8 - p->y, adx = iabs(dx), ady = iabs(dy);
        int dist = adx > ady ? adx + ady / 2 : ady + adx / 2;
        int spd = p->kind == 2 ? 32 : 56;                          /* 7 px per tick (boulders 4) */
        if (dist <= spd) {
            p->alive = 0;
            if (p->kind == 2) {                                    /* boulder: double damage to buildings, splash on units around */
                fx_add(FX_BLAST, p->tx, p->ty, 10, 0);
                for (int k = 0; k < MAXENT; k++) {
                    const Ent *e = &G.ents[k];
                    if (!e->alive || e->hidden || e->owner == p->owner || e->owner == NEUTRAL || (ent_valid(p->tidx, p->tuid) && k == p->tidx)) continue;
                    if (!IS_UNIT(e->type)) continue;
                    int ex, ey; ent_center(e, &ex, &ey);
                    if (iabs(ex - p->tx) <= 18 && iabs(ey - p->ty) <= 18) hurt(k, p->dmg / 2, p->owner);
                }
                if (ent_valid(p->tidx, p->tuid)) hurt(p->tidx, IS_BUILDING(G.ents[p->tidx].type) ? p->dmg * 2 : p->dmg, p->owner);
            } else if (ent_valid(p->tidx, p->tuid)) { hurt(p->tidx, p->dmg, p->owner); fx_add(FX_SPARK, p->tx, p->ty, 4, 0); }
        } else { p->x += dx * spd / dist; p->y += dy * spd / dist; }
    }
}

static int attack_roll(const Ent *u) { return unit_dmg(u) + (int)(game_rnd() % (unsigned)(STAT[u->type].dvar + 1)); }

/* Pursue and strike the current target (acquiring one when allowed).  Returns 1 if it used this tick. */
static int combat_step(Ent *u, int explicit_) {
    const Stat *s = &STAT[u->type];
    Ent *t = (u->tuid && ent_valid(u->tidx, u->tuid)) ? &G.ents[u->tidx] : 0;
    if (t && (t->hidden || t->owner == u->owner || t->owner == NEUTRAL)) t = 0;
    if (t && !explicit_) { int dx = t->tx - u->tx, dy = t->ty - u->ty, lk = s->sight + 5; if (dx * dx + dy * dy > lk * lk) t = 0; }
    if (!t) {
        u->tuid = 0;
        if (explicit_ || u->type == E_PEASANT || u->type == E_CLERIC) return 0;
        if (u->acq > 0) { u->acq--; return 0; }
        u->acq = (u8)(4 + (game_rnd() & 3));
        int e = find_enemy(u, s->sight);
        if (e < 0) return 0;
        u->tidx = (u16)e; u->tuid = G.ents[e].uid; t = &G.ents[e];
    }
    int r2 = s->range > 1 ? s->range * s->range : 2;
    if (gap2(u->tx, u->ty, t->tx, t->ty, t->tx + (t->w ? t->w : 1) - 1, t->ty + (t->h ? t->h : 1) - 1) <= r2) {
        face_ent(u, t);
        if (u->cooldown == 0) {
            u->cooldown = (u16)s->cd;
            if (s->range > 1) shoot(u, u->type == E_CATAPULT ? 2 : 0, (int)(t - G.ents), attack_roll(u));
            else hurt((int)(t - G.ents), attack_roll(u), u->owner);
        }
        return 1;
    }
    goal_rect_of(u, t, r2);
    int r = nav(u);
    if (r < 0) { u->tuid = 0; u->pn = u->pp = 0; return explicit_ ? 0 : 0; }
    return 1;
}

/* ------------------------------------------------------------------------------------------ units */
static void deposit(Ent *u) {
    int p = u->owner;
    if (u->carry_type == 0) { G.gold[p] += u->carry; G.st[p].gold_mined += u->carry; } else { G.lumber[p] += u->carry; G.st[p].wood_cut += u->carry; }
    u->carry = 0;
}

static void harvest_update(Ent *u) {
    int p = u->owner;
    if (u->task == H_GOTO) {
        if (u->rtype == 0) {
            if (!ent_valid(u->tidx, u->tuid) || G.ents[u->tidx].res <= 0) {          /* mine gone: find another */
                int best = -1, bd = 1 << 30;
                for (int i = 0; i < MAXENT; i++) { const Ent *m = &G.ents[i]; if (m->alive && m->type == E_MINE && m->res > 0) { int d = (m->tx - u->tx) * (m->tx - u->tx) + (m->ty - u->ty) * (m->ty - u->ty); if (d < bd && d < 30 * 30) { bd = d; best = i; } } }
                if (best < 0) { reset_order(u); return; }
                u->tidx = (u16)best; u->tuid = G.ents[best].uid;
            }
            Ent *m = &G.ents[u->tidx]; goal_rect_of(u, m, 2);
        } else {
            if (G.terrain[TI(u->rx, u->ry)] != T_FOREST) {
                int ox, oy; if (!find_tree(u->rx, u->ry, 12, &ox, &oy)) { reset_order(u); return; }
                u->rx = (u8)ox; u->ry = (u8)oy;
            }
            set_goal(u, u->rx, u->ry, u->rx, u->ry, 2);
        }
        int r = nav(u);
        if (r == 0) {
            if (u->rtype == 0) {
                Ent *m = &G.ents[u->tidx];
                if (m->builder && m->builder != (u16)(u - G.ents) && ent_valid(m->builder, m->builder_uid) && G.ents[m->builder].hidden) { u->face = (u8)face_toward((m->tx * 16 + 24) - (u->tx * 16 + 8), (m->ty * 16 + 24) - (u->ty * 16 + 8)); return; }   /* one miner at a time */
                m->builder = (u16)(u - G.ents); m->builder_uid = u->uid;
                u->face = (u8)face_toward((m->tx * 16 + 24) - (u->tx * 16 + 8), (m->ty * 16 + 24) - (u->ty * 16 + 8));
                G.occ[TI(u->tx, u->ty)] = 0; u->hidden = 1; u->timer = MINE_TICKS; u->task = H_WORK;
            } else {
                u->face = (u8)face_toward(u->rx * 16 + 8 - (u->tx * 16 + 8), u->ry * 16 + 8 - (u->ty * 16 + 8));
                u->timer = CHOP_TICKS; u->task = H_WORK;
            }
        } else if (r < 0) {
            if (u->rtype == 1) { int ox, oy; G.wood[TI(u->rx, u->ry)] = G.wood[TI(u->rx, u->ry)]; if (find_tree(u->tx, u->ty, 10, &ox, &oy) && (ox != u->rx || oy != u->ry)) { u->rx = (u8)ox; u->ry = (u8)oy; u->wait = 0; } else reset_order(u); }
            else reset_order(u);
        }
    } else if (u->task == H_WORK) {
        if (u->timer > 0) u->timer--;
        if (u->timer == 0) {
            if (u->rtype == 0) {
                Ent *m = ent_valid(u->tidx, u->tuid) ? &G.ents[u->tidx] : 0;
                int take = m ? imin(CARRY_GOLD, m->res) : 0;
                if (m) { if (m->builder == (u16)(u - G.ents)) m->builder = 0; m->res -= take; if (m->res <= 0) { fx_add(FX_PUFF, m->tx * 16 + 24, m->ty * 16 + 24, 14, 0); G.ents[u->tidx].hp = 0; kill_ent(u->tidx); } }
                unhide(u); u->carry = (u16)take; u->carry_type = 0;
            } else {
                int t = TI(u->rx, u->ry), take = imin(CARRY_WOOD, G.wood[t]);
                if (G.terrain[t] == T_FOREST) {
                    G.wood[t] = (u8)(G.wood[t] - take);
                    if (G.wood[t] == 0) { G.terrain[t] = T_STUMP; G.blk[t] = 0; }
                } else take = 0;
                u->carry = (u16)take; u->carry_type = 1;
            }
            u->task = u->carry ? H_RETURN : H_GOTO; u->pn = u->pp = 0; u->gx0 = 255;
        }
    } else {                                                                       /* H_RETURN */
        int h = find_nearest(p, E_HALL, u->tx, u->ty, 1);
        if (u->carry_type == 1) {                                                  /* lumber also goes to a lumber mill */
            int m = find_nearest(p, E_MILL, u->tx, u->ty, 1);
            if (m >= 0 && (h < 0 || gap2(u->tx, u->ty, G.ents[m].tx, G.ents[m].ty, G.ents[m].tx + 1, G.ents[m].ty + 1) <
                                    gap2(u->tx, u->ty, G.ents[h].tx, G.ents[h].ty, G.ents[h].tx + 2, G.ents[h].ty + 2))) h = m;
        }
        if (h < 0) { reset_order(u); return; }
        Ent *hall = &G.ents[h]; goal_rect_of(u, hall, 2);
        int r = nav(u);
        if (r == 0) { deposit(u); u->task = H_GOTO; u->pn = u->pp = 0; u->gx0 = 255; }
        else if (r < 0) { reset_order(u); }
    }
}

/* clerics heal the most wounded friendly unit in range */
static void heal_step(Ent *u) {
    int best = -1, bm = 0;
    for (int i = 0; i < MAXENT; i++) {
        const Ent *e = &G.ents[i];
        if (!e->alive || e->hidden || e->owner != u->owner || !IS_UNIT(e->type) || e->type == E_CATAPULT || e->hp >= e->maxhp) continue;
        int dx = e->tx - u->tx, dy = e->ty - u->ty; if (dx * dx + dy * dy > HEAL_RANGE * HEAL_RANGE) continue;
        int miss = e->maxhp - e->hp; if (miss > bm) { bm = miss; best = i; }
    }
    if (best < 0) return;
    Ent *t = &G.ents[best]; int cx, cy;
    t->hp += HEAL_HP; if (t->hp > t->maxhp) t->hp = t->maxhp;
    u->mana = (u8)(u->mana - HEAL_COST); u->cooldown = 20; G.st[u->owner].healed++;
    if (t != u) face_ent(u, t);
    ent_center(t, &cx, &cy); fx_add(FX_HEAL, cx, cy, 10, 0);
}

static void unit_update(int idx) {
    Ent *u = &G.ents[idx];
    if (u->cooldown) u->cooldown--;
    if (u->flash) u->flash--;
    u->anim++;
    if (u->type == E_CLERIC) {
        if ((G.tick % 6) == 0 && u->mana < MANA_MAX) u->mana++;
        if (!u->mv && u->cooldown == 0 && u->mana >= HEAL_COST) heal_step(u);
    }
    if (u->mv) { advance_move(u); if (u->mv) return; }
    switch (u->order) {
    case O_IDLE:
        if (u->type != E_PEASANT) combat_step(u, 0);
        break;
    case O_MOVE: {
        int r = nav(u);
        if (r == 0) { u->order = O_IDLE; u->pn = u->pp = 0; }
        else if (r < 0) { u->order = O_IDLE; }
        break; }
    case O_ATTACKMOVE:
        if (combat_step(u, 0)) break;
        { int r = nav(u); if (r <= 0) { u->order = O_IDLE; } }
        break;
    case O_ATTACK:
        if (!combat_step(u, 1)) u->order = O_IDLE;
        break;
    case O_HARVEST:
        harvest_update(u);
        break;
    case O_REPAIR: {
        if (!ent_valid(u->tidx, u->tuid)) { reset_order(u); break; }
        Ent *b = &G.ents[u->tidx];
        if (b->hp >= b->maxhp || b->owner != u->owner) { reset_order(u); break; }
        goal_rect_of(u, b, 2);
        int r = nav(u);
        if (r < 0) { reset_order(u); break; }
        if (r == 0) {
            face_ent(u, b);
            if (++u->timer >= 8) {                                  /* 10 hp for 1 gold + 1 lumber every 8 ticks */
                u->timer = 0;
                if (G.gold[u->owner] < 1 || G.lumber[u->owner] < 1) { reset_order(u); break; }
                G.gold[u->owner]--; G.lumber[u->owner]--; b->hp += 10; if (b->hp > b->maxhp) b->hp = b->maxhp;
            }
        }
        break; }
    case O_BUILD: {
        if (u->hidden) { if (!ent_valid(u->tidx, u->tuid) || G.ents[u->tidx].done) { reset_order(u); } break; }
        if (!ent_valid(u->tidx, u->tuid) || G.ents[u->tidx].done) { reset_order(u); break; }
        Ent *b = &G.ents[u->tidx];
        if (b->builder && b->builder != idx && ent_valid(b->builder, b->builder_uid) && G.ents[b->builder].hidden) { reset_order(u); break; }
        goal_rect_of(u, b, 2);
        int r = nav(u);
        if (r == 0) { G.occ[TI(u->tx, u->ty)] = 0; u->hidden = 1; b->builder = (u16)idx; b->builder_uid = u->uid; }
        else if (r < 0) reset_order(u);
        break; }
    }
}

/* ------------------------------------------------------------------------------------------ buildings */
static void apply_rally(Ent *b, int ui) {
    Ent *u = &G.ents[ui];
    if (b->rkind == R_NONE) return;
    if (b->rkind == R_GOLD && u->type == E_PEASANT) { int bi = G.bld[TI(b->rtx, b->rty)]; if (bi) cmd_harvest_mine(ui, bi - 1); }
    else if (b->rkind == R_WOOD && u->type == E_PEASANT) cmd_harvest_tree(ui, b->rtx, b->rty);
    else cmd_move(ui, b->rtx, b->rty, 0);
}

static void building_update(int idx) {
    Ent *b = &G.ents[idx];
    if (b->flash) b->flash--;
    if (b->type == E_MINE) return;
    if (!b->done) {
        if (b->builder && ent_valid(b->builder, b->builder_uid)) {
            Ent *u = &G.ents[b->builder];
            if (u->hidden && u->order == O_BUILD && u->tuid == b->uid) {
                if (b->cons > 0) b->cons--;
                b->hp = imin(b->maxhp, b->maxhp / 10 + (int)((long)b->maxhp * 9 / 10 * (STAT[b->type].time - b->cons) / STAT[b->type].time));
                if (b->cons == 0) {
                    b->done = 1; b->hp = b->maxhp; b->builder = 0;
                    u->order = O_IDLE; unhide(u);
                }
            }
        }
        return;
    }
    if (b->cooldown) b->cooldown--;
    if (b->qlen > 0 && b->queue[0] >= QR_BASE) {                   /* research */
        int rs = b->queue[0] - QR_BASE;
        if (++b->qprog >= RESEARCH[rs].time) {
            G.upg[b->owner][rs]++; G.upg_busy[b->owner][rs] = 0; G.st[b->owner].researched++;
            for (int i = 0; i < b->qlen - 1; i++) b->queue[i] = b->queue[i + 1];
            b->qlen--; b->qprog = 0;
        }
    } else if (b->qlen > 0) {
        int type = b->queue[0];
        if (b->qprog < STAT[type].time) b->qprog++;
        if (b->qprog >= STAT[type].time) {
            int fx, fy;
            if (free_tile_near(b->tx, b->ty, b->w, b->h, &fx, &fy)) {
                int ui = spawn_unit(b->owner, type, fx, fy);
                if (ui >= 0) {
                    G.st[b->owner].trained++; apply_rally(b, ui);
                    for (int i = 0; i < b->qlen - 1; i++) b->queue[i] = b->queue[i + 1];
                    b->qlen--; b->qprog = 0;
                }
            }
        }
    }
    if (b->type == E_TOWER && b->cooldown == 0) {
        if (b->acq > 0) b->acq--;
        else {
            b->acq = 3;
            int bestd = 1 << 30, best = -1;
            for (int i = 0; i < MAXENT; i++) {
                const Ent *e = &G.ents[i];
                if (!e->alive || e->owner == b->owner || e->owner == NEUTRAL || e->hidden || IS_BUILDING(e->type)) continue;
                int dx = e->tx - b->tx, dy = e->ty - b->ty, d2 = dx * dx + dy * dy;
                if (d2 <= 49 && d2 < bestd) { bestd = d2; best = i; }
            }
            if (best >= 0) { b->cooldown = (u16)STAT[E_TOWER].cd; shoot(b, 1, best, unit_dmg(b) + (int)(game_rnd() % (unsigned)(STAT[E_TOWER].dvar + 1))); }
        }
    }
}

/* ------------------------------------------------------------------------------------------ fog of war */
static void fog_update(void) {
    for (int p = 0; p < 2; p++) {
        u8 *v = G.vis[p];
        for (int i = 0; i < NTILES; i++) if (v[i] == 2) v[i] = 1;
        for (int i = 0; i < MAXENT; i++) {
            const Ent *e = &G.ents[i];
            if (!e->alive || e->owner != p) continue;
            int r = STAT[e->type].sight; if (IS_BUILDING(e->type) && !e->done) r = 3;
            int cx = e->tx, cy = e->ty, w = e->w ? e->w : 1, h = e->h ? e->h : 1;
            for (int y = imax(0, cy - r); y <= imin(MAPH - 1, cy + h - 1 + r); y++) for (int x = imax(0, cx - r); x <= imin(MAPW - 1, cx + w - 1 + r); x++) {
                int dx = x < cx ? cx - x : x > cx + w - 1 ? x - (cx + w - 1) : 0, dy = y < cy ? cy - y : y > cy + h - 1 ? y - (cy + h - 1) : 0;
                if (dx * dx + dy * dy <= r * r + 1) v[TI(x, y)] = 2;
            }
        }
    }
}

/* ------------------------------------------------------------------------------------------ top-level tick */
int ent_at_pixel(int px, int py) {
    int best = -1, bd = 1 << 30;
    for (int i = 0; i < MAXENT; i++) {
        const Ent *e = &G.ents[i]; if (!e->alive || e->hidden || !IS_UNIT(e->type)) continue;
        int cx, cy; ent_center(e, &cx, &cy);
        int dx = px - cx, dy = py - (cy - 2);
        if (iabs(dx) <= 7 && dy >= -8 && dy <= 8) { int d = dx * dx + dy * dy; if (d < bd) { bd = d; best = i; } }
    }
    if (best >= 0) return best;
    int tx = px / TILE, ty = py / TILE;
    if (px >= 0 && py >= 0 && inmap(tx, ty) && G.bld[TI(tx, ty)]) return G.bld[TI(tx, ty)] - 1;
    return -1;
}

void game_tick(void) {
    if (G.over) return;
    G.tick++; G.budget = 24;
    recount();
    for (int i = 0; i < MAXENT; i++) {
        if (!G.ents[i].alive) continue;
        if (IS_UNIT(G.ents[i].type)) unit_update(i); else building_update(i);
    }
    proj_update();
    for (int i = 0; i < MAXFX; i++) if (G.fx[i].alive && G.fx[i].ttl-- == 0) G.fx[i].alive = 0;
    if ((G.tick & 3) == 0) fog_update();
    for (int p = 0; p < 2; p++) if (G.ai_on[p] && (int)G.tick >= G.ai[p].next_think) ai_think(p);
    if ((G.tick % 20) == 0) {
        int a0 = player_alive(0), a1 = player_alive(1);
        if (!a0 || !a1) { G.over = 1; G.winner = a0 ? 0 : a1 ? 1 : -1; }
    }
}
