#pragma once
enum { K_NONE, K_UP, K_DOWN, K_LEFT, K_RIGHT, K_UPLEFT, K_UPRIGHT, K_DOWNLEFT, K_DOWNRIGHT, K_ENTER, K_ESC,
       K_NEXT, K_SKIP, K_CENTRE,
       K_BUILD, K_CITY, K_RESEARCH, K_LOG, K_BUY, K_CLICK, K_END };
int plat_init(int argc, char **argv);               /* 0 on success */
void plat_present(const unsigned *pixels);          /* VIEW_W x VIEW_H, 0x00RRGGBB */
int plat_input(int *x, int *y);                     /* next K_*, K_NONE if nothing; K_END when a test script is over */
void plat_pointer(int *x, int *y);                  /* in view coordinates, -1 if there is no pointer */
void plat_sleep(int ms);
void plat_close(void);
const char *plat_datadir(void);
unsigned plat_seed(void);
