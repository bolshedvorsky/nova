/*
 * game.h - Nova Realms: pure, deterministic game logic (no platform dependency, no libc, integer math only).
 *
 * One global Game state `G` with fixed-size arrays: no allocation anywhere.  Time is counted in simulation
 * ticks (20 per second).  Positions are tile based; a moving unit interpolates between two tiles.
 */
#ifndef REALMS_GAME_H
#define REALMS_GAME_H

typedef unsigned char u8; typedef unsigned short u16; typedef unsigned int u32; typedef unsigned long long u64;
typedef signed char i8; typedef short i16;

#define MAPW 64
#define MAPH 64
#define NTILES (MAPW * MAPH)
#define TILE 16
#define MAXENT 512
#define MAXPROJ 128
#define MAXFX 96
#define PATHMAX 96
#define QMAX 5
#define TICKS_PER_SEC 20
#define NEUTRAL 2

enum { T_GRASS, T_FOREST, T_WATER, T_ROCK, T_STUMP };
enum { E_PEASANT, E_FOOTMAN, E_ARCHER, E_KNIGHT, E_CATAPULT, E_CLERIC,                      /* units */
       E_HALL, E_FARM, E_BARRACKS, E_TOWER, E_MILL, E_SMITH, E_STABLE, E_CHURCH, E_MINE, E_NTYPES };   /* buildings */
enum { O_IDLE, O_MOVE, O_ATTACKMOVE, O_ATTACK, O_HARVEST, O_BUILD, O_REPAIR };
enum { H_GOTO, H_WORK, H_RETURN };
enum { R_NONE, R_MOVE, R_GOLD, R_WOOD };
enum { OK = 0, ERR_GOLD = -1, ERR_WOOD = -2, ERR_SUPPLY = -3, ERR_QUEUE = -4, ERR_SITE = -5, ERR_BAD = -6, ERR_REQ = -7, ERR_DONE = -8 };
/* research: a building queue slot holds a unit type, or QR_BASE + RS_* for an upgrade */
enum { RS_WEAPON, RS_ARMOR, RS_ARROW, RS_N };
#define QR_BASE 64
#define UPG_MAX 2
typedef struct { const char *name; int gold, wood, time, at; } Research;   /* costs of level 1; level 2 costs double */
extern const Research RESEARCH[RS_N];

/* Static per-type data. name[0] = Kingdom, name[1] = Marauders. */
typedef struct { const char *name[2]; int hp, armor, dmg, dvar, range, cd, sight, speed, gold, wood, time, w, h; } Stat;
extern const Stat STAT[E_NTYPES];
#define IS_BUILDING(t) ((t) >= E_HALL)
#define IS_UNIT(t) ((t) <= E_CLERIC)
#define IS_RANGED(t) ((t) == E_ARCHER || (t) == E_CATAPULT)
#define MANA_MAX 100
#define HEAL_COST 5
#define HEAL_HP 12
#define HEAL_RANGE 4
#define MINE_TICKS 160
#define CHOP_TICKS 200
#define CARRY_GOLD 100
#define CARRY_WOOD 50
#define TREE_WOOD 100
#define MAX_SUPPLY 60

typedef struct {
    u8 alive, type, owner;
    u32 uid;                       /* unique, never reused: a (idx, uid) pair is a safe reference */
    int hp, maxhp;
    u8 tx, ty;                     /* current tile (top-left for buildings) */
    u8 nx, ny, mv;                 /* next tile and "between tiles" flag (units) */
    u16 prog, plen;                /* move progress / length in 1/8 px */
    u8 face;                       /* 0..7 clockwise from north */
    u8 order, task;
    u8 gx0, gy0, gx1, gy1, gr2;    /* navigation goal rectangle and squared gap that counts as arrived */
    u8 path[PATHMAX]; u8 pn, pp;   /* cached path (directions) */
    u16 tidx; u32 tuid;            /* target entity */
    u8 rx, ry;                     /* resource tile (trees) */
    u8 rtype, carry_type; u16 carry;
    u16 cooldown, timer, wait, repath;
    u8 hidden, flash, anim, acq;
    u8 mana;                       /* clerics */
    /* buildings */
    u8 w, h, done; u16 cons;       /* done: finished; cons: construction ticks left */
    u8 queue[QMAX], qlen; u16 qprog;
    u8 rkind, rtx, rty;            /* rally kind and tile */
    u16 builder; u32 builder_uid;
    int res;                       /* gold remaining (mines) */
    u32 born;
} Ent;

typedef struct { int x, y; int tx, ty; u16 tidx; u32 tuid; int dmg; u8 owner, kind, alive; } Proj;   /* kind 0 arrow, 1 tower bolt, 2 boulder */
typedef struct { int x, y; u8 kind, ttl, alive, owner; } Fx;   /* kind: FX_* */
enum { FX_CORPSE, FX_PUFF, FX_MARK_MOVE, FX_MARK_ATK, FX_SPARK, FX_HEAL, FX_BLAST };

typedef struct { int kills, lost, gold_mined, wood_cut, trained, built, researched, healed; } Stats;

typedef struct {
    int next_think, wave, attacking, last_attack_tick, expanded, attacks_launched, sent;
} AIState;

typedef struct {
    u8 terrain[NTILES], wood[NTILES];
    u16 occ[NTILES];               /* unit reservation: idx+1 */
    u16 bld[NTILES];               /* building / mine footprint: idx+1 */
    u8 blk[NTILES];                /* static obstacle (terrain or building) */
    u8 vis[2][NTILES];             /* 0 unexplored, 1 explored, 2 visible */
    Ent ents[MAXENT];
    Proj proj[MAXPROJ];
    Fx fx[MAXFX];
    int gold[2], lumber[2], used[2], cap[2];
    u8 upg[2][RS_N], upg_busy[2][RS_N];   /* researched levels; a research in progress */
    u32 tick, rng, next_uid;
    int start[2][2];
    int map, difficulty;
    Stats st[2];
    int over, winner;
    u8 ai_on[2];
    AIState ai[2];
    int alert_tick;                /* last tick the player's things were attacked (0 = never) */
    int alert_x, alert_y;
    int budget;                    /* path searches left this tick */
} Game;
extern Game G;

/* lifecycle */
void game_new(int map, int difficulty, int ai0, int ai1);
void game_tick(void);
/* entities */
int  spawn_unit(int owner, int type, int tx, int ty);
int  spawn_building(int owner, int type, int tx, int ty, int complete);
int  ent_valid(int idx, u32 uid);
void ent_center(const Ent *e, int *x, int *y);   /* pixel centre */
int  ent_at_pixel(int px, int py);                /* topmost entity under a map pixel or -1 */
int  can_place(int owner, int type, int tx, int ty);
/* commands (return OK or an ERR_*) */
void cmd_stop(int idx);
void cmd_move(int idx, int tx, int ty, int attackmove);
void cmd_attack(int idx, int target);
int  cmd_harvest_mine(int idx, int mine);
int  cmd_harvest_tree(int idx, int tx, int ty);
int  cmd_build(int idx, int type, int tx, int ty);
int  cmd_continue_build(int idx, int bld);
int  cmd_repair(int idx, int bld);
int  cmd_research(int bidx, int rs);
int  cmd_train(int bidx, int type);
void cmd_cancel(int bidx, int slot);
void cmd_rally(int bidx, int tx, int ty);
/* queries */
int  supply_used(int p);
int  supply_cap(int p);
int  count_type(int p, int type, int doneonly);
int  find_nearest(int p, int type, int tx, int ty, int doneonly);   /* idx or -1 */
int  find_tree(int tx, int ty, int radius, int *ox, int *oy);
int  find_site(int owner, int type, int ax, int ay, int minr, int maxr, int *ox, int *oy);
int  free_tile_near(int tx, int ty, int w, int h, int *ox, int *oy);
int  find_path(int sx, int sy, int x0, int y0, int x1, int y1, int r2, u8 *out, int maxout);
int  tile_walkable(int x, int y);
int  train_time(int type);
int  missing_req(int p, int type);     /* a building type the player still needs before building/training `type`, or -1 */
int  trainer_of(int type);             /* the building type that trains a unit */
int  research_cost(int p, int rs, int *gold, int *wood);   /* level being bought (1..2), 0 when maxed */
int  unit_armor(const Ent *e);
int  unit_dmg(const Ent *e);           /* base damage including upgrades */
const char *ent_name(const Ent *e);
unsigned game_rnd(void);
int  player_alive(int p);
int  reachable(int sx, int sy, int tx, int ty);   /* static terrain flood fill (tests, map validation) */
/* ai.c */
void ai_think(int p);

extern const i8 dx8[8], dy8[8];
#endif
