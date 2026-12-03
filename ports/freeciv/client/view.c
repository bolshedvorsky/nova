/* Drawing: Freeciv's tile sheets (XPM) into a VIEW_W x VIEW_H picture. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "game.h"
#include "map.h"
#include "unit.h"
#include "city.h"
#include "player.h"
#include "civ.h"
#include "font.h"

#define CLEAR 0xFF000000u                    /* a transparent pixel */
typedef struct { int w, h; unsigned *p; } Image;
static Image tiles, units;

/* The next "..." string of an XPM file. */
static const char *quoted(const char **at, int *len) {
    const char *s = *at;
    for (;;) {
        while (*s && *s != '"' && !(s[0] == '/' && s[1] == '*')) s++;
        if (!*s) return NULL;
        if (*s == '"') break;
        for (s += 2; *s && !(s[0] == '*' && s[1] == '/'); s++) {}
    }
    const char *e = strchr(s + 1, '"');
    if (!e) return NULL;
    *at = e + 1;
    *len = (int)(e - s - 1);
    return s + 1;
}
static int hex(char c) { return c <= '9' ? c - '0' : (c | 32) - 'a' + 10; }

static int load_xpm(const char *dir, const char *name, Image *im) {
    char path[512];
    snprintf(path, sizeof path, "%s/%s", dir, name);
    FILE *f = fopen(path, "rb");
    if (!f) { fprintf(stderr, "civ: cannot open %s\n", path); return -1; }
    fseek(f, 0, SEEK_END);
    long size = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *text = malloc((size_t)size + 1);
    if (!text || fread(text, 1, (size_t)size, f) != (size_t)size) { fclose(f); free(text); return -1; }
    fclose(f);
    text[size] = 0;

    const char *at = text;
    int len, ncol, cpp;
    unsigned colour[256] = { 0 };
    const char *s = quoted(&at, &len);
    if (!s || sscanf(s, "%d %d %d %d", &im->w, &im->h, &ncol, &cpp) != 4 || cpp != 1) { free(text); return -1; }
    for (int i = 0; i < ncol; i++) {
        if (!(s = quoted(&at, &len)) || len < 4) { free(text); return -1; }
        const char *c = strstr(s + 1, "c ");
        unsigned v = CLEAR;
        if (c && c[2] == '#') {
            c += 3;
            int n = 0;
            while (c + n < s + len && c[n] != ' ' && c[n] != '\t') n++;
            int d = n / 3;                       /* 2 or 4 hex digits per component */
            v = 0;
            for (int k = 0; k < 3; k++) v = v << 8 | (unsigned)(hex(c[k * d]) << 4 | hex(c[k * d + 1]));
        }
        colour[(unsigned char)s[0]] = v;
    }
    im->p = malloc((size_t)im->w * im->h * 4);
    for (int y = 0; im->p && y < im->h; y++) {
        if (!(s = quoted(&at, &len)) || len < im->w) { free(text); return -1; }
        for (int x = 0; x < im->w; x++) im->p[y * im->w + x] = colour[(unsigned char)s[x]];
    }
    free(text);
    return im->p ? 0 : -1;
}

int view_load(const char *dir) {
    return load_xpm(dir, "tiles.xpm", &tiles) || load_xpm(dir, "units.xpm", &units) ? -1 : 0;
}

/* cell `n` of a sheet of 30x30 tiles, 20 to a row */
static void blit(unsigned *out, const Image *im, int n, int dx, int dy) {
    int sx = n % 20 * TILE, sy = n / 20 * TILE;
    if (n < 0 || sx + TILE > im->w || sy + TILE > im->h) return;
    for (int y = 0; y < TILE; y++)
        for (int x = 0; x < TILE; x++) {
            unsigned c = im->p[(sy + y) * im->w + sx + x];
            if (c != CLEAR) out[(dy + y) * VIEW_W + dx + x] = c;
        }
}
#define T(row, col) ((row) * 20 + (col))

static void fill(unsigned *out, int x, int y, int w, int h, unsigned c);
void view_fill(unsigned *out, int x, int y, int w, int h, unsigned c) {
    for (int j = y; j < y + h; j++) for (int i = x; i < x + w; i++)
        if (i >= 0 && i < VIEW_W && j >= 0 && j < VIEW_H) out[j * VIEW_W + i] = c;
}
static void fill(unsigned *out, int x, int y, int w, int h, unsigned c) { view_fill(out, x, y, w, h, c); }
void view_text(unsigned *out, int x, int y, const char *s, unsigned colour) {
    for (; *s; s++, x += 12) {
        const unsigned char *g = glyph(*s);
        for (int row = 0; row < 7; row++)
            for (int col = 0; col < 5; col++)
                if (g[row] & (16 >> col)) fill(out, x + col * 2, y + row * 2, 2, 2, colour);
    }
}

static int terrain_at(int x, int y) { return y < 0 || y >= map.ysize ? T_UNKNOWN : (int)map_get_tile(map_adjust_x(x), y)->terrain; }
static int special_at(int x, int y) { return y < 0 || y >= map.ysize ? 0 : (int)map_get_tile(map_adjust_x(x), y)->special; }
static int unknown_at(int x, int y) { return y < 0 || y >= map.ysize || map_get_tile(map_adjust_x(x), y)->known == TILE_UNKNOWN; }
static int edges(int n, int e, int s, int w) { return n + 2 * e + 4 * s + 8 * w; }

static void draw_terrain(unsigned *out, int x, int y, int px, int py) {
    /* rows of the tile sheet in terrain order: arctic desert forest grassland hills jungle mountains ocean plains river swamp tundra */
    static const int base[] = { T(3,0), T(2,0), T(11,4), T(1,0), T(11,0), T(4,0), T(11,8), T(10,0), T(5,0), T(9,0), T(6,0), T(7,0) };
    int t = terrain_at(x, y), spec = special_at(x, y);
    if (t >= T_UNKNOWN) return;
    int n = terrain_at(x, y - 1), s = terrain_at(x, y + 1), w = terrain_at(x - 1, y), e = terrain_at(x + 1, y);
    int tile = base[t];
    if (t == T_OCEAN) tile += edges(n != T_OCEAN, e != T_OCEAN, s != T_OCEAN, w != T_OCEAN);
    else if (t == T_RIVER) tile += edges(n == T_RIVER || n == T_OCEAN, e == T_RIVER || e == T_OCEAN, s == T_RIVER || s == T_OCEAN, w == T_RIVER || w == T_OCEAN);
    else if (t == T_MOUNTAINS || t == T_HILLS || t == T_FOREST) tile += w == t && e == t ? 2 : w == t ? 3 : e == t ? 1 : 0;
    else tile += edges(n != t, e != t, s != t, w != t);
    blit(out, &tiles, tile, px, py);
    if (t == T_OCEAN) {
        int c = (n == t && e == t && terrain_at(x + 1, y - 1) != t) + 2 * (e == t && s == t && terrain_at(x + 1, y + 1) != t)
              + 4 * (s == t && w == t && terrain_at(x - 1, y + 1) != t) + 8 * (n == t && w == t && terrain_at(x - 1, y - 1) != t);
        if (c) blit(out, &tiles, c - 1, px, py);
        if (n == T_RIVER) blit(out, &tiles, T(9,16), px, py);
        if (w == T_RIVER) blit(out, &tiles, T(9,17), px, py);
        if (s == T_RIVER) blit(out, &tiles, T(9,18), px, py);
        if (e == T_RIVER) blit(out, &tiles, T(9,19), px, py);
    }
    if (spec & S_IRRIGATION) blit(out, &tiles, T(15,8), px, py);
    if (spec & S_MINE) blit(out, &tiles, t == T_HILLS || t == T_MOUNTAINS ? T(15,9) : T(15,10), px, py);
    if (spec & S_ROAD) blit(out, &tiles, T(8,0) + edges(!!(special_at(x, y-1) & S_ROAD), !!(special_at(x+1, y) & S_ROAD), !!(special_at(x, y+1) & S_ROAD), !!(special_at(x-1, y) & S_ROAD)), px, py);
    if (spec & S_RAILROAD) blit(out, &tiles, T(13,0) + edges(!!(special_at(x, y-1) & S_RAILROAD), !!(special_at(x+1, y) & S_RAILROAD), !!(special_at(x, y+1) & S_RAILROAD), !!(special_at(x-1, y) & S_RAILROAD)), px, py);
    if (spec & S_SPECIAL) blit(out, &tiles, T(12,0) + t, px, py);
    if (spec & S_HUT) blit(out, &tiles, T(15,14), px, py);
    if (spec & S_FORTRESS) blit(out, &tiles, T(15,15), px, py);
    if (spec & S_POLLUTION) blit(out, &tiles, T(15,11), px, py);
    int b = edges(unknown_at(x, y - 1), unknown_at(x + 1, y), unknown_at(x, y + 1), unknown_at(x - 1, y));
    if (b) blit(out, &tiles, T(16,0) + b, px, py);
}

static void draw_unit(unsigned *out, struct unit *u, int px, int py) {
    blit(out, &tiles, T(14,0) + game.players[u->owner].race, px, py);          /* the nation's flag behind */
    blit(out, &units, get_unit_type(u->type)->graphics, px, py);
    static const struct { int activity, tile; } mark[] = { { ACTIVITY_MINE, T(12,15) }, { ACTIVITY_ROAD, T(12,17) },
        { ACTIVITY_IRRIGATE, T(12,18) }, { ACTIVITY_FORTIFY, T(12,19) }, { ACTIVITY_SENTRY, T(12,13) }, { ACTIVITY_GOTO, T(12,14) } };
    for (unsigned i = 0; i < sizeof mark / sizeof mark[0]; i++) if (u->activity == mark[i].activity) blit(out, &tiles, mark[i].tile, px, py);
    int full = get_unit_type(u->type)->hp;
    if (full > 0) blit(out, &tiles, T(19,0) + 11 * (full - u->hp) / full, px, py);
}

static void draw_tile(unsigned *out, int x, int y, int px, int py, struct unit *focus, int blink) {
    if (unknown_at(x, y)) return;
    struct tile *t = map_get_tile(x, y);
    struct city *c = map_get_city(x, y);
    int here = focus && focus->x == x && focus->y == y;
    draw_terrain(out, x, y, px, py);
    if (c && !(here && blink)) {
        blit(out, &tiles, T(14,0) + game.players[c->owner].race, px, py);
        blit(out, &tiles, T(15,12), px, py);
        if (c->size >= 10) blit(out, &tiles, T(17,9) + c->size / 10, px, py);
        blit(out, &tiles, T(17,0) + c->size % 10, px, py);
    } else if (here) {
        if (blink) draw_unit(out, focus, px, py);               /* the unit with the focus blinks */
    } else if (unit_list_size(&t->units) > 0) {
        draw_unit(out, unit_list_get(&t->units, 0), px, py);
        if (unit_list_size(&t->units) > 1) blit(out, &tiles, T(14,19), px, py);
    }
}

void view_draw(unsigned *out, int focus_id, int x0, int y0, int blink, int mx, int my) {
    char line[256];
    struct unit *focus = world_unit(focus_id);
    fill(out, 0, 0, VIEW_W, VIEW_H, 0);
    if (!map.tiles) { view_text(out, 20, 20, world_message(), 0xFFFFFF); return; }
    for (int row = 0; row < MAP_ROWS && y0 + row < map.ysize; row++)
        for (int col = 0; col < MAP_COLS; col++)
            draw_tile(out, map_adjust_x(x0 + col), y0 + row, col * TILE, row * TILE, focus, blink);
    for (int row = 0; row < MAP_ROWS && y0 + row < map.ysize; row++)          /* city names over their neighbours */
        for (int col = 0; col < MAP_COLS; col++) {
            struct city *c = unknown_at(x0 + col, y0 + row) ? NULL : map_get_city(map_adjust_x(x0 + col), y0 + row);
            if (c) view_text(out, col * TILE + 15 - (int)strlen(c->name) * 6, row * TILE + 30, c->name, 0xFFFFFF);
        }

    int top = VIEW_H - BAR_H;
    fill(out, 0, top, VIEW_W, BAR_H, 0x303040);
    int year = game.year;
    snprintf(line, sizeof line, "%d %s  GOLD %d  UNITS %d  CITIES %d%s", year < 0 ? -year : year, year < 0 ? "BC" : "AD",
             game.players[game.player_idx].economic.gold, unit_list_size(&game.players[game.player_idx].units),
             city_list_size(&game.players[game.player_idx].cities), world_waiting() ? "  WAITING..." : "");
    view_text(out, 8, top + 6, line, 0xFFFF80);
    if (focus) {
        int m = focus->moves_left;                  /* counted in thirds of a move */
        char moves[24];
        if (m % 3 == 0) snprintf(moves, sizeof moves, "%d", m / 3);
        else if (m < 3) snprintf(moves, sizeof moves, "%d/3", m);
        else snprintf(moves, sizeof moves, "%d %d/3", m / 3, m % 3);
        snprintf(line, sizeof line, "%s (%d,%d) MOVES %s", get_unit_type(focus->type)->name, focus->x, focus->y, moves);
        view_text(out, 8, top + 24, line, 0xFFFFFF);
    } else if (!world_waiting()) view_text(out, 8, top + 24, "NO UNIT TO MOVE: ENTER ENDS THE TURN", 0xFFFFFF);
    if (world_defeated()) view_text(out, 8, top + 42, "YOUR CIVILIZATION IS DESTROYED. ESC LEAVES.", 0xFF6060);
    else if (*world_message()) { snprintf(line, 79, "%s", world_message()); view_text(out, 8, top + 42, line, 0xA0C0FF); }
    else view_text(out, 8, top + 42, "ARROWS MOVE  B CITY  O OPEN  R RESEARCH  M MESSAGES  SPACE SKIP  ENTER TURN", 0x808090);

    view_pointer(out, mx, my);
}

void view_tile(unsigned *out, int x, int y, int px, int py) { draw_tile(out, x, y, px, py, NULL, 0); }
void view_sheet(unsigned *out, int row, int col, int px, int py) { blit(out, &tiles, T(row, col), px, py); }

void view_pointer(unsigned *out, int x, int y) {
    static const char *arrow[] = { "#", "##", "#.#", "#..#", "#...#", "#....#", "#.....#", "#......#", "#.......#",
                                   "#....####", "#..#..#", "#.# #..#", "##  #..#", "     #..#", "     ####" };
    if (x < 0) return;
    for (int j = 0; j < 15; j++)
        for (int i = 0; arrow[j][i]; i++)
            if (arrow[j][i] != ' ') fill(out, x + i, y + j, 1, 1, arrow[j][i] == '#' ? 0xFFFFFF : 0x000000);
}
