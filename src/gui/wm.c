/*
 * wm - the Nova GUI service: window manager, compositor, pointer/keyboard router and client scheduler.
 *
 * Clients (Program Manager, Clock, Calculator, Terminal, ...) are separate programs; each runs as a cooperative task on
 * its own stack (task.c) and talks to this file through the NovaGui table (nova/gui.h). The service loop (wm_iteration)
 * draws and presents the desktop when something changed, polls the pointer and keyboard, routes the input to the
 * windows as events, and then lets every client task run until it waits for its next event.
 *
 * Layout: windows and surfaces, geometry, events, focus, drawing, pointer, keyboard, tasks, the client API, the session.
 * Everything is drawn into a 640x400 logical frame which the kernel scales onto the display (os_gfx_present).
 */
#include "os.h"
#include "gfx.h"
#include "task.h"
#include "wm.h"
#include "klog.h"

#define MAXW      24
#define MAXTASK   8
#define EVQ       64
#define STACK_SZ  (2u * 1024 * 1024)
#define ICW       76
#define ICH       58
#define MINCW     96                      /* smallest client area of a resized window */
#define MINCH     48

enum { E_INVAL = 22, E_NOENT = 2, E_NOMEM = 12, E_NODEV = 19 };

typedef struct {
    int used, owner;                      /* owner: task index, -1 = none */
    unsigned flags;
    char title[40];
    int x, y, cw, ch;                     /* frame position (outer), client size */
    u32 *pix;                             /* surface: stride GW, GH rows, only cw*ch of it is shown */
    int state, rx, ry, rcw, rch, icon;    /* NGUI_NORMAL/MINIMIZED/MAXIMIZED, geometry to go back to */
    int has_focus;                        /* last focus state told to the client */
    NovaGuiEvent q[EVQ]; u32 seq[EVQ]; int qh, qn;
} Win;

typedef struct { Co co; int used; void *stack; char path[80]; char cmd[96]; int shell; } Task;   /* Co must stay first */

static Win  wins[MAXW];
static int  zord[MAXW], nz;               /* z-order, back to front */
static Task tasks[MAXTASK];
static int  focus = -1, dirty, session, shutting;
static u32  evseq;
static u32  frame[GW * GH];               /* the composed desktop */
static int  mx = GW / 2, my = GH / 2, mbtn;

/* ---- small helpers ---- */
static int  in(int x, int y, int rx, int ry, int rw, int rh) { return x >= rx && y >= ry && x < rx + rw && y < ry + rh; }
static void scpy(char *d, const char *s, int max) { int i = 0; for (; s && s[i] && i < max - 1; i++) d[i] = s[i]; d[i] = 0; }
static char lc(char c) { return c >= 'A' && c <= 'Z' ? (char)(c + 32) : c; }
static int  seqi(const char *a, const char *b) { while (*a && lc(*a) == lc(*b)) a++, b++; return *a == *b; }
static Win *win_of(int h) { return h >= 1 && h <= MAXW && wins[h - 1].used ? &wins[h - 1] : NULL; }
static int  idx_of(const Win *w) { return (int)(w - wins); }
static int  framed(const Win *w) { return !(w->flags & (NGUI_WF_NOFRAME | NGUI_WF_FULLSCREEN)); }
static int  fw(const Win *w) { return framed(w) ? w->cw + 8 : w->cw; }
static int  fh(const Win *w) { return framed(w) ? w->ch + 26 : w->ch; }
static void origin(const Win *w, int *x, int *y) { *x = w->x + (framed(w) ? 4 : 0); *y = w->y + (framed(w) ? 22 : 0); }
static Task *cur_task(void) { return (Task *)co_current(); }
static int  cur_owner(void) { Task *t = cur_task(); return t ? (int)(t - tasks) : -1; }

/* ---- events ---- */
/* Queue an event for a window. Pointer moves are coalesced (only the latest matters); a full queue drops the oldest. */
static void post(Win *w, int type, int a, int b, int c, int d) {
    NovaGuiEvent *e;
    if (type == NGUI_EV_MOUSE && w->qn && w->q[(w->qh + w->qn - 1) % EVQ].type == NGUI_EV_MOUSE) e = &w->q[(w->qh + w->qn - 1) % EVQ];
    else {
        if (w->qn == EVQ) { w->qh = (w->qh + 1) % EVQ; w->qn--; }
        int i = (w->qh + w->qn) % EVQ; e = &w->q[i]; w->seq[i] = ++evseq; w->qn++;
    }
    e->type = type; e->win = idx_of(w) + 1; e->a = a; e->b = b; e->c = c; e->d = d; e->ms = os_ms();
}
/* Oldest queued event over all windows of one task. */
static int pop_for(int owner, NovaGuiEvent *ev) {
    Win *best = NULL;
    for (int i = 0; i < MAXW; i++) {
        Win *w = &wins[i];
        if (!w->used || w->owner != owner || !w->qn) continue;
        if (!best || (int)(w->seq[w->qh] - best->seq[best->qh]) < 0) best = w;
    }
    if (!best) return 0;
    *ev = best->q[best->qh]; best->qh = (best->qh + 1) % EVQ; best->qn--;
    return 1;
}

/* ---- z-order and focus ---- */
static void unlink_z(int i) { int k = 0; for (int j = 0; j < nz; j++) if (zord[j] != i) zord[k++] = zord[j]; nz = k; }
static void raise_win(int i) {
    if (wins[i].flags & NGUI_WF_DESKTOP) { focus = i; dirty = 1; return; }          /* the desktop layer stays at the bottom */
    unlink_z(i); zord[nz++] = i; focus = i; dirty = 1;
}
static int active_win(void) {
    if (focus >= 0 && wins[focus].used && wins[focus].state != NGUI_MINIMIZED) return focus;
    for (int j = nz - 1; j >= 0; j--) if (wins[zord[j]].state != NGUI_MINIMIZED) return zord[j];
    return -1;
}
static int fullscreen_win(void) {
    for (int j = nz - 1; j >= 0; j--) if ((wins[zord[j]].flags & NGUI_WF_FULLSCREEN) && wins[zord[j]].state != NGUI_MINIMIZED) return zord[j];
    return -1;
}
/* Tell windows whose focus state changed (focus follows active_win()). */
static void sync_focus(void) {
    int a = active_win();
    for (int i = 0; i < MAXW; i++) if (wins[i].used) {
        int want = i == a;
        if (want != wins[i].has_focus) { wins[i].has_focus = want; post(&wins[i], NGUI_EV_FOCUS, want, 0, 0, 0); dirty = 1; }
    }
}

/* ---- geometry ---- */
enum { Z_NONE, Z_TITLE, Z_SYS, Z_MIN, Z_MAX, Z_CLIENT, Z_FRAME };
static int has_min(const Win *w) { return !(w->flags & NGUI_WF_NOMIN); }
static int has_max(const Win *w) { return (w->flags & NGUI_WF_RESIZABLE) != 0; }
static int win_zone(const Win *w, int x, int y) {
    if (!in(x, y, w->x, w->y, fw(w), fh(w))) return Z_NONE;
    if (!framed(w)) return Z_CLIENT;
    int tx = w->x + 4, ty = w->y + 4, tw = w->cw;
    if (in(x, y, tx, ty, 18, GFX_TITLE_H + 1)) return Z_SYS;
    int right = tx + tw;
    if (has_max(w)) { if (in(x, y, right - 18, ty, 18, GFX_TITLE_H + 1)) return Z_MAX; right -= 18; }
    if (has_min(w) && in(x, y, right - 18, ty, 18, GFX_TITLE_H + 1)) return Z_MIN;
    if (in(x, y, tx, ty, tw, GFX_TITLE_H + 1)) return Z_TITLE;
    return in(x, y, w->x + 4, w->y + 22, w->cw, w->ch) ? Z_CLIENT : Z_FRAME;
}
static int hit_window(int x, int y, int *zone) {
    for (int j = nz - 1; j >= 0; j--) {
        Win *w = &wins[zord[j]];
        if (w->state == NGUI_MINIMIZED) continue;
        int z = win_zone(w, x, y);
        if (z != Z_NONE) { *zone = z; return zord[j]; }
    }
    return -1;
}
/* Keep the frame on the screen. */
static void clamp_pos(Win *w) {
    if (w->x > GW - fw(w)) w->x = GW - fw(w);
    if (w->y > GH - fh(w)) w->y = GH - fh(w);
    if (w->x < 0) w->x = 0;
    if (w->y < 0) w->y = 0;
}
static void set_client_size(Win *w, int cw, int ch) {
    if (cw < 1) cw = 1;
    if (ch < 1) ch = 1;
    if (cw > GW) cw = GW;
    if (ch > GH) ch = GH;
    if (cw == w->cw && ch == w->ch) return;
    w->cw = cw; w->ch = ch;
    post(w, NGUI_EV_RESIZE, cw, ch, 0, 0); dirty = 1;
}
static void set_state(Win *w, int st) {
    if (st == w->state) return;
    if (st == NGUI_MAXIMIZED && has_max(w)) {
        if (w->state == NGUI_NORMAL) { w->rx = w->x; w->ry = w->y; w->rcw = w->cw; w->rch = w->ch; }
        w->state = NGUI_MAXIMIZED; w->x = 0; w->y = 0; set_client_size(w, GW - 8, GH - 26);
    } else if (st == NGUI_NORMAL) {
        if (w->state == NGUI_MAXIMIZED) { w->x = w->rx; w->y = w->ry; set_client_size(w, w->rcw, w->rch); }
        w->state = NGUI_NORMAL; raise_win(idx_of(w));
    } else if (st == NGUI_MINIMIZED && has_min(w)) w->state = NGUI_MINIMIZED;
    dirty = 1; sync_focus();
}

/* ---- window lifetime ---- */
static void free_win(int i) {
    Win *w = &wins[i];
    os_free(w->pix); w->pix = NULL; w->used = 0;
    unlink_z(i);
    if (focus == i) focus = -1;
    dirty = 1;
}
static int api_create(const char *title, int cw, int ch, unsigned flags) {
    if (!session) return -E_NODEV;
    if (flags & NGUI_WF_FULLSCREEN) { cw = GW; ch = GH; flags |= NGUI_WF_NOFRAME; }
    if (cw < 1 || ch < 1 || cw > GW || ch > GH) return -E_INVAL;
    for (int i = 0; i < MAXW; i++) if (!wins[i].used) {
        Win *w = &wins[i];
        w->pix = os_alloc((UINTN)GW * GH * 4);
        if (!w->pix) return -E_NOMEM;
        for (int k = 0; k < GW * GH; k++) w->pix[k] = C_GRAY;
        int n = 0; for (int k = 0; k < MAXW; k++) if (wins[k].used && framed(&wins[k])) n++;
        w->used = 1; w->owner = cur_owner(); w->flags = flags; scpy(w->title, title ? title : "", sizeof w->title);
        w->cw = cw; w->ch = ch; w->state = NGUI_NORMAL; w->icon = IC_PROGRAM; w->has_focus = 0; w->qh = w->qn = 0;
        w->x = (flags & (NGUI_WF_DESKTOP | NGUI_WF_NOFRAME)) ? 0 : 40 + (n % 8) * 22;
        w->y = (flags & (NGUI_WF_DESKTOP | NGUI_WF_NOFRAME)) ? 0 : 40 + (n % 8) * 22;
        clamp_pos(w);
        if (flags & NGUI_WF_DESKTOP) { for (int j = nz; j > 0; j--) zord[j] = zord[j - 1]; zord[0] = i; nz++; if (focus < 0) focus = i; }
        else { zord[nz++] = i; focus = i; }
        dirty = 1; sync_focus();
        klog_debug(KF_GUI, "window %d created: \"%s\" %dx%d flags 0x%x, owner task %d", i + 1, w->title, cw, ch, flags, w->owner);
        return i + 1;
    }
    klog_warn(KF_GUI, "window \"%s\" refused: no free window slot", title ? title : "");
    return -E_NOMEM;
}
static int api_destroy(int h) {
    Win *w = win_of(h); if (!w) return -E_INVAL;
    klog_debug(KF_GUI, "window %d (\"%s\") destroyed", h, w->title);
    free_win(idx_of(w)); sync_focus(); return 0;
}
static int api_get_surface(int h, NovaGuiSurface *s) {
    Win *w = win_of(h); if (!w || !s) return -E_INVAL;
    s->pixels = w->pix; s->width = w->cw; s->height = w->ch; s->stride = GW; return 0;
}
static int api_present(int h, int x, int y, int cw, int ch) {
    (void)x; (void)y; (void)cw; (void)ch;
    if (!win_of(h)) return -E_INVAL;
    dirty = 1;
    return 0;
}

/* ---- drawing ---- */
static int min_rank(int wi) { int r = 0; for (int i = 0; i < wi; i++) if (wins[i].used && wins[i].state == NGUI_MINIMIZED) r++; return r; }
/* Minimised windows of clients are packed along the bottom edge from the right (Program Manager uses the left). */
static void min_pos(int wi, int *x, int *y) { *x = GW - (min_rank(wi) + 1) * ICW; *y = GH - ICH - 2; }
static int hit_min(int x, int y) {
    for (int i = MAXW - 1; i >= 0; i--) if (wins[i].used && wins[i].state == NGUI_MINIMIZED) {
        int ix, iy; min_pos(i, &ix, &iy);
        if (in(x, y, ix, iy, ICW, ICH)) return i;
    }
    return -1;
}
static int min_sel = -1;

static struct { int type, win, id; } press;                 /* a window button held down */
enum { P_NONE, P_WINBTN };
static int sys_win = -1, sys_sel;                           /* system menu: window and highlighted item */
typedef struct { const char *label; int id, hot; } SysItem;
static const SysItem sys_items[4] = { {"Restore", 0, 'r'}, {"Minimize", 1, 'n'}, {"Maximize", 2, 'x'}, {"Close", 3, 'c'} };
static int sys_enabled(const Win *w, int k) {
    if (k == 0) return w->state != NGUI_NORMAL;
    if (k == 1) return has_min(w) && w->state != NGUI_MINIMIZED;
    if (k == 2) return has_max(w) && w->state != NGUI_MAXIMIZED;
    return 1;
}
static void sys_rect(int *x, int *y, int *w, int *h) { *x = wins[sys_win].x + 4; *y = wins[sys_win].y + 22; *w = 90; *h = 4 + 4 * 14; }
static void draw_sysmenu(void) {
    int px, py, pw, ph; sys_rect(&px, &py, &pw, &ph);
    gfx_rect(px, py, pw, ph, C_WHITE); gfx_box(px, py, pw, ph, C_BLACK);
    for (int k = 0; k < 4; k++) {
        int y = py + 2 + k * 14, sel = k == sys_sel, ok = sys_enabled(&wins[sys_win], k);
        u32 fg = sel ? C_WHITE : ok ? C_BLACK : C_DGRAY;
        if (sel) gfx_rect(px + 1, y, pw - 2, 14, C_NAVY);
        gfx_text(px + 12, y + 4, sys_items[k].label, fg);
    }
}

static int btn_down(int wi, int zone) { return press.type == P_WINBTN && press.win == wi && press.id == zone && win_zone(&wins[wi], mx, my) == zone; }
static void draw_window(int i, int active) {
    Win *w = &wins[i];
    if (framed(w)) {
        int fl = (active ? FR_ACTIVE : 0) | (has_min(w) ? FR_MIN : 0) | (has_max(w) ? FR_MAX : 0) | (w->state == NGUI_MAXIMIZED ? FR_RESTORE : 0)
               | (btn_down(i, Z_MIN) ? FR_DOWN_MIN : 0) | (btn_down(i, Z_MAX) ? FR_DOWN_MAX : 0);
        gfx_frame(w->x, w->y, fw(w), fh(w), w->title, fl);
    }
    int ox, oy; origin(w, &ox, &oy);
    gfx_blit(ox, oy, w->pix, w->cw, w->ch, GW);
}
static void draw_min_icons(void) {
    for (int i = 0; i < MAXW; i++) if (wins[i].used && wins[i].state == NGUI_MINIMIZED) {
        int x, y; min_pos(i, &x, &y);
        gfx_icon(wins[i].icon, x + (ICW - 32) / 2, y + 2);
        int tw = 0; while (wins[i].title[tw]) tw++; tw *= 6; if (tw > ICW) tw = ICW;
        if (i == min_sel) gfx_rect(x + (ICW - tw) / 2 - 2, y + 36, tw + 3, 9, C_NAVY);
        gfx_text_clip(x + (ICW - tw) / 2, y + 37, ICW, wins[i].title, i == min_sel ? C_WHITE : C_BLACK);
    }
}
/* Compose the desktop into `frame`: all windows back to front, minimised icons, menu, pointer. A full-screen window
 * is shown alone. */
static void compose(void) {
    gfx_target(frame, GW, GH, GW);
    int fs = fullscreen_win();
    if (fs >= 0) { draw_window(fs, 1); return; }
    int a = active_win();
    gfx_clear(C_WHITE);
    for (int j = 0; j < nz; j++) if (wins[zord[j]].state != NGUI_MINIMIZED) draw_window(zord[j], zord[j] == a);
    draw_min_icons();
    if (sys_win >= 0) draw_sysmenu();
    gfx_cursor(mx, my);
}

/* ---- window commands from the user (frame buttons, system menu) ---- */
static void request_close(Win *w) { post(w, NGUI_EV_CLOSE, 0, 0, 0, 0); }
static void sys_do(int k) {
    Win *w = &wins[sys_win]; int wi = sys_win; sys_win = -1; dirty = 1;
    if (!sys_enabled(w, k)) return;
    if (k == 0) set_state(w, NGUI_NORMAL);
    else if (k == 1) set_state(w, NGUI_MINIMIZED);
    else if (k == 2) set_state(w, NGUI_MAXIMIZED);
    else request_close(&wins[wi]);
}

/* ---- pointer ---- */
static u32 dc_t; static int dc_x, dc_y, dc_id = -1;
static int is_double(int id, int x, int y) {      /* a second click on the same thing, close in time and place */
    u32 now = os_ms();
    int dx = x > dc_x ? x - dc_x : dc_x - x, dy = y > dc_y ? y - dc_y : dc_y - y;
    int dbl = id == dc_id && now - dc_t < 400 && dx < 4 && dy < 4;
    dc_id = dbl ? -1 : id; dc_t = now; dc_x = x; dc_y = y;
    return dbl;
}
static struct { int win, dx, dy, edges, ox, oy, ow, oh; } drag = { -1, 0, 0, 0, 0, 0, 0, 0 };   /* move or resize in progress */
static int capture = -1;                           /* window that gets the pointer until the button is released */

static void to_client(const Win *w, int x, int y, int *cx, int *cy) { int ox, oy; origin(w, &ox, &oy); *cx = x - ox; *cy = y - oy; }
static void send_button(Win *w, int x, int y, int b, int changed) { int cx, cy; to_client(w, x, y, &cx, &cy); post(w, NGUI_EV_BUTTON, cx, cy, b, changed); }
static void send_move(Win *w, int x, int y, int b) { int cx, cy; to_client(w, x, y, &cx, &cy); post(w, NGUI_EV_MOUSE, cx, cy, b, 0); }

/* Which borders of a resizable frame is the point on? bit0 left, bit1 right, bit2 top, bit3 bottom. */
static int edge_bits(const Win *w, int x, int y) {
    int e = 0;
    if (x < w->x + 6) e |= 1;
    if (x >= w->x + fw(w) - 6) e |= 2;
    if (y < w->y + 6) e |= 4;
    if (y >= w->y + fh(w) - 6) e |= 8;
    return e;
}
static void drag_resize(Win *w, int x, int y) {
    int nx = drag.ox, ny = drag.oy, nw = drag.ow, nh = drag.oh, dx = x - drag.dx, dy = y - drag.dy;
    if (drag.edges & 2) nw += dx;
    if (drag.edges & 1) { nw -= dx; nx += dx; }
    if (drag.edges & 8) nh += dy;
    if (drag.edges & 4) { nh -= dy; ny += dy; }
    if (nw < MINCW + 8) { if (drag.edges & 1) nx -= MINCW + 8 - nw; nw = MINCW + 8; }
    if (nh < MINCH + 26) { if (drag.edges & 4) ny -= MINCH + 26 - nh; nh = MINCH + 26; }
    w->x = nx; w->y = ny;
    set_client_size(w, nw - 8, nh - 26);
    clamp_pos(w); dirty = 1;
}

static void press_in_window(int wi, int zone, int x, int y) {
    Win *w = &wins[wi];
    raise_win(wi); min_sel = -1;
    if (zone == Z_TITLE) {
        if (has_max(w) && is_double(2000 + wi, x, y)) set_state(w, w->state == NGUI_MAXIMIZED ? NGUI_NORMAL : NGUI_MAXIMIZED);
        else if (w->state == NGUI_NORMAL) { drag.win = wi; drag.dx = x - w->x; drag.dy = y - w->y; drag.edges = 0; }
    } else if (zone == Z_SYS) {
        if (is_double(3000 + wi, x, y)) request_close(w); else { sys_win = wi; sys_sel = 0; }
    } else if (zone == Z_MIN || zone == Z_MAX) { press.type = P_WINBTN; press.win = wi; press.id = zone; }
    else if (zone == Z_CLIENT) { capture = wi; send_button(w, x, y, 1, 1); }
    else if (zone == Z_FRAME && has_max(w) && w->state == NGUI_NORMAL) {
        int e = edge_bits(w, x, y);
        if (e) { drag.win = wi; drag.edges = e; drag.dx = x; drag.dy = y; drag.ox = w->x; drag.oy = w->y; drag.ow = fw(w); drag.oh = fh(w); }
    }
    dirty = 1; sync_focus();
}
static void on_press(int x, int y) {
    if (sys_win >= 0) {                              /* the system menu is modal: pick an item or dismiss it */
        int px, py, pw, ph; sys_rect(&px, &py, &pw, &ph);
        if (win_zone(&wins[sys_win], x, y) == Z_SYS && is_double(3000 + sys_win, x, y)) {   /* double click on the gadget closes */
            Win *w = &wins[sys_win]; sys_win = -1; request_close(w); dirty = 1; return;
        }
        if (in(x, y, px, py, pw, ph)) sys_do((y - py - 2) / 14 < 4 ? (y - py - 2) / 14 : 3);
        else { sys_win = -1; dirty = 1; }
        return;
    }
    int mi = hit_min(x, y);                          /* minimised icons are drawn above every window, so they are hit first */
    if (mi >= 0) {
        min_sel = mi; dirty = 1;
        if (is_double(4000 + mi, x, y)) { min_sel = -1; set_state(&wins[mi], NGUI_NORMAL); }
        return;
    }
    int zone, wi = hit_window(x, y, &zone);
    if (wi >= 0) { press_in_window(wi, zone, x, y); return; }
    if (min_sel >= 0) { min_sel = -1; dirty = 1; }
}
static void on_release(int x, int y) {
    int t = press.type, pw = press.win, pid = press.id; press.type = P_NONE; drag.win = -1; dirty = 1;
    if (capture >= 0) { Win *w = &wins[capture]; if (w->used) send_button(w, x, y, 0, 1); capture = -1; }
    if (t == P_WINBTN && wins[pw].used && win_zone(&wins[pw], x, y) == pid) {
        Win *w = &wins[pw];
        if (pid == Z_MIN) set_state(w, NGUI_MINIMIZED);
        else set_state(w, w->state == NGUI_MAXIMIZED ? NGUI_NORMAL : NGUI_MAXIMIZED);
    }
}
static void on_move(int x, int y) {
    if (sys_win >= 0) {
        int px, py, pw, ph; sys_rect(&px, &py, &pw, &ph);
        if (in(x, y, px, py, pw, ph)) { int k = (y - py - 2) / 14; sys_sel = k < 0 ? 0 : k > 3 ? 3 : k; dirty = 1; }
        return;
    }
    if (drag.win >= 0) {
        Win *w = &wins[drag.win];
        if (drag.edges) drag_resize(w, x, y);
        else { w->x = x - drag.dx; w->y = y - drag.dy; clamp_pos(w); dirty = 1; }
        return;
    }
    if (capture >= 0) { if (wins[capture].used) send_move(&wins[capture], x, y, mbtn); return; }
    int zone, wi = hit_window(x, y, &zone);
    if (wi >= 0 && zone == Z_CLIENT) send_move(&wins[wi], x, y, mbtn);
}
static void on_pointer(int x, int y, int b) {
    int old = mbtn, moved = x != mx || y != my;
    mx = x; my = y; mbtn = b;
    int fs = fullscreen_win();
    if (fs >= 0) {                                   /* exclusive window: everything goes to it, in screen coordinates */
        if (moved) send_move(&wins[fs], x, y, b);
        if ((b ^ old) & 3) send_button(&wins[fs], x, y, b, (b ^ old) & 3);
        return;
    }
    dirty = 1;
    if (moved || press.type == P_WINBTN) on_move(x, y);
    if ((b & 1) && !(old & 1)) on_press(x, y);
    else if (!(b & 1) && (old & 1)) on_release(x, y);
    else if ((b ^ old) & 2) {                         /* right button: a plain button event for the window under the pointer */
        int zone, wi = capture >= 0 ? capture : hit_window(x, y, &zone);
        if (wi >= 0 && wins[wi].used) send_button(&wins[wi], x, y, b, 2);
    }
}

/* ---- keyboard ---- */
static void key_sysmenu(u16 sc, CHAR16 c) {
    if (sc == 0x17) { sys_win = -1; dirty = 1; return; }
    if (sc == 2) sys_sel = (sys_sel + 1) % 4;
    else if (sc == 1) sys_sel = (sys_sel + 3) % 4;
    else if (c == 13 || c == 10) { sys_do(sys_sel); return; }
    dirty = 1;
}
static void on_key(u16 sc, CHAR16 c) {
    if (sys_win >= 0) { key_sysmenu(sc, c); return; }
    int fs = fullscreen_win(), a = fs >= 0 ? fs : active_win();
    if (a >= 0) post(&wins[a], NGUI_EV_KEY, sc, c, 0, 0);
}

/* ---- tasks: one per client program ---- */
static void task_body(void *p) {
    Task *t = p;
    gui_run_program(t->path, t->cmd);
}
static Task *task_new(const char *path, const char *cmd, int shell) {
    for (int i = 0; i < MAXTASK; i++) if (!tasks[i].used) {
        Task *t = &tasks[i];
        t->stack = os_alloc(STACK_SZ);
        if (!t->stack) return NULL;
        scpy(t->path, path, sizeof t->path); scpy(t->cmd, cmd ? cmd : path, sizeof t->cmd);
        t->used = 1; t->shell = shell;
        co_init(&t->co, task_body, t, t->stack, STACK_SZ);
        klog_debug(KF_GUI, "client task %d started: %s (%s)", i, path, shell ? "desktop shell" : "client");
        return t;
    }
    klog_warn(KF_GUI, "cannot start %s: no free client task or out of memory", path);
    return NULL;
}
static void task_reap(Task *t) {
    int id = (int)(t - tasks);
    klog_debug(KF_GUI, "client task %d exited: %s", id, t->path);
    for (int i = 0; i < MAXW; i++) if (wins[i].used && wins[i].owner == id) { klog_debug(KF_GUI, "window %d (\"%s\") closed with its client", i + 1, wins[i].title); free_win(i); }
    os_free(t->stack); t->stack = NULL; t->used = 0;
    sync_focus();
}
/* Let every client run until it waits again; finished clients are cleaned up (their windows vanish). */
static void run_tasks(void) {
    int reaped = 0;
    for (int i = 0; i < MAXTASK; i++) {
        Task *t = &tasks[i];
        if (!t->used) continue;
        co_resume(&t->co);
        if (t->co.done) { task_reap(t); reaped = 1; }
    }
    if (reaped) for (int i = 0; i < MAXTASK; i++) if (tasks[i].used) co_resume(&tasks[i].co);   /* focus moved: tell the others now */
}
static int tasks_alive(void) { int n = 0; for (int i = 0; i < MAXTASK; i++) n += tasks[i].used; return n; }

/* ---- the client API ---- */
static int api_wait_event(NovaGuiEvent *ev, int timeout_ms) {
    int owner = cur_owner();
    u32 start = os_ms();
    for (;;) {
        if (pop_for(owner, ev)) return 1;
        int mine = 0; for (int i = 0; i < MAXW; i++) if (wins[i].used && wins[i].owner == owner) mine++;
        if (!mine && timeout_ms < 0) return -E_INVAL;
        if (timeout_ms >= 0 && (int)(os_ms() - start) >= timeout_ms) return 0;
        if (!cur_task()) { os_sleep(10); return 0; }
        co_yield();
        if (timeout_ms == 0) return pop_for(owner, ev);
    }
}
static int api_poll_event(NovaGuiEvent *ev) { return api_wait_event(ev, 0); }
static int api_set_title(int h, const char *t) { Win *w = win_of(h); if (!w) return -E_INVAL; scpy(w->title, t, sizeof w->title); dirty = 1; return 0; }
static int api_set_icon(int h, int icon) { Win *w = win_of(h); if (!w) return -E_INVAL; w->icon = icon; return 0; }
static int api_move(int h, int x, int y) { Win *w = win_of(h); if (!w) return -E_INVAL; w->x = x; w->y = y; clamp_pos(w); dirty = 1; return 0; }
static int api_resize(int h, int cw, int ch) { Win *w = win_of(h); if (!w) return -E_INVAL; set_client_size(w, cw, ch); clamp_pos(w); return 0; }
static int api_raise(int h) { Win *w = win_of(h); if (!w) return -E_INVAL; raise_win(idx_of(w)); sync_focus(); return 0; }
static int api_focus(int h) { return api_raise(h); }
static int api_set_state(int h, int st) { Win *w = win_of(h); if (!w) return -E_INVAL; set_state(w, st); return 0; }
static int api_get_info(int h, NovaGuiInfo *in_) {
    Win *w = win_of(h); if (!w || !in_) return -E_INVAL;
    origin(w, &in_->x, &in_->y); in_->width = w->cw; in_->height = w->ch; in_->flags = w->flags;
    in_->state = w->state; in_->focused = idx_of(w) == active_win();
    return 0;
}
static int api_fullscreen(int h, int on) {
    Win *w = win_of(h); if (!w) return -E_INVAL;
    if (on && !(w->flags & NGUI_WF_FULLSCREEN)) {
        w->rx = w->x; w->ry = w->y; w->rcw = w->cw; w->rch = w->ch;
        w->flags |= NGUI_WF_FULLSCREEN; w->x = w->y = 0; set_client_size(w, GW, GH); raise_win(idx_of(w));
    } else if (!on && (w->flags & NGUI_WF_FULLSCREEN)) {
        w->flags &= ~(unsigned)NGUI_WF_FULLSCREEN; w->x = w->rx; w->y = w->ry; set_client_size(w, w->rcw, w->rch);
    }
    dirty = 1; sync_focus(); return 0;
}
static void api_screen_size(int *w, int *h) { if (w) *w = GW; if (h) *h = GH; }

static int api_launch(const char *path, const char *cmd, unsigned flags) {
    if (!session) return -E_NODEV;
    if (flags & NGUI_LAUNCH_SINGLE)
        for (int i = 0; i < MAXTASK; i++) if (tasks[i].used && !tasks[i].shell && seqi(tasks[i].path, path)) {
            for (int k = 0; k < MAXW; k++) if (wins[k].used && wins[k].owner == i) { wins[k].state = NGUI_NORMAL; raise_win(k); }
            sync_focus(); return 0;
        }
    klog_debug(KF_GUI, "launch %s", path);
    return task_new(path, cmd, 0) ? 0 : -E_NOMEM;
}

/* Leave graphics, run a command on the text console, wait for a key (except for a nested prompt), come back.
 * A leading '!' marks a full-screen graphical program (game): it cleans up its own screen, so on a clean exit (status 0)
 * the desktop comes straight back without "Press any key"; a failing program still pauses so its message can be read. */
static int api_run_console(const char *cmd) {
    int w, h;
    while (*cmd == ' ') cmd++;
    int quiet = *cmd == '!';
    if (quiet) cmd++;
    if (!*cmd) return 0;
    klog_info(KF_GUI, "console command from the desktop: %s", cmd);
    os_gfx_close();
    dos_exec(cmd);
    int status = dos_status;
    klog_debug(KF_GUI, "console command finished, status %d", status);
    klog_flush();
    int nested = lc(cmd[0]) == 'c' && lc(cmd[1]) == 'o' && lc(cmd[2]) == 'm' && lc(cmd[3]) == 'm' && lc(cmd[4]) == 'a';
    if (!nested && !(quiet && status == 0)) { puts_("\nPress any key to return to the desktop..."); u16 sc; os_readkey(&sc); }
    if (!os_gfx_open(&w, &h)) shutting = 1;          /* no graphics any more: end the session */
    press.type = P_NONE; mbtn = 0; capture = -1; drag.win = -1; sys_win = -1; dirty = 1;
    return status;
}
static unsigned int api_ms(void) { return os_ms(); }

NovaGui nova_gui = {
    NOVA_GUI_VERSION, sizeof(NovaGui),
    api_create, api_destroy, api_get_surface, api_present, api_wait_event, api_poll_event,
    api_set_title, api_set_icon, api_move, api_resize, api_raise, api_focus, api_set_state, api_get_info,
    api_fullscreen, api_screen_size, api_launch, api_run_console, api_ms,
};

/* ---- the service loop and the session ---- */
static void wm_iteration(void) {
    int x, y, b; u16 sc; CHAR16 c;
    if (dirty) { dirty = 0; compose(); os_gfx_present(frame, GW, GH); }
    if (os_pointer(&x, &y, &b, GW, GH)) on_pointer(x, y, b);
    while (os_key_poll(&sc, &c)) on_key(sc, c);
    sync_focus();
    run_tasks();
    if (!dirty) os_sleep(10);
}
static void session_reset(void) {
    for (int i = 0; i < MAXW; i++) wins[i].used = 0;
    nz = 0; focus = -1; dirty = 1; shutting = 0; press.type = P_NONE; sys_win = -1; min_sel = -1; capture = -1; drag.win = -1;
    dc_id = -1; mbtn = 0; mx = GW / 2; my = GH / 2;
}
static int shell_alive(void) { for (int i = 0; i < MAXTASK; i++) if (tasks[i].used && tasks[i].shell) return 1; return 0; }

int wm_session(const char *shell_prog, const char *cmdline) {
    u32 t_start = os_ms();
    session_reset();
    session = 1;
    klog_info(KF_GUI, "desktop session started (shell program %s)", shell_prog);
    if (!task_new(shell_prog, cmdline, 1)) { session = 0; klog_err(KF_GUI, "desktop session failed: cannot start %s", shell_prog); return -1; }
    run_tasks();                                      /* let Program Manager build its desktop before the first frame */
    while (shell_alive() && !shutting) wm_iteration();
    for (int i = 0; i < MAXW; i++) if (wins[i].used) request_close(&wins[i]);       /* the desktop is going away */
    u32 t0 = os_ms();
    while (tasks_alive() && (int)(os_ms() - t0) < 2000) wm_iteration();
    for (int i = 0; i < MAXW; i++) if (wins[i].used) free_win(i);
    for (int i = 0; i < MAXTASK; i++) tasks[i].used = 0;                         /* stragglers are abandoned, not killed */
    session = 0;
    klog_info(KF_GUI, "desktop session ended after %u ms", (unsigned)(os_ms() - t_start));
    klog_flush();
    return 0;
}

/* ---- test support ---- */
int wm_debug_window(int i, WmDebug *d) {
    if (i < 0 || i >= nz) return 0;
    Win *w = &wins[zord[i]];
    scpy(d->title, w->title, sizeof d->title);
    d->x = w->x; d->y = w->y; d->w = w->cw; d->h = w->ch; d->state = w->state; d->flags = w->flags; d->owner = w->owner;
    d->focused = zord[i] == active_win();
    return 1;
}
int wm_debug_selected_min(void) { return min_sel; }
