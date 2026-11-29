#include "gfx.h"

/* The drawing target: every primitive clips to it. Clients point it at their window surface, the compositor at its
 * own 640x400 frame. `stride` is in pixels. */
static u32 *tg_px; static int tg_w, tg_h, tg_stride;
void gfx_target(u32 *pixels, int w, int h, int stride) { tg_px = pixels; tg_w = w; tg_h = h; tg_stride = stride; }

/* ---- 5x7 font (the classic public-domain "glcd" font), ASCII 32..126, 5 columns, bit0 = top row ---- */
static const u8 font[95][5] = {
 {0x00,0x00,0x00,0x00,0x00},{0x00,0x00,0x5F,0x00,0x00},{0x00,0x07,0x00,0x07,0x00},{0x14,0x7F,0x14,0x7F,0x14},
 {0x24,0x2A,0x7F,0x2A,0x12},{0x23,0x13,0x08,0x64,0x62},{0x36,0x49,0x56,0x20,0x50},{0x00,0x08,0x07,0x03,0x00},
 {0x00,0x1C,0x22,0x41,0x00},{0x00,0x41,0x22,0x1C,0x00},{0x2A,0x1C,0x7F,0x1C,0x2A},{0x08,0x08,0x3E,0x08,0x08},
 {0x00,0x80,0x70,0x30,0x00},{0x08,0x08,0x08,0x08,0x08},{0x00,0x00,0x60,0x60,0x00},{0x20,0x10,0x08,0x04,0x02},
 {0x3E,0x51,0x49,0x45,0x3E},{0x00,0x42,0x7F,0x40,0x00},{0x72,0x49,0x49,0x49,0x46},{0x21,0x41,0x49,0x4D,0x33},
 {0x18,0x14,0x12,0x7F,0x10},{0x27,0x45,0x45,0x45,0x39},{0x3C,0x4A,0x49,0x49,0x31},{0x41,0x21,0x11,0x09,0x07},
 {0x36,0x49,0x49,0x49,0x36},{0x46,0x49,0x49,0x29,0x1E},{0x00,0x36,0x36,0x00,0x00},{0x00,0x56,0x36,0x00,0x00},
 {0x08,0x14,0x22,0x41,0x00},{0x14,0x14,0x14,0x14,0x14},{0x00,0x41,0x22,0x14,0x08},{0x02,0x01,0x59,0x09,0x06},
 {0x3E,0x41,0x5D,0x59,0x4E},{0x7E,0x11,0x11,0x11,0x7E},{0x7F,0x49,0x49,0x49,0x36},{0x3E,0x41,0x41,0x41,0x22},
 {0x7F,0x41,0x41,0x41,0x3E},{0x7F,0x49,0x49,0x49,0x41},{0x7F,0x09,0x09,0x09,0x01},{0x3E,0x41,0x41,0x51,0x73},
 {0x7F,0x08,0x08,0x08,0x7F},{0x00,0x41,0x7F,0x41,0x00},{0x20,0x40,0x41,0x3F,0x01},{0x7F,0x08,0x14,0x22,0x41},
 {0x7F,0x40,0x40,0x40,0x40},{0x7F,0x02,0x1C,0x02,0x7F},{0x7F,0x04,0x08,0x10,0x7F},{0x3E,0x41,0x41,0x41,0x3E},
 {0x7F,0x09,0x09,0x09,0x06},{0x3E,0x41,0x51,0x21,0x5E},{0x7F,0x09,0x19,0x29,0x46},{0x26,0x49,0x49,0x49,0x32},
 {0x03,0x01,0x7F,0x01,0x03},{0x3F,0x40,0x40,0x40,0x3F},{0x1F,0x20,0x40,0x20,0x1F},{0x3F,0x40,0x38,0x40,0x3F},
 {0x63,0x14,0x08,0x14,0x63},{0x03,0x04,0x78,0x04,0x03},{0x61,0x59,0x49,0x4D,0x43},{0x00,0x7F,0x41,0x41,0x00},
 {0x02,0x04,0x08,0x10,0x20},{0x00,0x41,0x41,0x7F,0x00},{0x04,0x02,0x01,0x02,0x04},{0x40,0x40,0x40,0x40,0x40},
 {0x00,0x03,0x07,0x08,0x00},{0x20,0x54,0x54,0x54,0x78},{0x7F,0x48,0x44,0x44,0x38},{0x38,0x44,0x44,0x44,0x28},
 {0x38,0x44,0x44,0x48,0x7F},{0x38,0x54,0x54,0x54,0x18},{0x08,0x7E,0x09,0x01,0x02},{0x08,0x14,0x54,0x54,0x3C},
 {0x7F,0x08,0x04,0x04,0x78},{0x00,0x44,0x7D,0x40,0x00},{0x20,0x40,0x44,0x3D,0x00},{0x7F,0x10,0x28,0x44,0x00},
 {0x00,0x41,0x7F,0x40,0x00},{0x7C,0x04,0x78,0x04,0x78},{0x7C,0x08,0x04,0x04,0x78},{0x38,0x44,0x44,0x44,0x38},
 {0x7C,0x14,0x14,0x14,0x08},{0x08,0x14,0x14,0x18,0x7C},{0x7C,0x08,0x04,0x04,0x08},{0x48,0x54,0x54,0x54,0x24},
 {0x04,0x3F,0x44,0x40,0x20},{0x3C,0x40,0x40,0x20,0x7C},{0x1C,0x20,0x40,0x20,0x1C},{0x3C,0x40,0x30,0x40,0x3C},
 {0x44,0x28,0x10,0x28,0x44},{0x0C,0x50,0x50,0x50,0x3C},{0x44,0x64,0x54,0x4C,0x44},{0x00,0x08,0x36,0x41,0x00},
 {0x00,0x00,0x77,0x00,0x00},{0x00,0x41,0x36,0x08,0x00},{0x02,0x01,0x02,0x04,0x02}
};

static inline void px(int x, int y, u32 c) { if (tg_px && (unsigned)x < (unsigned)tg_w && (unsigned)y < (unsigned)tg_h) tg_px[y * tg_stride + x] = c; }

void gfx_clear(u32 c) { gfx_rect(0, 0, tg_w, tg_h, c); }
void gfx_rect(int x, int y, int w, int h, u32 c) {
    if (!tg_px) return;
    if (x < 0) { w += x; x = 0; }
    if (y < 0) { h += y; y = 0; }
    if (x + w > tg_w) w = tg_w - x;
    if (y + h > tg_h) h = tg_h - y;
    for (int j = 0; j < h; j++) for (int i = 0; i < w; i++) tg_px[(y + j) * tg_stride + x + i] = c;
}
/* Copy a w*h block of pixels (source stride in pixels) to (x, y), clipped to the target. */
void gfx_blit(int x, int y, const u32 *src, int w, int h, int sstride) {
    if (!tg_px) return;
    int sx = 0, sy = 0;
    if (x < 0) { sx = -x; w += x; x = 0; }
    if (y < 0) { sy = -y; h += y; y = 0; }
    if (x + w > tg_w) w = tg_w - x;
    if (y + h > tg_h) h = tg_h - y;
    for (int j = 0; j < h; j++) {
        const u32 *s = src + (sy + j) * sstride + sx; u32 *d = tg_px + (y + j) * tg_stride + x;
        for (int i = 0; i < w; i++) d[i] = s[i];
    }
}
void gfx_hline(int x, int y, int w, u32 c) { gfx_rect(x, y, w, 1, c); }
void gfx_vline(int x, int y, int h, u32 c) { gfx_rect(x, y, 1, h, c); }
void gfx_box(int x, int y, int w, int h, u32 c) { gfx_hline(x, y, w, c); gfx_hline(x, y + h - 1, w, c); gfx_vline(x, y, h, c); gfx_vline(x + w - 1, y, h, c); }

void gfx_line(int x0, int y0, int x1, int y1, u32 c) {
    int dx = x1 > x0 ? x1 - x0 : x0 - x1, sx = x0 < x1 ? 1 : -1;
    int dy = y1 > y0 ? y0 - y1 : y1 - y0, sy = y0 < y1 ? 1 : -1, err = dx + dy;
    for (;;) {
        px(x0, y0, c);
        if (x0 == x1 && y0 == y1) break;
        int e2 = 2 * err;
        if (e2 >= dy) { err += dy; x0 += sx; }
        if (e2 <= dx) { err += dx; y0 += sy; }
    }
}
void gfx_circle(int cx, int cy, int r, u32 c) {
    int x = r, y = 0, err = 1 - r;
    while (x >= y) {
        px(cx + x, cy + y, c); px(cx + y, cy + x, c); px(cx - y, cy + x, c); px(cx - x, cy + y, c);
        px(cx - x, cy - y, c); px(cx - y, cy - x, c); px(cx + y, cy - x, c); px(cx + x, cy - y, c);
        y++;
        if (err < 0) err += 2 * y + 1; else { x--; err += 2 * (y - x) + 1; }
    }
}
void gfx_disc(int cx, int cy, int r, u32 c) {
    for (int y = -r; y <= r; y++) for (int x = -r; x <= r; x++) if (x * x + y * y <= r * r) px(cx + x, cy + y, c);
}

/* Windows 3.1 button edges: light top/left, dark bottom/right, black outer line on the far edges */
void gfx_bevel(int x, int y, int w, int h, int raised) {
    u32 hi = raised ? C_WHITE : C_DGRAY, lo = raised ? C_DGRAY : C_WHITE;
    gfx_hline(x, y, w - 1, hi); gfx_vline(x, y, h - 1, hi);
    gfx_hline(x + 1, y + h - 1, w - 1, lo); gfx_vline(x + w - 1, y + 1, h - 1, lo);
    if (raised) { gfx_hline(x + 1, y + h - 2, w - 2, lo); gfx_vline(x + w - 2, y + 1, h - 2, lo); }
}
void gfx_button(int x, int y, int w, int h, int pressed) {
    gfx_rect(x, y, w, h, C_GRAY);
    gfx_box(x, y, w, h, C_BLACK);
    gfx_bevel(x + 1, y + 1, w - 2, h - 2, !pressed);
}
void gfx_sunken(int x, int y, int w, int h, u32 face) {
    gfx_rect(x, y, w, h, face);
    gfx_hline(x, y, w, C_DGRAY); gfx_vline(x, y, h, C_DGRAY);
    gfx_hline(x, y + h - 1, w, C_WHITE); gfx_vline(x + w - 1, y, h, C_WHITE);
}

/* ---- text ---- */
int gfx_text_w(const char *s) { int n = 0; while (s[n]) n++; return n * 6; }
/* The base font has no descenders; g j p q y are redrawn here with 9 rows (bit n = row n, rows 7 and 8 hang below the baseline). */
static const struct { char ch; u16 col[5]; } descender[] = {
    { 'g', {0x0B8, 0x144, 0x144, 0x148, 0x0FC} }, { 'j', {0x000, 0x080, 0x100, 0x0FD, 0x000} },
    { 'p', {0x1FC, 0x048, 0x044, 0x044, 0x038} }, { 'q', {0x038, 0x044, 0x044, 0x048, 0x1FC} },
    { 'y', {0x11C, 0x0A0, 0x040, 0x020, 0x01C} },
};
static void glyph(int x, int y, char ch, u32 c) {
    if (ch < 32 || ch > 126) ch = '?';
    u16 g[5];
    for (int col = 0; col < 5; col++) g[col] = font[ch - 32][col];
    for (unsigned i = 0; i < sizeof descender / sizeof *descender; i++) if (descender[i].ch == ch) for (int col = 0; col < 5; col++) g[col] = descender[i].col[col];
    for (int col = 0; col < 5; col++) for (int row = 0; row < 9; row++) if (g[col] & (1 << row)) px(x + col, y + row, c);
}
void gfx_text(int x, int y, const char *s, u32 c) { for (; *s; s++, x += 6) glyph(x, y, *s, c); }
void gfx_text_bold(int x, int y, const char *s, u32 c) { gfx_text(x, y, s, c); gfx_text(x + 1, y, s, c); }
void gfx_text_clip(int x, int y, int maxw, const char *s, u32 c) { for (; *s && maxw >= 6; s++, x += 6, maxw -= 6) glyph(x, y, *s, c); }

/* ---- icons: small pictures drawn from rectangles, 32x32 ---- */
void gfx_icon(int kind, int x, int y) {
    switch (kind) {
    case IC_FILES:                                                   /* file cabinet */
        gfx_rect(x + 6, y + 3, 20, 26, C_GRAY); gfx_box(x + 6, y + 3, 20, 26, C_BLACK);
        gfx_bevel(x + 7, y + 4, 18, 24, 1);
        for (int d = 0; d < 3; d++) { gfx_box(x + 9, y + 6 + d * 8, 14, 6, C_BLACK); gfx_rect(x + 10, y + 7 + d * 8, 12, 4, C_WHITE); gfx_rect(x + 14, y + 8 + d * 8, 4, 2, C_NAVY); }
        break;
    case IC_PROMPT:                                                  /* MS-DOS prompt window */
        gfx_rect(x + 2, y + 5, 28, 22, C_GRAY); gfx_box(x + 2, y + 5, 28, 22, C_BLACK);
        gfx_rect(x + 4, y + 11, 24, 14, C_BLACK); gfx_rect(x + 3, y + 6, 26, 4, C_NAVY);
        gfx_text(x + 6, y + 14, ">_", C_WHITE);
        break;
    case IC_NOTEPAD:                                                 /* notepad */
        gfx_rect(x + 7, y + 4, 18, 25, C_WHITE); gfx_box(x + 7, y + 4, 18, 25, C_BLACK);
        gfx_rect(x + 7, y + 4, 18, 5, C_TEAL);
        for (int i = 0; i < 4; i++) gfx_hline(x + 10, y + 13 + i * 4, 12, C_BLUE);
        for (int i = 0; i < 4; i++) gfx_rect(x + 10 + i * 4, y + 2, 2, 4, C_BLACK);
        break;
    case IC_CLOCK:                                                   /* clock */
        gfx_disc(x + 16, y + 16, 13, C_WHITE); gfx_circle(x + 16, y + 16, 13, C_BLACK); gfx_circle(x + 16, y + 16, 12, C_DGRAY);
        gfx_line(x + 16, y + 16, x + 16, y + 8, C_BLACK); gfx_line(x + 16, y + 16, x + 22, y + 19, C_BLACK);
        gfx_rect(x + 15, y + 15, 3, 3, C_RED);
        for (int i = 0; i < 4; i++) { static const int dx[] = {16, 27, 16, 5}, dy[] = {5, 16, 27, 16}; gfx_rect(x + dx[i] - 1, y + dy[i] - 1, 2, 2, C_BLACK); }
        break;
    case IC_CALC:                                                    /* calculator */
        gfx_rect(x + 7, y + 3, 18, 26, C_DGRAY); gfx_box(x + 7, y + 3, 18, 26, C_BLACK);
        gfx_rect(x + 9, y + 5, 14, 6, C_GREEN);
        for (int r = 0; r < 4; r++) for (int c = 0; c < 3; c++) gfx_rect(x + 9 + c * 5, y + 13 + r * 4, 4, 3, r == 3 && c == 2 ? C_RED : C_WHITE);
        break;
    case IC_DOOM:                                                    /* a red skull-ish tile */
        gfx_rect(x + 3, y + 3, 26, 26, C_DRED); gfx_box(x + 3, y + 3, 26, 26, C_BLACK);
        gfx_disc(x + 16, y + 14, 8, C_WHITE); gfx_rect(x + 11, y + 20, 10, 5, C_WHITE);
        gfx_rect(x + 11, y + 11, 3, 4, C_BLACK); gfx_rect(x + 18, y + 11, 3, 4, C_BLACK); gfx_rect(x + 15, y + 17, 2, 3, C_BLACK);
        for (int i = 0; i < 4; i++) gfx_vline(x + 12 + i * 3, y + 21, 3, C_BLACK);
        break;
    case IC_NATIVE:                                                  /* chip */
        gfx_rect(x + 6, y + 6, 20, 20, C_DGRAY); gfx_box(x + 6, y + 6, 20, 20, C_BLACK);
        for (int i = 0; i < 4; i++) { gfx_rect(x + 9 + i * 4, y + 3, 2, 3, C_DGRAY); gfx_rect(x + 9 + i * 4, y + 26, 2, 3, C_DGRAY); gfx_rect(x + 3, y + 9 + i * 4, 3, 2, C_DGRAY); gfx_rect(x + 26, y + 9 + i * 4, 3, 2, C_DGRAY); }
        gfx_text(x + 8, y + 12, "ARM", C_YELLOW);
        break;
    case IC_GROUP:                                                   /* minimised group */
        gfx_rect(x + 3, y + 6, 26, 20, C_WHITE); gfx_box(x + 3, y + 6, 26, 20, C_BLACK);
        gfx_rect(x + 4, y + 7, 24, 4, C_NAVY);
        for (int r = 0; r < 2; r++) for (int c = 0; c < 3; c++) gfx_rect(x + 6 + c * 8, y + 13 + r * 6, 5, 4, c == 1 ? C_TEAL : C_DGRAY);
        break;
    case IC_HELP:
        gfx_disc(x + 16, y + 16, 12, C_YELLOW); gfx_circle(x + 16, y + 16, 12, C_BLACK); gfx_text_bold(x + 12, y + 12, "?", C_BLACK);
        break;
    case IC_C:                                                       /* a C source file */
        gfx_rect(x + 7, y + 3, 18, 26, C_WHITE); gfx_box(x + 7, y + 3, 18, 26, C_BLACK);
        gfx_text_bold(x + 12, y + 8, "C", C_NAVY);
        for (int i = 0; i < 3; i++) gfx_hline(x + 10, y + 19 + i * 3, 12, C_DGRAY);
        break;
    case IC_MINE:                                                    /* Minesweeper: a raised gray tile with a mine and a flag */
        gfx_rect(x + 2, y + 2, 28, 28, C_GRAY); gfx_box(x + 2, y + 2, 28, 28, C_BLACK);
        gfx_bevel(x + 3, y + 3, 26, 26, 1);
        gfx_disc(x + 12, y + 19, 6, C_BLACK);
        gfx_hline(x + 4, y + 19, 17, C_BLACK); gfx_vline(x + 12, y + 11, 17, C_BLACK);
        gfx_line(x + 6, y + 13, x + 18, y + 25, C_BLACK); gfx_line(x + 18, y + 13, x + 6, y + 25, C_BLACK);
        gfx_rect(x + 10, y + 17, 2, 2, C_WHITE);
        gfx_rect(x + 21, y + 7, 5, 4, C_RED); gfx_vline(x + 21, y + 7, 12, C_BLACK); gfx_hline(x + 19, y + 19, 7, C_BLACK);
        break;
    default:                                                         /* generic program: an application window */
        gfx_rect(x + 3, y + 6, 26, 20, C_WHITE); gfx_box(x + 3, y + 6, 26, 20, C_BLACK);
        gfx_rect(x + 4, y + 7, 24, 5, C_NAVY); gfx_rect(x + 5, y + 8, 3, 3, C_GRAY);
        gfx_hline(x + 6, y + 16, 18, C_DGRAY); gfx_hline(x + 6, y + 20, 12, C_DGRAY);
    }
}

/* ---- mouse pointer (classic arrow, 12x19) ---- */
static const char *arrow[19] = {
    "X           ", "XX          ", "X.X         ", "X..X        ", "X...X       ", "X....X      ", "X.....X     ",
    "X......X    ", "X.......X   ", "X........X  ", "X.....XXXXX ", "X..X..X     ", "X.X X..X    ", "XX  X..X    ",
    "X    X..X   ", "     X..X   ", "      X..X  ", "      X..X  ", "       XX   " };
void gfx_cursor(int x, int y) {
    for (int j = 0; j < 19; j++) for (int i = 0; i < 12; i++) {
        char c = arrow[j][i];
        if (c == 'X') px(x + i, y + j, C_BLACK); else if (c == '.') px(x + i, y + j, C_WHITE);
    }
}

/* ---- Windows 3.1 window frame: used by the window service for top-level windows and by Program Manager for the
 * group windows it draws inside its own surface ---- */
static void tri_down(int x, int y, int n) { for (int r = 0; r < n; r++) gfx_hline(x + r, y + r, 2 * (n - r) - 1, C_BLACK); }
static void tri_up(int x, int y, int n)   { for (int r = 0; r < n; r++) gfx_hline(x + n - 1 - r, y + r, 2 * r + 1, C_BLACK); }

void gfx_sys_button(int bx, int by) {
    gfx_rect(bx, by, 17, 17, C_GRAY); gfx_bevel(bx, by, 17, 17, 1);
    gfx_rect(bx + 3, by + 7, 10, 4, C_WHITE); gfx_box(bx + 3, by + 7, 10, 4, C_BLACK);
    gfx_vline(bx + 17, by, 18, C_BLACK);
}
void gfx_arrow_button(int bx, int by, int kind, int down) {   /* kind: 0 minimise, 1 maximise, 2 restore */
    gfx_vline(bx - 1, by, 18, C_BLACK);
    gfx_rect(bx, by, 17, 17, C_GRAY); gfx_bevel(bx, by, 17, 17, !down);
    int o = down;
    if (kind == 0) tri_down(bx + 5 + o, by + 6 + o, 4);
    else if (kind == 1) tri_up(bx + 5 + o, by + 6 + o, 4);
    else { tri_up(bx + 5 + o, by + 3 + o, 4); tri_down(bx + 5 + o, by + 9 + o, 4); }
}
void gfx_frame(int x, int y, int w, int h, const char *title, int fl) {
    int active = fl & FR_ACTIVE;
    gfx_rect(x, y, w, h, C_GRAY);
    gfx_box(x, y, w, h, C_BLACK);
    gfx_hline(x + 1, y + 1, w - 2, C_WHITE); gfx_vline(x + 1, y + 1, h - 2, C_WHITE);
    gfx_hline(x + 1, y + h - 2, w - 2, C_DGRAY); gfx_vline(x + w - 2, y + 1, h - 2, C_DGRAY);
    gfx_box(x + 3, y + 3, w - 6, h - 6, C_BLACK);
    int tx = x + 4, ty = y + 4, tw = w - 8;
    gfx_rect(tx, ty, tw, GFX_TITLE_H, active ? C_NAVY : C_WHITE);
    gfx_hline(tx, ty + GFX_TITLE_H, tw, C_BLACK);
    gfx_sys_button(tx, ty);
    int left = tx + 18, right = tx + tw;
    if (fl & FR_MAX) { gfx_arrow_button(tx + tw - 18, ty, (fl & FR_RESTORE) ? 2 : 1, (fl & FR_DOWN_MAX) != 0); right -= 19;
                       if (fl & FR_MIN) { gfx_arrow_button(tx + tw - 36, ty, 0, (fl & FR_DOWN_MIN) != 0); right -= 18; } }
    else if (fl & FR_MIN) { gfx_arrow_button(tx + tw - 18, ty, 0, (fl & FR_DOWN_MIN) != 0); right -= 19; }
    int tl = 0; while (title[tl]) tl++;
    int avail = right - left; tl = tl * 6 + 1;
    if (tl > avail) tl = avail;
    gfx_text_clip(left + (avail - tl) / 2, ty + 5, avail, title, active ? C_WHITE : C_BLACK);
    gfx_text_clip(left + (avail - tl) / 2 + 1, ty + 5, avail, title, active ? C_WHITE : C_BLACK);
}
