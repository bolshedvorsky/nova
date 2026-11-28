/*
 * test_logic.c - pure game logic: first-click safety, flood fill vs a brute-force reference, chord rules,
 * win/lose, counters, marks, best-times round trip. Built with ASan+UBSan.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "../mine.h"

static int fails, checks;
#define CHECK(c, msg) do { checks++; if (!(c)) { printf("FAIL: %s (line %d)\n", msg, __LINE__); fails++; } } while (0)

static unsigned lcg = 12345;
static unsigned rnd(void) { lcg = lcg * 1664525u + 1013904223u; return lcg >> 8; }

/* brute-force flood: BFS over zero-adjacency cells, flags block */
static void reference_open(const Board *b, int sx, int sy, unsigned char *open) {
    memset(open, 0, MB_MAXCELLS);
    int q[MB_MAXCELLS], h = 0, t = 0;
    open[sy * b->w + sx] = 1; q[t++] = sy * b->w + sx;
    while (h < t) {
        int i = q[h++], x = i % b->w, y = i / b->w;
        if (b->mine[i]) continue;
        int n = 0;
        for (int dy = -1; dy <= 1; dy++) for (int dx = -1; dx <= 1; dx++) {
            int nx = x + dx, ny = y + dy;
            if ((dx || dy) && nx >= 0 && ny >= 0 && nx < b->w && ny < b->h && b->mine[ny * b->w + nx]) n++;
        }
        if (n) continue;
        for (int dy = -1; dy <= 1; dy++) for (int dx = -1; dx <= 1; dx++) {
            int nx = x + dx, ny = y + dy;
            if (nx < 0 || ny < 0 || nx >= b->w || ny >= b->h) continue;
            int j = ny * b->w + nx;
            if (!open[j] && b->st[j] != CS_FLAG) { open[j] = 1; q[t++] = j; }
        }
    }
}

static void test_first_click(void) {
    int lv[3][3]; for (int i = 0; i < 3; i++) mb_level(i, &lv[i][0], &lv[i][1], &lv[i][2]);
    CHECK(lv[0][0] == 9 && lv[0][2] == 10 && lv[1][0] == 16 && lv[1][2] == 40 && lv[2][0] == 30 && lv[2][1] == 16 && lv[2][2] == 99, "level table");
    int bad = 0, wrongcount = 0;
    for (unsigned seed = 1; seed <= 100000; seed++) {
        Board b; int l = (int)(seed % 3);
        mb_init(&b, lv[l][0], lv[l][1], lv[l][2], seed * 2654435761u + 1);
        unsigned r = seed * 40503u; int x = (int)(r % (unsigned)b.w), y = (int)((r / 7) % (unsigned)b.h);
        if (seed % 5 == 0) { x = 0; y = 0; } else if (seed % 5 == 1) { x = b.w - 1; y = b.h - 1; }
        mb_reveal(&b, x, y);
        if (b.mine[y * b.w + x] || b.state == GS_LOST) bad++;
        int n = 0; for (int i = 0; i < b.w * b.h; i++) n += b.mine[i];
        if (n != b.mines) wrongcount++;
    }
    CHECK(bad == 0, "first click is never a mine on 100k seeds");
    CHECK(wrongcount == 0, "mine count exact after placement");
}

static void test_flood(void) {
    int bad = 0;
    for (unsigned seed = 1; seed <= 3000; seed++) {
        Board b; int l = (int)(seed % 3), w, h, m; mb_level(l, &w, &h, &m);
        mb_init(&b, w, h, m, seed * 7919u);
        /* put some random flags first (they must not be opened by flood) */
        for (int k = 0; k < 5; k++) mb_mark(&b, (int)(rnd() % (unsigned)w), (int)(rnd() % (unsigned)h), 1);
        int x = (int)(rnd() % (unsigned)w), y = (int)(rnd() % (unsigned)h);
        if (b.st[y * w + x] == CS_FLAG) continue;
        /* place mines by a first reveal on a scratch copy, then compare against the reference on the real result */
        mb_reveal(&b, x, y);
        /* the reference needs the mine layout and pre-click flags: rebuild */
        Board c = b; memset(c.st, 0, sizeof c.st);
        /* flags that existed before: those cells that are flags now AND closed (flood never opens flags) */
        for (int i = 0; i < w * h; i++) c.st[i] = b.st[i] == CS_FLAG ? CS_FLAG : CS_HIDDEN;
        if (b.mine[y * w + x]) continue;
        unsigned char ref[MB_MAXCELLS];
        reference_open(&c, x, y, ref);
        for (int i = 0; i < w * h; i++) if ((b.st[i] == CS_OPEN) != (ref[i] == 1)) { bad++; break; }
        if (b.state == GS_WON) continue;
        int open = 0; for (int i = 0; i < w * h; i++) open += b.st[i] == CS_OPEN;
        if (open != b.opened) bad++;
    }
    CHECK(bad == 0, "flood fill matches brute-force reference");
}

/* build a board from a picture: '*' mine, anything else empty */
static void from_picture(Board *b, int w, int h, const char *pic) {
    int m = 0; for (int i = 0; i < w * h; i++) m += pic[i] == '*';
    mb_init(b, w, h, m, 5);
    for (int i = 0; i < w * h; i++) b->mine[i] = pic[i] == '*';
    b->state = GS_PLAY;
}

static void test_chord(void) {
    Board b;
    /* 3x3: mines at (0,0) and (2,0); centre has 2 adjacent */
    from_picture(&b, 3, 3, "*.*"
                           "..."
                           "...");
    mb_reveal(&b, 1, 1);
    CHECK(b.st[4] == CS_OPEN, "reveal centre");
    CHECK(!mb_chord(&b, 1, 1), "chord needs matching flags (0 of 2)");
    mb_mark(&b, 0, 0, 1);
    CHECK(!mb_chord(&b, 1, 1), "chord with 1 of 2 flags does nothing");
    mb_mark(&b, 2, 0, 1);
    CHECK(mb_left(&b) == 0, "counter 0 with all mines flagged");
    CHECK(mb_chord(&b, 1, 1), "chord with 2 of 2 flags opens");
    CHECK(b.state == GS_WON, "chord revealed all safe cells -> win");

    from_picture(&b, 3, 3, "*.."
                           "..."
                           "...");
    mb_reveal(&b, 1, 1);
    mb_mark(&b, 2, 2, 1);                               /* wrong flag */
    CHECK(mb_chord(&b, 1, 1), "chord with wrong flag acts");
    CHECK(b.state == GS_LOST && b.hit == 0, "wrong chord explodes the real mine");
    CHECK(mb_left(&b) == 0, "counter after wrong flag");

    from_picture(&b, 5, 1, "..*..");
    mb_reveal(&b, 0, 0);                                /* a zero cell: opens itself and its neighbour only */
    CHECK(b.st[0] == CS_OPEN && b.state == GS_PLAY, "zero reveal keeps playing");
    CHECK(!mb_chord(&b, 0, 0), "chord on a zero cell does nothing");
    CHECK(!mb_chord(&b, 5, 5), "chord outside");
    /* flagged and question cells */
    from_picture(&b, 3, 3, "*.."
                           "..."
                           "...");
    mb_mark(&b, 0, 0, 1);
    CHECK(b.flags == 1 && mb_left(&b) == 0, "flag counts");
    mb_mark(&b, 0, 0, 1);
    CHECK(b.st[0] == CS_QUESTION && b.flags == 0, "flag -> question when marks on");
    mb_mark(&b, 0, 0, 1);
    CHECK(b.st[0] == CS_HIDDEN, "question -> none");
    mb_mark(&b, 0, 0, 0); mb_mark(&b, 0, 0, 0);
    CHECK(b.st[0] == CS_HIDDEN, "marks off: flag -> none");
    mb_mark(&b, 1, 1, 0); mb_mark(&b, 2, 2, 0); mb_mark(&b, 2, 1, 0);
    CHECK(mb_left(&b) == -2, "counter can go negative");
    CHECK(!mb_reveal(&b, 1, 1), "flagged cells cannot be revealed");
}

static void test_win_lose(void) {
    Board b;
    from_picture(&b, 4, 1, "*..*");
    mb_reveal(&b, 1, 0);
    CHECK(b.state == GS_PLAY && b.opened == 1, "one safe opened");
    mb_reveal(&b, 2, 0);
    CHECK(b.state == GS_WON, "all safe cells opened is a win");
    CHECK(b.st[0] == CS_FLAG && b.st[3] == CS_FLAG && mb_left(&b) == 0, "win auto-flags mines");
    CHECK(!mb_reveal(&b, 0, 0) && !mb_mark(&b, 1, 0, 1), "no input after a win");
    from_picture(&b, 4, 1, "*..*");
    mb_reveal(&b, 3, 0);
    CHECK(b.state == GS_LOST && b.hit == 3 && b.st[3] == CS_OPEN, "mine loses");
    CHECK(!mb_reveal(&b, 1, 0), "no input after a loss");
    /* a real random game solved by an oracle wins */
    Board g; mb_init(&g, 16, 16, 40, 777);
    mb_reveal(&g, 8, 8);
    for (int i = 0; i < 256; i++) if (!g.mine[i]) mb_reveal(&g, i % 16, i / 16);
    CHECK(g.state == GS_WON && g.opened == 216, "oracle solve wins with 216 safe cells");
    /* clamps */
    mb_init(&g, 100, 100, 100000, 1);
    CHECK(g.w == MB_MAXW && g.h == MB_MAXH && g.mines == g.w * g.h - 1, "size and mines are clamped");
}

static void test_best(void) {
    Best t, u; char buf[512];
    bt_default(&t);
    CHECK(t.time[0] == 999 && !strcmp(t.name[2], "Anonymous"), "defaults");
    CHECK(bt_qualifies(&t, 0, 998) && !bt_qualifies(&t, 0, 999), "qualify");
    bt_set(&t, 0, 12, "Ada"); bt_set(&t, 1, 100, "Bob Lovelace"); bt_set(&t, 2, 1500, "");
    CHECK(t.time[2] == 999 && !strcmp(t.name[2], "Anonymous"), "bt_set clamps");
    int n = bt_serialize(&t, buf, sizeof buf);
    CHECK(n == (int)strlen(buf) && n > 30, "serialised length");
    CHECK(strstr(buf, "[Beginner]\ntime=12\nname=Ada\n") != NULL, "text format");
    bt_default(&u); bt_parse(&u, buf);
    CHECK(!memcmp(&t, &u, sizeof t) || (u.time[0] == 12 && u.time[1] == 100 && !strcmp(u.name[1], "Bob Lovelace")), "round trip");
    CHECK(u.time[0] == 12 && !strcmp(u.name[0], "Ada") && u.time[2] == 999, "round trip values");
    bt_default(&u);
    bt_parse(&u, "garbage\n[Expert]\ntime=abc\nname=Zed\r\n[Nope]\ntime=5\n[Beginner]\ntime=7\n\n[Intermediate]\ntime=99999999999\nname=\n");
    CHECK(u.time[2] == 999 && !strcmp(u.name[2], "Zed"), "bad time skipped, CRLF name kept");
    CHECK(u.time[0] == 7 && u.time[1] == 999 && !strcmp(u.name[1], "Anonymous"), "unknown section ignored, huge time ignored, empty name");
    bt_parse(&u, "");
    CHECK(bt_serialize(&u, buf, 10) == 9, "serialise truncates safely");
}

int main(void) {
    test_first_click(); test_flood(); test_chord(); test_win_lose(); test_best();
    printf("minesweeper logic: %d checks, %d failures\n", checks, fails);
    return fails ? 1 : 0;
}
