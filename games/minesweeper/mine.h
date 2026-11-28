/*
 * mine.h - Minesweeper game logic (board, mine placement, flood fill, chord, win/lose, best times).
 * Pure C with only string.h: no platform dependency, so it runs unchanged in the host tests.
 */
#ifndef MINE_H
#define MINE_H

#define MB_MAXW 30
#define MB_MAXH 16
#define MB_MAXCELLS (MB_MAXW * MB_MAXH)

enum { LV_BEGINNER, LV_INTERMEDIATE, LV_EXPERT, LV_COUNT };
enum { CS_HIDDEN, CS_FLAG, CS_QUESTION, CS_OPEN };            /* what the player sees of a cell */
enum { GS_READY, GS_PLAY, GS_WON, GS_LOST };                  /* READY: no cell revealed yet (mines not placed) */

typedef struct {
    int w, h, mines;
    unsigned char mine[MB_MAXCELLS];      /* 1 = mine */
    unsigned char st[MB_MAXCELLS];        /* CS_* */
    int state;
    int opened;                           /* revealed safe cells */
    int flags;                            /* flagged cells */
    int hit;                              /* index of the mine that exploded, -1 if none */
    unsigned rng;
} Board;

void mb_level(int level, int *w, int *h, int *mines);
/* clears the board; seed 0 keeps the running RNG state (or a default) */
void mb_init(Board *b, int w, int h, int mines, unsigned seed);
int  mb_adj(const Board *b, int x, int y);                        /* mines around a cell */
int  mb_flagcount_around(const Board *b, int x, int y);
/* Each returns 1 when something changed. reveal places the mines on the first call (never under the clicked cell). */
int  mb_reveal(Board *b, int x, int y);
int  mb_mark(Board *b, int x, int y, int marks);                 /* none -> flag -> (question) -> none */
int  mb_chord(Board *b, int x, int y);
int  mb_left(const Board *b);                                     /* mines minus flags, may be negative */

/* ---- best times ---- */
typedef struct { int time[LV_COUNT]; char name[LV_COUNT][24]; } Best;
void bt_default(Best *t);
int  bt_serialize(const Best *t, char *buf, int cap);            /* returns length */
void bt_parse(Best *t, const char *text);                        /* tolerant: unknown/garbled lines are skipped */
int  bt_qualifies(const Best *t, int level, int secs);
void bt_set(Best *t, int level, int secs, const char *name);
extern const char *const LEVEL_NAMES[LV_COUNT];

#endif
