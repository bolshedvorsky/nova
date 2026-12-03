/* The screens that cover the map: a city, the choice of research, the message log. Each has at most one list; arrows
 * pick, Enter (or a click) chooses. */
#include <stdio.h>
#include <string.h>
#include "game.h"
#include "map.h"
#include "unit.h"
#include "city.h"
#include "player.h"
#include "tech.h"
#include "civ.h"
#include "platform.h"

#define ROW 18                          /* height of a list row */
#define LIST_X 540
#define LIST_Y 60
#define ROWS 28

static int current = S_MAP, city_id, sel, top, buying;

typedef struct { int id, is_unit; char text[40]; } Item;
static Item items[128];

int screen_current(void) { return current; }
void screen_open(int which) { current = which; sel = top = buying = 0; }
void screen_open_city(int id) { screen_open(S_CITY); city_id = id; }
void screen_close(void) { current = S_MAP; }

static int cost_of(int id, int is_unit) { return is_unit ? get_unit_type(id)->build_cost : improvement_value(id); }
static const char *name_of(int id, int is_unit) { return is_unit ? unit_name(id) : get_improvement_name(id); }

static int build_items(void) {
    struct city *c = world_city(city_id);
    int n = 0;
    if (!c) return 0;
    for (int i = 0; i < U_LAST && n < 128; i++)
        if (can_build_unit(c, i)) { items[n].id = i; items[n].is_unit = 1; snprintf(items[n++].text, 40, "%-20.20s %4d", unit_name(i), cost_of(i, 1)); }
    for (int i = 0; i < B_LAST && n < 128; i++)
        if (can_build_improvement(c, i)) { items[n].id = i; items[n].is_unit = 0; snprintf(items[n++].text, 40, "%-20.20s %4d", get_improvement_name(i), cost_of(i, 0)); }
    return n;
}
static int research_items(void) {
    struct player *me = &game.players[game.player_idx];
    int n = 0;
    for (int i = 1; i < A_LAST && n < 128; i++)
        if (get_invention(me, i) == TECH_REACHABLE) { items[n].id = i; snprintf(items[n++].text, 40, "%.28s", advances[i].name); }
    return n;
}
static int count(void) { return current == S_CITY ? build_items() : current == S_RESEARCH ? research_items() : world_messages(); }

static void choose(int n) {
    if (sel < 0 || sel >= n) return;
    if (current == S_CITY) {
        struct city *c = world_city(city_id);
        if (c) world_produce(c, items[sel].id, items[sel].is_unit);
    } else if (current == S_RESEARCH) { world_research(items[sel].id); screen_close(); }
}

void screen_key(int key, int x, int y) {
    int n = count();
    if (key != K_BUY) buying = 0;
    if (key == K_UP && sel > 0) sel--;
    else if (key == K_DOWN && sel < n - 1) sel++;
    else if (key == K_ENTER) choose(n);
    else if (key == K_CLICK) {
        if (y < 30) { screen_close(); return; }                        /* the title bar closes */
        int row = (y - LIST_Y) / ROW;
        int left = current == S_CITY ? LIST_X : 40;
        if (current != S_LOG && x >= left && y >= LIST_Y && row < ROWS && top + row < n) { sel = top + row; choose(n); }
    } else if (key == K_BUY && current == S_CITY) {                  /* asked twice: it spends gold */
        struct city *c = world_city(city_id);
        if (c && buying) { world_buy(c); buying = 0; }
        else buying = 1;
    }
    if (sel < top) top = sel;
    if (sel >= top + ROWS) top = sel - ROWS + 1;
}

static void list(unsigned *p, int x, int n) {
    for (int i = 0; i < ROWS && top + i < n; i++) {
        if (top + i == sel) view_fill(p, x - 4, LIST_Y + i * ROW - 2, 420, ROW, 0x5050A0);
        view_text(p, x, LIST_Y + i * ROW, items[top + i].text, 0xFFFFFF);
    }
}
static void line(unsigned *p, int x, int y, unsigned colour, const char *s) { view_text(p, x, y, s, colour); }

static void draw_city(unsigned *p) {
    char s[96];
    struct city *c = world_city(city_id);
    if (!c) { line(p, 12, 8, 0xFFFFFF, "THE CITY IS GONE. ESC"); return; }
    struct player *me = &game.players[game.player_idx];
    snprintf(s, sizeof s, "%s  SIZE %d     ESC CLOSES", c->name, c->size);
    line(p, 12, 8, 0xFFFF80, s);

    /* the city's squares, five by five without the corners; a worked square shows food, shields and trade */
    for (int j = 0; j < CITY_MAP_SIZE; j++)
        for (int i = 0; i < CITY_MAP_SIZE; i++) {
            if ((i == 0 || i == 4) && (j == 0 || j == 4)) continue;
            int x = map_adjust_x(c->x + i - 2), y = c->y + j - 2, px = 20 + i * TILE, py = 40 + j * TILE;
            if (y < 0 || y >= map.ysize) continue;
            view_tile(p, x, y, px, py);
            if (c->city_map[i][j] == C_TILE_WORKER) {
                int food = get_food_tile(i, j, c), shields = get_shields_tile(i, j, c), trade = get_trade_tile(i, j, c);
                view_sheet(p, 20, food < 10 ? food : 9, px, py);
                view_sheet(p, 18, shields < 10 ? shields : 9, px, py);
                view_sheet(p, 18, 10 + (trade < 10 ? trade : 9), px, py);
            }
        }

    int y = 210;
    snprintf(s, sizeof s, "FOOD    %d (%d)  STORED %d/%d", c->food_prod, c->food_surplus, c->food_stock, (c->size + 1) * game.foodbox); line(p, 20, y, 0xFFFFFF, s);
    snprintf(s, sizeof s, "SHIELDS %d (%d)", c->shield_prod, c->shield_surplus); line(p, 20, y += ROW, 0xFFFFFF, s);
    snprintf(s, sizeof s, "TRADE   %d  CORRUPTION %d", c->trade_prod, c->corruption); line(p, 20, y += ROW, 0xFFFFFF, s);
    snprintf(s, sizeof s, "GOLD %d  SCIENCE %d  LUXURY %d", c->tax_total, c->science_total, c->luxury_total); line(p, 20, y += ROW, 0xFFFFFF, s);
    snprintf(s, sizeof s, "HAPPY %d  CONTENT %d  UNHAPPY %d", c->ppl_happy[4], c->ppl_content[4], c->ppl_unhappy[4]); line(p, 20, y += ROW, 0xFFFFFF, s);

    int cost = cost_of(c->currently_building, c->is_building_unit), left = cost - c->shield_stock;
    snprintf(s, sizeof s, "BUILDING %s", name_of(c->currently_building, c->is_building_unit)); line(p, 20, y += 2 * ROW, 0xFFFF80, s);
    if (c->shield_surplus > 0) snprintf(s, sizeof s, "SHIELDS %d/%d  TURNS %d", c->shield_stock, cost, left <= 0 ? 1 : (left + c->shield_surplus - 1) / c->shield_surplus);
    else snprintf(s, sizeof s, "SHIELDS %d/%d  NO PROGRESS", c->shield_stock, cost);
    line(p, 20, y += ROW, 0xFFFFFF, s);
    if (buying) snprintf(s, sizeof s, "BUY FOR %d GOLD (YOU HAVE %d)? U AGAIN", city_buy_cost(c), me->economic.gold);
    else snprintf(s, sizeof s, "U BUYS IT FOR %d GOLD", city_buy_cost(c));
    line(p, 20, y += ROW, buying ? 0xFF6060 : 0x808090, s);

    line(p, 20, y += 2 * ROW, 0xFFFF80, "BUILDINGS");
    int shown = 0;
    for (int i = 0; i < B_LAST && y < VIEW_H - 3 * ROW; i++)
        if (c->improvements[i]) { line(p, 20, y += ROW, 0xFFFFFF, get_improvement_name(i)); shown++; }
    if (!shown) line(p, 20, y += ROW, 0x808090, "NONE YET");

    line(p, LIST_X, LIST_Y - 24, 0xFFFF80, "PRODUCE (ENTER OR CLICK)  COST");
    list(p, LIST_X, build_items());
    if (*world_message()) { snprintf(s, 79, "%s", world_message()); line(p, 12, VIEW_H - ROW, 0xA0C0FF, s); }
}

static void draw_research(unsigned *p) {
    char s[96];
    struct player *me = &game.players[game.player_idx];
    line(p, 12, 8, 0xFFFF80, "RESEARCH     ENTER OR CLICK CHOOSES, ESC KEEPS");
    int now = me->research.researching;
    snprintf(s, sizeof s, "NOW: %s  %d/%d", now > 0 && now < A_LAST && tech_exists(now) ? advances[now].name : "NOTHING YET",
             me->research.researched, research_time(me));
    line(p, 40, 34, 0xFFFFFF, s);
    list(p, 40, research_items());
}

static void draw_log(unsigned *p) {
    line(p, 12, 8, 0xFFFF80, "MESSAGES, NEWEST FIRST     ESC CLOSES");
    for (int i = 0; i < ROWS && top + i < world_messages(); i++) {
        char s[80];
        snprintf(s, sizeof s, "%s", world_message_at(top + i));
        line(p, 12, 40 + i * ROW, 0xFFFFFF, s);
    }
}

void screen_draw(unsigned *p) {
    view_fill(p, 0, 0, VIEW_W, VIEW_H, 0x202030);
    view_fill(p, 0, 0, VIEW_W, 28, 0x303060);
    if (current == S_CITY) draw_city(p);
    else if (current == S_RESEARCH) draw_research(p);
    else draw_log(p);
}
