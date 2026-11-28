#include <string.h>
#include "mine.h"

const char *const LEVEL_NAMES[LV_COUNT] = { "Beginner", "Intermediate", "Expert" };

void mb_level(int level, int *w, int *h, int *mines) {
    static const int d[3][3] = { { 9, 9, 10 }, { 16, 16, 40 }, { 30, 16, 99 } };
    if (level < 0 || level > 2) level = 0;
    *w = d[level][0]; *h = d[level][1]; *mines = d[level][2];
}

static unsigned rnd(Board *b) {                       /* xorshift32 */
    unsigned x = b->rng;
    x ^= x << 13; x ^= x >> 17; x ^= x << 5;
    return b->rng = x;
}

void mb_init(Board *b, int w, int h, int mines, unsigned seed) {
    unsigned keep = seed ? seed : (b->rng ? b->rng : 0x9E3779B9u);
    memset(b, 0, sizeof *b);
    if (w < 1) w = 1;
    if (w > MB_MAXW) w = MB_MAXW;
    if (h < 1) h = 1;
    if (h > MB_MAXH) h = MB_MAXH;
    if (mines > w * h - 1) mines = w * h - 1;
    if (mines < 0) mines = 0;
    b->w = w; b->h = h; b->mines = mines; b->hit = -1; b->rng = keep; b->state = GS_READY;
    for (int i = 0; i < 8; i++) rnd(b);               /* warm up weak seeds */
}

static int inb(const Board *b, int x, int y) { return x >= 0 && y >= 0 && x < b->w && y < b->h; }

int mb_adj(const Board *b, int x, int y) {
    int n = 0;
    for (int dy = -1; dy <= 1; dy++) for (int dx = -1; dx <= 1; dx++)
        if ((dx || dy) && inb(b, x + dx, y + dy) && b->mine[(y + dy) * b->w + x + dx]) n++;
    return n;
}
int mb_flagcount_around(const Board *b, int x, int y) {
    int n = 0;
    for (int dy = -1; dy <= 1; dy++) for (int dx = -1; dx <= 1; dx++)
        if ((dx || dy) && inb(b, x + dx, y + dy) && b->st[(y + dy) * b->w + x + dx] == CS_FLAG) n++;
    return n;
}

static void place(Board *b, int safe) {
    int n = b->w * b->h, placed = 0;
    while (placed < b->mines) {
        int i = (int)(rnd(b) % (unsigned)n);
        if (i == safe || b->mine[i]) continue;
        b->mine[i] = 1; placed++;
    }
}

static void lose(Board *b, int idx) { b->state = GS_LOST; b->hit = idx; }

static void check_win(Board *b) {
    if (b->state == GS_PLAY && b->opened == b->w * b->h - b->mines) {
        b->state = GS_WON;
        for (int i = 0; i < b->w * b->h; i++) if (b->mine[i]) b->st[i] = CS_FLAG;
        b->flags = b->mines;
    }
}

/* open one cell and flood through zero regions (iterative, bounded by the board size) */
static void open_from(Board *b, int x, int y) {
    int stack[MB_MAXCELLS], sp = 0;
    int i0 = y * b->w + x;
    if (b->st[i0] == CS_OPEN) return;
    if (b->st[i0] == CS_FLAG) b->flags--;
    b->st[i0] = CS_OPEN; b->opened++; stack[sp++] = i0;
    while (sp) {
        int i = stack[--sp], cx = i % b->w, cy = i / b->w;
        if (mb_adj(b, cx, cy)) continue;
        for (int dy = -1; dy <= 1; dy++) for (int dx = -1; dx <= 1; dx++) {
            int nx = cx + dx, ny = cy + dy;
            if (!inb(b, nx, ny)) continue;
            int j = ny * b->w + nx;
            if (b->st[j] == CS_OPEN || b->st[j] == CS_FLAG) continue;   /* flags stay shut, as in WINMINE */
            b->st[j] = CS_OPEN; b->opened++; stack[sp++] = j;
        }
    }
}

int mb_reveal(Board *b, int x, int y) {
    if (!inb(b, x, y) || b->state == GS_WON || b->state == GS_LOST) return 0;
    int i = y * b->w + x;
    if (b->st[i] == CS_OPEN || b->st[i] == CS_FLAG) return 0;
    if (b->state == GS_READY) { place(b, i); b->state = GS_PLAY; }
    if (b->mine[i]) { b->st[i] = CS_OPEN; lose(b, i); return 1; }
    open_from(b, x, y);
    check_win(b);
    return 1;
}

int mb_mark(Board *b, int x, int y, int marks) {
    if (!inb(b, x, y) || b->state == GS_WON || b->state == GS_LOST) return 0;
    int i = y * b->w + x;
    switch (b->st[i]) {
    case CS_HIDDEN: b->st[i] = CS_FLAG; b->flags++; return 1;
    case CS_FLAG: b->flags--; b->st[i] = marks ? CS_QUESTION : CS_HIDDEN; return 1;
    case CS_QUESTION: b->st[i] = CS_HIDDEN; return 1;
    }
    return 0;
}

int mb_chord(Board *b, int x, int y) {
    if (!inb(b, x, y) || b->state != GS_PLAY) return 0;
    int i = y * b->w + x;
    if (b->st[i] != CS_OPEN) return 0;
    int n = mb_adj(b, x, y);
    if (n == 0 || mb_flagcount_around(b, x, y) != n) return 0;
    int changed = 0;
    for (int dy = -1; dy <= 1; dy++) for (int dx = -1; dx <= 1; dx++) {
        int nx = x + dx, ny = y + dy;
        if (!inb(b, nx, ny)) continue;
        int j = ny * b->w + nx;
        if (b->st[j] == CS_HIDDEN || b->st[j] == CS_QUESTION) {
            if (b->mine[j]) { b->st[j] = CS_OPEN; if (b->state != GS_LOST) lose(b, j); changed = 1; }
            else if (b->state == GS_PLAY) { open_from(b, nx, ny); changed = 1; }
        }
    }
    check_win(b);
    return changed;
}

int mb_left(const Board *b) { return b->mines - b->flags; }

/* ---------------------------------------------------------------- best times */
void bt_default(Best *t) {
    for (int i = 0; i < LV_COUNT; i++) { t->time[i] = 999; strcpy(t->name[i], "Anonymous"); }
}

static int put(char *buf, int cap, int n, const char *s) {
    while (*s && n < cap - 1) buf[n++] = *s++;
    buf[n] = 0;
    return n;
}
static int put_int(char *buf, int cap, int n, int v) {
    char tmp[12]; int k = 0;
    if (v < 0) v = 0;
    do { tmp[k++] = (char)('0' + v % 10); v /= 10; } while (v && k < 11);
    while (k) { char c[2]; c[0] = tmp[--k]; c[1] = 0; n = put(buf, cap, n, c); }
    return n;
}

int bt_serialize(const Best *t, char *buf, int cap) {
    int n = 0;
    if (cap < 1) return 0;
    buf[0] = 0;
    for (int i = 0; i < LV_COUNT; i++) {
        n = put(buf, cap, n, "["); n = put(buf, cap, n, LEVEL_NAMES[i]); n = put(buf, cap, n, "]\n");
        n = put(buf, cap, n, "time="); n = put_int(buf, cap, n, t->time[i]); n = put(buf, cap, n, "\n");
        n = put(buf, cap, n, "name="); n = put(buf, cap, n, t->name[i]); n = put(buf, cap, n, "\n");
    }
    return n;
}

void bt_parse(Best *t, const char *s) {
    int cur = -1;
    while (*s) {
        const char *e = s;
        while (*e && *e != '\n') e++;
        int len = (int)(e - s);
        if (len && s[len - 1] == '\r') len--;
        if (len > 2 && s[0] == '[') {
            cur = -1;
            for (int i = 0; i < LV_COUNT; i++) {
                int l = (int)strlen(LEVEL_NAMES[i]);
                if (len == l + 2 && memcmp(s + 1, LEVEL_NAMES[i], (size_t)l) == 0 && s[len - 1] == ']') cur = i;
            }
        } else if (cur >= 0 && len >= 5 && memcmp(s, "time=", 5) == 0) {
            int v = 0, ok = len > 5;
            for (int k = 5; k < len; k++) {
                if (s[k] < '0' || s[k] > '9' || v > 100000) { ok = 0; break; }
                v = v * 10 + (s[k] - '0');
            }
            if (ok) t->time[cur] = v > 999 ? 999 : v;
        } else if (cur >= 0 && len >= 5 && memcmp(s, "name=", 5) == 0) {
            int k = 0;
            for (int j = 5; j < len && k < 23; j++) if ((unsigned char)s[j] >= 32 && s[j] < 127) t->name[cur][k++] = s[j];
            t->name[cur][k] = 0;
            if (!k) strcpy(t->name[cur], "Anonymous");
        }
        s = *e ? e + 1 : e;
    }
}

int bt_qualifies(const Best *t, int level, int secs) { return level >= 0 && level < LV_COUNT && secs < t->time[level]; }
void bt_set(Best *t, int level, int secs, const char *name) {
    if (level < 0 || level >= LV_COUNT) return;
    t->time[level] = secs > 999 ? 999 : secs;
    int k = 0;
    for (; name && name[k] && k < 23; k++) t->name[level][k] = name[k];
    t->name[level][k] = 0;
    if (!k) strcpy(t->name[level], "Anonymous");
}
