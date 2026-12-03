/* Nova's own Freeciv client (GPL-2.0 like Freeciv: drawing rules and packet meanings follow its X11 client).
 *   world.c    connection and the client's copy of the world       view.c   draws it into a 32-bit picture
 *   civ.c      commands (keys, mouse) and the main loop           platform.h  screen and input (Nova or a Mac test run)
 */
#pragma once

#define VIEW_W 960
#define VIEW_H 600
#define TILE 30
#define MAP_COLS (VIEW_W / TILE)              /* 32 */
#define MAP_ROWS ((VIEW_H - BAR_H) / TILE)    /* 18 */
#define BAR_H 60

struct unit;
struct city;

/* world.c */
void world_start(const char *name, unsigned seed);  /* start the server, join, add computer players, start the game */
int world_poll(void);                               /* let the server run and apply what it sent; 1 if anything changed */
int world_running(void);
int world_defeated(void);
void world_move(struct unit *punit, int dx, int dy);
void world_end_turn(void);
int world_waiting(void);                            /* turn ended, new year not here yet */
const char *world_message(void);                    /* the last message from the server */
struct unit *world_unit(int id);                    /* one of my units, or NULL */
struct unit *world_next_unit(int after_id);         /* my next unit that can still move, or NULL */
void world_skip(int id);                            /* no more orders for this unit this turn */

void world_build_city(struct unit *settlers);                      /* named by Freeciv's own suggestion */
void world_produce(struct city *c, int id, int is_unit);
void world_buy(struct city *c);
void world_research(int tech);
struct city *world_city(int id);                                   /* one of my cities, or NULL */
int world_new_city(void);                                          /* id of a city just founded, once; else 0 */
int world_new_research(void);                                      /* 1 once after the research target changed */
int world_messages(void);                                          /* how many are kept */
const char *world_message_at(int i);                               /* 0 is the newest */

/* screens.c: what covers the map */
enum { S_MAP, S_CITY, S_RESEARCH, S_LOG };
int screen_current(void);
void screen_open_city(int city_id);
void screen_open(int which);
void screen_close(void);
void screen_key(int key, int x, int y);                            /* a K_* while a screen is open */
void screen_draw(unsigned *pixels);

/* view.c */
int view_load(const char *datadir);                 /* tiles.xpm and units.xpm; 0 on success */
void view_draw(unsigned *pixels, int focus_id, int x0, int y0, int blink, int mouse_x, int mouse_y);
void view_text(unsigned *pixels, int x, int y, const char *s, unsigned colour);
void view_fill(unsigned *pixels, int x, int y, int w, int h, unsigned colour);
void view_tile(unsigned *pixels, int x, int y, int px, int py);    /* map square (x,y) drawn at (px,py) */
void view_sheet(unsigned *pixels, int row, int col, int px, int py);
void view_pointer(unsigned *pixels, int x, int y);
