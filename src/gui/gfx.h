#ifndef GFX_H
#define GFX_H
#include "os.h"
/* A tiny 2D layer: a 640x400 off-screen buffer (0x00RRGGBB pixels) with Windows-3.1-style primitives. */
#define GW 640
#define GH 400
enum { C_BLACK = 0x000000, C_WHITE = 0xFFFFFF, C_GRAY = 0xC0C0C0, C_DGRAY = 0x808080, C_NAVY = 0x000080,
       C_TEAL = 0x008080, C_YELLOW = 0xFFFF00, C_RED = 0xFF0000, C_GREEN = 0x00FF00, C_BLUE = 0x0000FF,
       C_DRED = 0x800000, C_DGREEN = 0x008000, C_CYAN = 0x00FFFF, C_PURPLE = 0x800080 };

extern u32 gfx_fb[GW * GH];

void gfx_clear(u32 c);
void gfx_rect(int x, int y, int w, int h, u32 c);                 /* filled, clipped */
void gfx_hline(int x, int y, int w, u32 c);
void gfx_vline(int x, int y, int h, u32 c);
void gfx_box(int x, int y, int w, int h, u32 c);                  /* 1px outline */
void gfx_line(int x0, int y0, int x1, int y1, u32 c);
void gfx_circle(int cx, int cy, int r, u32 c);                    /* outline */
void gfx_disc(int cx, int cy, int r, u32 c);                      /* filled */
void gfx_bevel(int x, int y, int w, int h, int raised);           /* 3D edge on a gray face (button look) */
void gfx_button(int x, int y, int w, int h, int pressed);         /* gray face + bevel */
void gfx_sunken(int x, int y, int w, int h, u32 face);            /* inset field */
int  gfx_text_w(const char *s);
void gfx_text(int x, int y, const char *s, u32 c);                /* 5x7 font, 6px advance */
void gfx_text_bold(int x, int y, const char *s, u32 c);
void gfx_text_clip(int x, int y, int maxw, const char *s, u32 c); /* stops before maxw pixels */
void gfx_icon(int kind, int x, int y);                            /* 32x32 program icon */
void gfx_cursor(int x, int y);                                    /* arrow pointer */
enum { IC_FILES, IC_PROMPT, IC_NOTEPAD, IC_CLOCK, IC_CALC, IC_DOOM, IC_PROGRAM, IC_NATIVE, IC_GROUP, IC_HELP, IC_C, IC_MINE, IC_NCOUNT };
#endif
