/*
 * render.c - Windows 3.1 flavoured drawing for Minesweeper. Pure pixel pushing into a Surf; no platform calls.
 * All bitmaps and shapes are original drawings (strings of '#', primitives and 7-segment rectangles).
 */
#include <string.h>
#include "render.h"
#include "font5x7.h"

#define C_BLACK 0x000000u
#define C_WHITE 0xFFFFFFu
#define C_GRAY  0xC0C0C0u
#define C_DGRAY 0x808080u
#define C_NAVY  0x000080u
#define C_RED   0xFF0000u
#define C_YELLOW 0xFFFF00u

static Surf *S;                                   /* current target */

static void px(int x, int y, unsigned c) { if (x >= 0 && y >= 0 && x < S->w && y < S->h) S->px[y * S->w + x] = c; }
static void rect(int x, int y, int w, int h, unsigned c) {
    for (int j = 0; j < h; j++) for (int i = 0; i < w; i++) px(x + i, y + j, c);
}
static void hline(int x, int y, int w, unsigned c) { rect(x, y, w, 1, c); }
static void vline(int x, int y, int h, unsigned c) { rect(x, y, 1, h, c); }
static void box(int x, int y, int w, int h, unsigned c) { hline(x, y, w, c); hline(x, y + h - 1, w, c); vline(x, y, h, c); vline(x + w - 1, y, h, c); }
static void bevel(int x, int y, int w, int h, int t, unsigned hi, unsigned lo) {
    for (int i = 0; i < t; i++) {
        hline(x + i, y + i, w - 2 * i, hi); vline(x + i, y + i, h - 2 * i, hi);
        hline(x + i, y + h - 1 - i, w - 2 * i, lo); vline(x + w - 1 - i, y + i, h - 2 * i, lo);
    }
}
static void raised(int x, int y, int w, int h, int t) { rect(x, y, w, h, C_GRAY); bevel(x, y, w, h, t, C_WHITE, C_DGRAY); }
static void sunken(int x, int y, int w, int h, int t) { bevel(x, y, w, h, t, C_DGRAY, C_WHITE); }

/* ---- text: 5x7 font, 6 px advance, 8 rows ---- */
int ms_text_w(const char *t) { return (int)strlen(t) * 6; }
static void glyph(int x, int y, char ch, unsigned c) {
    if (ch < 32 || ch > 126) ch = '?';
    const unsigned char *g = font5x7[ch - 32];
    for (int col = 0; col < 5; col++) for (int row = 0; row < 8; row++) if (g[col] & (1 << row)) px(x + col, y + row, c);
}
static void text(int x, int y, const char *t, unsigned c) { for (; *t; t++, x += 6) glyph(x, y, *t, c); }
static void text_bold(int x, int y, const char *t, unsigned c) { text(x, y, t, c); text(x + 1, y, t, c); }
void ms_draw_text(Surf *s, int x, int y, const char *t, unsigned c) { S = s; text(x, y, t, c); }

/* ---- bitmaps ---- */
static void bitmap(int x, int y, const char *const *rows, int n, unsigned c) {
    for (int j = 0; j < n; j++) for (int i = 0; rows[j][i]; i++) if (rows[j][i] == '#') px(x + i, y + j, c);
}
static const char *const DIGIT[8][9] = {
    { "...##..", "..###..", ".####..", "...##..", "...##..", "...##..", "...##..", "...##..", ".######" },
    { ".#####.", "##...##", ".....##", "....##.", "...##..", "..##...", ".##....", "##.....", "#######" },
    { ".#####.", "##...##", ".....##", "..####.", ".....##", ".....##", ".....##", "##...##", ".#####." },
    { "....##.", "...###.", "..####.", ".##.##.", "##..##.", "#######", "....##.", "....##.", "....##." },
    { "#######", "##.....", "##.....", "######.", ".....##", ".....##", ".....##", "##...##", ".#####." },
    { ".#####.", "##.....", "##.....", "######.", "##...##", "##...##", "##...##", "##...##", ".#####." },
    { "#######", ".....##", ".....##", "....##.", "...##..", "..##...", "..##...", "..##...", "..##..." },
    { ".#####.", "##...##", "##...##", ".#####.", "##...##", "##...##", "##...##", "##...##", ".#####." },
};
static const char *const QMARK[9] = { ".#####.", "##...##", ".....##", "....##.", "...##..", "...##..", ".......", "...##..", "...##.." };
static const unsigned NUMCOL[9] = { 0, 0x0000FF, 0x008000, 0xFF0000, 0x000080, 0x800000, 0x008080, 0x000000, 0x808080 };

/* ---- cells ---- */
static void cell_flat(int x, int y, unsigned bg) {
    rect(x, y, 16, 16, bg); hline(x, y, 16, C_DGRAY); vline(x, y, 16, C_DGRAY);
}
static void cell_raised(int x, int y) { raised(x, y, 16, 16, 2); }
static void draw_mine(int x, int y) {            /* (x,y) = cell origin; ball centred on (x+8,y+8) */
    int cx = x + 8, cy = y + 8;
    for (int dy = -5; dy <= 5; dy++) for (int dx = -5; dx <= 5; dx++) {
        int d2 = dx * dx + dy * dy, ax = dx < 0 ? -dx : dx, ay = dy < 0 ? -dy : dy;
        if (d2 <= 17 || ((ax == 0 || ay == 0) && ax + ay <= 5) || (ax == ay && ax <= 4)) px(cx + dx, cy + dy, C_BLACK);
    }
    rect(cx - 2, cy - 2, 2, 2, C_WHITE);
}
static void draw_flag(int x, int y) {
    static const int fw[7] = { 1, 3, 4, 5, 4, 3, 1 };
    for (int r = 0; r < 7; r++) hline(x + 8 - fw[r], y + 3 + r, fw[r], C_RED);
    vline(x + 8, y + 3, 9, C_BLACK);
    rect(x + 6, y + 11, 5, 1, C_BLACK); rect(x + 4, y + 12, 9, 2, C_BLACK);
}
static void draw_cross(int x, int y) {
    for (int i = 0; i < 10; i++) {
        px(x + 3 + i, y + 3 + i, C_RED); px(x + 4 + i, y + 3 + i, C_RED);
        px(x + 12 - i, y + 3 + i, C_RED); px(x + 13 - i, y + 3 + i, C_RED);
    }
}

static void draw_cell(int x, int y, const View *v, int cx, int cy) {
    const Board *b = v->b; int i = cy * b->w + cx, st = b->st[i];
    int over = b->state == GS_LOST, held = 0;
    if (v->press_x >= 0 && b->state != GS_WON && b->state != GS_LOST) {
        if (v->press_chord) held = (cx >= v->press_x - 1 && cx <= v->press_x + 1 && cy >= v->press_y - 1 && cy <= v->press_y + 1);
        else held = (cx == v->press_x && cy == v->press_y);
    }
    if (st == CS_OPEN) {
        if (b->mine[i]) { cell_flat(x, y, i == b->hit ? C_RED : C_GRAY); draw_mine(x, y); return; }
        cell_flat(x, y, C_GRAY);
        int n = mb_adj(b, cx, cy);
        if (n) bitmap(x + 5, y + 4, DIGIT[n - 1], 9, NUMCOL[n]);
        return;
    }
    if (over) {
        if (b->mine[i] && st != CS_FLAG) { cell_flat(x, y, C_GRAY); draw_mine(x, y); return; }
        if (!b->mine[i] && st == CS_FLAG) { cell_flat(x, y, C_GRAY); draw_mine(x, y); draw_cross(x, y); return; }
    }
    if (st == CS_FLAG) { cell_raised(x, y); draw_flag(x, y); return; }
    if (held) cell_flat(x, y, C_GRAY); else cell_raised(x, y);
    if (st == CS_QUESTION) bitmap(x + (held ? 5 : 4), y + (held ? 4 : 3), QMARK, 9, C_BLACK);
}

/* ---- LED counters ---- */
static void hbar(int x, int y, unsigned c) { hline(x + 3, y, 7, c); hline(x + 2, y + 1, 9, c); hline(x + 3, y + 2, 7, c); }
static void vbar(int x, int y, unsigned c) {      /* 3 wide, 9 tall */
    vline(x, y + 1, 7, c); vline(x + 1, y, 9, c); vline(x + 2, y + 1, 7, c);
}
static void led_digit(int x, int y, int d) {      /* d: 0-9, 10 = minus, 11 = blank */
    static const unsigned char seg[10] = { 0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F };   /* a b c d e f g = bits 0..6 */
    unsigned m = d < 10 ? seg[d] : d == 10 ? 0x40 : 0;
    unsigned on = C_RED;
    if (m & 1) hbar(x, y, on);
    if (m & 2) vbar(x + 10, y + 2, on);
    if (m & 4) vbar(x + 10, y + 12, on);
    if (m & 8) hbar(x, y + 20, on);
    if (m & 16) vbar(x, y + 12, on);
    if (m & 32) vbar(x, y + 2, on);
    if (m & 64) hbar(x, y + 10, on);
}
static void led(int x, int y, int v) {
    rect(x, y, 45, 27, C_BLACK); sunken(x, y, 45, 27, 1);
    int d[3];
    if (v > 999) v = 999;
    if (v < 0) { if (v < -99) v = -99; d[0] = 10; d[1] = (-v) / 10; d[2] = (-v) % 10; }
    else { d[0] = v / 100; d[1] = v / 10 % 10; d[2] = v % 10; }
    for (int i = 0; i < 3; i++) led_digit(x + 2 + i * 14, y + 2, d[i]);
}

/* ---- the smiley ---- */
static void face(int x, int y, int kind, int down) {
    raised(x, y, 26, 26, 2);
    if (down) { rect(x, y, 26, 26, C_GRAY); box(x, y, 26, 26, C_DGRAY); box(x + 1, y + 1, 24, 24, C_DGRAY); }
    int cx = x + 12 + (down ? 1 : 0), cy = y + 12 + (down ? 1 : 0);
    for (int dy = -9; dy <= 9; dy++) for (int dx = -9; dx <= 9; dx++) {
        int d2 = dx * dx + dy * dy;
        if (d2 <= 70) px(cx + dx, cy + dy, d2 >= 56 ? C_BLACK : C_YELLOW);
    }
    px(cx - 4, cy - 4, 0xFFFF80); px(cx - 5, cy - 3, 0xFFFF80);
    static const signed char smile[9] = { 2, 3, 4, 4, 4, 4, 4, 3, 2 }, frown[9] = { 5, 4, 3, 3, 3, 3, 3, 4, 5 };
    switch (kind) {
    case FACE_SURPRISED:
        rect(cx - 4, cy - 4, 2, 2, C_BLACK); rect(cx + 2, cy - 4, 2, 2, C_BLACK);
        box(cx - 2, cy + 2, 4, 5, C_BLACK); rect(cx - 1, cy + 3, 2, 3, C_BLACK);
        break;
    case FACE_DEAD:
        for (int e = 0; e < 2; e++) {
            int ex = cx + (e ? 2 : -5), ey = cy - 5;
            for (int k = 0; k < 4; k++) { px(ex + k, ey + k, C_BLACK); px(ex + 3 - k, ey + k, C_BLACK); }
        }
        for (int k = 0; k < 9; k++) px(cx - 4 + k, cy + frown[k], C_BLACK);
        break;
    case FACE_COOL:
        rect(cx - 7, cy - 5, 15, 2, C_BLACK);                       /* bridge and arms */
        rect(cx - 6, cy - 5, 5, 4, C_BLACK); rect(cx + 1, cy - 5, 5, 4, C_BLACK);
        px(cx - 7, cy - 4, C_BLACK); px(cx + 7, cy - 4, C_BLACK);
        px(cx - 5, cy - 4, C_WHITE);  px(cx + 2, cy - 4, C_WHITE);
        for (int k = 0; k < 9; k++) px(cx - 4 + k, cy + smile[k], C_BLACK);
        break;
    default:
        rect(cx - 4, cy - 4, 2, 2, C_BLACK); rect(cx + 2, cy - 4, 2, 2, C_BLACK);
        for (int k = 0; k < 9; k++) px(cx - 4 + k, cy + smile[k], C_BLACK);
    }
}
int ms_face(const Board *b, int surprised) {
    if (b->state == GS_LOST) return FACE_DEAD;
    if (b->state == GS_WON) return FACE_COOL;
    return surprised ? FACE_SURPRISED : FACE_NORMAL;
}

/* ---- layout ---- */
void ms_layout(Layout *l, int bw, int bh) {
    l->ww = bw * 16 + 26; l->wh = bh * 16 + 107;
    l->sys_x = 4; l->sys_y = 4; l->min_x = l->ww - 22;
    l->menu_y = 22; l->menu_h = 18;
    l->menu_x[0] = 4; l->menu_w[0] = 36; l->menu_x[1] = 40; l->menu_w[1] = 36;
    l->hdr_x = 10; l->hdr_y = 47; l->hdr_w = bw * 16 + 6; l->hdr_h = 38;
    l->led_y = l->hdr_y + 5; l->led1_x = l->hdr_x + 6; l->led2_x = l->hdr_x + l->hdr_w - 6 - 45;
    l->face_x = l->hdr_x + (l->hdr_w - 26) / 2; l->face_y = l->hdr_y + 6;
    l->bd_x = 10 + 3; l->bd_y = 91 + 3;
}

/* ---- menus ---- */
static const MenuItem GAME_MENU[] = {
    { "New", "F2", MI_NEW, 0 }, { "", "", 0, 0 },
    { "Beginner", "", MI_BEGINNER, 0 }, { "Intermediate", "", MI_INTERMEDIATE, 0 }, { "Expert", "", MI_EXPERT, 0 }, { "", "", 0, 0 },
    { "Marks (?)", "", MI_MARKS, 0 }, { "", "", 0, 0 },
    { "Best Times...", "", MI_BEST, 5 }, { "", "", 0, 0 }, { "Exit", "", MI_EXIT, 1 },
};
static const MenuItem HELP_MENU[] = { { "About Minesweeper...", "", MI_ABOUT, 0 } };
int ms_menu_count(int menu) { return menu == 0 ? (int)(sizeof GAME_MENU / sizeof *GAME_MENU) : 1; }
const MenuItem *ms_menu_item(int menu, int i) { return menu == 0 ? &GAME_MENU[i] : &HELP_MENU[i]; }
static int menu_width(int menu) { return menu == 0 ? 136 : 150; }
void ms_menu_item_rect(const Layout *l, int menu, int i, int *x, int *y, int *w, int *h) {
    int yy = l->menu_y + l->menu_h + 2;
    for (int k = 0; k < i; k++) yy += ms_menu_item(menu, k)->id ? 16 : 9;
    *x = l->menu_x[menu] + 2; *y = yy; *w = menu_width(menu) - 4; *h = ms_menu_item(menu, i)->id ? 16 : 9;
}
int ms_menu_hit(const Layout *l, int menu, int mx, int my) {
    for (int i = 0; i < ms_menu_count(menu); i++) {
        int x, y, w, h; ms_menu_item_rect(l, menu, i, &x, &y, &w, &h);
        if (mx >= x && mx < x + w && my >= y && my < y + h) return i;
    }
    return -1;
}
int ms_menubar_hit(const Layout *l, int mx, int my) {
    if (my < l->menu_y || my >= l->menu_y + l->menu_h) return -1;
    for (int m = 0; m < 2; m++) if (mx >= l->menu_x[m] && mx < l->menu_x[m] + l->menu_w[m]) return m;
    return -1;
}
static void underline(int x, int y, const char *label, int idx, unsigned c) { hline(x + idx * 6, y + 9, 5, c); (void)label; }
static void tick(int x, int y, unsigned c) {
    static const char *const T[7] = { "......#", ".....##", "#...##.", "##.##..", ".###...", "..#....", "......." };
    bitmap(x, y, T, 7, c);
}
static void draw_menus(const Layout *l, const View *v) {
    static const char *const titles[2] = { "Game", "Help" };
    rect(4, l->menu_y, l->ww - 8, l->menu_h, C_WHITE); hline(4, l->menu_y + l->menu_h - 1, l->ww - 8, C_BLACK);
    for (int m = 0; m < 2; m++) {
        int sel = v->menu == m || (v->menu < 0 && v->menu_sel == -2 - m);     /* -2/-3: bar focus from the keyboard */
        if (sel) rect(l->menu_x[m], l->menu_y, l->menu_w[m], l->menu_h - 1, C_NAVY);
        unsigned c = sel ? C_WHITE : C_BLACK;
        text(l->menu_x[m] + 6, l->menu_y + 5, titles[m], c); underline(l->menu_x[m] + 6, l->menu_y + 5, titles[m], 0, c);
    }
    if (v->menu < 0) return;
    int m = v->menu, n = ms_menu_count(m), x0 = l->menu_x[m], y0 = l->menu_y + l->menu_h;
    int h = 4; for (int i = 0; i < n; i++) h += ms_menu_item(m, i)->id ? 16 : 9;
    rect(x0, y0, menu_width(m), h, C_WHITE); box(x0, y0, menu_width(m), h, C_BLACK);
    for (int i = 0; i < n; i++) {
        const MenuItem *it = ms_menu_item(m, i); int x, y, w, hh; ms_menu_item_rect(l, m, i, &x, &y, &w, &hh);
        if (!it->id) { hline(x, y + 4, w, C_DGRAY); continue; }
        int hot = i == v->menu_sel;
        if (hot) rect(x, y, w, hh, C_NAVY);
        unsigned c = hot ? C_WHITE : C_BLACK;
        text(x + 16, y + 4, it->label, c); underline(x + 16, y + 4, it->label, it->mnem, c);
        if (it->accel[0]) text(x + w - 6 - ms_text_w(it->accel), y + 4, it->accel, c);
        int checked = (it->id == MI_BEGINNER && v->level == 0) || (it->id == MI_INTERMEDIATE && v->level == 1) ||
                      (it->id == MI_EXPERT && v->level == 2) || (it->id == MI_MARKS && v->marks);
        if (checked) tick(x + 4, y + 4, c);
    }
}

/* ---- frames ---- */
static void frame(int w, int h) {
    rect(0, 0, w, h, C_GRAY); box(0, 0, w, h, C_BLACK); bevel(1, 1, w - 2, h - 2, 1, C_WHITE, C_DGRAY);
}
static void caption(int w, const char *title, int active, int sysbox, int minbtn) {
    unsigned bg = active ? C_NAVY : C_WHITE, fg = active ? C_WHITE : C_BLACK;
    rect(4, 4, w - 8, 18, bg);
    if (!active) hline(4, 21, w - 8, C_BLACK);
    int tw = ms_text_w(title) + 1;
    text_bold((w - tw) / 2, 4 + 5, title, fg);
    if (sysbox) {
        raised(4, 4, 18, 18, 1); box(4, 4, 18, 18, C_BLACK); raised(5, 5, 16, 16, 1);
        rect(8, 11, 10, 3, C_WHITE); box(8, 11, 10, 3, C_BLACK);
    }
    if (minbtn) {
        int x = w - 22;
        raised(x, 4, 18, 18, 1); box(x, 4, 18, 18, C_BLACK); raised(x + 1, 5, 16, 16, 1);
        for (int r = 0; r < 4; r++) hline(x + 5 + r, 9 + r, 8 - 2 * r, C_BLACK);
    }
}

void ms_draw_window(Surf *s, const Layout *l, const View *v) {
    S = s;
    frame(l->ww, l->wh);
    caption(l->ww, "Minesweeper", v->active, 1, 1);
    int cy0 = l->menu_y + l->menu_h;                                  /* client starts here */
    rect(4, cy0, l->ww - 8, l->wh - 4 - cy0, C_GRAY);
    bevel(4, cy0, l->ww - 8, l->wh - 4 - cy0, 3, C_WHITE, C_DGRAY);
    /* header panel */
    rect(l->hdr_x, l->hdr_y, l->hdr_w, l->hdr_h, C_GRAY); sunken(l->hdr_x, l->hdr_y, l->hdr_w, l->hdr_h, 2);
    led(l->led1_x, l->led_y, mb_left(v->b));
    led(l->led2_x, l->led_y, v->time);
    int surprised = v->press_x >= 0 && v->b->state <= GS_PLAY;
    face(l->face_x, l->face_y, ms_face(v->b, surprised), v->face_down);
    /* board */
    int bw = v->b->w, bh = v->b->h;
    rect(l->bd_x - 3, l->bd_y - 3, bw * 16 + 6, bh * 16 + 6, C_GRAY); sunken(l->bd_x - 3, l->bd_y - 3, bw * 16 + 6, bh * 16 + 6, 3);
    for (int cy = 0; cy < bh; cy++) for (int cx = 0; cx < bw; cx++) draw_cell(l->bd_x + cx * 16, l->bd_y + cy * 16, v, cx, cy);
    if (v->cur_x >= 0 && v->cur_x < bw && v->cur_y >= 0 && v->cur_y < bh) {   /* keyboard cursor: a dotted frame */
        int x = l->bd_x + v->cur_x * 16 + 2, y = l->bd_y + v->cur_y * 16 + 2;
        for (int i = 0; i < 12; i += 2) { px(x + i, y, C_BLACK); px(x + i, y + 11, C_BLACK); px(x, y + i, C_BLACK); px(x + 11, y + i, C_BLACK); }
    }
    draw_menus(l, v);
}

/* ---- dialogs ---- */
int ms_dlg_height(int dlg) { return dlg == DLG_ABOUT ? 150 : dlg == DLG_BEST ? 152 : 140; }
void ms_dlg_button(int dlg, int which, int *x, int *y, int *w, int *h) {
    int dh = ms_dlg_height(dlg);
    *h = 24; *y = dh - 24 - 14;
    if (dlg == DLG_BEST) { if (which == 0) { *x = DLG_W - 14 - 70; *w = 70; } else { *x = 14; *w = 96; } }
    else { *x = (DLG_W - 70) / 2; *w = 70; }
}
static void button(int x, int y, int w, int h, const char *label, int down, int def) {
    rect(x, y, w, h, C_GRAY); box(x, y, w, h, C_BLACK);
    if (down) { box(x + 1, y + 1, w - 2, h - 2, C_DGRAY); }
    else if (def) { box(x + 1, y + 1, w - 2, h - 2, C_BLACK); bevel(x + 2, y + 2, w - 4, h - 4, 1, C_WHITE, C_DGRAY); }
    else bevel(x + 1, y + 1, w - 2, h - 2, 1, C_WHITE, C_DGRAY);
    text_bold(x + (w - ms_text_w(label)) / 2 + (down ? 1 : 0), y + (h - 8) / 2 + (down ? 1 : 0), label, C_BLACK);
}
static void dlg_open(Surf *s, const char *title) {
    S = s; frame(s->w, s->h); caption(s->w, title, 1, 1, 0);
}
void ms_draw_mine_icon(Surf *s, int x, int y) {
    S = s;
    raised(x + 2, y + 2, 28, 28, 2); box(x + 1, y + 1, 30, 30, C_BLACK);
    draw_mine(x + 4, y + 12); draw_flag(x + 14, y + 2);
}
void ms_draw_about(Surf *s, int ok_down) {
    dlg_open(s, "About Minesweeper");
    ms_draw_mine_icon(s, 20, 36); S = s;
    text_bold(68, 38, "Minesweeper", C_BLACK);
    text(68, 54, "Version 1.0 for Nova", C_BLACK);
    text(68, 68, "A WINMINE-style game.", C_BLACK);
    text(68, 82, "Original code and art.", C_BLACK);
    int x, y, w, h; ms_dlg_button(DLG_ABOUT, 0, &x, &y, &w, &h); button(x, y, w, h, "OK", ok_down, 1);
}
static void num3(char *b, int v) { if (v > 999) v = 999; int k = 0; if (v >= 100) b[k++] = (char)('0' + v / 100); if (v >= 10) b[k++] = (char)('0' + v / 10 % 10); b[k++] = (char)('0' + v % 10); b[k] = 0; }
void ms_draw_best(Surf *s, const Best *t, int ok_down, int reset_down) {
    dlg_open(s, "Fastest Mine Sweepers");
    for (int i = 0; i < LV_COUNT; i++) {
        int y = 40 + i * 20; char lab[24], tm[24], nm[16];
        strcpy(lab, LEVEL_NAMES[i]); strcat(lab, ":");
        num3(tm, t->time[i]); strcat(tm, " seconds");
        strncpy(nm, t->name[i], 15); nm[15] = 0;
        text_bold(14, y, lab, C_BLACK); text(100 + (11 - (int)strlen(tm)) * 6, y, tm, C_BLACK); text(178, y, nm, C_BLACK);
    }
    int x, y, w, h;
    ms_dlg_button(DLG_BEST, 1, &x, &y, &w, &h); button(x, y, w, h, "Reset Scores", reset_down, 0);
    ms_dlg_button(DLG_BEST, 0, &x, &y, &w, &h); button(x, y, w, h, "OK", ok_down, 1);
}
void ms_draw_name(Surf *s, int level, const char *name, int caret, int ok_down) {
    dlg_open(s, "Fastest Time");
    text(16, 34, "You have the fastest time for", C_BLACK);
    char l[32]; strcpy(l, LEVEL_NAMES[level]); strcat(l, " level.");
    text(16, 46, l, C_BLACK);
    text(16, 62, "Please type your name:", C_BLACK);
    rect(16, 78, DLG_W - 32, 18, C_WHITE); sunken(16, 78, DLG_W - 32, 18, 1);
    text(21, 83, name, C_BLACK);
    if (caret) vline(21 + ms_text_w(name), 81, 11, C_BLACK);
    int x, y, w, h; ms_dlg_button(DLG_NAME, 0, &x, &y, &w, &h); button(x, y, w, h, "OK", ok_down, 1);
}

/* ---- desktop ---- */
void ms_fill(Surf *s, unsigned c) { for (int i = 0; i < s->w * s->h; i++) s->px[i] = c; }
void ms_blit(Surf *d, const Surf *src, int x, int y) {
    for (int j = 0; j < src->h; j++) {
        int dy = y + j; if (dy < 0 || dy >= d->h) continue;
        for (int i = 0; i < src->w; i++) { int dx = x + i; if (dx >= 0 && dx < d->w) d->px[dy * d->w + dx] = src->px[j * src->w + i]; }
    }
}
static const char *const ARROW[19] = {
    "#           ", "##          ", "#.#         ", "#..#        ", "#...#       ", "#....#      ", "#.....#     ", "#......#    ",
    "#.......#   ", "#........#  ", "#.....#####.", "#..#..#     ", "#.# #..#    ", "##  #..#    ", "#    #..#   ", "     #..#   ",
    "      #..#  ", "      #..#  ", "       ##   " };
void ms_cursor(Surf *s, int x, int y) {
    S = s;
    for (int j = 0; j < 19; j++) for (int i = 0; i < 12; i++) {
        char c = ARROW[j][i];
        if (c == '#') px(x + i, y + j, C_BLACK); else if (c == '.') px(x + i, y + j, C_WHITE);
    }
}
