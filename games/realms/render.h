/*
 * render.h - drawing for Nova Realms into the 640x400 off-screen buffer R_fb (all original, procedural pixel art).
 */
#ifndef REALMS_RENDER_H
#define REALMS_RENDER_H
#include "game.h"
#include "platform.h"

#define VIEW_W 480
#define VIEW_H 368
#define SIDE_X 480

/* palette */
#define COL_PANEL 0x2a2f3c
#define COL_PANEL_HI 0x5a6378
#define COL_PANEL_LO 0x14171f
#define COL_TEXT 0xe8e4d4
#define COL_GOLD 0xf0c040
#define COL_WOOD 0x6dbf5a

void render_init(void);
/* primitives (all clipped to the current clip rectangle) */
void r_clip(int x0, int y0, int x1, int y1);
void r_noclip(void);
void r_pixel(int x, int y, unsigned c);
void r_rect(int x, int y, int w, int h, unsigned c);
void r_box(int x, int y, int w, int h, unsigned c);
void r_hline(int x, int y, int w, unsigned c);
void r_vline(int x, int y, int h, unsigned c);
void r_line(int x0, int y0, int x1, int y1, unsigned c);
void r_disc(int cx, int cy, int r, unsigned c);
void r_shade(int x, int y, int w, int h, int amount);      /* darken a region (amount 0..8, 8 = black) */
void r_text(int x, int y, const char *s, unsigned c);
void r_text_shadow(int x, int y, const char *s, unsigned c);
void r_text_big(int x, int y, const char *s, unsigned c, int scale);
int  r_text_w(const char *s);
void r_text_center(int cx, int y, const char *s, unsigned c);
void r_panel(int x, int y, int w, int h, int sunken);
void r_button(int x, int y, int w, int h, int state);       /* 0 normal, 1 hover, 2 pressed/selected, 3 disabled */
void r_num(char *buf, int v);                                /* decimal into buf (no libc) */
/* world */
void r_world(int camx, int camy, int tick, int pov);        /* terrain, buildings, units, effects, fog */
void r_selection(int camx, int camy, const int *sel, int nsel, int hover);   /* circles, health bars */
void r_ghost(int camx, int camy, int type, int tx, int ty, int ok, int owner);
void r_marker(int x, int y, int kind, int ttl);              /* click feedback in world pixels already screen-relative */
void r_minimap(int x, int y, int camx, int camy, int pov);   /* 128x128 */
/* UI art */
void r_portrait(int type, int owner, int x, int y, int scale);
void r_icon(int icon, int owner, int x, int y);              /* 24x24 command icon */
enum { IC_MOVE, IC_STOP, IC_ATTACK, IC_BUILD, IC_CANCEL, IC_PEASANT, IC_FOOTMAN, IC_ARCHER, IC_HALL, IC_FARM, IC_BARRACKS, IC_TOWER, IC_RALLY, IC_GOLD, IC_WOOD, IC_FOOD,
       IC_KNIGHT, IC_CATAPULT, IC_CLERIC, IC_MILL, IC_SMITH, IC_STABLE, IC_CHURCH, IC_REPAIR,
       IC_WEAPON, IC_ARMOR, IC_ARROW };   /* the last three follow the RS_* order */
void r_cursor(int x, int y, int kind);
void r_title_bg(int tick);
void r_building(int type, int owner, int x, int y, int cons_pct, int flash);   /* x,y = screen top-left */
unsigned r_team(int owner, int shade);                       /* 0 main, 1 dark, 2 light */
#endif
