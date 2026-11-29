/*
 * render.c - all drawing: procedural terrain textures, pixel-art unit bitmaps, buildings, effects, fog, minimap, UI art.
 * Everything is original and generated in code; nothing is loaded.  Integer math only.
 */
#include "render.h"
#include "font5x7.h"

unsigned R_fb[SCR_W * SCR_H];
static int cx0 = 0, cy0 = 0, cx1 = SCR_W, cy1 = SCR_H;

void r_clip(int x0, int y0, int x1, int y1) { cx0 = x0; cy0 = y0; cx1 = x1; cy1 = y1; }
void r_noclip(void) { cx0 = 0; cy0 = 0; cx1 = SCR_W; cy1 = SCR_H; }
void r_pixel(int x, int y, unsigned c) { if (x >= cx0 && y >= cy0 && x < cx1 && y < cy1) R_fb[y * SCR_W + x] = c; }
void r_rect(int x, int y, int w, int h, unsigned c) {
    int x1 = x + w, y1 = y + h; if (x < cx0) x = cx0; if (y < cy0) y = cy0; if (x1 > cx1) x1 = cx1; if (y1 > cy1) y1 = cy1;
    for (int j = y; j < y1; j++) for (int i = x; i < x1; i++) R_fb[j * SCR_W + i] = c;
}
void r_hline(int x, int y, int w, unsigned c) { r_rect(x, y, w, 1, c); }
void r_vline(int x, int y, int h, unsigned c) { r_rect(x, y, 1, h, c); }
void r_box(int x, int y, int w, int h, unsigned c) { r_hline(x, y, w, c); r_hline(x, y + h - 1, w, c); r_vline(x, y, h, c); r_vline(x + w - 1, y, h, c); }
void r_line(int x0, int y0, int x1, int y1, unsigned c) {
    int dx = x1 > x0 ? x1 - x0 : x0 - x1, sx = x0 < x1 ? 1 : -1, dy = y1 > y0 ? y0 - y1 : y1 - y0, sy = y0 < y1 ? 1 : -1, err = dx + dy;
    for (;;) { r_pixel(x0, y0, c); if (x0 == x1 && y0 == y1) break; int e2 = 2 * err; if (e2 >= dy) { err += dy; x0 += sx; } if (e2 <= dx) { err += dx; y0 += sy; } }
}
void r_disc(int cx, int cy, int r, unsigned c) { for (int y = -r; y <= r; y++) for (int x = -r; x <= r; x++) if (x * x + y * y <= r * r) r_pixel(cx + x, cy + y, c); }
static unsigned dim(unsigned c, int a) {   /* a/8 darker */
    unsigned r = (c >> 16 & 255) * (8 - a) / 8, g = (c >> 8 & 255) * (8 - a) / 8, b = (c & 255) * (8 - a) / 8; return r << 16 | g << 8 | b;
}
void r_shade(int x, int y, int w, int h, int a) {
    int x1 = x + w, y1 = y + h; if (x < cx0) x = cx0; if (y < cy0) y = cy0; if (x1 > cx1) x1 = cx1; if (y1 > cy1) y1 = cy1;
    for (int j = y; j < y1; j++) for (int i = x; i < x1; i++) R_fb[j * SCR_W + i] = dim(R_fb[j * SCR_W + i], a);
}
static unsigned mix(unsigned a, unsigned b, int t8) {   /* t8/8 of b */
    unsigned r = ((a >> 16 & 255) * (8 - t8) + (b >> 16 & 255) * t8) / 8, g = ((a >> 8 & 255) * (8 - t8) + (b >> 8 & 255) * t8) / 8, bl = ((a & 255) * (8 - t8) + (b & 255) * t8) / 8;
    return r << 16 | g << 8 | bl;
}

/* ---- text: the 5x7 font ---- */
int r_text_w(const char *s) { int n = 0; while (s[n]) n++; return n * 6; }
static void glyph(int x, int y, char ch, unsigned c, int sc) {
    if (ch < 32 || ch > 126) ch = '?';
    const unsigned char *g = font5x7[ch - 32];
    for (int col = 0; col < 5; col++) for (int row = 0; row < 8; row++) if (g[col] & (1 << row)) {
        if (sc == 1) r_pixel(x + col, y + row, c); else r_rect(x + col * sc, y + row * sc, sc, sc, c);
    }
}
void r_text(int x, int y, const char *s, unsigned c) { for (; *s; s++, x += 6) glyph(x, y, *s, c, 1); }
void r_text_shadow(int x, int y, const char *s, unsigned c) { r_text(x + 1, y + 1, s, 0x101018); r_text(x, y, s, c); }
void r_text_big(int x, int y, const char *s, unsigned c, int sc) {
    for (const char *p = s; *p; p++, x += 6 * sc) { glyph(x + sc, y + sc, *p, 0x101018, sc); }
    x -= (int)(0); for (const char *p = s; *p; p++) x -= 6 * sc;
    for (; *s; s++, x += 6 * sc) glyph(x, y, *s, c, sc);
}
void r_text_center(int cx, int y, const char *s, unsigned c) { r_text_shadow(cx - r_text_w(s) / 2, y, s, c); }
void r_num(char *b, int v) {
    char t[12]; int n = 0, neg = v < 0; if (neg) v = -v;
    do { t[n++] = (char)('0' + v % 10); v /= 10; } while (v);
    int k = 0; if (neg) b[k++] = '-'; while (n) b[k++] = t[--n]; b[k] = 0;
}
void r_panel(int x, int y, int w, int h, int sunken) {
    r_rect(x, y, w, h, COL_PANEL);
    r_hline(x, y, w, sunken ? COL_PANEL_LO : COL_PANEL_HI); r_vline(x, y, h, sunken ? COL_PANEL_LO : COL_PANEL_HI);
    r_hline(x, y + h - 1, w, sunken ? COL_PANEL_HI : COL_PANEL_LO); r_vline(x + w - 1, y, h, sunken ? COL_PANEL_HI : COL_PANEL_LO);
}
void r_button(int x, int y, int w, int h, int st) {
    unsigned face = st == 1 ? 0x3c4560 : st == 2 ? 0x1c2230 : st == 3 ? 0x23262e : 0x2f3648;
    r_rect(x, y, w, h, face);
    unsigned hi = st == 2 ? COL_PANEL_LO : st == 3 ? 0x3a3d46 : 0x7a86a4, lo = st == 2 ? 0x7a86a4 : COL_PANEL_LO;
    r_hline(x, y, w, hi); r_vline(x, y, h, hi); r_hline(x, y + h - 1, w, lo); r_vline(x + w - 1, y, h, lo);
}

/* ---- team colours ---- */
unsigned r_team(int owner, int shade) {
    static const unsigned k[3] = { 0x3a6fe0, 0x1f3f94, 0x8fb4ff }, m[3] = { 0xd23c34, 0x7e1d1a, 0xff9078 };
    return owner == 1 ? m[shade] : k[shade];
}

/* ---- terrain textures (16x16), built once ---- */
static unsigned T_grass[4][256], T_tree[4][256], T_water[4][256], T_rock[4][256], T_stump[256];
static unsigned hash2(unsigned x, unsigned y) { unsigned h = x * 374761393u + y * 668265263u; h = (h ^ (h >> 13)) * 1274126177u; return h ^ (h >> 16); }
static void tput(unsigned *t, int x, int y, unsigned c) { if ((unsigned)x < 16 && (unsigned)y < 16) t[y * 16 + x] = c; }
static void tdisc(unsigned *t, int cx, int cy, int r, unsigned c) { for (int y = -r; y <= r; y++) for (int x = -r; x <= r; x++) if (x * x + y * y <= r * r + r / 2) tput(t, cx + x, cy + y, c); }

static void make_grass(unsigned *t, int v) {
    for (int y = 0; y < 16; y++) for (int x = 0; x < 16; x++) {
        unsigned h = hash2((unsigned)x + v * 31u, (unsigned)y + v * 17u), c = 0x4b8d3b;
        if ((h & 15) == 0) c = 0x3f7d32; else if ((h & 15) == 1) c = 0x5a9c46; else if ((h & 63) == 2) c = 0x6aaa52;
        t[y * 16 + x] = c;
    }
    if (v == 1) { tput(t, 4, 5, 0x3a7030); tput(t, 5, 4, 0x3a7030); tput(t, 5, 5, 0x3a7030); tput(t, 11, 11, 0x3a7030); tput(t, 12, 10, 0x3a7030); }
    if (v == 2) { tput(t, 10, 4, 0xe8e060); tput(t, 3, 12, 0xf0f0f0); }
}
static void make_tree(unsigned *t, int v) {
    for (int y = 0; y < 16; y++) for (int x = 0; x < 16; x++) t[y * 16 + x] = (hash2((unsigned)x, (unsigned)y) & 7) == 0 ? 0x2c6428 : 0x356e2e;
    for (int y = 11; y < 16; y++) { tput(t, 7, y, 0x4a2e14); tput(t, 8, y, 0x6b4423); }
    int ox = v & 1, oy = v >> 1;
    tdisc(t, 8 + ox, 6 + oy, 7, 0x14381c); tdisc(t, 8 + ox, 6 + oy, 6, 0x1f5a28);
    tdisc(t, 7 + ox, 5 + oy, 4, 0x2b7a34); tdisc(t, 6 + ox, 4 + oy, 2, 0x44a04a);
    for (int y = 0; y < 16; y++) for (int x = 0; x < 16; x++) if ((hash2((unsigned)x + 9, (unsigned)y + (unsigned)v * 5) & 15) == 0 && t[y * 16 + x] == 0x2b7a34) t[y * 16 + x] = 0x235f2a;
}
static void make_water(unsigned *t, int f) {
    for (int y = 0; y < 16; y++) for (int x = 0; x < 16; x++) {
        unsigned c = 0x2a5fa8; int w = (x + y * 3 + f * 4) & 15;
        if (w == 0 || w == 1) c = 0x3b78c8; if (w == 0 && ((x * 7 + y) & 3) == 0) c = 0x7fb0e8;
        if (((x + f * 2) & 7) == 3 && (y & 3) == 1) c = 0x4a88d4;
        t[y * 16 + x] = c;
    }
}
static void make_rock(unsigned *t, int v) {
    for (int y = 0; y < 16; y++) for (int x = 0; x < 16; x++) t[y * 16 + x] = (hash2((unsigned)x, (unsigned)y + 40) & 7) == 0 ? 0x4d4d56 : 0x5a5a64;
    int px = 7 + (v & 1), top = 1 + (v >> 1);
    for (int y = top; y < 16; y++) {
        int half = (y - top) * 7 / 14 + 1;
        for (int x = px - half; x <= px + half; x++) {
            unsigned c = x < px ? 0x9a9aa6 : 0x6c6c78;
            if (y < top + 4) c = x < px ? 0xf0f0f8 : 0xc8c8d8;           /* snow cap */
            if (x == px - half || x == px + half) c = 0x38383f;
            tput(t, x, y, c);
        }
    }
    for (int x = 0; x < 16; x++) tput(t, x, 15, 0x3a3a42);
}
static void make_stump(unsigned *t) {
    for (int i = 0; i < 256; i++) t[i] = T_grass[0][i];
    tdisc(t, 8, 9, 3, 0x5a3a1c); tdisc(t, 8, 8, 2, 0xa07848); tput(t, 8, 8, 0x80583a);
}
void render_init(void) {
    for (int v = 0; v < 4; v++) { make_grass(T_grass[v], v); make_tree(T_tree[v], v); make_water(T_water[v], v); make_rock(T_rock[v], v); }
    make_stump(T_stump);
}

/* ---- unit bitmaps: 16 wide, 13 rows of upper body; legs/weapons/eyes are procedural ---- */
static const char *B_peasant[13] = {
    "................", ".....kkkkkk.....", "....k111111k....", "...k11311112k...", "...kkkkkkkkkk...", "....kssssssk....", "....kssssssk....",
    "....kSssssSk....", ".....kkssskk....", "...kkbbbbbbkk...", "..kssbbBBbbssk..", "..kssbbbbbbssk..", "...kkbbBBbbkk..." };
static const char *B_footman[13] = {
    "................", "......kkkk......", "....kkggggkk....", "...kgggggggGk...", "...kggggggGGk...", "...kgsssssgGk...", "...kgsssssgGk...",
    "....kssSSsGk....", "...kkgggggGkk...", "..kgg1111112Gk..", ".kgg111331112ggk", ".kgg111111112ggk", "..kkgg2222ggkk.." };
static const char *B_archer[13] = {
    "................", ".....kkkkkk.....", "....kGGGGGGk....", "...kGGGGGGGGk...", "...kGGssssGGk...", "...kGGssssGGk...", "....kGsSSsGk....",
    "....kkGGGGkk....", "...kkaaaaaakk...", "..kssaa11aassk..", "..kssaa11aassk..", "...kkaa11aakk...", "....kaaaaaak...." };
static const char *B_cleric[13] = {
    "................", ".....kkkkkk.....", "....kwwwwwwk....", "...kwwwwwwwwk...", "...kwssssssk....", "...kwsSssSsk....", "....kwssssk.....",
    "....kkwwwwkk....", "...kwww11wwwk...", "..kwwww33wwwwk..", "..kwwww11wwwwk..", "..kwwww11wwwwk..", "..kkwwwwwwwwkk.." };
static unsigned pal(char ch, int owner, int tint) {
    int m = owner == 1;
    unsigned c;
    switch (ch) {
    case 'k': c = 0x1c1410; break;
    case 's': c = m ? 0x73ad52 : 0xe8b88a; break;
    case 'S': c = m ? 0x4f823a : 0xc08a60; break;
    case 'g': c = m ? 0x6a5560 : 0xc4ccd8; break;
    case 'G': c = m ? 0x3e2f3a : 0x6c7684; break;
    case 'b': c = m ? 0x6b4a34 : 0x9c6a38; break;
    case 'B': c = m ? 0x45301f : 0x6a4424; break;
    case 'a': c = m ? 0x5a3a3a : 0x5f8a4a; break;
    case 'w': c = m ? 0x5a4a3a : 0xe8e4d8; break;
    case '1': c = r_team(owner, 0); break;
    case '2': c = r_team(owner, 1); break;
    case '3': c = r_team(owner, 2); break;
    default: c = 0xff00ff;
    }
    if (tint) c = mix(c, 0xffffff, 6);
    return c;
}
static void blit_body(const char **rows, int x, int y, int owner, int up, int flash) {
    for (int j = 0; j < 13; j++) for (int i = 0; i < 16; i++) {
        char ch = rows[j][i]; if (ch == '.') continue;
        unsigned c = pal(ch, owner, flash);
        if (up && j >= 2 && j <= 7 && (ch == 's' || ch == 'S')) c = flash ? 0xffffff : (owner ? 0x2a1818 : 0x5a3a20);   /* back of the head: hair */
        r_pixel(x + i, y + j, c);
    }
}

typedef struct { int vx, vy; } V2;
/* weapon tip offsets (relative to the hand) for poses idle / wind-up / strike / follow-through, facing right or down */
static void sword(int hx, int hy, int tx, int ty, int len_col) {
    r_line(hx, hy, tx, ty, 0x40454f); r_line(hx, hy, tx, ty, len_col);
    r_pixel(tx, ty, 0xffffff);
}

/* catapult: a wheeled frame and a throwing arm that snaps forward after each shot */
static void draw_catapult(const Ent *e, int x, int y) {
    int left = e->face >= 5, d = left ? -1 : 1, m = e->owner == 1, flash = e->flash > 0;
    unsigned wood = flash ? 0xffffff : m ? 0x4a3020 : 0x8a5a2a, dk = m ? 0x2a1a10 : 0x5a3a1c;
    r_shade(x + 1, y + 14, 14, 2, 3);
    r_rect(x + 1, y + 9, 14, 3, wood); r_hline(x + 1, y + 11, 14, dk);
    for (int k = 0; k < 2; k++) { int wx = x + 3 + k * 9; r_disc(wx, y + 13, 2, 0x2a1a10); r_pixel(wx, y + 13, 0x9a9aa4); }
    r_vline(x + 7, y + 5, 5, wood); r_vline(x + 8, y + 5, 5, dk);
    int t = STAT[E_CATAPULT].cd - e->cooldown, fired = e->cooldown > 0 && t < 10;
    int ax = x + 8 + (fired ? d * 6 : -d * 6), ay = fired ? y + 1 : y + 7;
    r_line(x + 8, y + 9, ax, ay, wood); r_line(x + 8, y + 10, ax, ay + 1, dk);
    if (!fired) r_disc(ax, ay - 1, 1, 0x7a7a84);
    r_rect(x + (left ? 11 : 2), y + 7, 3, 3, r_team(e->owner, 0));   /* team banner */
}
/* knight: a horse (Kingdom) or a wolf (Marauders) with the rider on top */
static void draw_mount(const Ent *e, int x, int y, int phase) {
    int m = e->owner == 1, left = e->face >= 5, f = e->face, side = !(f == 0 || f == 4);
    unsigned hide = e->flash ? 0xffffff : m ? 0x6a6a72 : 0x8a5a30, dk = m ? 0x3a3a42 : 0x5a3a1c;
    r_shade(x + 1, y + 15, 14, 1, 3);
    if (side) {
        r_rect(x + 2, y + 9, 12, 4, hide); r_hline(x + 2, y + 12, 12, dk);
        int hx = left ? x + 1 : x + 12; r_rect(hx, y + 6, 3, 4, hide); r_pixel(left ? hx : hx + 2, y + 9, dk);   /* head */
        if (m) { r_pixel(left ? hx : hx + 2, y + 5, dk); r_pixel(left ? x + 15 : x, y + 9, hide); }            /* ears, tail */
        else { r_vline(left ? x + 14 : x + 1, y + 9, 4, dk); }                                                  /* tail */
        int a = phase ? 1 : 0;
        r_vline(x + 3 + a, y + 13, 3, dk); r_vline(x + 6 - a, y + 13, 3, dk); r_vline(x + 10 + a, y + 13, 3, dk); r_vline(x + 12 - a, y + 13, 3, dk);
    } else {
        r_rect(x + 5, y + 8, 6, 6, hide); r_vline(x + 5, y + 13, 3 - phase, dk); r_vline(x + 10, y + 13, 2 + phase, dk);
        if (f == 4) { r_rect(x + 6, y + 11, 4, 4, hide); r_pixel(x + 6, y + 12, 0x101010); r_pixel(x + 9, y + 12, 0x101010); }
    }
}

static void draw_unit(const Ent *e, int ox, int oy, int tick) {
    int cx, cy; ent_center(e, &cx, &cy);
    int x = cx - 8 - ox, y = cy - 11 - oy;                       /* 16x16 cell */
    if (e->type == E_CATAPULT) { draw_catapult(e, x, y); return; }
    int owner = e->owner, f = e->face, mv = e->mv;
    int view = (f == 0 || f == 1 || f == 7) ? 1 : (f == 2 || f == 6) ? 2 : 0;   /* 0 down, 1 up, 2 side */
    int left = f >= 5;                                            /* facing left half */
    int phase = mv ? (e->prog / 40 + (f & 1)) & 1 : 0;
    int bob = mv && phase ? -1 : 0;
    int flash = e->flash > 0;
    /* shadow */
    for (int i = -5; i <= 5; i++) { int w = 5 - (i < 0 ? -i : i) / 2 - 2; if (w >= 0) { r_shade(x + 8 + i, y + 14, 1, 1, 3); } }
    r_shade(x + 4, y + 15, 8, 1, 3);
    /* legs */
    unsigned leg = e->type == E_PEASANT ? 0x5a3a1c : e->type == E_FOOTMAN ? 0x454c58 : e->type == E_CLERIC ? 0xb8b4a8 : 0x3a4a2a;
    if (owner == 1) leg = dim(leg, 2);
    if (e->type == E_KNIGHT) { draw_mount(e, x, y, phase); y -= 5; }
    else if (view == 2) {
        int a = mv ? (phase ? 5 : 8) : 6, b = mv ? (phase ? 9 : 7) : 8;
        r_rect(x + a, y + 13, 2, 2, leg); r_rect(x + b, y + 13, 2, 2 - (mv && !phase ? 0 : 0), leg); r_pixel(x + a, y + 15, 0x1c1410); r_pixel(x + b + 1, y + 15, 0x1c1410);
    } else {
        int la = mv && phase ? 2 : 1, lb = mv && !phase ? 2 : 1;
        r_rect(x + 5, y + 13, 2, la + 1, leg); r_rect(x + 9, y + 13, 2, lb + 1, leg);
        r_hline(x + 5, y + 13 + la + 1, 2, 0x1c1410); r_hline(x + 9, y + 13 + lb + 1, 2, 0x1c1410);
    }
    int by = y + bob;
    const char **body = e->type == E_PEASANT ? B_peasant : e->type == E_FOOTMAN || e->type == E_KNIGHT ? B_footman : e->type == E_CLERIC ? B_cleric : B_archer;
    int swing = (e->cooldown > 0 && STAT[e->type].cd - e->cooldown < 8) ? STAT[e->type].cd - e->cooldown : -1;
    /* weapon behind the body for up view */
    int hx = x + (view == 2 ? (left ? 4 : 11) : 12), hy = by + 9;
    int dir = left ? -1 : 1;
    if (e->type == E_KNIGHT) {                                       /* lance */
        int up = swing >= 0 && swing < 4;
        r_line(hx, hy, hx + dir * 6, up ? hy - 8 : hy - 3, flash ? 0xffffff : 0xc8a070); r_pixel(hx + dir * 6, up ? hy - 8 : hy - 3, 0xffffff);
        r_rect(x + 7, by, 2, 2, r_team(owner, 2));                  /* plume */
    } else if (e->type == E_CLERIC) {                                /* staff with a glowing tip */
        int sx = view == 2 ? hx + dir : x + 13;
        r_vline(sx, by + 3, 12, 0x7a5a2a);
        unsigned glow = owner ? 0x80ff60 : 0xfff0a0; if (e->cooldown > 8) glow = 0xffffff;
        r_pixel(sx, by + 2, glow); r_pixel(sx - 1, by + 3, glow); r_pixel(sx + 1, by + 3, glow);
    } else if (e->type == E_FOOTMAN) {
        /* shield on the off hand */
        int sx = view == 2 ? (left ? x + 10 : x + 3) : x + 1;
        if (view != 1 || 1) { r_rect(sx, by + 8, 4, 5, r_team(owner, 1)); r_rect(sx + 1, by + 9, 2, 3, r_team(owner, 2)); r_box(sx, by + 8, 4, 5, 0x1c1410); }
        int tx = hx + dir * 1, ty = hy - 7;
        if (swing >= 0) { if (swing < 3) { tx = hx - dir * 3; ty = hy - 6; } else if (swing < 6) { tx = hx + (view == 2 ? dir * 7 : 2); ty = hy + (view == 2 ? -1 : (view ? -7 : 5)); } else { tx = hx + dir * 5; ty = hy + 3; } }
        sword(hx, hy, tx, ty, flash ? 0xffffff : 0xd8dee8);
        r_pixel(hx, hy, 0xa07030);
    } else if (e->type == E_ARCHER) {
        int bx = view == 2 ? hx + dir * 2 : x + 14;
        r_line(bx, by + 4, bx + dir, by + 8, 0x7a4a20); r_line(bx + dir, by + 8, bx, by + 12, 0x7a4a20);
        int pull = swing >= 0 && swing < 5;
        r_line(bx, by + 4, bx - (pull ? dir * 2 : 0), by + 8, 0xe0e0d0); r_line(bx - (pull ? dir * 2 : 0), by + 8, bx, by + 12, 0xe0e0d0);
        if (pull) r_line(bx - dir * 2, by + 8, bx + dir * 3, by + 8, 0xc8a060);
        r_rect(x + (view == 1 ? 6 : 3), by + 7, 2, 4, 0x5a3a1c);   /* quiver */
    } else {                                                        /* peasant tool and load */
        int work = (e->order == O_HARVEST && e->task == H_WORK) || e->order == O_BUILD || (e->order == O_REPAIR && !e->mv) || (e->cooldown > 0 && STAT[E_PEASANT].cd - e->cooldown < 8);
        int ph = work ? (tick / 3 + e->anim) & 3 : 0;
        int tx = hx + dir * (work ? (ph == 2 ? 5 : ph == 1 ? 2 : -2) : 1), ty = hy - (work ? (ph == 2 ? 1 : ph == 3 ? 3 : 6) : 5);
        r_line(hx, hy, tx, ty, 0x6a4424); r_rect(tx - 1, ty - 1, 3, 2, 0xb0b8c4);
        if (e->carry) {
            if (e->carry_type == 0) { r_rect(x + 5, by + 10, 6, 4, 0x8a6a30); r_rect(x + 6, by + 11, 4, 2, 0xf0c040); }
            else { r_rect(x + 3, by + 6, 10, 3, 0x6b4423); r_rect(x + 3, by + 6, 2, 3, 0xc8a070); r_hline(x + 4, by + 7, 8, 0x4a2e14); }
        }
    }
    blit_body(body, x, by, owner, view == 1, flash);
    /* eyes (procedural so every facing shares one bitmap) */
    if (view == 0) { r_pixel(x + 6, by + 6, 0x101010); r_pixel(x + 9, by + 6, 0x101010); }
    else if (view == 2) { r_pixel(x + (left ? 5 : 10), by + 6, 0x101010); }
    if (owner == 1 && e->type != E_ARCHER && e->type != E_CLERIC) { r_pixel(x + 4, by + 3, 0xe8e0c8); r_pixel(x + 3, by + 2, 0xe8e0c8); r_pixel(x + 11, by + 3, 0xe8e0c8); r_pixel(x + 12, by + 2, 0xe8e0c8); }   /* horns */
    if (owner == 1 && e->type == E_ARCHER) { r_pixel(x + 4, by + 2, 0xe8e0c8); r_pixel(x + 11, by + 2, 0xe8e0c8); }
}

/* ---- buildings: drawn at screen x,y (top-left), size from STAT ---- */
static void brick(int x, int y, int w, int h, unsigned c, unsigned line) {
    r_rect(x, y, w, h, c);
    for (int j = 0; j < h; j += 4) { r_hline(x, y + j, w, line); for (int i = ((j / 4) & 1) * 4; i < w; i += 8) r_vline(x + i, y + j, 4, line); }
}
static void roof(int x, int y, int w, int h, unsigned c, unsigned dk, unsigned lt) {
    for (int j = 0; j < h; j++) { int ins = (h - 1 - j) * w / (h * 2) ; r_rect(x + ins, y + j, w - 2 * ins, 1, (j & 3) == 3 ? dk : c); r_pixel(x + ins, y + j, lt); r_pixel(x + w - 1 - ins, y + j, dk); }
}
void r_building(int type, int o, int x, int y, int cons, int flash) {
    unsigned t0 = r_team(o, 0), t1 = r_team(o, 1), t2 = r_team(o, 2);
    int W = STAT[type].w * 16, H = STAT[type].h * 16, m = o == 1;
    unsigned wall = m ? 0x5a3e30 : 0xb4aca0, wall2 = m ? 0x3e2a20 : 0x8a8478, wood = m ? 0x3a2418 : 0x7a5230;
    if (cons < 100) {                                              /* scaffolding while building */
        r_rect(x + 2, y + H - 6, W - 4, 6, 0x6b5a3a);
        int hh = (H - 8) * cons / 100 + 6;
        r_rect(x + 3, y + H - hh, W - 6, hh - 4, mix(wall, 0x6b4423, 3));
        for (int i = 3; i < W - 3; i += 8) r_vline(x + i, y + H - hh - 4, hh + 2, 0x8a6a3a);
        r_hline(x + 2, y + H - hh - 2, W - 4, 0xa07a40);
        if (cons < 60) { for (int i = 0; i < W; i += 6) r_pixel(x + i + 2, y + H - 3, 0x3a2a18); return; }
    }
    int hh = cons < 100 ? (cons - 40) * 100 / 60 : 100; (void)hh;
    switch (type) {
    case E_HALL:
        brick(x + 3, y + 18, W - 6, H - 18, wall, wall2); r_box(x + 3, y + 18, W - 6, H - 18, 0x1c1410);
        roof(x, y + 2, W, 18, t0, t1, t2); r_hline(x, y + 20, W, 0x1c1410);
        r_rect(x + 20, y + 30, 8, 18, 0x2a1a10); r_rect(x + 21, y + 31, 6, 17, wood); r_pixel(x + 25, y + 40, COL_GOLD);
        r_rect(x + 8, y + 26, 6, 6, 0xf0d870); r_box(x + 8, y + 26, 6, 6, 0x1c1410); r_rect(x + 34, y + 26, 6, 6, 0xf0d870); r_box(x + 34, y + 26, 6, 6, 0x1c1410);
        r_vline(x + 24, y - 6 < 0 ? y : y - 6, 10, 0x2a1a10); r_rect(x + 25, y - 6, 8, 5, t0); r_hline(x + 25, y - 6, 8, t2);
        if (m) { for (int i = 4; i < W - 4; i += 8) { r_pixel(x + i, y + 1, 0xe8e0c8); r_pixel(x + i, y, 0xe8e0c8); } }
        break;
    case E_FARM:
        if (!m) { r_rect(x + 1, y + 14, 30, 17, 0x7a5a2a); for (int i = 0; i < 4; i++) { r_hline(x + 2, y + 17 + i * 4, 28, 0xc8a838); r_hline(x + 2, y + 18 + i * 4, 28, 0x8a9a30); } }
        else { r_rect(x + 1, y + 14, 30, 17, 0x3a2a24); for (int i = 0; i < 4; i++) { r_hline(x + 2, y + 17 + i * 4, 28, 0x8a4a30); r_hline(x + 2, y + 18 + i * 4, 28, 0x5a2a20); } }
        r_rect(x + 8, y + 5, 16, 11, wall); r_box(x + 8, y + 5, 16, 11, 0x1c1410); roof(x + 5, y, 22, 8, t0, t1, t2); r_rect(x + 14, y + 9, 4, 7, 0x2a1a10);
        break;
    case E_BARRACKS:
        brick(x + 3, y + 14, W - 6, H - 14, wall2, 0x2a2018); r_box(x + 3, y + 14, W - 6, H - 14, 0x1c1410);
        r_rect(x, y + 6, W, 10, t1); r_hline(x, y + 6, W, t0); r_hline(x, y + 15, W, 0x1c1410);
        for (int i = 4; i < W - 4; i += 8) { r_rect(x + i, y + 4, 4, 4, wall); r_hline(x + i, y + 4, 4, 0x1c1410); }
        r_rect(x + 18, y + 28, 12, 20, 0x2a1a10); r_rect(x + 19, y + 29, 10, 19, wood);
        r_line(x + 8, y + 22, x + 14, y + 32, 0xd8dee8); r_line(x + 14, y + 22, x + 8, y + 32, 0xd8dee8); r_rect(x + 7, y + 21, 3, 2, COL_GOLD);
        r_line(x + 34, y + 22, x + 40, y + 32, 0xd8dee8); r_line(x + 40, y + 22, x + 34, y + 32, 0xd8dee8);
        break;
    case E_TOWER:
        brick(x + 6, y + 8, 20, 24, wall, wall2); r_box(x + 6, y + 8, 20, 24, 0x1c1410);
        for (int i = 6; i < 26; i += 6) { r_rect(x + i, y + 3, 4, 6, wall); r_box(x + i, y + 3, 4, 6, 0x1c1410); }
        r_rect(x + 5, y + 8, 22, 3, t1); r_hline(x + 5, y + 8, 22, t0);
        r_rect(x + 14, y + 14, 4, 7, 0x101018); r_rect(x + 13, y + 24, 6, 8, 0x2a1a10);
        r_vline(x + 16, y - 4, 7, 0x2a1a10); r_rect(x + 17, y - 4, 6, 4, t0);
        if (m) { r_pixel(x + 6, y + 2, 0xe8e0c8); r_pixel(x + 25, y + 2, 0xe8e0c8); }
        break;
    case E_MILL:                                                   /* log store with a big saw blade */
        r_rect(x + 2, y + 14, W - 4, H - 16, wood); for (int j = y + 16; j < y + H - 2; j += 4) r_hline(x + 2, j, W - 4, 0x4a2e14);
        r_box(x + 2, y + 14, W - 4, H - 16, 0x1c1410); roof(x, y + 3, W, 12, t0, t1, t2);
        r_disc(x + 9, y + 23, 5, 0xb0b8c4); r_disc(x + 9, y + 23, 2, 0x5a5a64);
        for (int k = 0; k < 8; k++) r_pixel(x + 9 + (k < 4 ? k - 2 : 5 - k) * 2, y + 17 + (k & 3) * 4 - (k & 1), 0xe8eef8);
        for (int k = 0; k < 3; k++) { r_rect(x + 17, y + 18 + k * 4, 12, 3, 0x8a5a2a); r_rect(x + 27, y + 18 + k * 4, 2, 3, 0xd8b078); }
        break;
    case E_SMITH:                                                  /* forge: chimney with smoke, anvil, glowing hearth */
        brick(x + 2, y + 12, W - 4, H - 14, wall2, 0x2a2018); r_box(x + 2, y + 12, W - 4, H - 14, 0x1c1410);
        r_rect(x + 2, y + 9, W - 4, 4, t1); r_hline(x + 2, y + 9, W - 4, t0);
        r_rect(x + 22, y + 1, 6, 10, 0x6a6a74); r_box(x + 22, y + 1, 6, 10, 0x1c1410);
        r_disc(x + 25, y - 1, 2, 0x9a9aa4);
        r_rect(x + 5, y + 18, 9, 9, 0x2a1a10); r_rect(x + 6, y + 22, 7, 4, 0xff8030); r_hline(x + 6, y + 21, 7, 0xffd060);
        r_rect(x + 17, y + 22, 9, 3, 0x40454f); r_rect(x + 20, y + 25, 3, 4, 0x40454f);
        break;
    case E_STABLE:                                                 /* long barn with a hay loft */
        r_rect(x + 2, y + 18, W - 4, H - 20, wood); for (int i = x + 4; i < x + W - 4; i += 4) r_vline(i, y + 18, H - 20, mix(wood, 0x000000, 2));
        r_box(x + 2, y + 18, W - 4, H - 20, 0x1c1410); roof(x, y + 4, W, 15, t0, t1, t2);
        r_rect(x + 18, y + 9, 12, 8, 0x2a1a10); r_rect(x + 19, y + 12, 10, 5, 0xe0c050);
        for (int k = 0; k < 3; k++) { r_rect(x + 6 + k * 14, y + 30, 8, 14, 0x2a1a10); r_line(x + 6 + k * 14, y + 30, x + 13 + k * 14, y + 43, wood); r_line(x + 13 + k * 14, y + 30, x + 6 + k * 14, y + 43, wood); }
        break;
    case E_CHURCH:                                                 /* nave with a steeple (a bone spire for the Marauders) */
        brick(x + 4, y + 20, W - 8, H - 20, wall, wall2); r_box(x + 4, y + 20, W - 8, H - 20, 0x1c1410);
        roof(x + 2, y + 12, W - 4, 10, t0, t1, t2);
        r_rect(x + 19, y + 2, 10, 20, wall); r_box(x + 19, y + 2, 10, 20, 0x1c1410); roof(x + 17, y - 4, 14, 8, t0, t1, t2);
        r_rect(x + 21, y + 30, 6, 18, 0x2a1a10); r_disc(x + 24, y + 30, 3, 0x2a1a10);
        r_rect(x + 22, y + 8, 4, 6, m ? 0x80ff60 : 0x80c0ff);
        r_rect(x + 9, y + 28, 4, 7, m ? 0x80ff60 : 0x80c0ff); r_rect(x + 35, y + 28, 4, 7, m ? 0x80ff60 : 0x80c0ff);
        if (m) { r_pixel(x + 18, y - 2, 0xe8e0c8); r_pixel(x + 29, y - 2, 0xe8e0c8); } else { r_vline(x + 24, y - 10, 6, COL_GOLD); r_hline(x + 22, y - 8, 5, COL_GOLD); }
        break;
    case E_MINE:
        for (int j = 0; j < H - 6; j++) { int ins = (H - 6 - j) * W / (H * 3); r_rect(x + ins, y + 6 + j, W - 2 * ins, 1, j < 10 ? 0x8a8a94 : 0x6a6a74); r_pixel(x + ins, y + 6 + j, 0x38383f); r_pixel(x + W - 1 - ins, y + 6 + j, 0x38383f); }
        r_rect(x + 18, y + 28, 12, 16, 0x1a1410); r_hline(x + 18, y + 28, 12, 0x5a3a1c);
        for (int i = 0; i < 9; i++) { unsigned h = hash2((unsigned)i, 7); r_rect(x + 6 + (int)(h % 36), y + 16 + (int)((h >> 8) % 24), 2, 2, i & 1 ? 0xf0c040 : 0xfff0a0); }
        break;
    }
    if (flash) r_shade(x, y, W, H, 0);
}

/* ---- world rendering ---- */
static const unsigned MINI_T[5] = { 0x3d7a2e, 0x1d4a22, 0x2a5fa8, 0x808088, 0x3d7a2e };

static int vis_at(int pov, int tx, int ty) { if (tx < 0 || ty < 0 || tx >= MAPW || ty >= MAPH) return 2; return pov < 0 ? 2 : G.vis[pov][ty * MAPW + tx]; }

void r_world(int camx, int camy, int tick, int pov) {
    r_clip(0, 0, VIEW_W, VIEW_H);
    int tx0 = camx / TILE, ty0 = camy / TILE;
    for (int ty = ty0; ty <= ty0 + VIEW_H / TILE + 1 && ty < MAPH; ty++) for (int tx = tx0; tx <= tx0 + VIEW_W / TILE + 1 && tx < MAPW; tx++) {
        int i = ty * MAPW + tx, sx = tx * TILE - camx, sy = ty * TILE - camy;
        unsigned h = hash2((unsigned)tx, (unsigned)ty);
        const unsigned *tex;
        switch (G.terrain[i]) {
        case T_FOREST: tex = T_tree[h & 3]; break;
        case T_WATER: tex = T_water[((unsigned)tick / 8 + (h & 3)) & 3]; break;
        case T_ROCK: tex = T_rock[h & 3]; break;
        case T_STUMP: tex = T_stump; break;
        default: tex = T_grass[(h & 7) < 5 ? 0 : (h & 7) - 4];
        }
        for (int j = 0; j < 16; j++) for (int k = 0; k < 16; k++) r_pixel(sx + k, sy + j, tex[j * 16 + k]);
        if (G.terrain[i] == T_WATER) {                              /* foam along the shore */
            for (int d = 0; d < 4; d++) {
                int nx = tx + (d == 1) - (d == 3), ny = ty + (d == 2) - (d == 0);
                if (nx < 0 || ny < 0 || nx >= MAPW || ny >= MAPH || G.terrain[ny * MAPW + nx] == T_WATER) continue;
                for (int k = 0; k < 16; k += 2) { int a = (k + (int)(h & 1)) & 15; if (d == 0) r_pixel(sx + a, sy, 0xd8ecf8); if (d == 2) r_pixel(sx + a, sy + 15, 0xd8ecf8); if (d == 1) r_pixel(sx + 15, sy + a, 0xd8ecf8); if (d == 3) r_pixel(sx, sy + a, 0xd8ecf8); }
            }
        }
    }
    /* buildings and mines */
    for (int i = 0; i < MAXENT; i++) {
        const Ent *e = &G.ents[i]; if (!e->alive || !IS_BUILDING(e->type)) continue;
        int sx = e->tx * TILE - camx, sy = e->ty * TILE - camy;
        if (sx + e->w * TILE < 0 || sy + e->h * TILE < 0 || sx > VIEW_W || sy > VIEW_H) continue;
        int seen = 0; for (int y = e->ty; y < e->ty + e->h && !seen; y++) for (int x = e->tx; x < e->tx + e->w; x++) if (vis_at(pov, x, y)) { seen = 1; break; }
        if (!seen) continue;
        int pct = e->done ? 100 : 100 - e->cons * 100 / STAT[e->type].time;
        r_building(e->type, e->owner, sx, sy, pct, 0);
        if (e->flash) r_shade(sx, sy, e->w * 16, e->h * 16, 0);
        if (e->flash) { for (int k = 0; k < 6; k++) r_pixel(sx + (int)hash2((unsigned)k, (unsigned)tick) % (unsigned)(e->w * 16), sy + (int)hash2((unsigned)tick, (unsigned)k) % (unsigned)(e->h * 16), 0xffe080); }
    }
    /* corpses, then units sorted by y */
    for (int i = 0; i < MAXFX; i++) {
        const Fx *f = &G.fx[i]; if (!f->alive || f->kind != FX_CORPSE) continue;
        int sx = f->x - camx, sy = f->y - camy; if (vis_at(pov, f->x / TILE, f->y / TILE) != 2) continue;
        unsigned c = r_team(f->owner / 16, 1); int a = f->ttl > 30 ? 0 : (30 - f->ttl) / 6;
        r_rect(sx - 6, sy + 1, 12, 4, dim(0x5a4a3a, a)); r_rect(sx - 3, sy, 6, 3, dim(c, a)); r_rect(sx - 7, sy + 1, 3, 2, dim(0xc8a080, a));
    }
    static short order[MAXENT]; static int ykey[MAXENT]; int n = 0;
    for (int i = 0; i < MAXENT; i++) {
        const Ent *e = &G.ents[i]; if (!e->alive || e->hidden || !IS_UNIT(e->type)) continue;
        int cx, cy; ent_center(e, &cx, &cy);
        if (cx - camx < -16 || cx - camx > VIEW_W + 16 || cy - camy < -16 || cy - camy > VIEW_H + 16) continue;
        if (vis_at(pov, e->tx, e->ty) != 2 && !(e->mv && vis_at(pov, e->nx, e->ny) == 2)) continue;
        int k = n++; while (k > 0 && ykey[k - 1] > cy) { order[k] = order[k - 1]; ykey[k] = ykey[k - 1]; k--; } order[k] = (short)i; ykey[k] = cy;
    }
    for (int k = 0; k < n; k++) draw_unit(&G.ents[order[k]], camx, camy, tick);
    /* projectiles */
    for (int i = 0; i < MAXPROJ; i++) {
        const Proj *p = &G.proj[i]; if (!p->alive) continue;
        int x = p->x / 8 - camx, y = p->y / 8 - camy;
        int dx = p->tx - p->x / 8, dy = p->ty - p->y / 8, l = (dx < 0 ? -dx : dx) + (dy < 0 ? -dy : dy); if (!l) l = 1;
        int ex = x - dx * 4 / l, ey = y - dy * 4 / l;
        if (p->kind == 2) { r_disc(x + 1, y + 2, 2, 0x202028); r_disc(x, y - 3, 2, 0x7a7a84); r_pixel(x - 1, y - 4, 0xc0c0c8); }
        else if (p->kind == 0) { r_line(ex, ey, x, y, 0xb08850); r_pixel(x, y, 0xffffff); } else { r_line(ex, ey, x, y, 0xffd060); r_pixel(x, y, 0xffffff); }
    }
    /* effects */
    for (int i = 0; i < MAXFX; i++) {
        const Fx *f = &G.fx[i]; if (!f->alive) continue;
        int sx = f->x - camx, sy = f->y - camy;
        if (f->kind == FX_PUFF) { int r = 8 - f->ttl / 3; if (r < 2) r = 2; r_disc(sx, sy - (14 - f->ttl) / 2, r, f->ttl > 8 ? 0x707078 : 0x9a9aa4); r_disc(sx + 2, sy - 3, r / 2, 0xe0803a); }
        else if (f->kind == FX_HEAL) { int r = (10 - f->ttl) / 2 + 2; for (int k = 0; k < 6; k++) { int a = (k * 21 + f->ttl * 3) % 16 - 8; r_pixel(sx + a * r / 8, sy - (10 - f->ttl) - (k & 1) * 3, k & 1 ? 0xa0ffa0 : 0xffffff); } r_rect(sx - 1, sy - 12 + f->ttl / 2, 3, 1, 0x60ff60); r_rect(sx, sy - 13 + f->ttl / 2, 1, 3, 0x60ff60); }
        else if (f->kind == FX_BLAST) { int r = 9 - f->ttl * 2 / 3; if (r < 2) r = 2; r_disc(sx, sy, r, f->ttl > 6 ? 0xffc040 : 0x8a7a6a); r_disc(sx, sy, r / 2, f->ttl > 6 ? 0xffffff : 0x6a5a4a); }
        else if (f->kind == FX_SPARK) { r_pixel(sx, sy, 0xffffff); r_pixel(sx - 1, sy, 0xffe080); r_pixel(sx + 1, sy, 0xffe080); r_pixel(sx, sy - 1, 0xffe080); r_pixel(sx, sy + 1, 0xffe080); }
    }
    /* fog of war, drawn per pixel with a dithered edge towards brighter neighbours */
    if (pov >= 0) {
        for (int ty = ty0; ty <= ty0 + VIEW_H / TILE + 1 && ty < MAPH; ty++) for (int tx = tx0; tx <= tx0 + VIEW_W / TILE + 1 && tx < MAPW; tx++) {
            int l = vis_at(pov, tx, ty); if (l == 2) {
                continue;
            }
            int sx = tx * TILE - camx, sy = ty * TILE - camy;
            int nl[4] = { vis_at(pov, tx, ty - 1), vis_at(pov, tx + 1, ty), vis_at(pov, tx, ty + 1), vis_at(pov, tx - 1, ty) };
            int edge = (nl[0] > l) | (nl[1] > l) << 1 | (nl[2] > l) << 2 | (nl[3] > l) << 3;
            for (int j = 0; j < 16; j++) for (int k = 0; k < 16; k++) {
                int px = sx + k, py = sy + j;
                if (px < cx0 || py < cy0 || px >= cx1 || py >= cy1) continue;
                int d = 9;
                if ((edge & 1) && j < d) d = j; if ((edge & 2) && 15 - k < d) d = 15 - k; if ((edge & 4) && 15 - j < d) d = 15 - j; if ((edge & 8) && k < d) d = k;
                if (d == 0 && ((j + k) & 1)) continue;
                if (d == 1 && ((j & 1) && (k & 1))) continue;
                unsigned c = R_fb[py * SCR_W + px];
                R_fb[py * SCR_W + px] = l == 0 ? (d == 0 ? dim(c, 4) : d == 1 ? dim(c, 6) : 0) : mix(dim(c, 4), 0x10182c, 1);
            }
        }
    }
    r_noclip();
}

void r_selection(int camx, int camy, const int *sel, int nsel, int hover) {
    r_clip(0, 0, VIEW_W, VIEW_H);
    for (int k = 0; k < nsel + 1; k++) {
        int i = k < nsel ? sel[k] : hover; if (i < 0 || !G.ents[i].alive) continue;
        const Ent *e = &G.ents[i]; if (e->hidden) continue;
        int cx, cy; ent_center(e, &cx, &cy); cx -= camx; cy -= camy;
        int selected = k < nsel;
        unsigned col = e->owner == 0 ? 0x40ff60 : e->owner == 1 ? 0xff4040 : 0xffe040;
        if (selected) {
            if (IS_BUILDING(e->type)) {
                int x = e->tx * TILE - camx - 1, y = e->ty * TILE - camy - 1, w = e->w * TILE + 2, h = e->h * TILE + 2;
                for (int c = 0; c < 4; c++) { int ax = c & 1 ? x + w - 1 : x, ay = c & 2 ? y + h - 1 : y; r_hline(c & 1 ? ax - 5 : ax, ay, 6, col); r_vline(ax, c & 2 ? ay - 5 : ay, 6, col); }
            } else {
                int r = 7;
                for (int a = 0; a < 32; a++) { static const signed char co[8] = { 7, 6, 5, 3, 0, -3, -5, -6 }; (void)co; }
                for (int x = -r; x <= r; x++) { int yy = 0; for (int y = 0; y <= 4; y++) if (x * x * 16 + y * y * 49 <= 49 * 16) yy = y; r_pixel(cx + x, cy + 3 + yy, col); r_pixel(cx + x, cy + 3 - yy, col); }
            }
        }
        if (selected || e->hp < e->maxhp) {
            int w = IS_BUILDING(e->type) ? e->w * TILE - 4 : 14, x = IS_BUILDING(e->type) ? e->tx * TILE - camx + 2 : cx - 7, y = IS_BUILDING(e->type) ? e->ty * TILE - camy - 5 : cy - 17;
            if (e->type == E_MINE) continue;
            int fill = e->hp * w / e->maxhp; if (fill < 1) fill = 1;
            unsigned c = e->hp * 100 / e->maxhp > 60 ? 0x40d040 : e->hp * 100 / e->maxhp > 30 ? 0xe0d030 : 0xe03030;
            r_rect(x - 1, y - 1, w + 2, 4, 0x101018); r_rect(x, y, w, 2, 0x401818); r_rect(x, y, fill, 2, c);
        }
    }
    r_noclip();
}

void r_ghost(int camx, int camy, int type, int tx, int ty, int ok, int owner) {
    r_clip(0, 0, VIEW_W, VIEW_H);
    int sx = tx * TILE - camx, sy = ty * TILE - camy, w = STAT[type].w, h = STAT[type].h;
    r_building(type, owner, sx, sy, 100, 0);
    unsigned c = ok ? 0x30e040 : 0xe03030;
    for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) {
        int good = tx + x < MAPW && ty + y < MAPH && can_place(owner, type, tx + x, ty + y);
        unsigned cc = good ? 0x30e040 : 0xe03030;
        for (int j = 0; j < 16; j++) for (int k = 0; k < 16; k++) if ((j + k) & 1) r_pixel(sx + x * 16 + k, sy + y * 16 + j, cc);
        r_box(sx + x * 16, sy + y * 16, 16, 16, cc);
    }
    r_box(sx - 1, sy - 1, w * 16 + 2, h * 16 + 2, c);
    r_noclip();
}

void r_marker(int x, int y, int kind, int ttl) {
    int r = 3 + (12 - ttl) / 2; unsigned c = kind == FX_MARK_ATK ? 0xff4040 : 0x40ff60;
    for (int a = -r; a <= r; a++) { int b = 0; while ((b + 1) * (b + 1) + a * a <= r * r) b++; r_pixel(x + a, y + b / 2, c); r_pixel(x + a, y - b / 2, c); }
}

void r_minimap(int x, int y, int camx, int camy, int pov) {
    r_rect(x - 2, y - 2, 132, 132, 0x101018);
    for (int ty = 0; ty < MAPH; ty++) for (int tx = 0; tx < MAPW; tx++) {
        int l = vis_at(pov, tx, ty); unsigned c = 0;
        if (l) { c = MINI_T[G.terrain[ty * MAPW + tx]]; if (l == 1) c = dim(c, 3); }
        r_rect(x + tx * 2, y + ty * 2, 2, 2, c);
    }
    for (int i = 0; i < MAXENT; i++) {
        const Ent *e = &G.ents[i]; if (!e->alive || e->hidden) continue;
        if (e->type == E_MINE) { if (vis_at(pov, e->tx, e->ty)) r_rect(x + e->tx * 2, y + e->ty * 2, 6, 6, 0xf0c040); continue; }
        if (e->owner != pov && pov >= 0 && vis_at(pov, e->tx, e->ty) != 2) continue;
        unsigned c = e->owner == 0 ? 0x70a0ff : 0xff5040;
        if (IS_BUILDING(e->type)) r_rect(x + e->tx * 2, y + e->ty * 2, e->w * 2, e->h * 2, c); else r_rect(x + e->tx * 2, y + e->ty * 2, 2, 2, c);
    }
    r_clip(x, y, x + 128, y + 128);
    r_box(x + camx / 8, y + camy / 8, VIEW_W / 8, VIEW_H / 8, 0xffffff);
    r_noclip();
    r_hline(x - 2, y - 2, 132, COL_PANEL_LO); r_vline(x - 2, y - 2, 132, COL_PANEL_LO); r_hline(x - 2, y + 129, 132, COL_PANEL_HI); r_vline(x + 129, y - 2, 132, COL_PANEL_HI);
}

/* ---- UI art ---- */
void r_portrait(int type, int owner, int x, int y, int sc) {
    if (IS_UNIT(type)) {
        Ent e; unsigned char *p = (unsigned char *)&e; for (unsigned i = 0; i < sizeof e; i++) p[i] = 0;
        e.alive = 1; e.type = (u8)type; e.owner = (u8)owner; e.face = 4; e.tx = e.nx = 0; e.ty = e.ny = 0;
        /* draw at 1x into a scratch area of the framebuffer's corner, then scale up by pixel replication */
        static unsigned save[16 * 16]; int cl[4] = { cx0, cy0, cx1, cy1 };
        r_clip(0, 0, 16, 16); for (int j = 0; j < 256; j++) save[j] = R_fb[(j / 16) * SCR_W + j % 16];
        r_rect(0, 0, 16, 16, 0x3a4a30);
        draw_unit(&e, 0, -3, 0);          /* tile centre (8,8) puts the 16x16 cell at (0,0) */
        static unsigned img[16 * 16]; for (int j = 0; j < 256; j++) img[j] = R_fb[(j / 16) * SCR_W + j % 16];
        for (int j = 0; j < 256; j++) R_fb[(j / 16) * SCR_W + j % 16] = save[j];
        cx0 = cl[0]; cy0 = cl[1]; cx1 = cl[2]; cy1 = cl[3];
        for (int j = 0; j < 16; j++) for (int i = 0; i < 16; i++) r_rect(x + i * sc, y + j * sc, sc, sc, img[j * 16 + i]);
    } else {
        int w = STAT[type].w * 16, h = STAT[type].h * 16;
        static unsigned save2[48 * 48], img2[48 * 48]; int cl[4] = { cx0, cy0, cx1, cy1 };
        r_clip(0, 0, 48, 48); for (int j = 0; j < 48 * 48; j++) save2[j] = R_fb[(j / 48) * SCR_W + j % 48];
        r_rect(0, 0, 48, 48, 0x3a4a30); r_building(type, owner, (48 - w) / 2, (48 - h) / 2, 100, 0);
        for (int j = 0; j < 48 * 48; j++) { img2[j] = R_fb[(j / 48) * SCR_W + j % 48]; R_fb[(j / 48) * SCR_W + j % 48] = save2[j]; }
        cx0 = cl[0]; cy0 = cl[1]; cx1 = cl[2]; cy1 = cl[3];
        int s = sc >= 2 ? 1 : 1; (void)s;
        for (int j = 0; j < 48; j += 2) for (int i = 0; i < 48; i += 2) r_rect(x + i / 2 * sc, y + j / 2 * sc, sc, sc, img2[j * 48 + i]);
    }
}

void r_icon(int ic, int o, int x, int y) {
    unsigned t0 = r_team(o, 0);
    switch (ic) {
    case IC_MOVE: r_line(x + 4, y + 18, x + 18, y + 4, 0x40e060); r_line(x + 5, y + 18, x + 19, y + 4, 0x40e060); r_line(x + 18, y + 4, x + 11, y + 5, 0x40e060); r_line(x + 18, y + 4, x + 17, y + 11, 0x40e060); r_line(x + 19, y + 4, x + 12, y + 5, 0x40e060); r_line(x + 19, y + 4, x + 18, y + 11, 0x40e060); break;
    case IC_STOP: r_rect(x + 5, y + 5, 14, 14, 0xd03030); r_box(x + 5, y + 5, 14, 14, 0xffd0d0); r_rect(x + 9, y + 9, 6, 6, 0xffffff); break;
    case IC_ATTACK: r_line(x + 5, y + 19, x + 18, y + 5, 0xe0e8f0); r_line(x + 6, y + 19, x + 19, y + 5, 0xa0a8b8); r_line(x + 18, y + 19, x + 5, y + 5, 0xe0e8f0); r_line(x + 19, y + 19, x + 6, y + 5, 0xa0a8b8); r_rect(x + 3, y + 17, 5, 2, 0xa07030); r_rect(x + 16, y + 17, 5, 2, 0xa07030); break;
    case IC_BUILD: r_line(x + 6, y + 19, x + 16, y + 9, 0x8a5a2a); r_line(x + 7, y + 19, x + 17, y + 9, 0x8a5a2a); r_rect(x + 12, y + 4, 9, 6, 0x9aa0ac); r_box(x + 12, y + 4, 9, 6, 0x303540); break;
    case IC_CANCEL: r_line(x + 5, y + 5, x + 19, y + 19, 0xe04040); r_line(x + 6, y + 5, x + 20, y + 19, 0xe04040); r_line(x + 19, y + 5, x + 5, y + 19, 0xe04040); r_line(x + 20, y + 5, x + 6, y + 19, 0xe04040); break;
    case IC_PEASANT: r_portrait(E_PEASANT, o, x + 4, y + 4, 1); break;
    case IC_KNIGHT: r_portrait(E_KNIGHT, o, x + 4, y + 4, 1); break;
    case IC_CATAPULT: r_portrait(E_CATAPULT, o, x + 4, y + 4, 1); break;
    case IC_CLERIC: r_portrait(E_CLERIC, o, x + 4, y + 4, 1); break;
    case IC_MILL: r_portrait(E_MILL, o, x, y, 1); break;
    case IC_SMITH: r_portrait(E_SMITH, o, x, y, 1); break;
    case IC_STABLE: r_portrait(E_STABLE, o, x, y, 1); break;
    case IC_CHURCH: r_portrait(E_CHURCH, o, x, y, 1); break;
    case IC_REPAIR: r_line(x + 5, y + 19, x + 15, y + 9, 0x8a5a2a); r_line(x + 6, y + 19, x + 16, y + 9, 0x8a5a2a); r_rect(x + 13, y + 5, 8, 4, 0x9aa0ac); r_rect(x + 16, y + 9, 2, 3, 0x9aa0ac);
        r_rect(x + 3, y + 3, 5, 5, 0x40d040); r_rect(x + 5, y + 2, 1, 7, 0xffffff); r_rect(x + 2, y + 5, 7, 1, 0xffffff); break;
    case IC_WEAPON: r_line(x + 6, y + 19, x + 18, y + 5, 0xe0e8f0); r_line(x + 7, y + 19, x + 19, y + 5, 0xa0a8b8); r_rect(x + 4, y + 16, 7, 2, 0xa07030); r_rect(x + 15, y + 15, 6, 6, 0x40c040); r_rect(x + 17, y + 13, 2, 10, 0xffffff); r_rect(x + 13, y + 17, 10, 2, 0xffffff); break;
    case IC_ARMOR: r_rect(x + 6, y + 4, 12, 10, t0); r_rect(x + 8, y + 14, 8, 3, t0); r_rect(x + 10, y + 17, 4, 2, t0); r_box(x + 6, y + 4, 12, 10, 0x1c1410); r_rect(x + 11, y + 6, 2, 9, 0xe0e0e8); r_rect(x + 8, y + 9, 8, 2, 0xe0e0e8); break;
    case IC_ARROW: r_line(x + 4, y + 20, x + 18, y + 6, 0xc8a060); r_line(x + 18, y + 6, x + 14, y + 7, 0xe0e8f0); r_line(x + 18, y + 6, x + 17, y + 10, 0xe0e8f0); r_line(x + 4, y + 20, x + 4, y + 16, 0xe04040); r_line(x + 4, y + 20, x + 8, y + 20, 0xe04040); break;
    case IC_FOOTMAN: r_portrait(E_FOOTMAN, o, x + 4, y + 4, 1); break;
    case IC_ARCHER: r_portrait(E_ARCHER, o, x + 4, y + 4, 1); break;
    case IC_HALL: r_portrait(E_HALL, o, x, y, 1); break;
    case IC_FARM: r_portrait(E_FARM, o, x, y, 1); break;
    case IC_BARRACKS: r_portrait(E_BARRACKS, o, x, y, 1); break;
    case IC_TOWER: r_portrait(E_TOWER, o, x, y, 1); break;
    case IC_RALLY: r_vline(x + 6, y + 4, 16, 0xc0c0c0); r_rect(x + 7, y + 4, 10, 7, t0); break;
    case IC_GOLD: r_disc(x + 6, y + 6, 5, 0x8a6a10); r_disc(x + 6, y + 6, 4, COL_GOLD); r_pixel(x + 4, y + 4, 0xfff8c0); r_pixel(x + 5, y + 4, 0xfff8c0); break;
    case IC_WOOD: r_rect(x + 1, y + 3, 11, 3, 0x7a4a20); r_rect(x + 1, y + 7, 11, 3, 0x8a5a2a); r_rect(x, y + 3, 2, 3, 0xd8b078); r_rect(x, y + 7, 2, 3, 0xd8b078); break;
    case IC_FOOD: r_rect(x + 2, y + 4, 8, 7, 0xc8b070); r_hline(x + 1, y + 3, 10, 0xc03030); r_hline(x + 2, y + 2, 8, 0xc03030); r_rect(x + 5, y + 7, 2, 4, 0x4a2a10); break;
    }
}

void r_cursor(int x, int y, int kind) {
    static const char *arrow[19] = {
        "X           ", "XX          ", "X.X         ", "X..X        ", "X...X       ", "X....X      ", "X.....X     ", "X......X    ", "X.......X   ", "X........X  ",
        "X.....XXXXX ", "X..X..X     ", "X.X X..X    ", "XX  X..X    ", "X    X..X   ", "     X..X   ", "      X..X  ", "      X..X  ", "       XX   " };
    for (int j = 0; j < 19; j++) for (int i = 0; i < 12; i++) { char c = arrow[j][i]; if (c == 'X') r_pixel(x + i, y + j, 0x101018); else if (c == '.') r_pixel(x + i, y + j, kind == 1 ? 0xff9090 : 0xffffff); }
    if (kind == 1) { r_pixel(x + 12, y + 2, 0xff4040); r_pixel(x + 13, y + 3, 0xff4040); }
}

void r_title_bg(int tick) {
    r_noclip();
    for (int y = 0; y < SCR_H; y++) { unsigned c = mix(0x10163a, 0xd88a50, y * 8 / 260 > 8 ? 8 : y * 8 / 260); r_rect(0, y, SCR_W, 1, c); }
    for (int i = 0; i < 60; i++) { unsigned h = hash2((unsigned)i, 3); if ((h & 3) != 0 || (int)((h >> 4) % 130) > 120) r_pixel((int)(h >> 8) % SCR_W, (int)((h >> 16) % 130), (((unsigned)tick / 10 + i) & 7) == 0 ? 0xffffff : 0xb0b8e0); }
    for (int x = 0; x < SCR_W; x++) { int h1 = 250 + (int)(hash2((unsigned)(x / 24), 1) % 40) - (x % 24 < 12 ? x % 24 : 24 - x % 24) * 2; r_rect(x, h1, 1, SCR_H - h1, 0x2a2a46); }
    for (int x = 0; x < SCR_W; x++) { int h2 = 300 + (int)(hash2((unsigned)(x / 40), 9) % 30) - (x % 40 < 20 ? x % 40 : 40 - x % 40); r_rect(x, h2, 1, SCR_H - h2, 0x1a3a2a); }
    for (int i = 0; i < 40; i++) { int x = i * 17 % SCR_W; int y = 340 + (int)(hash2((unsigned)i, 5) % 50); r_rect(x, y, 3, 14, 0x0f2a1c); r_disc(x + 1, y - 3, 6, 0x123a22); }
}
