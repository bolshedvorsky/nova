/* The server half as the harness sees it: its entry point, and a look at the world it keeps. */
#include <stdio.h>
#include <stdlib.h>
#include "game.h"
#include "player.h"
#include "city.h"
#include "unit.h"
#include "genlist.h"
#include "harness.h"

int civserver_main(int argc, char *argv[]);       /* civserver.c's main, renamed by the build */

void server_entry(void) {
    static char *argv[] = { "civserver", "-n", NULL };      /* -n: no metaserver */
    civserver_main(2, argv);
    exit(0);
}

void report_world(void) {
    printf("harness: year %d, %d players\n", game.year, game.nplayers);
    for (int i = 0; i < game.nplayers; i++) {
        struct player *p = &game.players[i];
        printf("harness:   %-20s %s cities %d units %d\n", p->name, p->ai.control ? "AI   " : "human",
               genlist_size(&p->cities.list), genlist_size(&p->units.list));
    }
}
