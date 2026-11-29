#ifndef GFX_H
#define GFX_H
/* A tiny 2D layer: drawing into a pixel target (0x00RRGGBB, i.e. BGRX in memory) with Windows-3.1-style primitives.
 * Used by the window service (src/gui) and by GUI client programs (libs/gui builds the same source). */
#if !defined(OS_H) && !defined(NOVA_UEFI_H)
typedef unsigned char      u8;
typedef unsigned short     u16;
typedef unsigned int       u32;
typedef unsigned long long u64;
#endif
#define GW 640
#define GH 400
enum { C_BLACK = 0x000000, C_WHITE = 0xFFFFFF, C_GRAY = 0xC0C0C0, C_DGRAY = 0x808080, C_NAVY = 0x000080,
       C_TEAL = 0x008080, C_YELLOW = 0xFFFF00, C_RED = 0xFF0000, C_GREEN = 0x00FF00, C_BLUE = 0x0000FF,
       C_DRED = 0x800000, C_DGREEN = 0x008000, C_CYAN = 0x00FFFF, C_PURPLE = 0x800080 };

void gfx_target(u32 *pixels, int w, int h, int stride);          /* where the primitives draw (stride in pixels) */
void gfx_blit(int x, int y, const u32 *src, int w, int h, int sstride);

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
#define GFX_TITLE_H 17                                              /* navy part of a title bar */
enum { FR_ACTIVE = 1, FR_MIN = 2, FR_MAX = 4, FR_RESTORE = 8, FR_DOWN_MIN = 16, FR_DOWN_MAX = 32 };
void gfx_sys_button(int x, int y);                                /* system-menu gadget of a title bar */
void gfx_arrow_button(int x, int y, int kind, int down);          /* kind: 0 minimise, 1 maximise, 2 restore */
void gfx_frame(int x, int y, int w, int h, const char *title, int flags);   /* frame + title bar, client = (x+4, y+22, w-8, h-26) */
enum { IC_FILES, IC_PROMPT, IC_NOTEPAD, IC_CLOCK, IC_CALC, IC_DOOM, IC_PROGRAM, IC_NATIVE, IC_GROUP, IC_HELP, IC_C, IC_MINE, IC_NCOUNT };
#endif
