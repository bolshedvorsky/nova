/*
 * app.c - Nova Realms front end: title screen, in-game input (selection, orders, build menu, minimap), HUD, menus, end screen.
 * Platform independent: app_frame() takes the polled input and the clock, and renders into R_fb.
 */
#include "game.h"
#include "render.h"

enum { S_TITLE, S_PLAY, S_END };
enum { A_NONE, A_MOVE, A_STOP, A_ATTACK, A_BUILDMENU, A_CANCEL, A_REPAIR, A_BUILD = 100, A_TRAIN = 200, A_RESEARCH = 300 };
#define MINI_X 496
#define MINI_Y 8
#define BTN_X 484
#define BTN_Y 232

typedef struct { int act, key, icon; const char *label; int gold, wood, enabled, req; } Btn;   /* req: missing building type, -2 busy, -1 none */
typedef struct { int x, y, kind, ttl; } Mark;

static struct {
    int scene, menu, menu_sel, paused, map, diff, title_sel, quit;
    int camx, camy, sel[9], nsel, bmenu, place, cmdmode;
    int dragging, dx, dy, mini_drag, prev_buttons, mx, my;
    char msg[56]; int msg_ttl;
    unsigned last_ms; int acc, frame, end_delay, last_alert;
    Mark marks[6];
} A;

static int clampi(int v, int lo, int hi) { return v < lo ? lo : v > hi ? hi : v; }
static void say(const char *s) { int i = 0; for (; s[i] && i < 55; i++) A.msg[i] = s[i]; A.msg[i] = 0; A.msg_ttl = 120; }
static void clamp_cam(void) { A.camx = clampi(A.camx, 0, MAPW * TILE - VIEW_W); A.camy = clampi(A.camy, 0, MAPH * TILE - VIEW_H); }
static void center_cam(int wx, int wy) { A.camx = wx - VIEW_W / 2; A.camy = wy - VIEW_H / 2; clamp_cam(); }
static void add_mark(int wx, int wy, int kind) { for (int i = 0; i < 6; i++) if (A.marks[i].ttl <= 0) { A.marks[i].x = wx; A.marks[i].y = wy; A.marks[i].kind = kind; A.marks[i].ttl = 12; return; } }

static void start_game(void) {
    game_new(A.map, A.diff, 0, 1);
    for (int i = 0; i < 4; i++) game_tick();
    A.scene = S_PLAY; A.menu = 0; A.paused = 0; A.nsel = 0; A.bmenu = 0; A.place = -1; A.cmdmode = 0; A.dragging = 0; A.last_alert = 0; A.end_delay = 0;
    for (int i = 0; i < 6; i++) A.marks[i].ttl = 0;
    center_cam(G.start[0][0] * TILE + 24, G.start[0][1] * TILE + 24);
    say("Build up your kingdom and destroy the Marauders!");
}
static void title_preview(void) { game_new(A.map, A.diff, 0, 1); }

void app_init(void) {
    render_init();
    A.map = 0; A.diff = 1; A.scene = S_TITLE; A.place = -1; A.title_sel = 2;
    title_preview();
}

/* ------------------------------------------------------------------ selection helpers */
static void sel_clean(void) {
    int n = 0;
    for (int i = 0; i < A.nsel; i++) { const Ent *e = &G.ents[A.sel[i]]; if (e->alive && !e->hidden) A.sel[n++] = A.sel[i]; }
    A.nsel = n;
}
static int vis_ent_at(int wx, int wy) {
    int e = ent_at_pixel(wx, wy); if (e < 0) return -1;
    const Ent *t = &G.ents[e];
    if (t->owner == 0) return e;
    int v = G.vis[0][clampi(t->ty, 0, MAPH - 1) * MAPW + clampi(t->tx, 0, MAPW - 1)];
    if (IS_UNIT(t->type)) return v == 2 ? e : -1;
    return v ? e : -1;
}
static int sel_first(void) { return A.nsel ? A.sel[0] : -1; }
/* camera accessors for the tests */
int app_camx(void) { return A.camx; }
int app_camy(void) { return A.camy; }
void app_center(int wx, int wy) { center_cam(wx, wy); }

static void box_select(int x0, int y0, int x1, int y1) {
    if (x0 > x1) { int t = x0; x0 = x1; x1 = t; } if (y0 > y1) { int t = y0; y0 = y1; y1 = t; }
    int n = 0, tmp[9];
    for (int i = 0; i < MAXENT && n < 9; i++) {
        const Ent *e = &G.ents[i]; if (!e->alive || e->hidden || e->owner != 0 || !IS_UNIT(e->type)) continue;
        int cx, cy; ent_center(e, &cx, &cy);
        if (cx >= x0 - 4 && cx <= x1 + 4 && cy >= y0 - 6 && cy <= y1 + 6) tmp[n++] = i;
    }
    if (!n) for (int i = 0; i < MAXENT; i++) {
        const Ent *e = &G.ents[i]; if (!e->alive || e->owner != 0 || !IS_BUILDING(e->type)) continue;
        int cx, cy; ent_center(e, &cx, &cy);
        if (cx >= x0 && cx <= x1 && cy >= y0 && cy <= y1) { tmp[n++] = i; break; }
    }
    for (int i = 0; i < n; i++) A.sel[i] = tmp[i];
    A.nsel = n; A.bmenu = 0;
}

/* ------------------------------------------------------------------ command buttons */
static int type_icon(int t) {
    switch (t) {
    case E_PEASANT: return IC_PEASANT; case E_FOOTMAN: return IC_FOOTMAN; case E_ARCHER: return IC_ARCHER; case E_KNIGHT: return IC_KNIGHT;
    case E_CATAPULT: return IC_CATAPULT; case E_CLERIC: return IC_CLERIC; case E_HALL: return IC_HALL; case E_FARM: return IC_FARM;
    case E_BARRACKS: return IC_BARRACKS; case E_TOWER: return IC_TOWER; case E_MILL: return IC_MILL; case E_SMITH: return IC_SMITH;
    case E_STABLE: return IC_STABLE; default: return IC_CHURCH;
    }
}
static int queue_icon(int q) { return q >= QR_BASE ? IC_WEAPON + (q - QR_BASE) : type_icon(q); }
static const int RS_KEY[RS_N] = { 'w', 'r', 'a' };

static int make_buttons(Btn *b) {
    int n = 0, f = sel_first(); if (f < 0) return 0;
    const Ent *e = &G.ents[f]; if (e->owner != 0) return 0;
    int p = 0;
#define ADD(a, k, ic, lb, g, w, rq) do { b[n].act = a; b[n].key = k; b[n].icon = ic; b[n].label = lb; b[n].gold = g; b[n].wood = w; b[n].req = rq; \
        b[n].enabled = rq == -1 && G.gold[p] >= (g) && G.lumber[p] >= (w); n++; } while (0)
#define ADDTYPE(a, k, t) ADD(a, k, type_icon(t), STAT[t].name[0], STAT[t].gold, STAT[t].wood, missing_req(p, t))
    if (IS_UNIT(e->type)) {
        if (e->type == E_PEASANT && A.bmenu) {
            static const int bt[8] = { E_HALL, E_FARM, E_BARRACKS, E_MILL, E_SMITH, E_TOWER, E_STABLE, E_CHURCH }, bk[8] = { 'h', 'f', 'r', 'l', 's', 't', 'k', 'c' };
            for (int i = 0; i < 8; i++) ADDTYPE(A_BUILD + bt[i], bk[i], bt[i]);
            ADD(A_CANCEL, K_ESC, IC_CANCEL, "Cancel", 0, 0, -1);
            return 9;
        }
        ADD(A_MOVE, 'm', IC_MOVE, "Move", 0, 0, -1); ADD(A_STOP, 's', IC_STOP, "Stop", 0, 0, -1);
        if (e->type != E_PEASANT) ADD(A_ATTACK, 'a', IC_ATTACK, "Attack", 0, 0, -1);
        else { ADD(A_BUILDMENU, 'b', IC_BUILD, "Build", 0, 0, -1); ADD(A_REPAIR, 'r', IC_REPAIR, "Repair", 0, 0, -1); }
    } else if (e->done && e->owner == 0) {
        for (int t = 0; t <= E_CLERIC; t++) if (trainer_of(t) == e->type) {
            static const int tk[E_CLERIC + 1] = { 't', 't', 'a', 'k', 'c', 't' };
            ADDTYPE(A_TRAIN + t, tk[t], t);
        }
        for (int rs = 0; rs < RS_N; rs++) if (RESEARCH[rs].at == e->type) {
            int g, w; if (!research_cost(p, rs, &g, &w)) continue;
            ADD(A_RESEARCH + rs, RS_KEY[rs], IC_WEAPON + rs, RESEARCH[rs].name, g, w, G.upg_busy[p][rs] ? -2 : -1);
        }
    }
    return n;
}
static void btn_refuse(const Btn *b) {
    if (b->req >= 0) { char m[56] = "Requires "; int l = 9; const char *nm = STAT[b->req].name[0]; while (*nm && l < 54) m[l++] = *nm++; m[l] = 0; say(m); }
    else if (b->req == -2) say("Already researching that");
    else say(G.gold[0] < b->gold ? "Not enough gold" : "Not enough lumber");
}

static void err_msg(int r) {
    switch (r) {
    case ERR_GOLD: say("Not enough gold"); break; case ERR_WOOD: say("Not enough lumber"); break;
    case ERR_SUPPLY: say("Build more farms: supply limit reached"); break; case ERR_QUEUE: say("Training queue is full"); break;
    case ERR_SITE: say("Cannot build there"); break; case ERR_REQ: say("Missing a required building"); break;
    case ERR_DONE: say("Nothing to do"); break; default: break;
    }
}

static void do_action(int act) {
    int f = sel_first();
    if (act == A_MOVE) { A.cmdmode = 1; say("Click a destination (Esc cancels)"); }
    else if (act == A_ATTACK) { A.cmdmode = 2; say("Click where to attack-move (Esc cancels)"); }
    else if (act == A_STOP) { for (int i = 0; i < A.nsel; i++) cmd_stop(A.sel[i]); }
    else if (act == A_BUILDMENU) { A.bmenu = 1; }
    else if (act == A_CANCEL) { A.bmenu = 0; A.place = -1; }
    else if (act == A_REPAIR) { A.cmdmode = 3; say("Click a damaged building to repair (Esc cancels)"); }
    else if (act >= A_RESEARCH && f >= 0) { int r = cmd_research(f, act - A_RESEARCH); if (r) err_msg(r); else say("Research started"); }
    else if (act >= A_TRAIN && f >= 0) { int r = cmd_train(f, act - A_TRAIN); if (r) err_msg(r); }
    else if (act >= A_BUILD) {
        int t = act - A_BUILD;
        if (G.gold[0] < STAT[t].gold) { err_msg(ERR_GOLD); return; }
        if (G.lumber[0] < STAT[t].wood) { err_msg(ERR_WOOD); return; }
        A.place = t; A.bmenu = 0; say("Left-click to place, right-click or Esc to cancel");
    }
}

/* ------------------------------------------------------------------ orders */
/* distinct goal tiles around (tx,ty) for a group */
static void spread_goal(int k, int tx, int ty, int *gx, int *gy, const int *ux, const int *uy) {
    int cnt = 0;
    for (int r = 0; r <= 4; r++) for (int dy = -r; dy <= r; dy++) for (int dx = -r; dx <= r; dx++) {
        if ((dx < 0 ? -dx : dx) != r && (dy < 0 ? -dy : dy) != r) continue;
        int x = tx + dx, y = ty + dy; if (!tile_walkable(x, y)) continue;
        int used = 0; for (int i = 0; i < k; i++) if (ux[i] == x && uy[i] == y) used = 1;
        if (used) continue;
        *gx = x; *gy = y; return; (void)cnt;
    }
    *gx = tx; *gy = ty;
}

static void group_move(int tx, int ty, int attack) {
    int ux[9], uy[9], k = 0;
    for (int i = 0; i < A.nsel; i++) {
        const Ent *e = &G.ents[A.sel[i]]; if (e->owner != 0 || !IS_UNIT(e->type)) continue;
        int gx, gy; spread_goal(k, tx, ty, &gx, &gy, ux, uy); ux[k] = gx; uy[k] = gy; k++;
        cmd_move(A.sel[i], gx, gy, attack && e->type != E_PEASANT);
    }
}

static void context_order(int wx, int wy) {
    int tx = clampi(wx / TILE, 0, MAPW - 1), ty = clampi(wy / TILE, 0, MAPH - 1), f = sel_first();
    if (f < 0 || G.ents[f].owner != 0) return;
    if (IS_BUILDING(G.ents[f].type)) {
        for (int i = 0; i < A.nsel; i++) if (G.ents[A.sel[i]].owner == 0) cmd_rally(A.sel[i], tx, ty);
        add_mark(tx * TILE + 8, ty * TILE + 8, FX_MARK_MOVE); say("Rally point set"); return;
    }
    int e = vis_ent_at(wx, wy);
    if (e >= 0 && G.ents[e].owner == 1) {
        for (int i = 0; i < A.nsel; i++) cmd_attack(A.sel[i], e);
        add_mark(wx, wy, FX_MARK_ATK); return;
    }
    add_mark(wx, wy, FX_MARK_MOVE);
    if (e >= 0 && G.ents[e].type == E_MINE) {
        for (int i = 0; i < A.nsel; i++) if (G.ents[A.sel[i]].type == E_PEASANT) cmd_harvest_mine(A.sel[i], e); else cmd_move(A.sel[i], tx, ty, 0);
        return;
    }
    if (e >= 0 && G.ents[e].owner == 0 && IS_BUILDING(G.ents[e].type) && G.ents[e].done && G.ents[e].hp < G.ents[e].maxhp) {
        int any = 0; for (int i = 0; i < A.nsel; i++) if (G.ents[A.sel[i]].type == E_PEASANT) any |= cmd_repair(A.sel[i], e) == OK;
        if (any) { say("Repairing"); return; }
    }
    if (e >= 0 && G.ents[e].owner == 0 && IS_BUILDING(G.ents[e].type) && !G.ents[e].done) {
        for (int i = 0; i < A.nsel; i++) if (G.ents[A.sel[i]].type == E_PEASANT) cmd_continue_build(A.sel[i], e); else cmd_move(A.sel[i], tx, ty, 0);
        return;
    }
    if (G.terrain[ty * MAPW + tx] == T_FOREST && G.vis[0][ty * MAPW + tx]) {
        for (int i = 0; i < A.nsel; i++) if (G.ents[A.sel[i]].type == E_PEASANT) cmd_harvest_tree(A.sel[i], tx, ty); else cmd_move(A.sel[i], tx, ty, 0);
        return;
    }
    group_move(tx, ty, 0);
}

static int place_tile_x(int wx, int t) { return clampi((wx - STAT[t].w * 8 + 8) / TILE, 0, MAPW - 1); }
static int place_tile_y(int wy, int t) { return clampi((wy - STAT[t].h * 8 + 8) / TILE, 0, MAPH - 1); }

/* ------------------------------------------------------------------ input */
static int in_view(int x, int y) { return x >= 0 && y >= 0 && x < VIEW_W && y < VIEW_H; }
static int in_mini(int x, int y) { return x >= MINI_X && y >= MINI_Y && x < MINI_X + 128 && y < MINI_Y + 128; }

static void left_down(int mx, int my) {
    Btn b[9]; int n = make_buttons(b);
    if (in_mini(mx, my)) { A.mini_drag = 1; center_cam((mx - MINI_X) * 8, (my - MINI_Y) * 8); return; }
    if (in_view(mx, my)) {
        int wx = mx + A.camx, wy = my + A.camy;
        if (A.place >= 0) {
            int tx = place_tile_x(wx, A.place), ty = place_tile_y(wy, A.place), builder = -1;
            for (int i = 0; i < A.nsel; i++) if (G.ents[A.sel[i]].type == E_PEASANT && G.ents[A.sel[i]].owner == 0) { builder = A.sel[i]; break; }
            if (builder < 0) { A.place = -1; return; }
            int r = cmd_build(builder, A.place, tx, ty);
            if (r) err_msg(r); else { add_mark(tx * TILE + STAT[A.place].w * 8, ty * TILE + STAT[A.place].h * 8, FX_MARK_MOVE); A.place = -1; }
            return;
        }
        if (A.cmdmode == 3) {
            A.cmdmode = 0; int e = vis_ent_at(wx, wy), any = 0;
            if (e >= 0) for (int i = 0; i < A.nsel; i++) if (G.ents[A.sel[i]].type == E_PEASANT) any |= cmd_repair(A.sel[i], e) == OK;
            say(any ? "Repairing" : "Pick one of your damaged buildings"); return;
        }
        if (A.cmdmode) {
            int m = A.cmdmode; A.cmdmode = 0;
            add_mark(wx, wy, m == 2 ? FX_MARK_ATK : FX_MARK_MOVE); group_move(wx / TILE, wy / TILE, m == 2); return;
        }
        A.dragging = 1; A.dx = mx; A.dy = my; return;
    }
    if (mx >= SIDE_X) {
        for (int i = 0; i < n; i++) {
            int x = BTN_X + (i % 3) * 52, y = BTN_Y + (i / 3) * 44;
            if (mx >= x && mx < x + 48 && my >= y && my < y + 40) { if (b[i].enabled) do_action(b[i].act); else btn_refuse(&b[i]); return; }
        }
        int f = sel_first();
        if (f >= 0 && A.nsel > 1) {                                             /* pick one unit out of a group */
            for (int i = 0; i < A.nsel; i++) { int x = 488 + (i % 5) * 30, y = 150 + (i / 5) * 32; if (mx >= x && mx < x + 28 && my >= y && my < y + 30) { A.sel[0] = A.sel[i]; A.nsel = 1; return; } }
        } else if (f >= 0 && G.ents[f].owner == 0 && IS_BUILDING(G.ents[f].type)) {
            for (int i = 0; i < G.ents[f].qlen; i++) { int x = 488 + i * 28; if (mx >= x && mx < x + 24 && my >= 190 && my < 214) cmd_cancel(f, i); }
        }
    }
}

static void left_up(int mx, int my) {
    A.mini_drag = 0;
    if (!A.dragging) return;
    A.dragging = 0;
    int ax = A.dx + A.camx, ay = A.dy + A.camy, bx = mx + A.camx, by = my + A.camy;
    int ddx = mx - A.dx, ddy = my - A.dy;
    if (ddx < 0) ddx = -ddx; if (ddy < 0) ddy = -ddy;
    if (ddx < 5 && ddy < 5) {
        int e = vis_ent_at(bx, by);
        if (e >= 0) { A.sel[0] = e; A.nsel = 1; A.bmenu = 0; } else A.nsel = 0;
    } else box_select(ax, ay, bx, by);
}

static void right_down(int mx, int my) {
    if (A.place >= 0 || A.cmdmode || A.bmenu) { A.place = -1; A.cmdmode = 0; A.bmenu = 0; return; }
    if (in_mini(mx, my)) {
        int tx = (mx - MINI_X) / 2, ty = (my - MINI_Y) / 2; int f = sel_first();
        if (f >= 0 && IS_UNIT(G.ents[f].type) && G.ents[f].owner == 0) { add_mark(tx * TILE + 8, ty * TILE + 8, FX_MARK_ATK); group_move(tx, ty, 1); }
        return;
    }
    if (in_view(mx, my)) context_order(mx + A.camx, my + A.camy);
}

static void key_press(int k) {
    if (k >= 'A' && k <= 'Z') k += 32;
    if (A.menu) {
        if (k == K_UP || k == K_DOWN) A.menu_sel = (A.menu_sel + (k == K_UP ? 2 : 1)) % 3;
        else if (k == K_ESC || k == K_F10) A.menu = 0;
        else if (k == K_ENTER) {
            if (A.menu_sel == 0) A.menu = 0; else if (A.menu_sel == 1) start_game(); else A.quit = 1;
        }
        return;
    }
    if (k == K_F10) { A.menu = 1; A.menu_sel = 0; return; }
    if (k == 'p') { A.paused = !A.paused; return; }
    if (k == K_ESC) {
        if (A.bmenu) A.bmenu = 0; else if (A.place >= 0 || A.cmdmode) { A.place = -1; A.cmdmode = 0; }
        else { A.menu = 1; A.menu_sel = 0; }
        return;
    }
    if (k == K_UP) A.camy -= 32; else if (k == K_DOWN) A.camy += 32; else if (k == K_LEFT) A.camx -= 32; else if (k == K_RIGHT) A.camx += 32;
    else if (k == ' ' && G.alert_tick) center_cam(G.alert_x * TILE, G.alert_y * TILE);
    else if (k == 'y' && A.nsel) { /* rally hint */ say("Right-click the ground to set a rally point"); }
    else {
        Btn b[9]; int n = make_buttons(b);
        for (int i = 0; i < n; i++) if (b[i].key == k && b[i].label) { if (b[i].enabled) do_action(b[i].act); else btn_refuse(&b[i]); break; }
    }
    clamp_cam();
}

/* ------------------------------------------------------------------ drawing the HUD */
static void draw_hud(int hover) {
    (void)hover;
    r_panel(SIDE_X, 0, 160, SCR_H, 0);
    r_minimap(MINI_X, MINI_Y, A.camx, A.camy, 0);
    /* info panel */
    r_panel(484, 142, 152, 86, 1);
    int f = sel_first(); char tb[24];
    if (f >= 0 && A.nsel == 1) {
        const Ent *e = &G.ents[f];
        r_portrait(e->type, e->owner, 490, 148, IS_UNIT(e->type) ? 2 : 1);
        r_text_shadow(528, 148, e->type == E_MINE ? "Gold Mine" : ent_name(e), e->owner == 1 ? 0xff9080 : COL_TEXT);
        if (e->type == E_MINE) { r_num(tb, e->res); r_text(528, 162, "Gold:", COL_TEXT); r_text(564, 162, tb, COL_GOLD); }
        else {
            char hb[24]; r_num(tb, e->hp); int l = 0; while (tb[l]) { hb[l] = tb[l]; l++; } hb[l++] = '/'; r_num(hb + l, e->maxhp);
            r_text(528, 160, hb, 0xa0e0a0);
            if (IS_UNIT(e->type)) {
                r_text(528, 170, "Armor", 0xa0a8c0); r_num(tb, unit_armor(e)); r_text(564, 170, tb, unit_armor(e) > STAT[e->type].armor ? 0x80e0ff : COL_TEXT);
                r_text(528, 180, "Damage", 0xa0a8c0); r_num(tb, unit_dmg(e)); unsigned dc = unit_dmg(e) > STAT[e->type].dmg ? 0x80e0ff : COL_TEXT; r_text(570, 180, tb, dc);
                char d2[8]; r_num(d2, unit_dmg(e) + STAT[e->type].dvar); int dl = r_text_w(tb); r_text(570 + dl, 180, "-", dc); r_text(576 + dl, 180, d2, dc);
                if (e->type == E_CLERIC) { r_text(490, 192, "Mana", 0xa0a8c0); r_rect(520, 193, 104, 5, 0x101018); r_rect(520, 193, 104 * e->mana / MANA_MAX, 5, 0x5080ff); r_text(490, 210, "Heals nearby wounded", 0xa0a8c0); }
                if (e->carry) { r_text(490, 200, e->carry_type ? "Carrying lumber" : "Carrying gold", e->carry_type ? COL_WOOD : COL_GOLD); }
                else if (e->order == O_HARVEST) r_text(490, 200, "Harvesting", 0xa0a8c0);
                else if (e->order == O_BUILD) r_text(490, 200, "Building", 0xa0a8c0);
                else if (e->order == O_REPAIR) r_text(490, 200, "Repairing", 0xa0a8c0);
                else if (e->order == O_ATTACK || e->order == O_ATTACKMOVE) r_text(490, 200, "Fighting", 0xff9080);
            } else {
                if (!e->done) { r_text(528, 170, "Under construction", 0xe0d080); r_rect(490, 210, 140, 6, 0x101018); r_rect(490, 210, 140 * (STAT[e->type].time - e->cons) / STAT[e->type].time, 6, 0xe0c030); }
                else if (e->owner == 0) {
                    for (int i = 0; i < e->qlen; i++) r_icon(queue_icon(e->queue[i]), 0, 488 + i * 28, 190);
                    if (e->qlen) { int q = e->queue[0], t = q >= QR_BASE ? RESEARCH[q - QR_BASE].time : STAT[q].time; r_rect(490, 218, 136, 5, 0x101018); r_rect(490, 218, 136 * e->qprog / t, 5, q >= QR_BASE ? 0xe0a040 : 0x40c0e0); }
                    else {
                        const char *d = "Ready";
                        switch (e->type) {
                        case E_TOWER: d = "Shoots enemies"; break; case E_FARM: d = "Supplies 4 food"; break;
                        case E_MILL: d = "Takes lumber"; break; case E_SMITH: d = "Forges upgrades"; break;
                        case E_STABLE: d = "Allows knights"; break; case E_CHURCH: d = "Trains clerics"; break;
                        case E_HALL: d = "Takes gold+lumber"; break; default: break;
                        }
                        r_text(528, 170, d, 0xa0a8c0);
                        if (e->type == E_SMITH || e->type == E_MILL) for (int rs = 0; rs < RS_N; rs++) if (RESEARCH[rs].at == e->type) {
                            char lv[24]; int l = 0; const char *nm = RESEARCH[rs].name; while (*nm) lv[l++] = *nm++; lv[l++] = ' '; r_num(lv + l, G.upg[0][rs]); while (lv[l]) l++; lv[l++] = '/'; lv[l++] = '0' + UPG_MAX; lv[l] = 0;
                            r_text(490, 192 + (rs == RS_ARMOR) * 10, lv, 0x80e0ff);
                        }
                    }
                }
            }
        }
    } else if (A.nsel > 1) {
        for (int i = 0; i < A.nsel; i++) {
            const Ent *e = &G.ents[A.sel[i]]; int x = 488 + (i % 5) * 30, y = 150 + (i / 5) * 32;
            r_rect(x, y, 28, 30, 0x20242e); r_portrait(e->type, e->owner, x + 6, y + 2, 1);
            r_rect(x + 2, y + 22, 24, 3, 0x401818); r_rect(x + 2, y + 22, 24 * e->hp / e->maxhp, 3, 0x40d040);
        }
        r_num(tb, A.nsel); r_text(490, 214, tb, COL_TEXT); r_text(500, 214, "units selected", 0xa0a8c0);
    } else r_text_center(560, 180, "Nothing selected", 0x707890);
    /* buttons */
    Btn b[9]; int n = make_buttons(b);
    for (int i = 0; i < 9; i++) {
        int x = BTN_X + (i % 3) * 52, y = BTN_Y + (i / 3) * 44;
        if (i >= n || !b[i].label) { r_button(x, y, 48, 40, 3); continue; }
        int hov = A.mx >= x && A.mx < x + 48 && A.my >= y && A.my < y + 40;
        r_button(x, y, 48, 40, !b[i].enabled ? 3 : hov ? 1 : 0);
        r_icon(b[i].icon, 0, x + 12, y + 2);
        char k[2] = { (char)(b[i].key >= 'a' && b[i].key <= 'z' ? b[i].key - 32 : b[i].key == K_ESC ? 'E' : b[i].key), 0 };
        r_text(x + 3, y + 3, k, b[i].enabled ? 0xffe880 : 0x707070);
        char c[16]; int l = 0; if (b[i].gold) { r_num(c, b[i].gold); l = r_text_w(c); r_text(x + 3, y + 29, c, b[i].enabled ? COL_GOLD : 0x806020); }
        if (b[i].wood) { r_num(c, b[i].wood); r_text(x + 3 + l + (l ? 3 : 0), y + 29, c, COL_WOOD); }
        if (!b[i].gold && !b[i].wood) r_text(x + 3, y + 29, b[i].label, 0xb0b8d0);
    }
    int tip = -1; for (int i = 0; i < n; i++) { int x = BTN_X + (i % 3) * 52, y = BTN_Y + (i / 3) * 44; if (b[i].label && A.mx >= x && A.mx < x + 48 && A.my >= y && A.my < y + 40) tip = i; }
    if (tip >= 0) {
        r_text(488, 366, b[tip].label, COL_TEXT);
        if (b[tip].req >= 0) { r_text(488, 376, "Needs", 0xff8070); r_text(524, 376, STAT[b[tip].req].name[0], 0xff8070); }
        else if (b[tip].req == -2) r_text(488, 376, "Researching...", 0xe0a040);
    } else { r_text(488, 366, "B build  P pause", 0x606880); r_text(488, 376, "F10 menu  Space alert", 0x606880); }
    /* bottom bar */
    r_panel(0, VIEW_H, VIEW_W, 32, 0);
    char nb[16];
    r_icon(IC_GOLD, 0, 8, VIEW_H + 4); r_num(nb, G.gold[0]); r_text_shadow(24, VIEW_H + 6, nb, COL_GOLD);
    r_icon(IC_WOOD, 0, 90, VIEW_H + 5); r_num(nb, G.lumber[0]); r_text_shadow(106, VIEW_H + 6, nb, COL_WOOD);
    r_icon(IC_FOOD, 0, 172, VIEW_H + 4); char fb[16]; r_num(fb, G.used[0]); int l = 0; while (fb[l]) l++; fb[l++] = '/'; r_num(fb + l, G.cap[0]);
    r_text_shadow(188, VIEW_H + 6, fb, G.used[0] >= G.cap[0] ? 0xff6050 : COL_TEXT);
    int secs = (int)G.tick / TICKS_PER_SEC; char tm[12]; r_num(tm, secs / 60); l = 0; while (tm[l]) l++; tm[l++] = ':'; tm[l++] = (char)('0' + secs % 60 / 10); tm[l++] = (char)('0' + secs % 10); tm[l] = 0;
    r_text(440, VIEW_H + 6, tm, 0x909ab0);
    if (A.msg_ttl > 0) r_text_shadow(8, VIEW_H + 20, A.msg, 0xf0f0c0);
}

static void draw_menu(void) {
    r_shade(0, 0, VIEW_W, VIEW_H, 5);
    r_panel(150, 90, 180, 150, 0); r_text_center(240, 100, "NOVA REALMS", COL_GOLD);
    static const char *it[3] = { "Resume", "Restart", "Quit to Nova" };
    for (int i = 0; i < 3; i++) { r_button(170, 124 + i * 36, 140, 28, A.menu_sel == i ? 1 : 0); r_text_center(240, 134 + i * 36, it[i], COL_TEXT); }
}

static void draw_title(int mx, int my) {
    (void)mx; (void)my;
    r_title_bg(A.frame);
    r_text_big(110, 36, "NOVA REALMS", COL_GOLD, 5);
    r_text_center(320, 90, "A real-time strategy skirmish: Kingdom vs Marauders", 0xe8e0d0);
    static const char *maps[3] = { "Greenwood", "Lakeside", "Highlands" }, *diffs[2] = { "Easy", "Normal" };
    r_panel(40, 130, 330, 190, 0);
    r_text(56, 140, "Map", 0xa0a8c0);
    for (int i = 0; i < 3; i++) { r_button(56 + i * 104, 154, 98, 24, A.map == i ? 2 : (A.title_sel == 0 && 0) ? 1 : 0); r_text_center(105 + i * 104, 162, maps[i], A.map == i ? COL_GOLD : COL_TEXT); }
    r_text(56, 190, "Difficulty", 0xa0a8c0);
    for (int i = 0; i < 2; i++) { r_button(56 + i * 104, 204, 98, 24, A.diff == i ? 2 : 0); r_text_center(105 + i * 104, 212, diffs[i], A.diff == i ? COL_GOLD : COL_TEXT); }
    r_button(56, 246, 150, 30, A.title_sel == 2 ? 1 : 0); r_text_center(131, 257, "Start Game", COL_TEXT);
    r_button(220, 246, 100, 30, A.title_sel == 3 ? 1 : 0); r_text_center(270, 257, "Quit", COL_TEXT);
    r_text(56, 290, "Arrows+Enter or mouse. In game: B build, T train", 0x8088a0);
    r_panel(398, 130, 190, 190, 0);
    r_text(408, 138, "Preview", 0xa0a8c0);
    r_minimap(430, 160, 9999, 9999, -1);
    r_text(24, 334, "Gold, lumber and farms. Mill, blacksmith, stables and church open knights, catapults,", 0xd0d0e0);
    r_text(24, 346, "clerics and upgrades. Destroy every enemy building and unit.", 0xd0d0e0);
}

static void draw_end(void) {
    r_shade(0, 0, SCR_W, SCR_H, 5);
    int win = G.winner == 0;
    r_panel(170, 70, 300, 250, 0);
    { const char *t = win ? "VICTORY" : "DEFEAT"; r_text_big(320 - r_text_w(t) * 3 / 2, 84, t, win ? COL_GOLD : 0xff6050, 3); }
    r_text_center(320, 124, win ? "The Marauders are vanquished." : "Your kingdom has fallen.", COL_TEXT);
    static const char *lab[7] = { "Time", "Units trained", "Enemies slain", "Units lost", "Gold mined", "Lumber cut", "Upgrades" };
    int secs = (int)G.tick / TICKS_PER_SEC, val[7] = { 0, G.st[0].trained, G.st[0].kills, G.st[0].lost, G.st[0].gold_mined, G.st[0].wood_cut, G.st[0].researched };
    for (int i = 0; i < 7; i++) {
        char nb[16]; r_text(200, 150 + i * 18, lab[i], 0xa0a8c0);
        if (i == 0) { r_num(nb, secs / 60); int l = 0; while (nb[l]) l++; nb[l++] = ':'; nb[l++] = (char)('0' + secs % 60 / 10); nb[l++] = (char)('0' + secs % 10); nb[l] = 0; } else r_num(nb, val[i]);
        r_text(380, 150 + i * 18, nb, COL_TEXT);
    }
    r_button(250, 280, 140, 28, 1); r_text_center(320, 290, "Back to title", COL_TEXT);
}

/* ------------------------------------------------------------------ frame */
int app_frame(const Input *in, unsigned now) {
    int dt = A.last_ms ? (int)(now - A.last_ms) : 50; A.last_ms = now; if (dt > 200) dt = 200; if (dt < 0) dt = 0;
    A.frame++;
    int mx = clampi(in->mx, 0, SCR_W - 1), my = clampi(in->my, 0, SCR_H - 1);
    int lpress = (in->buttons & 1) && !(A.prev_buttons & 1), lrel = !(in->buttons & 1) && (A.prev_buttons & 1), rpress = (in->buttons & 2) && !(A.prev_buttons & 2);
    A.prev_buttons = in->buttons; A.mx = mx; A.my = my;
    if (A.msg_ttl > 0) A.msg_ttl--;

    if (A.scene == S_TITLE) {
        int changed = 0;
        for (int i = 0; i < in->nkeys; i++) {
            int k = in->keys[i];
            if (k == K_UP) A.title_sel = (A.title_sel + 3) % 4; else if (k == K_DOWN) A.title_sel = (A.title_sel + 1) % 4;
            else if (k == K_LEFT || k == K_RIGHT) {
                int d = k == K_RIGHT ? 1 : -1;
                if (A.title_sel == 0) { A.map = (A.map + 3 + d) % 3; changed = 1; } else if (A.title_sel == 1) A.diff = 1 - A.diff;
            } else if (k == K_ENTER) { if (A.title_sel == 3) A.quit = 1; else start_game(); }
            else if (k == K_ESC) A.quit = 1;
            else if (k >= '1' && k <= '3') { A.map = k - '1'; changed = 1; }
        }
        if (lpress) {
            for (int i = 0; i < 3; i++) if (mx >= 56 + i * 104 && mx < 154 + i * 104 && my >= 154 && my < 178) { A.map = i; changed = 1; }
            for (int i = 0; i < 2; i++) if (mx >= 56 + i * 104 && mx < 154 + i * 104 && my >= 204 && my < 228) A.diff = i;
            if (mx >= 56 && mx < 206 && my >= 246 && my < 276) start_game();
            else if (mx >= 220 && mx < 320 && my >= 246 && my < 276) A.quit = 1;
        }
        if (changed && A.scene == S_TITLE) title_preview();
        if (A.scene == S_TITLE) { draw_title(mx, my); r_cursor(mx, my, 0); }
        if (A.scene == S_PLAY) goto play_render;
        return A.quit;
    }

    if (A.scene == S_END) {
        for (int i = 0; i < in->nkeys; i++) if (in->keys[i] == K_ENTER || in->keys[i] == K_ESC) { A.scene = S_TITLE; title_preview(); return A.quit; }
        if (lpress && mx >= 250 && mx < 390 && my >= 280 && my < 308) { A.scene = S_TITLE; title_preview(); return A.quit; }
        goto play_render;
    }

    /* ---- playing ---- */
    sel_clean();
    for (int i = 0; i < in->nkeys; i++) key_press(in->keys[i]);
    if (A.menu) {
        if (lpress) for (int i = 0; i < 3; i++) if (mx >= 170 && mx < 310 && my >= 124 + i * 36 && my < 152 + i * 36) { A.menu_sel = i; if (i == 0) A.menu = 0; else if (i == 1) start_game(); else A.quit = 1; }
    } else {
        if (lpress) left_down(mx, my);
        if (A.mini_drag && (in->buttons & 1) && in_mini(mx, my)) center_cam((mx - MINI_X) * 8, (my - MINI_Y) * 8);
        if (lrel) left_up(mx, my);
        if (rpress) right_down(mx, my);
        /* edge scrolling */
        int sp = dt * 3 / 10 + 1;
        if (mx <= 1) A.camx -= sp; if (mx >= SCR_W - 2) A.camx += sp; if (my <= 1) A.camy -= sp; if (my >= SCR_H - 2) A.camy += sp;
        clamp_cam();
        if (!A.paused) {
            A.acc += dt; int n = 0;
            while (A.acc >= 1000 / TICKS_PER_SEC && n < 4) { A.acc -= 1000 / TICKS_PER_SEC; game_tick(); n++; }
            if (A.acc > 200) A.acc = 0;
            for (int i = 0; i < 6; i++) if (A.marks[i].ttl > 0 && (A.frame & 1)) A.marks[i].ttl--;
        }
        if (G.alert_tick && G.alert_tick != A.last_alert) { A.last_alert = G.alert_tick; say("Your forces are under attack! (Space: jump)"); }
        if (G.over && A.scene == S_PLAY) { if (++A.end_delay > 40) A.scene = S_END; }
    }

play_render:
    r_world(A.camx, A.camy, (int)G.tick, 0);
    sel_clean();
    int hover = in_view(mx, my) && !A.menu && A.scene == S_PLAY ? vis_ent_at(mx + A.camx, my + A.camy) : -1;
    r_selection(A.camx, A.camy, A.sel, A.nsel, hover);
    r_clip(0, 0, VIEW_W, VIEW_H);
    for (int i = 0; i < 6; i++) if (A.marks[i].ttl > 0) r_marker(A.marks[i].x - A.camx, A.marks[i].y - A.camy, A.marks[i].kind, A.marks[i].ttl);
    r_noclip();
    if (A.place >= 0 && in_view(mx, my) && !A.menu) {
        int tx = place_tile_x(mx + A.camx, A.place), ty = place_tile_y(my + A.camy, A.place);
        r_ghost(A.camx, A.camy, A.place, tx, ty, can_place(0, A.place, tx, ty), 0);
    }
    if (A.dragging && in_view(mx, my)) { r_clip(0, 0, VIEW_W, VIEW_H); int x0 = A.dx < mx ? A.dx : mx, y0 = A.dy < my ? A.dy : my; r_box(x0, y0, (mx > A.dx ? mx - A.dx : A.dx - mx) + 1, (my > A.dy ? my - A.dy : A.dy - my) + 1, 0x60ff80); r_noclip(); }
    draw_hud(hover);
    if (A.paused && !A.menu && A.scene == S_PLAY) { r_text_center(240, 150, "PAUSED", COL_GOLD); }
    if (A.menu) draw_menu();
    if (A.scene == S_END) draw_end();
    int ck = (hover >= 0 && G.ents[hover].owner == 1) || A.cmdmode == 2 ? 1 : 0;
    r_cursor(mx, my, ck);
    return A.quit;
}
