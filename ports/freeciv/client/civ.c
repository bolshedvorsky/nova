/* Commands and the main loop. */
#include <stdio.h>
#include <stdlib.h>
#include "game.h"
#include "map.h"
#include "unit.h"
#include "city.h"
#include "player.h"
#include "civ.h"
#include "platform.h"
#include "fcnet.h"

static unsigned picture[VIEW_W * VIEW_H];
static int focus, view_x, view_y;

static void centre(int x, int y) {
    view_x = map_adjust_x(x - MAP_COLS / 2);
    view_y = y - MAP_ROWS / 2;
    if (view_y > map.ysize - MAP_ROWS) view_y = map.ysize - MAP_ROWS;
    if (view_y < 0) view_y = 0;
}
static void show(struct unit *u) {                 /* scroll only when the unit is near the edge */
    int col = map_adjust_x(u->x - view_x), row = u->y - view_y;
    if (col < 3 || col > MAP_COLS - 4 || row < 3 || row > MAP_ROWS - 4) centre(u->x, u->y);
}
static void set_focus(struct unit *u) { focus = u ? u->id : 0; if (u) show(u); }

static void click(int x, int y) {
    if (y >= MAP_ROWS * TILE || !map.tiles) return;
    int tx = map_adjust_x(view_x + x / TILE), ty = view_y + y / TILE;
    if (ty >= map.ysize) return;
    struct city *c = map_get_city(tx, ty);
    if (c && c->owner == game.player_idx) { screen_open_city(c->id); return; }
    struct unit_list *mine = &game.players[game.player_idx].units;
    for (int i = 0; i < unit_list_size(mine); i++) {
        struct unit *u = unit_list_get(mine, i);
        if (u->x == tx && u->y == ty && u->id != focus) { focus = u->id; return; }
    }
    centre(tx, ty);
}

static void command(int key, int x, int y) {
    static const signed char dir[][2] = { {0,-1}, {0,1}, {-1,0}, {1,0}, {-1,-1}, {1,-1}, {-1,1}, {1,1} };
    struct unit *u = world_unit(focus);
    if (key >= K_UP && key <= K_DOWNRIGHT) {
        if (u && u->moves_left > 0 && !world_waiting()) world_move(u, dir[key - K_UP][0], dir[key - K_UP][1]);
    } else if (key == K_NEXT) set_focus(world_next_unit(focus));
    else if (key == K_SKIP) { if (u) world_skip(u->id); set_focus(world_next_unit(focus)); }
    else if (key == K_CENTRE) { if (u) centre(u->x, u->y); }
    else if (key == K_ENTER) world_end_turn();
    else if (key == K_CLICK) click(x, y);
    else if (key == K_BUILD) { if (u && u->moves_left > 0 && !world_waiting()) world_build_city(u); }
    else if (key == K_CITY) {                       /* the city after the one opened last */
        struct city_list *l = &game.players[game.player_idx].cities;
        static int next;
        if (city_list_size(l)) screen_open_city(city_list_get(l, next++ % city_list_size(l))->id);
    } else if (key == K_RESEARCH) screen_open(S_RESEARCH);
    else if (key == K_LOG) screen_open(S_LOG);
}

/* one line per call, for test runs */
static void report(void) {
    struct unit_list *mine = &game.players[game.player_idx].units;
    printf("civ: year %d, %d units:", game.year, unit_list_size(mine));
    for (int i = 0; i < unit_list_size(mine); i++) {
        struct unit *u = unit_list_get(mine, i);
        printf(" %s#%d(%d,%d)m%d", get_unit_type(u->type)->name, u->id, u->x, u->y, u->moves_left);
    }
    printf(" focus %d\n", focus);
    struct city_list *l = &game.players[game.player_idx].cities;
    for (int i = 0; i < city_list_size(l); i++) {
        struct city *c = city_list_get(l, i);
        printf("civ: city %s size %d shields %d building %s %d\n", c->name, c->size, c->shield_stock,
               c->is_building_unit ? "unit" : "improvement", c->currently_building);
    }
    printf("civ: researching %d screen %d messages %d\n", game.players[game.player_idx].research.researching, screen_current(), world_messages());
}

int main(int argc, char **argv) {
    if (plat_init(argc, argv)) return 1;
    if (view_load(plat_datadir())) { plat_close(); fprintf(stderr, "civ: no tile graphics in %s\n", plat_datadir()); return 1; }
    view_text(picture, 20, 20, "FREECIV: CREATING THE WORLD...", 0xFFFFFF);
    plat_present(picture);
    fc_quiet = 1;
    world_start("Nova", plat_seed());
    if (!world_running()) { plat_close(); fprintf(stderr, "civ: the game did not start: %s\n", world_message()); return 1; }
    set_focus(world_next_unit(0));

    int blink = 1, ticks = 0, scripted_end = 0, leaving = 0;
    for (;;) {
        int x = 0, y = 0, key, dirty = 0;
        while ((key = plat_input(&x, &y)) != K_NONE) {
            if (key == K_END) { scripted_end = 1; goto out; }
            dirty = 1; blink = 1; ticks = 0;
            if (screen_current() != S_MAP) {
                leaving = 0;
                if (key == K_ESC) screen_close(); else screen_key(key, x, y);
                world_poll();
                break;
            }
            if (key == K_ESC) {                     /* twice: the game is not saved */
                if (leaving++) goto out;
                break;
            }
            leaving = 0;
            command(key, x, y);
            world_poll();
            struct unit *u = world_unit(focus);
            if (!u || u->moves_left <= 0) { if (key != K_CLICK) set_focus(world_next_unit(focus)); }
            else if (key >= K_UP && key <= K_DOWNRIGHT) show(u);
            break;                                  /* draw between commands */
        }
        if (world_poll()) dirty = 1;
        int founded = world_new_city();             /* as the original client: show a new city, ask after a discovery */
        if (founded) { screen_open_city(founded); dirty = 1; }
        if (world_new_research() && screen_current() == S_MAP) { screen_open(S_RESEARCH); dirty = 1; }
        if (!world_unit(focus) && !world_waiting()) {
            struct unit *u = world_next_unit(0);
            if (u) { set_focus(u); dirty = 1; }
        }
        int mx, my;
        static int old_mx, old_my;
        plat_pointer(&mx, &my);
        if (mx != old_mx || my != old_my) { old_mx = mx; old_my = my; dirty = 1; }
        if (++ticks >= 20) { ticks = 0; blink = !blink; dirty = 1; }
        if (dirty) {
            if (screen_current() == S_MAP) view_draw(picture, focus, view_x, view_y, blink, mx, my);
            else { screen_draw(picture); view_pointer(picture, mx, my); }
            if (leaving) view_text(picture, 8, 8, "PRESS ESC AGAIN TO LEAVE: THE GAME IS NOT SAVED", 0xFF6060);
            plat_present(picture);
        }
        plat_sleep(20);
    }
out:
    if (screen_current() == S_MAP) view_draw(picture, focus, view_x, view_y, 1, -1, -1);
    else screen_draw(picture);
    plat_present(picture);
    plat_close();
    fc_quiet = 0;
    if (scripted_end) report();
    exit(0);                                        /* the server lives in this program too */
}
