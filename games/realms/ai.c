/*
 * ai.c - the computer opponent.  It plays by the same rules as the player (same commands, same costs):
 * every second or so it looks at what it owns and decides: put idle peasants to work, keep supply ahead,
 * build barracks / towers / a second town hall, train a mixed army, defend the base and launch waves.
 */
#include "game.h"

static int iabs_(int v) { return v < 0 ? -v : v; }

/* A peasant that is not already building, preferring idle ones and ones close to (tx,ty). */
static int pick_builder(int p, int tx, int ty) {
    int best = -1, bs = 1 << 30;
    for (int i = 0; i < MAXENT; i++) {
        const Ent *e = &G.ents[i];
        if (!e->alive || e->owner != p || e->type != E_PEASANT || e->order == O_BUILD || e->hidden || e->carry) continue;
        int s = (e->tx - tx) * (e->tx - tx) + (e->ty - ty) * (e->ty - ty) + (e->order == O_IDLE ? 0 : 60);
        if (s < bs) { bs = s; best = i; }
    }
    return best;
}

static int try_build(int p, int type, int ax, int ay, int minr, int maxr) {
    if (G.gold[p] < STAT[type].gold || G.lumber[p] < STAT[type].wood) return 0;
    int x, y;
    if (!find_site(p, type, ax, ay, minr, maxr, &x, &y)) return 0;
    int b = pick_builder(p, x, y);
    if (b < 0) return 0;
    return cmd_build(b, type, x, y) == OK;
}

static int army_member(const Ent *e, int p) { return e->alive && e->owner == p && IS_UNIT(e->type) && e->type != E_PEASANT; }
static int first_done(int p, int type) {
    for (int i = 0; i < MAXENT; i++) { const Ent *e = &G.ents[i]; if (e->alive && e->owner == p && e->type == type && e->done) return i; }
    return -1;
}

void ai_think(int p) {
    AIState *a = &G.ai[p];
    int normal = G.difficulty >= 1, en = 1 - p;
    a->next_think = (int)G.tick + (normal ? 20 : 36);

    int hall = -1;
    for (int i = 0; i < MAXENT; i++) if (G.ents[i].alive && G.ents[i].owner == p && G.ents[i].type == E_HALL && G.ents[i].done) { hall = i; break; }
    int hx = G.start[p][0] + 1, hy = G.start[p][1] + 1;
    if (hall >= 0) { hx = G.ents[hall].tx + 1; hy = G.ents[hall].ty + 1; }

    /* census */
    int npeas = 0, nwood = 0, nfarm = 0, nfarm_done = 0, nbar = 0, nbar_done = 0, ntow = 0, nhall = 0, builders = 0, army = 0, queued_peas = 0;
    int nmill = 0, nmill_done = 0, nsmith = 0, nstable = 0, nchurch = 0;
    for (int i = 0; i < MAXENT; i++) {
        const Ent *e = &G.ents[i]; if (!e->alive || e->owner != p) continue;
        switch (e->type) {
        case E_PEASANT: npeas++; if (e->order == O_HARVEST && e->rtype == 1) nwood++; if (e->order == O_BUILD) builders++; break;
        case E_FARM: nfarm++; nfarm_done += e->done; break;
        case E_BARRACKS: nbar++; nbar_done += e->done; break;
        case E_TOWER: ntow++; break;
        case E_MILL: nmill++; nmill_done += e->done; break;
        case E_SMITH: nsmith++; break;
        case E_STABLE: nstable++; break;
        case E_CHURCH: nchurch++; break;
        case E_HALL: nhall++; queued_peas += e->qlen; break;
        default: if (army_member(e, p)) army++;
        }
    }

    /* 1. idle peasants go to work: keep about 40% on lumber */
    for (int i = 0; i < MAXENT; i++) {
        Ent *e = &G.ents[i];
        if (!e->alive || e->owner != p || e->type != E_PEASANT || e->order != O_IDLE || e->hidden || hall < 0) continue;
        int wantwood = (nwood * 100 < npeas * 28 || G.lumber[p] < 80) && G.lumber[p] < 500;
        int tx, ty;
        if (wantwood && find_tree(hx, hy, 18, &tx, &ty)) { cmd_harvest_tree(i, tx, ty); nwood++; continue; }
        int best = -1, bd = 1 << 30;
        for (int m = 0; m < MAXENT; m++) {
            const Ent *me = &G.ents[m]; if (!me->alive || me->type != E_MINE || me->res <= 0) continue;
            int d = (me->tx - e->tx) * (me->tx - e->tx) + (me->ty - e->ty) * (me->ty - e->ty), crowd = 0;
            for (int k = 0; k < MAXENT; k++) { const Ent *w = &G.ents[k]; if (w->alive && w->owner == p && w->order == O_HARVEST && w->rtype == 0 && w->tidx == m) crowd++; }
            d += crowd * 90;                                  /* one miner works at a time: spread out */
            if (d < bd && d < 26 * 26) { bd = d; best = m; }
        }
        if (best >= 0) cmd_harvest_mine(i, best);
    }

    /* lumber piling up: move a chopper (not carrying) to the mines */
    if (G.lumber[p] > 600 && nwood > 2) {
        for (int i = 0; i < MAXENT; i++) { Ent *e = &G.ents[i]; if (e->alive && e->owner == p && e->type == E_PEASANT && e->order == O_HARVEST && e->rtype == 1 && !e->carry && e->task == H_GOTO) { cmd_stop(i); break; } }
    }
    /* 2. supply: build a farm when headroom runs low */
    int pending_farms = nfarm - nfarm_done;
    if (G.cap[p] - G.used[p] <= 3 && pending_farms == 0 && G.cap[p] < MAX_SUPPLY && builders < 2) {
        if (try_build(p, E_FARM, hx, hy, 5, 12)) pending_farms++;
    }
    /* 3. barracks (as soon as the economy runs), second one on normal */
    int want_bar = normal ? (G.gold[p] > 700 && nhall > 1 ? 3 : (army >= 5 || npeas >= 12 ? 2 : 1)) : 1;
    if (nbar < want_bar && npeas >= 6 && builders < 2 && G.cap[p] - G.used[p] > -1) try_build(p, E_BARRACKS, hx, hy, 5, 13);
    /* 4. peasants */
    int ptarget = normal ? 14 + (nhall > 1 ? 6 : 0) : 8;
    if (hall >= 0 && G.ents[hall].qlen < 2 && npeas + queued_peas < ptarget && (nbar > 0 || G.gold[p] > 120 || npeas < 5)) cmd_train(hall, E_PEASANT);
    /* 5. expansion: a second town hall near another mine */
    if (normal && nhall == 1 && !a->expanded && npeas >= 10 && G.gold[p] >= 300 && G.lumber[p] >= 200 && builders < 2) {
        int best = -1, bd = 1 << 30;
        for (int m = 0; m < MAXENT; m++) {
            const Ent *me = &G.ents[m]; if (!me->alive || me->type != E_MINE || me->res < 1500) continue;
            int d = (me->tx - hx) * (me->tx - hx) + (me->ty - hy) * (me->ty - hy);
            if (d > 10 * 10 && d < bd) { bd = d; best = m; }
        }
        int x, y;
        if (best >= 0 && find_site(p, E_HALL, G.ents[best].tx + 1, G.ents[best].ty + 1, 4, 9, &x, &y)) {
            int b = pick_builder(p, x, y);
            if (b >= 0 && cmd_build(b, E_HALL, x, y) == OK) a->expanded = 1;
        }
    }
    /* 5b. the tech tree: lumber mill, blacksmith, then (normal) stables and a church */
    if (builders < 2 && nbar_done > 0) {
        if (nmill == 0 && npeas >= 7) try_build(p, E_MILL, hx, hy, 5, 12);
        else if (nsmith == 0 && army >= 2) try_build(p, E_SMITH, hx, hy, 5, 13);
        else if (normal && nstable == 0 && army >= 5 && G.gold[p] > 350 && missing_req(p, E_STABLE) < 0) try_build(p, E_STABLE, hx, hy, 5, 14);
        else if (normal && nchurch == 0 && army >= 7 && G.gold[p] > 400 && nmill_done) try_build(p, E_CHURCH, hx, hy, 5, 14);
    }
    /* 5c. upgrades once the economy has a surplus */
    for (int rs = 0; rs < RS_N; rs++) {
        int b = first_done(p, RESEARCH[rs].at), g, w;
        if (b < 0 || G.ents[b].qlen || !research_cost(p, rs, &g, &w)) continue;
        if (G.gold[p] >= g + (normal ? 250 : 450) && G.lumber[p] >= w + 100) cmd_research(b, rs);
    }
    /* 6. towers on normal once the army exists */
    if (normal && nmill_done > 0 && ntow < 2 && army >= 6 && nbar_done > 0 && builders < 2 && G.gold[p] > 300) {
        int ex = G.start[en][0], ey = G.start[en][1];
        int tx = hx + (ex > hx ? 6 : -6), ty = hy + (ey > hy ? 4 : -4) + ntow * 4;
        try_build(p, E_TOWER, tx, ty, 0, 6);
    }
    /* 7. army production */
    int nfoot = 0, narch = 0, nknight = 0, ncat = 0, nclr = 0;
    for (int i = 0; i < MAXENT; i++) { const Ent *e = &G.ents[i]; if (e->alive && e->owner == p) { nfoot += e->type == E_FOOTMAN; narch += e->type == E_ARCHER; nknight += e->type == E_KNIGHT; ncat += e->type == E_CATAPULT; nclr += e->type == E_CLERIC; } }
    for (int i = 0; i < MAXENT; i++) { const Ent *e = &G.ents[i]; if (e->alive && e->owner == p && IS_BUILDING(e->type)) for (int k = 0; k < e->qlen; k++) { int t = e->queue[k]; nknight += t == E_KNIGHT; ncat += t == E_CATAPULT; nclr += t == E_CLERIC; } }
    { int c = first_done(p, E_CHURCH); if (c >= 0 && G.ents[c].qlen == 0 && nclr < (normal ? 2 : 1)) { cmd_train(c, E_CLERIC); nclr++; } }
    for (int i = 0; i < MAXENT; i++) {
        Ent *b = &G.ents[i];
        if (!b->alive || b->owner != p || b->type != E_BARRACKS || !b->done) continue;
        if (b->rkind == R_NONE) { int sx, sy; if (free_tile_near(hx + (G.start[en][0] > hx ? 7 : -7), hy + (G.start[en][1] > hy ? 5 : -5), 1, 1, &sx, &sy)) cmd_rally(i, sx, sy); }
        int keep = normal ? (G.gold[p] > 500 ? 4 : 2) : 1;
        if (b->qlen >= keep) continue;
        int want_arch = nfoot + nknight >= 2 * narch + 2, r = ERR_BAD;
        if (ncat < (normal ? 2 : 1) && missing_req(p, E_CATAPULT) < 0 && narch + nfoot >= 4) { r = cmd_train(i, E_CATAPULT); if (r == OK) { ncat++; continue; } }
        if (missing_req(p, E_KNIGHT) < 0 && nknight * 2 < nfoot + 1) { r = cmd_train(i, E_KNIGHT); if (r == OK) { nknight++; continue; } }
        r = want_arch ? cmd_train(i, E_ARCHER) : cmd_train(i, E_FOOTMAN);
        if (r == ERR_WOOD) r = cmd_train(i, E_FOOTMAN);
        if (r == OK) { if (want_arch) narch++; else nfoot++; }
    }
    if (hall >= 0 && G.ents[hall].rkind == R_NONE) {                      /* new peasants go straight to the nearest mine */
        int best = -1, bd = 1 << 30;
        for (int m = 0; m < MAXENT; m++) { const Ent *me = &G.ents[m]; if (me->alive && me->type == E_MINE && me->res > 0) { int d = (me->tx - hx) * (me->tx - hx) + (me->ty - hy) * (me->ty - hy); if (d < bd) { bd = d; best = m; } } }
        if (best >= 0) cmd_rally(hall, G.ents[best].tx + 1, G.ents[best].ty + 1);
    }

    /* 8. defence: enemy fighters near any of my buildings pull the whole army home */
    int threat = -1;
    for (int i = 0; i < MAXENT && threat < 0; i++) {
        const Ent *e = &G.ents[i]; if (!e->alive || e->owner != en || e->hidden) continue;
        for (int j = 0; j < MAXENT; j++) {
            const Ent *m = &G.ents[j]; if (!m->alive || m->owner != p || !(m->type >= E_HALL && m->type != E_MINE)) continue;
            int dx = e->tx - m->tx, dy = e->ty - m->ty;
            if (dx * dx + dy * dy <= 12 * 12) { threat = i; break; }
        }
    }
    if (threat >= 0) {
        for (int i = 0; i < MAXENT; i++) {
            Ent *u = &G.ents[i]; if (!army_member(u, p)) continue;
            if (u->order == O_IDLE || (u->order == O_ATTACKMOVE && (iabs_(u->gx0 - G.ents[threat].tx) > 4 || iabs_(u->gy0 - G.ents[threat].ty) > 4))) cmd_move(i, G.ents[threat].tx, G.ents[threat].ty, 1);
        }
        return;
    }

    /* 9. waves */
    int need = normal ? 9 + 3 * a->wave : 10 + 3 * a->wave;
    if ((int)G.tick < (normal ? 4800 : 7200)) need = 1000;
    if (a->attacking) {
        if (army <= 1) { a->attacking = 0; }
        else {
            /* target: the enemy thing closest to our army's first member */
            int cx = hx, cy = hy, found = 0;
            for (int i = 0; i < MAXENT; i++) if (army_member(&G.ents[i], p)) { cx = G.ents[i].tx; cy = G.ents[i].ty; found = 1; break; }
            (void)found;
            int tgt = -1, bd = 1 << 30;
            for (int i = 0; i < MAXENT; i++) {
                const Ent *e = &G.ents[i]; if (!e->alive || e->owner != en) continue;
                int d = (e->tx - cx) * (e->tx - cx) + (e->ty - cy) * (e->ty - cy) - (IS_BUILDING(e->type) ? 100 : 0);
                if (d < bd) { bd = d; tgt = i; }
            }
            if (tgt >= 0) for (int i = 0; i < MAXENT; i++) {
                Ent *u = &G.ents[i]; if (!army_member(u, p)) continue;
                if (u->order == O_IDLE) cmd_move(i, G.ents[tgt].tx, G.ents[tgt].ty, 1);
            }
        }
    } else if (army >= need) {
        a->attacking = 1; a->wave++; a->attacks_launched++; a->last_attack_tick = (int)G.tick;
        int tgt = -1, bd = 1 << 30;
        for (int i = 0; i < MAXENT; i++) {
            const Ent *e = &G.ents[i]; if (!e->alive || e->owner != en) continue;
            int d = (e->tx - hx) * (e->tx - hx) + (e->ty - hy) * (e->ty - hy);
            if (d < bd) { bd = d; tgt = i; }
        }
        if (tgt >= 0) for (int i = 0; i < MAXENT; i++) if (army_member(&G.ents[i], p)) cmd_move(i, G.ents[tgt].tx, G.ents[tgt].ty, 1);
    }
}
