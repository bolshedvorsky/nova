/*
 * render.h - the Windows 3.1 look of Minesweeper. Everything is drawn into a caller-supplied surface in
 * surface-local coordinates (the window rectangle, or a dialog rectangle), never into "the screen": the same
 * renderer can therefore target a desktop buffer today and a window-service surface later.
 */
#ifndef MS_RENDER_H
#define MS_RENDER_H
#include "mine.h"

typedef struct { unsigned *px; int w, h; } Surf;

#define WIN_MAXW 520            /* Expert: 30*16 + 26 = 506 */
#define WIN_MAXH 380            /* Expert: 16*16 + 107 = 363 */

typedef struct {
    int ww, wh;                         /* window size */
    int menu_x[2], menu_w[2], menu_y, menu_h;    /* "Game" and "Help" titles in the menu bar */
    int hdr_x, hdr_y, hdr_w, hdr_h;     /* header panel */
    int led1_x, led2_x, led_y;          /* LED counters (45x27 each) */
    int face_x, face_y;                 /* smiley button (26x26) */
    int bd_x, bd_y;                     /* top-left pixel of cell (0,0) */
    int sys_x, sys_y, min_x;            /* system box / minimise button (18x18) */
} Layout;
void ms_layout(Layout *l, int bw, int bh);

enum { FACE_NORMAL, FACE_SURPRISED, FACE_DEAD, FACE_COOL };

typedef struct {
    const Board *b;
    int level, marks;
    int time;                           /* seconds shown on the LED timer */
    int face_down;                      /* smiley button held */
    int menu;                           /* open menu: -1, 0 = Game, 1 = Help */
    int menu_sel;                       /* highlighted item of the open menu (-1 none); with menu < 0: menu bar focus */
    int press_x, press_y, press_chord;  /* cell(s) held down (-1 = none); chord = 3x3 area */
    int cur_x, cur_y;                   /* keyboard cursor (-1 = hidden) */
    int active;
} View;
int  ms_face(const Board *b, int surprised);
void ms_draw_window(Surf *s, const Layout *l, const View *v);

/* menus */
typedef struct { const char *label, *accel; int id; int mnem; } MenuItem;   /* id 0 = separator */
enum { MI_NEW = 1, MI_BEGINNER, MI_INTERMEDIATE, MI_EXPERT, MI_MARKS, MI_BEST, MI_EXIT, MI_ABOUT };
int  ms_menu_count(int menu);
const MenuItem *ms_menu_item(int menu, int i);
void ms_menu_item_rect(const Layout *l, int menu, int i, int *x, int *y, int *w, int *h);
int  ms_menu_hit(const Layout *l, int menu, int x, int y);       /* item index under (x,y) or -1 (separators too) */
int  ms_menubar_hit(const Layout *l, int x, int y);              /* -1, 0 or 1 */

/* dialogs */
enum { DLG_ABOUT, DLG_BEST, DLG_NAME };
#define DLG_W 244
int  ms_dlg_height(int dlg);
void ms_dlg_button(int dlg, int which, int *x, int *y, int *w, int *h);   /* which 0 = OK, 1 = Reset Scores */
void ms_draw_about(Surf *s, int ok_down);
void ms_draw_best(Surf *s, const Best *t, int ok_down, int reset_down);
void ms_draw_name(Surf *s, int level, const char *text, int caret, int ok_down);

/* desktop */
void ms_fill(Surf *s, unsigned c);
void ms_blit(Surf *dst, const Surf *src, int x, int y);
void ms_cursor(Surf *s, int x, int y);
void ms_draw_text(Surf *s, int x, int y, const char *t, unsigned c);
int  ms_text_w(const char *t);
void ms_draw_mine_icon(Surf *s, int x, int y);                   /* 32x32 */

#endif
