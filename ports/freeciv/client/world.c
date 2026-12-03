/* The client half: joins the server living in the same program and keeps the world as the server describes it. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "game.h"
#include "map.h"
#include "unit.h"
#include "city.h"
#include "player.h"
#include "packets.h"
#include "shared.h"
#include "capability.h"
#include "fcnet.h"
#include "harness.h"
#include "civ.h"

static struct connection conn;
static int state, waiting, joined;
static char message[160] = "Starting...";
static unsigned char skipped[65536 / 8];

static void say(const char *command) { fc_console(command); fc_pump(); }
const char *world_message(void) { return message; }
int world_running(void) { return state == CLIENT_GAME_RUNNING_STATE; }
int world_waiting(void) { return waiting; }
int world_defeated(void) { return world_running() && !game.players[game.player_idx].is_alive; }

static void note(const char *s) { strncpy(message, s, sizeof message - 1); message[sizeof message - 1] = 0; }

static void unlink_unit(struct unit *u) {
    unit_list_unlink(&game.players[u->owner].units, u);
    unit_list_unlink(&map_get_tile(u->x, u->y)->units, u);
}
static struct unit *find_unit(int id) {
    for (int p = 0; p < MAX_PLAYERS; p++) {
        struct unit *u = unit_list_find(&game.players[p].units, id);
        if (u) return u;
    }
    return NULL;
}
struct unit *world_unit(int id) { return id ? unit_list_find(&game.players[game.player_idx].units, id) : NULL; }

static int can_act(struct unit *u) {
    return u && u->moves_left > 0 && u->activity == ACTIVITY_IDLE && !(skipped[(u->id & 65535) / 8] & (1 << (u->id & 7)));
}
struct unit *world_next_unit(int after_id) {
    struct unit_list *l = &game.players[game.player_idx].units;
    int n = unit_list_size(l), start = 0;
    for (int i = 0; i < n; i++) if (unit_list_get(l, i)->id == after_id) start = i + 1;
    for (int i = 0; i < n; i++) {
        struct unit *u = unit_list_get(l, (start + i) % n);
        if (can_act(u)) return u;
    }
    return NULL;
}
void world_skip(int id) { skipped[(id & 65535) / 8] |= 1 << (id & 7); }

void world_move(struct unit *u, int dx, int dy) {
    struct packet_move_unit m;
    m.unid = u->id;
    m.x = map_adjust_x(u->x + dx);
    m.y = u->y + dy;
    if (m.y < 0 || m.y >= map.ysize) return;
    note("");
    send_packet_move_unit(&conn, &m);
}
void world_end_turn(void) {
    struct packet_generic_message m;
    if (waiting || !world_running()) return;
    memset(&m, 0, sizeof m);
    waiting = 1;
    send_packet_generic_message(&conn, PACKET_TURN_DONE, &m);
}

static void on_unit(const struct packet_unit_info *p) {
    struct unit *u = unit_list_find(&game.players[p->owner].units, p->id);
    if (!u) {
        u = calloc(1, sizeof *u);
        u->id = p->id; u->owner = p->owner; u->x = p->x; u->y = p->y;
        unit_list_insert(&game.players[p->owner].units, u);
        unit_list_insert(&map_get_tile(u->x, u->y)->units, u);
    } else if (u->x != p->x || u->y != p->y) {
        unit_list_unlink(&map_get_tile(u->x, u->y)->units, u);
        u->x = p->x; u->y = p->y;
        unit_list_insert(&map_get_tile(u->x, u->y)->units, u);     /* the one that moved is drawn on top */
    }
    u->type = p->type; u->veteran = p->veteran; u->homecity = p->homecity; u->moves_left = p->movesleft;
    u->hp = p->hp; u->activity = p->activity; u->ai.control = p->ai;
}

static void on_city(const struct packet_city_info *p) {
    struct city *c = game_find_city_by_id(p->id);
    if (!c) {
        c = calloc(1, sizeof *c);
        c->id = p->id; c->owner = p->owner; c->x = p->x; c->y = p->y;
        unit_list_init(&c->units_supported);
        city_list_insert(&game.players[p->owner].cities, c);
        map_set_city(c->x, c->y, c);
    }
    c->owner = p->owner; c->size = p->size;
    strncpy(c->name, p->name, MAX_LENGTH_NAME - 1);
}

static void apply(char *packet, int type) {
    switch (type) {
    case PACKET_JOIN_GAME_REPLY: {
        struct packet_join_game_reply *r = (void *)packet;
        joined = r->you_can_join;
        note(r->message);
        break;
    }
    case PACKET_SELECT_RACE: {
        static int sent;
        struct packet_alloc_race a;
        if (((struct packet_generic_integer *)packet)->value == -1 || sent++) break;
        memset(&a, 0, sizeof a);
        a.race_no = 0;
        strcpy(a.name, "Nova");
        send_packet_alloc_race(&conn, &a);
        break;
    }
    case PACKET_GAME_STATE: state = ((struct packet_generic_integer *)packet)->value; break;
    case PACKET_MAP_INFO: {
        struct packet_map_info *m = (void *)packet;
        map.xsize = m->xsize; map.ysize = m->ysize; map.is_earth = m->is_earth;
        free(map.tiles);
        map.tiles = calloc((size_t)map.xsize * map.ysize, sizeof(struct tile));
        if (!map.tiles) exit(1);
        for (int y = 0; y < map.ysize; y++) for (int x = 0; x < map.xsize; x++) tile_init(map_get_tile(x, y));
        break;
    }
    case PACKET_TILE_INFO: {
        struct packet_tile_info *t = (void *)packet;
        struct tile *tile = map_get_tile(t->x, t->y);
        tile->terrain = t->type; tile->special = t->special; tile->known = t->known;
        break;
    }
    case PACKET_GAME_INFO: {
        struct packet_game_info *g = (void *)packet;
        game.player_idx = g->player_idx; game.player_ptr = &game.players[g->player_idx];
        game.year = g->year; game.nplayers = g->nplayers;
        break;
    }
    case PACKET_PLAYER_INFO: {
        struct packet_player_info *p = (void *)packet;
        struct player *pl = &game.players[p->playerno];
        strncpy(pl->name, p->name, MAX_LENGTH_NAME - 1);
        pl->race = p->race; pl->is_alive = p->is_alive; pl->economic.gold = p->gold;
        break;
    }
    case PACKET_UNIT_INFO: on_unit((void *)packet); break;
    case PACKET_REMOVE_UNIT: {
        struct unit *u = find_unit(((struct packet_generic_integer *)packet)->value);
        if (u) { unlink_unit(u); free(u); }
        break;
    }
    case PACKET_CITY_INFO: on_city((void *)packet); break;
    case PACKET_REMOVE_CITY: {
        struct city *c = game_find_city_by_id(((struct packet_generic_integer *)packet)->value);
        if (c) { map_set_city(c->x, c->y, NULL); city_list_unlink(&game.players[c->owner].cities, c); free(c); }
        break;
    }
    case PACKET_NEW_YEAR:
        game.year = ((struct packet_new_year *)packet)->year;
        waiting = 0;
        memset(skipped, 0, sizeof skipped);
        break;
    case PACKET_CHAT_MSG:
    case PACKET_PAGE_MSG: {
        const char *m = ((struct packet_generic_message *)packet)->message;
        if (strncmp(m, "Year:", 5)) note(m);            /* the status bar has the year, and this one lags */
        break;
    }
    default: break;                                   /* diplomacy, combat effects...: later stages */
    }
}

int world_poll(void) {
    int changed = 0;
    fc_pump();
    while (fc_pending(conn.sock)) {
        if (read_socket_data(conn.sock, &conn.buffer) <= 0) break;
        char *p;
        int type;
        while ((p = get_packet_from_connection(&conn, &type))) { apply(p, type); free(p); changed = 1; }
        fc_pump();
    }
    return changed;
}

void world_start(const char *name, unsigned seed) {
    char line[64];
    game_init();
    fc_start_server(server_entry, 1 << 20);
    fc_pump();
    conn.sock = fc_socket(1);
    fc_connect(conn.sock);
    conn.used = 1;
    fc_pump();

    struct packet_req_join_game req;
    memset(&req, 0, sizeof req);
    strncpy(req.name, name, NAME_SIZE - 1);
    req.major_version = MAJOR_VERSION; req.minor_version = MINOR_VERSION; req.patch_version = PATCH_VERSION;
    strcpy(req.capability, CAPABILITY);
    send_packet_req_join_game(&conn, &req);
    fc_pump();
    if (seed) {
        snprintf(line, sizeof line, "set randseed %u\n", seed); say(line);
        snprintf(line, sizeof line, "set seed %u\n", seed); say(line);
    }
    say("set aifill 4\n");
    say("s\n");
    for (int i = 0; i < 200 && !world_running(); i++) world_poll();
    world_poll();
}
