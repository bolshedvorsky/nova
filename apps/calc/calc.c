/* calc.efi: the Calculator, a client of the GUI service. Mouse buttons and keyboard; memory keys; 12 digits. */
#include <stdio.h>
#include <string.h>
#include "gfx.h"
#include "guicli.h"

#define CW 212                       /* client area: the classic 220x194 window minus its frame */
#define CH 168

static char c_disp[32] = "0"; static int c_fresh = 1, c_have, c_err; static double c_acc, c_mem; static char c_op;
static const char *cb_lbl[4][6] = { {"MC","7","8","9","/","sqrt"}, {"MR","4","5","6","*","%"}, {"MS","1","2","3","-","1/x"}, {"M+","0","+/-",".","+","="} };
static const char  cb_key[4][6] = { {'a','7','8','9','/','q'},    {'b','4','5','6','*','%'},    {'c','1','2','3','-','r'},    {'d','0','n','.','+','='} };
static const char *ct_lbl[3] = { "Back", "CE", "C" };
static const char  ct_key[3] = { 'B', 'E', 'C' };

static int  slen(const char *s) { int n = 0; while (s[n]) n++; return n; }
static void scpy(char *d, const char *s, int max) { int i = 0; for (; s[i] && i < max - 1; i++) d[i] = s[i]; d[i] = 0; }
static int  in(int x, int y, int rx, int ry, int rw, int rh) { return x >= rx && y >= ry && x < rx + rw && y < ry + rh; }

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
}

/* button rectangle (id 100.. = top row, 0..23 = grid), relative to the client origin */
static void calc_btn(int id, int *x, int *y, int *w, int *h) {
    if (id >= 100) { *x = 6 + (id - 100) * 68; *y = 40; *w = 64; *h = 20; return; }
    *x = 6 + (id % 6) * 34; *y = 64 + (id / 6) * 26; *w = 30; *h = 22;
}
static int calc_hit(int x, int y) {
    for (int id = 0; id < 24; id++) { int bx, by, bw, bh; calc_btn(id, &bx, &by, &bw, &bh); if (in(x, y, bx, by, bw, bh)) return id; }
    for (int id = 100; id < 103; id++) { int bx, by, bw, bh; calc_btn(id, &bx, &by, &bw, &bh); if (in(x, y, bx, by, bw, bh)) return id; }
    return -1;
}
static int calc_code(int id) { return id >= 100 ? ct_key[id - 100] : cb_key[id / 6][id % 6]; }

static int pressed = -1, mx, my;      /* the button held down with the mouse, and the pointer position */

static void draw(const NovaGuiSurface *sf) {
    gfx_target(sf->pixels, sf->width, sf->height, sf->stride);
    int cw = sf->width;
    gfx_rect(0, 0, cw, sf->height, C_GRAY);
    gfx_sunken(6, 8, cw - 12, 26, C_WHITE);
    gfx_text_bold(cw - 12 - gfx_text_w(c_disp) - 1, 17, c_disp, C_BLACK);
    if (c_mem != 0) gfx_text_bold(11, 17, "M", C_BLACK);
    for (int id = 0; id < 27; id++) {
        int k = id < 24 ? id : 100 + id - 24, bx, by, bw, bh; calc_btn(k, &bx, &by, &bw, &bh);
        int down = pressed == k && in(mx, my, bx, by, bw, bh);
        const char *lbl = k >= 100 ? ct_lbl[k - 100] : cb_lbl[k / 6][k % 6];
        int code = calc_code(k), digit = (code >= '0' && code <= '9') || code == '.' || code == 'n';
        gfx_button(bx, by, bw, bh, down);
        gfx_text_bold(bx + (bw - gfx_text_w(lbl)) / 2 + down, by + (bh - 7) / 2 + down, lbl, digit ? C_BLUE : C_RED);
    }
}

/* Keyboard: digits and operators as typed, Esc = C, Del = CE, Enter = "=" */
static void key_calc(int sc, int c) {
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

#ifdef NOVA_HOST_TEST
void calc_test_state(char *out) { sprintf(out, "calc=\"%s\" mem=%g", c_disp, c_mem); }
#endif

int main(int argc, char **argv) {
    (void)argc; (void)argv;
    NovaGui *gui = gui_get();
    if (!gui) { puts("calc: the GUI service is not available (start the desktop with `gui`)"); return 1; }
    int win = gui->create_window("Calculator", CW, CH, 0);
    if (win < 0) { puts("calc: no desktop session (start it with `gui`)"); return 1; }
    gui->move_window(win, 200, 80);
    gui->set_icon(win, IC_CALC);
    int dirty = 1, quit = 0;
    while (!quit) {
        if (dirty) { NovaGuiSurface sf; gui->get_surface(win, &sf); draw(&sf); gui->present(win, 0, 0, 0, 0); dirty = 0; }
        NovaGuiEvent ev;
        int r = gui->wait_event(&ev, -1);
        if (r <= 0) break;
        do {
            if (ev.type == NGUI_EV_CLOSE) quit = 1;
            else if (ev.type == NGUI_EV_KEY) { key_calc(ev.a, ev.b); dirty = 1; }
            else if (ev.type == NGUI_EV_MOUSE) { mx = ev.a; my = ev.b; if (pressed >= 0) dirty = 1; }
            else if (ev.type == NGUI_EV_BUTTON && (ev.d & 1)) {
                mx = ev.a; my = ev.b; dirty = 1;
                if (ev.c & 1) pressed = calc_hit(mx, my);
                else { int id = calc_hit(mx, my); if (pressed >= 0 && id == pressed) calc_key(calc_code(id)); pressed = -1; }
            } else if (ev.type == NGUI_EV_FOCUS || ev.type == NGUI_EV_RESIZE) dirty = 1;
        } while (gui->poll_event(&ev) > 0);
    }
    gui->destroy_window(win);
    return 0;
}
