/*
 * gui - the Nova desktop: a Windows 3.1 "Program Manager" with group windows, a few built-in apps
 * (Clock, Calculator), pull-down menus and modal dialogs. Mouse and keyboard.
 *
 * Programs that are not built in run like full-screen DOS apps under Windows 3.1: the desktop leaves
 * graphics, the command runs on the text console, and after a key press the desktop comes back.
 *
 * Layout of this file: data model, geometry, drawing, menus, dialogs, built-in apps, input, main loop.
 * All drawing goes through gfx.c into a 640x400 buffer which the kernel scales onto the screen.
 */
#include "gfx.h"
#include "cmd.h"
#include "fs.h"

#define WSY       36          /* top of the Program Manager workspace (below title + menu bar) */
#define MAXWIN    14
#define MAXITEMS  16
#define IW        76          /* group window: icon cell size */
#define IH        62
#define ICW       76          /* minimised icon cell size */
#define ICH       58
#define TITLE_H   17          /* navy part of a title bar */

/* ---- small string helpers (no libc) ---- */
static int  slen(const char *s) { int n = 0; while (s[n]) n++; return n; }
static void scpy(char *d, const char *s, int max) { int i = 0; for (; s[i] && i < max - 1; i++) d[i] = s[i]; d[i] = 0; }
static char lc(char c) { return c >= 'A' && c <= 'Z' ? (char)(c + 32) : c; }
static int  seqi(const char *a, const char *b) { while (*a && lc(*a) == lc(*b)) a++, b++; return *a == *b; }
static int  starts(const char *s, const char *p) { while (*p && lc(*s) == lc(*p)) s++, p++; return !*p; }
static int  ends(const char *s, const char *p) { int a = slen(s), b = slen(p); return a >= b && seqi(s + a - b, p); }
static int  has(const char *s, const char *p) { for (; *s; s++) if (starts(s, p)) return 1; return 0; }
static void two(char *d, int v) { d[0] = (char)('0' + v / 10 % 10); d[1] = (char)('0' + v % 10); }

/* ---- data model ---- */
enum { K_GROUP, K_CLOCK, K_CALC };
typedef struct { char cap[28]; char cmd[80]; int icon; } Item;
typedef struct {
    int used, kind;
    char title[24];
    int x, y, w, h;               /* outer frame */
    int min, max;
    int rx, ry, rw, rh;           /* where to go back to when un-maximised */
    Item items[MAXITEMS]; int n, sel;
} Win;

static Win wins[MAXWIN];
static int zord[MAXWIN], nz;      /* z-order, back to front; groups always below the built-in apps */
static int auto_arrange = 1;
static int min_sel = -1;          /* selected minimised icon */
static int quit, dirty;
static int focus = -1;             /* the window that gets the keyboard (apps are drawn above groups, but need not have the focus) */

static int is_app(const Win *w) { return w->kind != K_GROUP; }

static int icon_for(const char *cmd) {
    if (starts(cmd, "@clock")) return IC_CLOCK;
    if (starts(cmd, "@calc")) return IC_CALC;
    if (starts(cmd, "nc")) return IC_FILES;
    if (starts(cmd, "command")) return IC_PROMPT;
    if (starts(cmd, "edit") || starts(cmd, "ed ")) return IC_NOTEPAD;
    if (has(cmd, "doom")) return IC_DOOM;
    if (has(cmd, "winmine")) return IC_MINE;
    if (starts(cmd, "apps/") || ends(cmd, ".efi")) return IC_NATIVE;
    if (starts(cmd, "run ") || has(cmd, ".c")) return IC_C;
    return IC_PROGRAM;
}

static int new_win(int kind, const char *title) {
    for (int i = 0; i < MAXWIN; i++) if (!wins[i].used) {
        Win *w = &wins[i];
        w->used = 1; w->kind = kind; scpy(w->title, title, sizeof w->title);
        w->x = w->y = 0; w->w = w->h = 100; w->min = w->max = 0; w->n = 0; w->sel = 0;
        zord[nz++] = i;
        return i;
    }
    return -1;
}
static int find_group(const char *title) {
    for (int i = 0; i < MAXWIN; i++) if (wins[i].used && !is_app(&wins[i]) && seqi(wins[i].title, title)) return i;
    return -1;
}
static int add_group(const char *title) {
    int g = find_group(title);
    return g >= 0 ? g : new_win(K_GROUP, title);
}
static void add_item(int g, const char *cap, const char *cmd) {
    if (g < 0 || wins[g].n >= MAXITEMS) return;
    Item *it = &wins[g].items[wins[g].n++];
    scpy(it->cap, cap, sizeof it->cap); scpy(it->cmd, cmd, sizeof it->cmd); it->icon = icon_for(cmd);
}

/* /progman.ini: "[Group]" lines start groups, "Caption=command" lines add items. */
static void load_ini(void) {
    File *f = fs_find_abs("progman.ini");
    if (!f || f->isdir || !f->data) return;
    int g = -1; const char *p = f->data;
    while (*p) {
        char line[120]; int n = 0;
        while (*p && *p != '\n') { if (*p != '\r' && n < 119) line[n++] = *p; p++; }
        if (*p) p++;
        line[n] = 0;
        char *s = line; while (*s == ' ' || *s == '\t') s++;
        int len = slen(s); while (len && (s[len - 1] == ' ' || s[len - 1] == '\t')) s[--len] = 0;
        if (!*s || *s == ';') continue;
        if (*s == '[') { s++; for (int i = 0; s[i]; i++) if (s[i] == ']') s[i] = 0; g = add_group(s); continue; }
        char *eq = s; while (*eq && *eq != '=') eq++;
        if (!*eq) continue;
        *eq = 0; char *cmd = eq + 1;
        int cl = slen(s); while (cl && s[cl - 1] == ' ') s[--cl] = 0;
        while (*cmd == ' ') cmd++;
        if (*s && *cmd) add_item(g, s, cmd);
    }
}

/* ---- z-order ---- */
static void unlink_z(int i) {
    int k = 0;
    for (int j = 0; j < nz; j++) if (zord[j] != i) zord[k++] = zord[j];
    nz = k;
}
static void raise_win(int i) {
    unlink_z(i);
    int at = nz;
    if (!is_app(&wins[i])) for (int j = 0; j < nz; j++) if (is_app(&wins[zord[j]])) { at = j; break; }   /* groups stay below apps */
    for (int j = nz; j > at; j--) zord[j] = zord[j - 1];
    zord[at] = i; nz++;
    focus = i; dirty = 1;
}
static int active_win(void) {
    if (focus >= 0 && wins[focus].used && !wins[focus].min) return focus;
    for (int j = nz - 1; j >= 0; j--) if (!wins[zord[j]].min) return zord[j];
    return -1;
}

/* ---- window arrangement ---- */
static int any_min(void) { for (int i = 0; i < MAXWIN; i++) if (wins[i].used && wins[i].min) return 1; return 0; }

static void fit_group(Win *w) { w->max = 0; }
static void tile(void) {
    int vis[MAXWIN], n = 0;
    for (int j = 0; j < nz; j++) { Win *w = &wins[zord[j]]; if (!is_app(w) && !w->min) vis[n++] = zord[j]; }
    if (!n) return;
    for (int a = 0; a < n; a++) for (int b = a + 1; b < n; b++) if (vis[b] < vis[a]) { int t = vis[a]; vis[a] = vis[b]; vis[b] = t; }
    int cols = 1; while (cols * cols < n) cols++;
    int rows = (n + cols - 1) / cols, avail = GH - WSY - (any_min() ? ICH + 2 : 0);
    for (int k = 0; k < n; k++) {
        Win *w = &wins[vis[k]]; fit_group(w);
        int c = k % cols, r = k / cols;
        w->x = c * (GW / cols); w->y = WSY + r * (avail / rows);
        w->w = c == cols - 1 ? GW - w->x : GW / cols; w->h = r == rows - 1 ? WSY + avail - w->y : avail / rows;
    }
    dirty = 1;
}
static void cascade(void) {
    int k = 0;
    for (int j = 0; j < nz; j++) {
        Win *w = &wins[zord[j]];
        if (is_app(w) || w->min) continue;
        fit_group(w);
        w->x = 4 + k * 22; w->y = WSY + 4 + k * 22; w->w = 400; w->h = 220;
        if (w->y + w->h > GH) w->y = WSY + 4;
        k++;
    }
    dirty = 1;
}
static void maximise(Win *w, int on) {
    if (is_app(w)) return;
    if (on && !w->max) { w->rx = w->x; w->ry = w->y; w->rw = w->w; w->rh = w->h; w->x = 0; w->y = WSY; w->w = GW; w->h = GH - WSY; w->max = 1; }
    else if (!on && w->max) { w->x = w->rx; w->y = w->ry; w->w = w->rw; w->h = w->rh; w->max = 0; }
    dirty = 1;
}

/* ---- geometry helpers ---- */
static void client_rect(const Win *w, int *x, int *y, int *cw, int *ch) { *x = w->x + 4; *y = w->y + 22; *cw = w->w - 8; *ch = w->h - 26; }
static int in(int x, int y, int rx, int ry, int rw, int rh) { return x >= rx && y >= ry && x < rx + rw && y < ry + rh; }
static int group_cols(const Win *w) { int cw = w->w - 8, c = cw / IW; return c < 1 ? 1 : c; }

/* position of a minimised window's icon: packed left to right along the bottom (or by window slot) */
static void min_pos(int wi, int *x, int *y) {
    int rank = wi;
    if (auto_arrange) { rank = 0; for (int i = 0; i < wi; i++) if (wins[i].used && wins[i].min) rank++; }
    int per = GW / ICW;
    *x = (rank % per) * ICW; *y = GH - (rank / per + 1) * ICH - 2;
}
static int hit_min(int x, int y) {
    for (int i = MAXWIN - 1; i >= 0; i--) if (wins[i].used && wins[i].min) {
        int ix, iy; min_pos(i, &ix, &iy);
        if (in(x, y, ix, iy, ICW, ICH)) return i;
    }
    return -1;
}

enum { Z_NONE, Z_TITLE, Z_SYS, Z_MIN, Z_MAX, Z_CLIENT, Z_FRAME };
static int has_max(const Win *w) { return w->kind == K_GROUP; }
static int win_zone(const Win *w, int x, int y) {
    if (!in(x, y, w->x, w->y, w->w, w->h)) return Z_NONE;
    int tx = w->x + 4, ty = w->y + 4, tw = w->w - 8;
    if (in(x, y, tx, ty, 18, TITLE_H + 1)) return Z_SYS;
    if (has_max(w) && in(x, y, tx + tw - 18, ty, 18, TITLE_H + 1)) return Z_MAX;
    int mb = tx + tw - (w->kind == K_GROUP ? 36 : 18);
    if (in(x, y, mb, ty, 18, TITLE_H + 1)) return Z_MIN;
    if (in(x, y, tx, ty, tw, TITLE_H + 1)) return Z_TITLE;
    int cx, cy, cw, ch; client_rect(w, &cx, &cy, &cw, &ch);
    return in(x, y, cx, cy, cw, ch) ? Z_CLIENT : Z_FRAME;
}
static int hit_window(int x, int y, int *zone) {
    for (int j = nz - 1; j >= 0; j--) {
        Win *w = &wins[zord[j]];
        if (w->min) continue;
        int z = win_zone(w, x, y);
        if (z != Z_NONE) { *zone = z; return zord[j]; }
    }
    return -1;
}

/* ---- the clock (built in) ---- */
static int clk_h, clk_m, clk_s, clk_y, clk_mo, clk_d;
static void clock_refresh(void) {
    int h, m, s, y, mo, d;
    if (os_time(&y, &mo, &d, &h, &m, &s)) {
        if (s != clk_s || m != clk_m || h != clk_h) dirty = 1;
        clk_h = h; clk_m = m; clk_s = s; clk_y = y; clk_mo = mo; clk_d = d;
    }
}
static int sin60(int i) {                    /* sin(6 degrees * i) * 1000 */
    static const int q[16] = {0,105,208,309,407,500,588,669,743,809,866,914,951,978,995,1000};
    i = ((i % 60) + 60) % 60;
    int quad = i / 15, r = i % 15;
    switch (quad) { case 0: return q[r]; case 1: return q[15 - r]; case 2: return -q[r]; default: return -q[15 - r]; }
}
static void hand(int cx, int cy, int idx, int len, u32 col, int thick) {
    int x = cx + len * sin60(idx) / 1000, y = cy - len * sin60(idx + 15) / 1000;
    gfx_line(cx, cy, x, y, col);
    if (thick) { gfx_line(cx + 1, cy, x + 1, y, col); gfx_line(cx, cy + 1, x, y + 1, col); }
}
static void draw_clock(const Win *w) {
    int cx, cy, cw, ch; client_rect(w, &cx, &cy, &cw, &ch);
    gfx_rect(cx, cy, cw, ch, C_WHITE);
    int mx = cx + cw / 2, my = cy + 64;
    for (int i = 0; i < 60; i++) {
        int px = mx + 56 * sin60(i) / 1000, py = my - 56 * sin60(i + 15) / 1000;
        if (i % 15 == 0) gfx_rect(px - 1, py - 1, 3, 3, C_BLACK);
        else if (i % 5 == 0) gfx_rect(px, py, 2, 2, C_BLACK);
        else gfx_rect(px, py, 1, 1, C_DGRAY);
    }
    hand(mx, my, (clk_h % 12) * 5 + clk_m / 12, 30, C_BLACK, 1);
    hand(mx, my, clk_m, 44, C_BLACK, 1);
    hand(mx, my, clk_s, 50, C_RED, 0);
    gfx_rect(mx - 1, my - 1, 3, 3, C_BLACK);
    char t[16], d[16];
    two(t, clk_h); t[2] = ':'; two(t + 3, clk_m); t[5] = ':'; two(t + 6, clk_s); t[8] = 0;
    d[0] = (char)('0' + clk_y / 1000 % 10); d[1] = (char)('0' + clk_y / 100 % 10); two(d + 2, clk_y); d[4] = '-';
    two(d + 5, clk_mo); d[7] = '-'; two(d + 8, clk_d); d[10] = 0;
    gfx_sunken(cx + 12, cy + 128, cw - 24, 24, C_WHITE);
    gfx_text_bold(cx + (cw - gfx_text_w(t)) / 2, cy + 132, t, C_BLACK);
    gfx_text(cx + (cw - gfx_text_w(d)) / 2, cy + 142, d, C_DGRAY);
}

/* ---- the calculator (built in) ---- */
static char c_disp[32] = "0"; static int c_fresh = 1, c_have, c_err; static double c_acc, c_mem; static char c_op;
static const char *cb_lbl[4][6] = { {"MC","7","8","9","/","sqrt"}, {"MR","4","5","6","*","%"}, {"MS","1","2","3","-","1/x"}, {"M+","0","+/-",".","+","="} };
static const char  cb_key[4][6] = { {'a','7','8','9','/','q'},    {'b','4','5','6','*','%'},    {'c','1','2','3','-','r'},    {'d','0','n','.','+','='} };
static const char *ct_lbl[3] = { "Back", "CE", "C" };
static const char  ct_key[3] = { 'B', 'E', 'C' };
#define CALC_W 220
#define CALC_H 194

static double parse_num(const char *s) {
    int neg = 0; double v = 0, f = 0.1;
    if (*s == '-') { neg = 1; s++; }
    for (; *s >= '0' && *s <= '9'; s++) v = v * 10 + (*s - '0');
    if (*s == '.') for (s++; *s >= '0' && *s <= '9'; s++) { v += (*s - '0') * f; f /= 10; }
    return neg ? -v : v;
}
static void fmt_num(double v, char *out) {      /* up to 12 significant digits, trailing zeros trimmed */
    if (v != v || v >= 1e12 || v <= -1e12) { scpy(out, "Error", 32); c_err = 1; return; }
    int n = 0, neg = v < 0; if (neg) v = -v;
    int digs = 1; for (double t = v; t >= 10; t /= 10) digs++;
    int dec = 12 - digs; if (dec > 8) dec = 8;
    double sc = 1; for (int i = 0; i < dec; i++) sc *= 10;
    u64 all = (u64)(v * sc + 0.5), ip = all / (u64)sc, fp = all % (u64)sc;
    char tmp[24]; int t = 0;
    do { tmp[t++] = (char)('0' + ip % 10); ip /= 10; } while (ip);
    if (neg && all) out[n++] = '-';
    while (t) out[n++] = tmp[--t];
    if (dec > 0 && fp) {
        char fd[10];
        for (int i = dec - 1; i >= 0; i--) { fd[i] = (char)('0' + fp % 10); fp /= 10; }
        int last = dec; while (last > 0 && fd[last - 1] == '0') last--;
        out[n++] = '.'; for (int i = 0; i < last; i++) out[n++] = fd[i];
    }
    out[n] = 0;
}
static double my_sqrt(double v) { if (v <= 0) return 0; double x = v > 1 ? v : 1; for (int i = 0; i < 60; i++) x = (x + v / x) / 2; return x; }
static void calc_show(double v) { fmt_num(v, c_disp); }
static void calc_clear(void) { scpy(c_disp, "0", 32); c_fresh = 1; c_have = 0; c_err = 0; c_acc = 0; c_op = 0; }

static void calc_binop(char o) {
    double v = parse_num(c_disp);
    if (c_op && c_have) {
        switch (c_op) {
        case '+': c_acc += v; break;
        case '-': c_acc -= v; break;
        case '*': c_acc *= v; break;
        default:  if (v == 0) { c_err = 1; scpy(c_disp, "Error", 32); return; } c_acc /= v; break;
        }
        calc_show(c_acc);
    } else if (!c_op) c_acc = v;
    c_op = o == '=' ? 0 : o; c_have = 0; c_fresh = 1;
}
static void calc_key(int k) {
    if (c_err && k != 'C' && k != 'E') return;
    double v = parse_num(c_disp);
    int len = slen(c_disp);
    if (k >= '0' && k <= '9') {
        if (c_fresh) { c_disp[0] = 0; len = 0; c_fresh = 0; }
        if (len == 1 && c_disp[0] == '0') len = 0;
        if (len < 12) { c_disp[len] = (char)k; c_disp[len + 1] = 0; }
        c_have = 1;
    } else if (k == '.') {
        if (c_fresh) { scpy(c_disp, "0", 32); len = 1; c_fresh = 0; }
        int dot = 0; for (int i = 0; i < len; i++) if (c_disp[i] == '.') dot = 1;
        if (!dot && len < 12) { c_disp[len] = '.'; c_disp[len + 1] = 0; }
        c_have = 1;
    } else if (k == 'B') {
        if (!c_fresh) { if (len > 1) c_disp[len - 1] = 0; else scpy(c_disp, "0", 32); if (c_disp[0] == '-' && !c_disp[1]) scpy(c_disp, "0", 32); }
    } else if (k == 'E') { scpy(c_disp, "0", 32); c_fresh = 1; c_err = 0; c_have = 0; }
    else if (k == 'C') calc_clear();
    else if (k == '+' || k == '-' || k == '*' || k == '/' || k == '=') calc_binop((char)k);
    else if (k == 'n') { if (v != 0) { if (c_disp[0] == '-') { for (int i = 0; c_disp[i]; i++) c_disp[i] = c_disp[i + 1]; } else { for (int i = len + 1; i > 0; i--) c_disp[i] = c_disp[i - 1]; c_disp[0] = '-'; } } }
    else if (k == 'q') { if (v < 0) { c_err = 1; scpy(c_disp, "Error", 32); } else { calc_show(my_sqrt(v)); c_fresh = 1; c_have = 1; } }
    else if (k == 'r') { if (v == 0) { c_err = 1; scpy(c_disp, "Error", 32); } else { calc_show(1 / v); c_fresh = 1; c_have = 1; } }
    else if (k == '%') { calc_show(c_op ? c_acc * v / 100 : v / 100); c_fresh = 1; c_have = 1; }
    else if (k == 'a') c_mem = 0;
    else if (k == 'b') { calc_show(c_mem); c_fresh = 1; c_have = 1; }
    else if (k == 'c') c_mem = v;
    else if (k == 'd') c_mem += v;
    dirty = 1;
}

/* button rectangle (id 100.. = top row, 0..23 = grid), relative to the client origin */
static void calc_btn(int id, int *x, int *y, int *w, int *h) {
    if (id >= 100) { *x = 6 + (id - 100) * 68; *y = 40; *w = 64; *h = 20; return; }
    *x = 6 + (id % 6) * 34; *y = 64 + (id / 6) * 26; *w = 30; *h = 22;
}
static int calc_hit(const Win *w, int x, int y) {
    int cx, cy, cw, ch; client_rect(w, &cx, &cy, &cw, &ch);
    for (int id = 0; id < 24; id++) { int bx, by, bw, bh; calc_btn(id, &bx, &by, &bw, &bh); if (in(x, y, cx + bx, cy + by, bw, bh)) return id; }
    for (int id = 100; id < 103; id++) { int bx, by, bw, bh; calc_btn(id, &bx, &by, &bw, &bh); if (in(x, y, cx + bx, cy + by, bw, bh)) return id; }
    return -1;
}
static int calc_code(int id) { return id >= 100 ? ct_key[id - 100] : cb_key[id / 6][id % 6]; }

/* mouse press state (a button being held down on a control) */
enum { P_NONE, P_WINBTN, P_CALC, P_DLG };
static struct { int type, win, id; } press;
static int mx = GW / 2, my = GH / 2, mbtn;

static void draw_calc(const Win *w) {
    int cx, cy, cw, ch; client_rect(w, &cx, &cy, &cw, &ch);
    gfx_rect(cx, cy, cw, ch, C_GRAY);
    gfx_sunken(cx + 6, cy + 8, cw - 12, 26, C_WHITE);
    gfx_text_bold(cx + cw - 12 - gfx_text_w(c_disp) - 1, cy + 17, c_disp, C_BLACK);
    if (c_mem != 0) gfx_text_bold(cx + 11, cy + 17, "M", C_BLACK);
    for (int id = 0; id < 27; id++) {
        int k = id < 24 ? id : 100 + id - 24, bx, by, bw, bh; calc_btn(k, &bx, &by, &bw, &bh);
        int down = press.type == P_CALC && press.id == k && in(mx, my, cx + bx, cy + by, bw, bh);
        const char *lbl = k >= 100 ? ct_lbl[k - 100] : cb_lbl[k / 6][k % 6];
        int code = calc_code(k), digit = (code >= '0' && code <= '9') || code == '.' || code == 'n';
        gfx_button(cx + bx, cy + by, bw, bh, down);
        gfx_text_bold(cx + bx + (bw - gfx_text_w(lbl)) / 2 + down, cy + by + (bh - 7) / 2 + down, lbl, digit ? C_BLUE : C_RED);
    }
}

/* ---- drawing: windows ---- */
static void tri_down(int x, int y, int n) { for (int r = 0; r < n; r++) gfx_hline(x + r, y + r, 2 * (n - r) - 1, C_BLACK); }
static void tri_up(int x, int y, int n)   { for (int r = 0; r < n; r++) gfx_hline(x + n - 1 - r, y + r, 2 * r + 1, C_BLACK); }

static void sys_button(int bx, int by) {
    gfx_rect(bx, by, 17, 17, C_GRAY); gfx_bevel(bx, by, 17, 17, 1);
    gfx_rect(bx + 3, by + 7, 10, 4, C_WHITE); gfx_box(bx + 3, by + 7, 10, 4, C_BLACK);
    gfx_vline(bx + 17, by, 18, C_BLACK);
}
static void arrow_button(int bx, int by, int kind, int down) {   /* kind: 0 minimise, 1 maximise, 2 restore */
    gfx_vline(bx - 1, by, 18, C_BLACK);
    gfx_rect(bx, by, 17, 17, C_GRAY); gfx_bevel(bx, by, 17, 17, !down);
    int o = down;
    if (kind == 0) tri_down(bx + 5 + o, by + 6 + o, 4);
    else if (kind == 1) tri_up(bx + 5 + o, by + 6 + o, 4);
    else { tri_up(bx + 5 + o, by + 3 + o, 4); tri_down(bx + 5 + o, by + 9 + o, 4); }
}
static int btn_down(int wi, int zone) { return press.type == P_WINBTN && press.win == wi && press.id == zone && win_zone(&wins[wi], mx, my) == zone; }

/* frame + title bar common to every window */
static void draw_chrome(int wi, int active) {
    const Win *w = &wins[wi];
    gfx_rect(w->x, w->y, w->w, w->h, C_GRAY);
    gfx_box(w->x, w->y, w->w, w->h, C_BLACK);
    gfx_hline(w->x + 1, w->y + 1, w->w - 2, C_WHITE); gfx_vline(w->x + 1, w->y + 1, w->h - 2, C_WHITE);
    gfx_hline(w->x + 1, w->y + w->h - 2, w->w - 2, C_DGRAY); gfx_vline(w->x + w->w - 2, w->y + 1, w->h - 2, C_DGRAY);
    gfx_box(w->x + 3, w->y + 3, w->w - 6, w->h - 6, C_BLACK);
    int tx = w->x + 4, ty = w->y + 4, tw = w->w - 8;
    gfx_rect(tx, ty, tw, TITLE_H, active ? C_NAVY : C_WHITE);
    gfx_hline(tx, ty + TITLE_H, tw, C_BLACK);
    sys_button(tx, ty);
    int left = tx + 18, right = tx + tw;
    if (w->kind == K_GROUP) { arrow_button(tx + tw - 18, ty, w->max ? 2 : 1, btn_down(wi, Z_MAX)); right -= 19; arrow_button(tx + tw - 36, ty, 0, btn_down(wi, Z_MIN)); right -= 18; }
    else arrow_button(tx + tw - 18, ty, 0, btn_down(wi, Z_MIN)), right -= 19;
    int avail = right - left, tl = slen(w->title) * 6 + 1;
    if (tl > avail) tl = avail;
    gfx_text_clip(left + (avail - tl) / 2, ty + 5, avail, w->title, active ? C_WHITE : C_BLACK);
    gfx_text_clip(left + (avail - tl) / 2 + 1, ty + 5, avail, w->title, active ? C_WHITE : C_BLACK);
}

/* word-wrap a caption into at most two centred lines of `maxc` characters */
static int wrap2(const char *s, int maxc, char out[2][32]) {
    int n = 0, len = 0; out[0][0] = out[1][0] = 0;
    while (*s) {
        int wl = 0; while (s[wl] && s[wl] != ' ') wl++;
        int need = len ? len + 1 + wl : wl;
        if (need > maxc && len && n == 0) { n = 1; len = 0; continue; }
        if (len) out[n][len++] = ' ';
        for (int i = 0; i < wl && len < 30; i++) out[n][len++] = s[i];
        out[n][len] = 0;
        s += wl; while (*s == ' ') s++;
    }
    return n + 1;
}
static void caption(int cx, int y, int cellw, const char *text, int sel, u32 selbg) {
    char ln[2][32]; int nl = wrap2(text, (cellw - 8) / 6, ln);
    for (int i = 0; i < nl; i++) {
        int tw = slen(ln[i]) * 6, tx = cx + (cellw - tw) / 2, ty = y + i * 10;
        if (sel) gfx_rect(tx - 2, ty - 1, tw + 3, 9, selbg);
        gfx_text_clip(tx, ty, cellw, ln[i], sel ? C_WHITE : C_BLACK);
    }
}
static void draw_group(int wi, int active) {
    const Win *w = &wins[wi];
    int cx, cy, cw, ch; client_rect(w, &cx, &cy, &cw, &ch);
    gfx_rect(cx, cy, cw, ch, C_WHITE);
    int cols = group_cols(w);
    for (int i = 0; i < w->n; i++) {
        int ix = cx + (i % cols) * IW, iy = cy + (i / cols) * IH + 2;
        if (iy + IH > cy + ch + 2 || ix + IW > cx + cw) continue;
        gfx_icon(w->items[i].icon, ix + (IW - 32) / 2, iy + 3);
        caption(ix, iy + 38, IW, w->items[i].cap, active && i == w->sel, C_NAVY);
    }
}
static void draw_min_icons(void) {
    for (int i = 0; i < MAXWIN; i++) if (wins[i].used && wins[i].min) {
        int x, y; min_pos(i, &x, &y);
        gfx_icon(wins[i].kind == K_GROUP ? IC_GROUP : wins[i].kind == K_CLOCK ? IC_CLOCK : IC_CALC, x + (ICW - 32) / 2, y + 2);
        caption(x, y + 37, ICW, wins[i].title, i == min_sel, C_NAVY);
    }
}

/* ---- menus ---- */
typedef struct { char label[28]; char key[10]; int id; char hot; int flags; } MItem;   /* flags: 1 separator, 2 checked, 4 disabled */
static MItem mi_[16]; static int nmi;
static int menu_open = -1, menu_sel, sys_win = -1;      /* menu_open: 0..3 menu bar, 9 = a window's system menu */
static const char *bar_name[4] = { "File", "Options", "Window", "Help" };
static const char  bar_hot[4]  = { 'f', 'o', 'w', 'h' };
enum { ID_OPEN = 1, ID_RUN, ID_EXIT, ID_AUTO, ID_CASCADE, ID_TILE, ID_ABOUT, ID_SYS_RESTORE, ID_SYS_MIN, ID_SYS_MAX, ID_SYS_CLOSE, ID_WIN = 100 };

static int bar_x(int m) { int x = 0; for (int i = 0; i < m; i++) x += slen(bar_name[i]) * 6 + 16; return x; }
static int bar_hit(int x, int y) {
    if (y < 18 || y >= 35) return -1;
    for (int m = 0; m < 4; m++) if (x >= bar_x(m) && x < bar_x(m) + slen(bar_name[m]) * 6 + 16) return m;
    return -1;
}
static void mi_add(const char *label, const char *key, int id, char hot, int flags) {
    MItem *m = &mi_[nmi++]; scpy(m->label, label, sizeof m->label); scpy(m->key, key, sizeof m->key); m->id = id; m->hot = hot; m->flags = flags;
}
static int open_target_ok(void) { int a = active_win(); return a >= 0 && !is_app(&wins[a]) && wins[a].n > 0; }
static void menu_build(int m) {
    nmi = 0;
    if (m == 0) {
        mi_add("Open", "Enter", ID_OPEN, 'o', open_target_ok() ? 0 : 4);
        mi_add("Run...", "", ID_RUN, 'r', 0);
        mi_add("", "", 0, 0, 1);
        mi_add("Exit Nova...", "", ID_EXIT, 'x', 0);
    } else if (m == 1) {
        mi_add("Auto Arrange", "", ID_AUTO, 'a', auto_arrange ? 2 : 0);
    } else if (m == 2) {
        mi_add("Cascade", "", ID_CASCADE, 'c', 0);
        mi_add("Tile", "", ID_TILE, 't', 0);
        mi_add("", "", 0, 0, 1);
        int a = active_win(), k = 0;
        for (int i = 0; i < MAXWIN; i++) if (wins[i].used && !is_app(&wins[i]) && k < 9) {
            char l[28]; l[0] = (char)('1' + k); l[1] = ' '; scpy(l + 2, wins[i].title, 24);
            mi_add(l, "", ID_WIN + i, (char)('1' + k), i == a ? 2 : 0); k++;
        }
    } else if (m == 3) {
        mi_add("About Program Manager...", "", ID_ABOUT, 'a', 0);
    } else {
        Win *w = &wins[sys_win];
        mi_add("Restore", "", ID_SYS_RESTORE, 'r', w->min || w->max ? 0 : 4);
        mi_add("Minimize", "", ID_SYS_MIN, 'n', 0);
        mi_add("Maximize", "", ID_SYS_MAX, 'x', has_max(w) && !w->max ? 0 : 4);
        mi_add("", "", 0, 0, 1);
        mi_add("Close", "", ID_SYS_CLOSE, 'c', 0);
    }
}
#define MI_H 14
static int mi_h(int i) { return mi_[i].flags & 1 ? 8 : MI_H; }
static void popup_rect(int *x, int *y, int *w, int *h) {
    int lw = 0, kw = 0;
    for (int i = 0; i < nmi; i++) { int a = slen(mi_[i].label) * 6, b = slen(mi_[i].key) * 6; if (a > lw) lw = a; if (b > kw) kw = b; }
    *w = 22 + lw + (kw ? kw + 18 : 8);
    *h = 4; for (int i = 0; i < nmi; i++) *h += mi_h(i);
    if (menu_open == 9) { *x = wins[sys_win].x + 4; *y = wins[sys_win].y + 22; }
    else { *x = bar_x(menu_open); *y = 35; }
    if (*x + *w > GW) *x = GW - *w;
}
static int popup_hit(int x, int y) {          /* item index under the point, -1 if none / separator */
    int px, py, pw, ph; popup_rect(&px, &py, &pw, &ph);
    if (!in(x, y, px, py, pw, ph)) return -2;
    int yy = py + 2;
    for (int i = 0; i < nmi; i++) { if (y >= yy && y < yy + mi_h(i)) return mi_[i].flags & 5 ? -1 : i; yy += mi_h(i); }
    return -1;
}
static void menu_start(int m) {
    menu_open = m; menu_build(m); menu_sel = -1;
    for (int i = 0; i < nmi; i++) if (!(mi_[i].flags & 5)) { menu_sel = i; break; }
    dirty = 1;
}
static void menu_close(void) { menu_open = -1; dirty = 1; }
static void menu_move(int dir) {
    if (menu_sel < 0) return;
    for (int k = 1; k <= nmi; k++) {
        int j = ((menu_sel + dir * k) % nmi + nmi) % nmi;
        if (!(mi_[j].flags & 5)) { menu_sel = j; break; }
    }
    dirty = 1;
}
static void draw_menubar(int progman_active) {
    gfx_rect(0, 0, GW, TITLE_H, progman_active ? C_NAVY : C_WHITE);
    gfx_hline(0, TITLE_H, GW, C_BLACK);
    sys_button(0, 0);
    gfx_text_bold((GW - 14 * 6) / 2, 5, "Program Manager", progman_active ? C_WHITE : C_BLACK);
    arrow_button(GW - 18, 0, 0, 0); arrow_button(GW - 36, 0, 2, 0);
    gfx_rect(0, 18, GW, 17, C_WHITE); gfx_hline(0, 35, GW, C_BLACK);
    for (int m = 0; m < 4; m++) {
        int x = bar_x(m), w = slen(bar_name[m]) * 6 + 16, on = menu_open == m;
        if (on) gfx_rect(x, 18, w, 17, C_NAVY);
        gfx_text(x + 8, 23, bar_name[m], on ? C_WHITE : C_BLACK);
        gfx_hline(x + 8, 31, 5, on ? C_WHITE : C_BLACK);               /* underline the hot letter (always the first) */
    }
}
static void draw_popup(void) {
    int px, py, pw, ph; popup_rect(&px, &py, &pw, &ph);
    gfx_rect(px, py, pw, ph, C_WHITE); gfx_box(px, py, pw, ph, C_BLACK);
    int y = py + 2;
    for (int i = 0; i < nmi; i++) {
        MItem *m = &mi_[i];
        if (m->flags & 1) { gfx_hline(px + 1, y + 3, pw - 2, C_BLACK); y += 8; continue; }
        int sel = i == menu_sel, dis = m->flags & 4;
        u32 fg = sel ? C_WHITE : dis ? C_DGRAY : C_BLACK;
        if (sel) gfx_rect(px + 1, y, pw - 2, MI_H, C_NAVY);
        if (m->flags & 2) { gfx_line(px + 6, y + 7, px + 8, y + 9, fg); gfx_line(px + 8, y + 9, px + 12, y + 4, fg); gfx_line(px + 6, y + 6, px + 8, y + 8, fg); gfx_line(px + 8, y + 8, px + 12, y + 3, fg); }
        gfx_text(px + 18, y + 4, m->label, fg);
        for (int k = 0; m->label[k]; k++) if (m->hot && lc(m->label[k]) == m->hot) { gfx_hline(px + 18 + k * 6, y + 12, 5, fg); break; }   /* underline the accelerator */
        gfx_text(px + pw - 8 - slen(m->key) * 6, y + 4, m->key, fg);
        y += MI_H;
    }
}

/* ---- dialogs ---- */
enum { D_NONE, D_RUN, D_ABOUT, D_EXIT };
static int dlg, dlg_len; static char dlg_text[72];
static const int dlg_w[] = { 0, 312, 296, 288 }, dlg_h[] = { 0, 112, 142, 104 };
static void dlg_rect(int *x, int *y, int *w, int *h) { *w = dlg_w[dlg]; *h = dlg_h[dlg]; *x = (GW - *w) / 2; *y = (GH - *h) / 2 - 20; }
static int dlg_nbtn(void) { return dlg == D_ABOUT ? 1 : 2; }
static void dlg_btn(int i, int *x, int *y, int *w, int *h) {
    int dx, dy, dw, dh; dlg_rect(&dx, &dy, &dw, &dh);
    *w = 68; *h = 22; *y = dy + dh - 34;
    *x = dlg_nbtn() == 1 ? dx + (dw - 68) / 2 : dx + dw / 2 - 74 + i * 80;
}
static int dlg_hit(int x, int y) { for (int i = 0; i < dlg_nbtn(); i++) { int bx, by, bw, bh; dlg_btn(i, &bx, &by, &bw, &bh); if (in(x, y, bx, by, bw, bh)) return i; } return -1; }
static void open_dialog(int d) { dlg = d; if (d == D_RUN) { dlg_text[0] = 0; dlg_len = 0; } menu_open = -1; press.type = P_NONE; dirty = 1; }

static void draw_dialog(void) {
    int x, y, w, h; dlg_rect(&x, &y, &w, &h);
    gfx_rect(x, y, w, h, C_GRAY); gfx_box(x, y, w, h, C_BLACK);
    gfx_hline(x + 1, y + 1, w - 2, C_WHITE); gfx_vline(x + 1, y + 1, h - 2, C_WHITE);
    gfx_hline(x + 1, y + h - 2, w - 2, C_DGRAY); gfx_vline(x + w - 2, y + 1, h - 2, C_DGRAY);
    gfx_box(x + 3, y + 3, w - 6, h - 6, C_BLACK);
    gfx_rect(x + 4, y + 4, w - 8, TITLE_H, C_NAVY); gfx_hline(x + 4, y + 4 + TITLE_H, w - 8, C_BLACK);
    sys_button(x + 4, y + 4);
    const char *title = dlg == D_RUN ? "Run" : dlg == D_ABOUT ? "About Program Manager" : "Exit Nova";
    gfx_text_bold(x + 22 + (w - 26 - slen(title) * 6) / 2, y + 9, title, C_WHITE);
    int ty = y + 30;
    if (dlg == D_RUN) {
        gfx_text(x + 14, ty, "Command Line:", C_BLACK);
        gfx_sunken(x + 14, ty + 12, w - 28, 18, C_WHITE);
        int maxc = (w - 28 - 8) / 6, off = dlg_len > maxc ? dlg_len - maxc : 0;
        gfx_text_clip(x + 18, ty + 17, w - 36, dlg_text + off, C_BLACK);
        if ((os_ms() / 500) & 1) gfx_vline(x + 18 + (dlg_len - off) * 6, ty + 15, 10, C_BLACK);
    } else if (dlg == D_ABOUT) {
        gfx_icon(IC_GROUP, x + 18, ty + 4);
        gfx_text_bold(x + 66, ty + 2, "Program Manager", C_BLACK);
        gfx_text(x + 66, ty + 18, "Nova Desktop for ARM64", C_BLACK);
        gfx_text(x + 66, ty + 30, "Version 0.5", C_BLACK);
        gfx_text(x + 66, ty + 42, "Windows 3.11 style", C_DGRAY);
        gfx_hline(x + 14, ty + 58, w - 28, C_DGRAY); gfx_hline(x + 14, ty + 59, w - 28, C_WHITE);
    } else {
        gfx_icon(IC_HELP, x + 18, ty + 4);
        gfx_text(x + 64, ty + 8, "This will end your Nova desktop", C_BLACK);
        gfx_text(x + 64, ty + 20, "session and return to the prompt.", C_BLACK);
    }
    for (int i = 0; i < dlg_nbtn(); i++) {
        int bx, by, bw, bh; dlg_btn(i, &bx, &by, &bw, &bh);
        int down = press.type == P_DLG && press.id == i && dlg_hit(mx, my) == i;
        const char *l = i == 0 ? "OK" : "Cancel";
        if (i == 0) gfx_box(bx - 1, by - 1, bw + 2, bh + 2, C_BLACK);           /* default button */
        gfx_button(bx, by, bw, bh, down);
        gfx_text_bold(bx + (bw - slen(l) * 6) / 2 + down, by + 8 + down, l, C_BLACK);
    }
}

/* ---- launching ---- */
static int gfx_ok = 1;
static void reset_input(void) { press.type = P_NONE; mbtn = 0; menu_open = -1; dirty = 1; }

/* Leave graphics, run a text-mode / native program on the console, wait for a key, come back. */
static void run_external(const char *cmd) {
    int w, h;
    os_gfx_close();
    dos_exec(cmd);
    if (!starts(cmd, "command")) {                         /* a nested prompt has already had its say */
        puts_("\nPress any key to return to the desktop...");
        u16 sc; os_readkey(&sc);
    }
    gfx_ok = os_gfx_open(&w, &h);
    if (!gfx_ok) quit = 1;
    reset_input();
}

static int open_app(int kind) {
    for (int i = 0; i < MAXWIN; i++) if (wins[i].used && wins[i].kind == kind) { wins[i].min = 0; raise_win(i); return i; }
    int i = new_win(kind, kind == K_CLOCK ? "Clock" : "Calculator");
    if (i < 0) return -1;
    Win *w = &wins[i];
    w->w = kind == K_CLOCK ? 172 : CALC_W; w->h = kind == K_CLOCK ? 188 : CALC_H;
    w->x = kind == K_CLOCK ? 420 : 200; w->y = kind == K_CLOCK ? 60 : 80;
    raise_win(i);
    return i;
}
static void close_win(int i) {
    Win *w = &wins[i];
    if (is_app(w)) { w->used = 0; unlink_z(i); }
    else w->min = 1;                                    /* closing a group iconises it */
    if (min_sel == i) min_sel = -1;
    dirty = 1;
}
static void restore_win(int i) { wins[i].min = 0; raise_win(i); if (min_sel == i) min_sel = -1; }

static void run_command(const char *cmd) {
    while (*cmd == ' ') cmd++;
    if (!*cmd) return;
    if (seqi(cmd, "@clock") || seqi(cmd, "clock")) { open_app(K_CLOCK); return; }
    if (seqi(cmd, "@calc") || seqi(cmd, "calc") || seqi(cmd, "calculator")) { open_app(K_CALC); return; }
    if (seqi(cmd, "@run")) { open_dialog(D_RUN); return; }
    run_external(cmd);
}
static void launch_selected(void) {
    int a = active_win();
    if (a >= 0 && !is_app(&wins[a]) && wins[a].sel < wins[a].n) run_command(wins[a].items[wins[a].sel].cmd);
}

static void menu_do(int id) {
    menu_close();
    if (id >= ID_WIN) { restore_win(id - ID_WIN); return; }
    switch (id) {
    case ID_OPEN: launch_selected(); break;
    case ID_RUN: open_dialog(D_RUN); break;
    case ID_EXIT: open_dialog(D_EXIT); break;
    case ID_AUTO: auto_arrange = !auto_arrange; dirty = 1; break;
    case ID_CASCADE: cascade(); break;
    case ID_TILE: tile(); break;
    case ID_ABOUT: open_dialog(D_ABOUT); break;
    case ID_SYS_RESTORE: if (wins[sys_win].min) restore_win(sys_win); else maximise(&wins[sys_win], 0); break;
    case ID_SYS_MIN: wins[sys_win].min = 1; dirty = 1; break;
    case ID_SYS_MAX: maximise(&wins[sys_win], 1); break;
    case ID_SYS_CLOSE: close_win(sys_win); break;
    }
}
static void dialog_ok(void) {
    int d = dlg; dlg = D_NONE; dirty = 1;
    if (d == D_EXIT) quit = 1;
    else if (d == D_RUN) run_command(dlg_text);
}
static void dialog_cancel(void) { dlg = D_NONE; dirty = 1; }

/* ---- drawing: the whole desktop ---- */
static void draw_all(void) {
    int a = active_win();
    int pm_active = a < 0 || !is_app(&wins[a]);
    gfx_clear(C_WHITE);
    draw_menubar(pm_active);
    draw_min_icons();
    for (int j = 0; j < nz; j++) {
        int i = zord[j]; Win *w = &wins[i];
        if (w->min) continue;
        int act = i == a;
        draw_chrome(i, act);
        if (w->kind == K_GROUP) draw_group(i, act); else if (w->kind == K_CLOCK) draw_clock(w); else draw_calc(w);
    }
    if (menu_open >= 0) draw_popup();
    if (dlg) draw_dialog();
    gfx_cursor(mx, my);
}

/* ---- input ---- */
static u32 dc_t; static int dc_x, dc_y, dc_id = -1;
static int is_double(int id, int x, int y) {      /* a second click on the same thing, close in time and place */
    u32 now = os_ms();
    int dx = x > dc_x ? x - dc_x : dc_x - x, dy = y > dc_y ? y - dc_y : dc_y - y;
    int dbl = id == dc_id && now - dc_t < 400 && dx < 4 && dy < 4;
    dc_id = dbl ? -1 : id; dc_t = now; dc_x = x; dc_y = y;
    return dbl;
}

static struct { int win, dx, dy; } drag = { -1, 0, 0 };

static void click_group(int wi, int x, int y) {
    Win *w = &wins[wi]; int cx, cy, cw, ch; client_rect(w, &cx, &cy, &cw, &ch);
    int cols = group_cols(w), col = (x - cx) / IW, row = (y - cy - 2) / IH;
    int i = row * cols + col;
    if (y - cy < 2 || col >= cols || i < 0 || i >= w->n) return;
    w->sel = i; dirty = 1;
    if (is_double(1000 + wi * 32 + i, x, y)) run_command(w->items[i].cmd);
}

static void on_press(int x, int y) {
    if (dlg) { int b = dlg_hit(x, y); if (b >= 0) { press.type = P_DLG; press.id = b; dirty = 1; } return; }
    if (menu_open >= 0) {
        int it = popup_hit(x, y);
        if (it >= 0) menu_do(mi_[it].id);
        else if (it == -1) { }
        else { int m = bar_hit(x, y); if (m >= 0 && m != menu_open && menu_open < 9) menu_start(m); else menu_close(); }
        return;
    }
    int m = bar_hit(x, y);
    if (m >= 0) { menu_start(m); return; }
    if (y < WSY) return;
    int zone, wi = hit_window(x, y, &zone);
    if (wi >= 0) {
        Win *w = &wins[wi];
        raise_win(wi); min_sel = -1;
        if (zone == Z_TITLE) {
            if (has_max(w) && is_double(2000 + wi, x, y)) maximise(w, !w->max);
            else if (!w->max) { drag.win = wi; drag.dx = x - w->x; drag.dy = y - w->y; }
        } else if (zone == Z_SYS) {
            if (is_double(3000 + wi, x, y)) close_win(wi); else { sys_win = wi; menu_start(9); }
        } else if (zone == Z_MIN || zone == Z_MAX) { press.type = P_WINBTN; press.win = wi; press.id = zone; }
        else if (zone == Z_CLIENT) {
            if (w->kind == K_GROUP) click_group(wi, x, y);
            else if (w->kind == K_CALC) { int id = calc_hit(w, x, y); if (id >= 0) { press.type = P_CALC; press.win = wi; press.id = id; } }
        }
        dirty = 1;
        return;
    }
    int mi = hit_min(x, y);
    if (mi >= 0) { min_sel = mi; dirty = 1; if (is_double(4000 + mi, x, y)) restore_win(mi); }
    else if (min_sel >= 0) { min_sel = -1; dirty = 1; }
}
static void on_release(int x, int y) {
    drag.win = -1;
    int t = press.type, pw = press.win, pid = press.id; press.type = P_NONE; dirty = 1;
    if (t == P_WINBTN) {
        Win *w = &wins[pw];
        if (win_zone(w, x, y) == pid) { if (pid == Z_MIN) { w->min = 1; } else maximise(w, !w->max); }
    } else if (t == P_CALC) {
        Win *w = &wins[pw];
        if (w->used && w->kind == K_CALC && calc_hit(w, x, y) == pid) calc_key(calc_code(pid));
    } else if (t == P_DLG) {
        if (dlg_hit(x, y) == pid) { if (pid == 0) dialog_ok(); else dialog_cancel(); }
    }
}
static void on_move(int x, int y) {
    if (drag.win >= 0) {
        Win *w = &wins[drag.win];
        int nx = x - drag.dx, ny = y - drag.dy, miny = is_app(w) ? 0 : WSY;
        if (nx > GW - w->w) nx = GW - w->w;
        if (ny > GH - w->h) ny = GH - w->h;
        if (nx < 0) nx = 0;
        if (ny < miny) ny = miny;
        w->x = nx; w->y = ny;
    }
    if (menu_open >= 0) {
        int it = popup_hit(x, y);
        if (it >= 0) menu_sel = it;
        else if (menu_open < 9) { int m = bar_hit(x, y); if (m >= 0 && m != menu_open) menu_start(m); }
    }
}
static void on_pointer(int x, int y, int b) {
    int old = mbtn;
    mx = x; my = y; mbtn = b; dirty = 1;
    on_move(x, y);
    if ((b & 1) && !(old & 1)) on_press(x, y);
    else if (!(b & 1) && (old & 1)) on_release(x, y);
}

/* Tab: next group window (restoring it if minimised) */
static void cycle(int dir) {
    int cur = active_win(); if (cur < 0 || is_app(&wins[cur])) { cur = -1; for (int j = nz - 1; j >= 0; j--) if (!is_app(&wins[zord[j]]) && !wins[zord[j]].min) { cur = zord[j]; break; } }
    if (cur < 0) cur = dir > 0 ? MAXWIN - 1 : 0;
    for (int k = 1; k <= MAXWIN; k++) {
        int i = ((cur + dir * k) % MAXWIN + MAXWIN) % MAXWIN;
        if (wins[i].used && !is_app(&wins[i])) { restore_win(i); return; }
    }
}
static void move_sel(Win *w, int d) {
    int s = w->sel + d;
    if (s < 0 || s >= w->n) return;
    w->sel = s; dirty = 1;
}

static void key_menu(u16 sc, CHAR16 c) {
    if (sc == 0x17 || sc == 20) { menu_close(); return; }
    if (sc == 2) menu_move(1);
    else if (sc == 1) menu_move(-1);
    else if ((sc == 3 || sc == 4) && menu_open < 9) menu_start((menu_open + (sc == 3 ? 1 : 3)) % 4);
    else if (c == 13 || c == 10) { if (menu_sel >= 0) menu_do(mi_[menu_sel].id); else menu_close(); }
    else if (c >= 32) {
        for (int i = 0; i < nmi; i++) if (!(mi_[i].flags & 5) && mi_[i].hot == lc((char)c)) { menu_do(mi_[i].id); return; }
        if (menu_open < 9) for (int m = 0; m < 4; m++) if (bar_hot[m] == lc((char)c)) { menu_start(m); return; }
    }
    dirty = 1;
}
static void key_dialog(u16 sc, CHAR16 c) {
    if (sc == 0x17) { dialog_cancel(); return; }
    if (c == 13 || c == 10) { dialog_ok(); return; }
    if (dlg == D_RUN) {
        if (c == 8) { if (dlg_len) dlg_text[--dlg_len] = 0; }
        else if (c >= 32 && c < 127 && dlg_len < (int)sizeof dlg_text - 1) { dlg_text[dlg_len++] = (char)c; dlg_text[dlg_len] = 0; }
    }
    dirty = 1;
}
static void key_calc(u16 sc, CHAR16 c) {
    int k = 0;
    if (sc == 0x17) k = 'C'; else if (sc == 8) k = 'E';
    else if (c == 8) k = 'B';
    else if (c == 13) k = '=';
    else if ((c >= '0' && c <= '9') || c == '+' || c == '-' || c == '*' || c == '/' || c == '=' || c == '%' || c == '.') k = c;
    else if (c == ',') k = '.';
    else if (c == 'c' || c == 'C') k = 'C';
    else if (c == 'q' || c == 'Q') k = 'q';
    else if (c == 'r' || c == 'R') k = 'r';
    else if (c == 'n' || c == 'N') k = 'n';
    if (k) calc_key(k);
}
static void on_key(u16 sc, CHAR16 c) {
    if (dlg) { key_dialog(sc, c); return; }
    if (menu_open >= 0) { key_menu(sc, c); return; }
    if (sc == 20) { menu_start(0); return; }                                  /* F10 */
    int a = active_win();
    if (sc == 19 && a >= 0) { sys_win = a; menu_start(9); return; }           /* F9: system menu of the active window */
    if (c == 9 || sc == 10) { cycle(1); return; }                             /* Tab / PgDn */
    if (sc == 9) { cycle(-1); return; }                                       /* PgUp (Shift-Tab cannot be told from Tab in UEFI) */
    if (a < 0) return;
    Win *w = &wins[a];
    if (w->kind == K_CALC) { key_calc(sc, c); return; }
    if (w->kind == K_CLOCK) { if (sc == 0x17) close_win(a); return; }
    if (c == 13) { launch_selected(); return; }
    if (sc == 3) move_sel(w, 1); else if (sc == 4) move_sel(w, -1);
    else if (sc == 2) move_sel(w, group_cols(w)); else if (sc == 1) move_sel(w, -group_cols(w));
    else if (sc == 5) { w->sel = 0; dirty = 1; } else if (sc == 6 && w->n) { w->sel = w->n - 1; dirty = 1; }
}

/* ---- main loop ---- */
static void defaults(void) {
    int g;
    g = add_group("Main");
    add_item(g, "File Manager", "nc"); add_item(g, "Command Prompt", "command");
    add_item(g, "Text Editor", "edit notes.txt"); add_item(g, "Run...", "@run");
    g = add_group("Accessories");
    add_item(g, "Clock", "@clock"); add_item(g, "Calculator", "@calc");
    g = add_group("Games");
    add_item(g, "Doom", "apps/doom"); add_item(g, "Primes", "run primes.c"); add_item(g, "Fibonacci", "run fib.c");
    add_item(g, "Minesweeper", "apps/winmine");
    g = add_group("Applications");
    add_item(g, "Hello (native)", "apps/hello first second"); add_item(g, "C Hello", "run hello.c"); add_item(g, "Structs demo", "run structs.c");
}

static void desktop_reset(void) {
    for (int i = 0; i < MAXWIN; i++) wins[i].used = 0;
    nz = 0; menu_open = -1; dlg = D_NONE; min_sel = -1; quit = 0; press.type = P_NONE; drag.win = -1; dc_id = -1; mbtn = 0;
    calc_clear(); c_mem = 0;
    defaults();
    load_ini();
    tile();
    /* Main in front, as in a fresh Windows 3.1 */
    raise_win(0);
    clock_refresh();
    dirty = 1;
}

static void tick(void) {
    static u32 last_clock, last_blink;
    u32 now = os_ms();
    if (now - last_clock >= 200) {
        last_clock = now;
        for (int i = 0; i < MAXWIN; i++) if (wins[i].used && wins[i].kind == K_CLOCK) { clock_refresh(); break; }
    }
    if (dlg == D_RUN && ((now / 500) & 1) != ((last_blink / 500) & 1)) dirty = 1;
    last_blink = now;
}

static void gui_loop(void) {
    while (!quit) {
        int x, y, b; u16 sc; CHAR16 c;
        if (dirty) { dirty = 0; draw_all(); os_gfx_present(gfx_fb, GW, GH); }
        if (os_pointer(&x, &y, &b, GW, GH)) on_pointer(x, y, b);
        while (os_key_poll(&sc, &c)) on_key(sc, c);
        tick();
        if (!dirty) os_sleep(10);
    }
}

static void cmd_gui(const char *args) {
    (void)args;
    int w, h;
    if (!os_gfx_open(&w, &h)) { puts_("gui: no graphics output on this machine\n"); return; }
    desktop_reset();
    gui_loop();
    os_gfx_close();
}

void gui_init(void) {
    static const Command cmds[] = {
        { "gui", "System", "gui", "open the Program Manager desktop (mouse + keyboard)", cmd_gui },
        { 0 }
    };
    cmd_register_all(cmds);
}
