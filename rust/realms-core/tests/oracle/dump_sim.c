/* Oracle for the Rust port: prints deterministic facts of the C game (build: see ../README in tests.rs header). */
#include <stdio.h>
#include "../../../../games/realms/game.h"
static unsigned world_hash(void) {
    unsigned h = 2166136261u;
    for (int i = 0; i < MAXENT; i++) { const Ent *e = &G.ents[i]; if (!e->alive) continue; h = (h ^ (unsigned)(e->tx | e->ty << 8 | e->type << 16 | e->hp << 20)) * 16777619u; }
    return h ^ (unsigned)G.gold[0] ^ (unsigned)G.gold[1] << 7;
}
static unsigned map_hash(void) { unsigned h = 2166136261u; for (int i = 0; i < NTILES; i++) h = (h ^ G.terrain[i] ^ (unsigned)G.blk[i] << 8) * 16777619u; return h; }
int main(void) {
    for (int m = 0; m < 3; m++) { game_new(m, 1, 0, 0); printf("map %d hash %08x ents", m, map_hash()); int n = 0; for (int i = 0; i < MAXENT; i++) n += G.ents[i].alive; printf(" %d rng %08x\n", n, G.rng); }
    for (int m = 0; m < 3; m++) for (int d = 0; d < 2; d++) {
        game_new(m, d, 1, 1); int t = 0; while (!G.over && t < 20 * 60 * 40) { game_tick(); t++; }
        printf("game %d %d winner %d ticks %d kills %d %d hash %08x gold %d %d\n", m, d, G.winner, t, G.st[0].kills, G.st[1].kills, world_hash(), G.gold[0], G.gold[1]);
    }
    return 0;
}
