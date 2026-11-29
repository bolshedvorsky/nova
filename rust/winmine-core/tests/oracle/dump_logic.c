/* Oracle for the Rust port: a hash over many boards produced by the C logic (placement, flood fill, chord). */
#include <stdio.h>
#include <string.h>
#include "../../../../games/minesweeper/mine.h"
int main(void) {
    unsigned h = 2166136261u;
    for (unsigned seed = 1; seed <= 3000; seed++) {
        Board b; int l = (int)(seed % 3), w, hh, m; mb_level(l, &w, &hh, &m);
        mb_init(&b, w, hh, m, seed * 2654435761u + 1);
        unsigned r = seed * 40503u; int x = (int)(r % (unsigned)w), y = (int)((r / 7) % (unsigned)hh);
        mb_reveal(&b, x, y);
        mb_mark(&b, (int)(r % 5), (int)(r % 3), 1);
        for (int k = 0; k < 6; k++) { mb_reveal(&b, (int)((r >> k) % (unsigned)w), (int)((r >> (k + 3)) % (unsigned)hh)); mb_chord(&b, (int)((r >> k) % (unsigned)w), (int)((r >> (k + 3)) % (unsigned)hh)); }
        for (int i = 0; i < w * hh; i++) h = (h ^ b.mine[i] ^ (unsigned)b.st[i] << 8) * 16777619u;
        h = (h ^ (unsigned)b.state ^ (unsigned)b.opened << 4 ^ (unsigned)b.flags << 14 ^ (unsigned)(b.hit + 1) << 20) * 16777619u;
    }
    printf("logic hash %08x\n", h);
    return 0;
}
