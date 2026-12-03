/* Headless test client: joins the server in the same program, asks for computer players, and only ends its turn.
 * Compiled against the CLIENT copy of common/ (symbols renamed by the build). Usage: harness [turns]. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "game.h"
#include "packets.h"
#include "shared.h"
#include "capability.h"
#include "fcnet.h"
#include "harness.h"

static struct connection conn;

static void say(const char *command) { fc_console(command); fc_pump(); }
static void end_turn(void) {
    struct packet_generic_message m;
    memset(&m, 0, sizeof m);
    send_packet_generic_message(&conn, PACKET_TURN_DONE, &m);
}

int main(int argc, char **argv) {
    int want = argc > 1 ? atoi(argv[1]) : 30, turns = 0, packets = 0, idle = 0;
    setvbuf(stdout, NULL, _IONBF, 0);
    fc_start_server(server_entry, 1 << 20);
    fc_pump();                                        /* the server opens its socket and waits */

    conn.sock = fc_socket(1);
    fc_connect(conn.sock);
    conn.used = 1;
    fc_pump();                                        /* accept */

    struct packet_req_join_game req;
    memset(&req, 0, sizeof req);
    strcpy(req.name, "Nova");
    req.major_version = MAJOR_VERSION; req.minor_version = MINOR_VERSION; req.patch_version = PATCH_VERSION;
    strcpy(req.capability, CAPABILITY);
    send_packet_req_join_game(&conn, &req);
    fc_pump();
    say("set randseed 1\n");
    say("set mapseed 1\n");
    say("set aifill 4\n");
    say("s\n");

    while (turns < want && idle < 20) {
        if (!fc_pending(conn.sock)) { idle++; fc_pump(); continue; }
        idle = 0;
        if (read_socket_data(conn.sock, &conn.buffer) <= 0) break;
        char *p;
        int type;
        while ((p = get_packet_from_connection(&conn, &type))) {
            packets++;
            if (type == PACKET_JOIN_GAME_REPLY) {
                struct packet_join_game_reply *r = (void *)p;
                printf("harness: join %s: %s\n", r->you_can_join ? "accepted" : "REFUSED", r->message);
            } else if (type == PACKET_SELECT_RACE && ((struct packet_generic_integer *)p)->value != -1) {
                static int sent;
                struct packet_alloc_race a;
                memset(&a, 0, sizeof a);
                a.race_no = 0;
                strcpy(a.name, "Nova");
                if (!sent++) send_packet_alloc_race(&conn, &a);
            } else if (type == PACKET_GAME_STATE && ((struct packet_generic_integer *)p)->value == CLIENT_GAME_RUNNING_STATE) {
                printf("harness: game running\n");
                end_turn();
            } else if (type == PACKET_NEW_YEAR) {
                if (++turns < want) end_turn();
            }
            free(p);
        }
        fc_pump();
    }
    report_world();
    printf("harness: %d turns, %d packets from the server: %s\n", turns, packets, turns == want ? "OK" : "FAILED");
    return turns == want ? 0 : 1;
}
