/* app.h - Minesweeper application: input handling, menus, dialogs, window composition. Platform independent. */
#ifndef MS_APP_H
#define MS_APP_H
#include "platform.h"
#include "mine.h"
#include "render.h"

#define APP_QUIT 1
#define APP_REDRAW 2

void app_init(unsigned seed);                                     /* seed 0 = plat_seed() */
int  app_frame(const Input *in, unsigned now_ms);                 /* APP_* bits; APP_REDRAW: R_fb changed, present it */
extern unsigned R_fb[SCR_W * SCR_H];

/* test/inspection hooks */
void app_set_ini(const char *path);
const Board *app_board(void);
const Best *app_best(void);
const Layout *app_layout(void);
void app_win_pos(int *x, int *y);
int  app_level(void);
int  app_marks(void);
int  app_dialog(void);          /* -1 none, else DLG_* */
int  app_menu(void);            /* open menu or -1 */
int  app_seconds(void);
const char *app_name(void);     /* name being typed in the record dialog */

#endif
