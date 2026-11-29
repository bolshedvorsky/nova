//! The computer opponent (port of games/realms/ai.c). It plays by the same rules as the player (same commands, same
//! costs): every second or so it puts idle peasants to work, keeps supply ahead, builds barracks / towers / a second
//! town hall, trains a mixed army, defends the base and launches waves.
use crate::game::*;

fn army_member(e: &Ent, p: i32) -> bool { e.alive && e.owner == p && is_unit(e.typ) && e.typ != E_PEASANT }

impl Game {
    fn first_done(&self, p: i32, typ: i32) -> Option<usize> {
        self.ents.iter().position(|e| e.alive && e.owner == p && e.typ == typ && e.done)
    }
    /// A peasant that is not already building, preferring idle ones and ones close to (tx,ty).
    fn pick_builder(&self, p: i32, tx: i32, ty: i32) -> Option<usize> {
        let (mut best, mut bs) = (None, 1 << 30);
        for (i, e) in self.ents.iter().enumerate() {
            if !e.alive || e.owner != p || e.typ != E_PEASANT || e.order == O_BUILD || e.hidden || e.carry != 0 { continue; }
            let s = (e.tx - tx) * (e.tx - tx) + (e.ty - ty) * (e.ty - ty) + if e.order == O_IDLE { 0 } else { 60 };
            if s < bs { bs = s; best = Some(i); }
        }
        best
    }
    fn try_build(&mut self, p: i32, typ: i32, ax: i32, ay: i32, minr: i32, maxr: i32) -> bool {
        let s = &STAT[typ as usize];
        if self.gold[p as usize] < s.gold || self.lumber[p as usize] < s.wood { return false; }
        let Some((x, y)) = self.find_site(p, typ, ax, ay, minr, maxr) else { return false };
        let Some(b) = self.pick_builder(p, x, y) else { return false };
        self.cmd_build(b, typ, x, y) == OK
    }

    #[allow(unused_assignments)]
    pub fn ai_think(&mut self, p: usize) {
        let pi = p as i32;
        let normal = self.difficulty >= 1; let en = 1 - pi; let enu = en as usize;
        self.ai[p].next_think = self.tick as i32 + if normal { 20 } else { 36 };

        let hall = (0..MAXENT).find(|&i| { let e = &self.ents[i]; e.alive && e.owner == pi && e.typ == E_HALL && e.done });
        let (mut hx, mut hy) = (self.start[p][0] + 1, self.start[p][1] + 1);
        if let Some(h) = hall { hx = self.ents[h].tx + 1; hy = self.ents[h].ty + 1; }

        // census
        let (mut nmill, mut nmill_done, mut nsmith, mut nstable, mut nchurch) = (0, 0, 0, 0, 0);
        let (mut npeas, mut nwood, mut nfarm, mut nfarm_done, mut nbar, mut nbar_done, mut ntow, mut nhall, mut builders, mut army, mut queued_peas) = (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        for e in self.ents.iter() {
            if !e.alive || e.owner != pi { continue; }
            match e.typ {
                E_PEASANT => { npeas += 1; if e.order == O_HARVEST && e.rtype == 1 { nwood += 1; } if e.order == O_BUILD { builders += 1; } }
                E_FARM => { nfarm += 1; nfarm_done += e.done as i32; }
                E_BARRACKS => { nbar += 1; nbar_done += e.done as i32; }
                E_TOWER => ntow += 1,
                E_MILL => { nmill += 1; nmill_done += e.done as i32; }
                E_SMITH => nsmith += 1,
                E_STABLE => nstable += 1,
                E_CHURCH => nchurch += 1,
                E_HALL => { nhall += 1; queued_peas += e.qlen; }
                _ => if army_member(e, pi) { army += 1; },
            }
        }

        // 1. idle peasants go to work: keep about 40% on lumber
        for i in 0..MAXENT {
            let e = &self.ents[i];
            if !e.alive || e.owner != pi || e.typ != E_PEASANT || e.order != O_IDLE || e.hidden || hall.is_none() { continue; }
            let (ex, ey) = (e.tx, e.ty);
            let wantwood = (nwood * 100 < npeas * 28 || self.lumber[p] < 80) && self.lumber[p] < 500;
            if wantwood { if let Some((tx, ty)) = self.find_tree(hx, hy, 18) { self.cmd_harvest_tree(i, tx, ty); nwood += 1; continue; } }
            let (mut best, mut bd) = (None, 1 << 30);
            for m in 0..MAXENT {
                let me = &self.ents[m]; if !me.alive || me.typ != E_MINE || me.res <= 0 { continue; }
                let mut d = (me.tx - ex) * (me.tx - ex) + (me.ty - ey) * (me.ty - ey);
                let crowd = self.ents.iter().filter(|w| w.alive && w.owner == pi && w.order == O_HARVEST && w.rtype == 0 && w.tidx == m).count() as i32;
                d += crowd * 90;                                  // one miner works at a time: spread out
                if d < bd && d < 26 * 26 { bd = d; best = Some(m); }
            }
            if let Some(m) = best { self.cmd_harvest_mine(i, m); }
        }

        // lumber piling up: move a chopper (not carrying) to the mines
        if self.lumber[p] > 600 && nwood > 2 {
            for i in 0..MAXENT {
                let e = &self.ents[i];
                if e.alive && e.owner == pi && e.typ == E_PEASANT && e.order == O_HARVEST && e.rtype == 1 && e.carry == 0 && e.task == H_GOTO { self.cmd_stop(i); break; }
            }
        }
        // 2. supply: build a farm when headroom runs low
        let mut pending_farms = nfarm - nfarm_done;
        if self.cap[p] - self.used[p] <= 3 && pending_farms == 0 && self.cap[p] < MAX_SUPPLY && builders < 2 && self.try_build(pi, E_FARM, hx, hy, 5, 12) { pending_farms += 1; }
        let _ = pending_farms;
        // 3. barracks (as soon as the economy runs), second one on normal
        let want_bar = if normal { if self.gold[p] > 700 && nhall > 1 { 3 } else if army >= 5 || npeas >= 12 { 2 } else { 1 } } else { 1 };
        if nbar < want_bar && npeas >= 6 && builders < 2 && self.cap[p] - self.used[p] > -1 { self.try_build(pi, E_BARRACKS, hx, hy, 5, 13); }
        // 4. peasants
        let ptarget = if normal { 14 + if nhall > 1 { 6 } else { 0 } } else { 8 };
        if let Some(h) = hall {
            if self.ents[h].qlen < 2 && npeas + queued_peas < ptarget && (nbar > 0 || self.gold[p] > 120 || npeas < 5) { self.cmd_train(h, E_PEASANT); }
        }
        // 5. expansion: a second town hall near another mine
        if normal && nhall == 1 && !self.ai[p].expanded && npeas >= 10 && self.gold[p] >= 300 && self.lumber[p] >= 200 && builders < 2 {
            let (mut best, mut bd) = (None, 1 << 30);
            for m in 0..MAXENT {
                let me = &self.ents[m]; if !me.alive || me.typ != E_MINE || me.res < 1500 { continue; }
                let d = (me.tx - hx) * (me.tx - hx) + (me.ty - hy) * (me.ty - hy);
                if d > 10 * 10 && d < bd { bd = d; best = Some(m); }
            }
            if let Some(b) = best {
                let (bx, by) = (self.ents[b].tx + 1, self.ents[b].ty + 1);
                if let Some((x, y)) = self.find_site(pi, E_HALL, bx, by, 4, 9) {
                    if let Some(bd) = self.pick_builder(pi, x, y) { if self.cmd_build(bd, E_HALL, x, y) == OK { self.ai[p].expanded = true; } }
                }
            }
        }
        // 5b. the tech tree: lumber mill, blacksmith, then (normal) stables and a church
        if builders < 2 && nbar_done > 0 {
            if nmill == 0 && npeas >= 7 { self.try_build(pi, E_MILL, hx, hy, 5, 12); }
            else if nsmith == 0 && army >= 2 { self.try_build(pi, E_SMITH, hx, hy, 5, 13); }
            else if normal && nstable == 0 && army >= 5 && self.gold[p] > 350 && self.missing_req(pi, E_STABLE) < 0 { self.try_build(pi, E_STABLE, hx, hy, 5, 14); }
            else if normal && nchurch == 0 && army >= 7 && self.gold[p] > 400 && nmill_done != 0 { self.try_build(pi, E_CHURCH, hx, hy, 5, 14); }
        }
        // 5c. upgrades once the economy has a surplus
        for rs in 0..RS_N {
            let Some(b) = self.first_done(pi, RESEARCH[rs].at) else { continue };
            if self.ents[b].qlen != 0 { continue; }
            let Some((_, g, w)) = self.research_cost(pi, rs) else { continue };
            if self.gold[p] >= g + if normal { 250 } else { 450 } && self.lumber[p] >= w + 100 { self.cmd_research(b, rs); }
        }
        // 6. towers on normal once the army exists
        if normal && nmill_done > 0 && ntow < 2 && army >= 6 && nbar_done > 0 && builders < 2 && self.gold[p] > 300 {
            let (ex, ey) = (self.start[enu][0], self.start[enu][1]);
            let tx = hx + if ex > hx { 6 } else { -6 }; let ty = hy + if ey > hy { 4 } else { -4 } + ntow * 4;
            self.try_build(pi, E_TOWER, tx, ty, 0, 6);
        }
        // 7. army production
        let (mut nfoot, mut narch, mut nknight, mut ncat, mut nclr) = (0, 0, 0, 0, 0);
        for e in self.ents.iter() {
            if e.alive && e.owner == pi { nfoot += (e.typ == E_FOOTMAN) as i32; narch += (e.typ == E_ARCHER) as i32; nknight += (e.typ == E_KNIGHT) as i32; ncat += (e.typ == E_CATAPULT) as i32; nclr += (e.typ == E_CLERIC) as i32; }
        }
        for e in self.ents.iter() {
            if e.alive && e.owner == pi && is_building(e.typ) { for k in 0..e.qlen as usize { let t = e.queue[k]; nknight += (t == E_KNIGHT) as i32; ncat += (t == E_CATAPULT) as i32; nclr += (t == E_CLERIC) as i32; } }
        }
        if let Some(c) = self.first_done(pi, E_CHURCH) {
            if self.ents[c].qlen == 0 && nclr < if normal { 2 } else { 1 } { self.cmd_train(c, E_CLERIC); nclr += 1; }
        }
        for i in 0..MAXENT {
            let b = &self.ents[i];
            if !b.alive || b.owner != pi || b.typ != E_BARRACKS || !b.done { continue; }
            if b.rkind == R_NONE {
                let (a, c) = (hx + if self.start[enu][0] > hx { 7 } else { -7 }, hy + if self.start[enu][1] > hy { 5 } else { -5 });
                if let Some((sx, sy)) = self.free_tile_near(a, c, 1, 1) { self.cmd_rally(i, sx, sy); }
            }
            let keep = if normal { if self.gold[p] > 500 { 4 } else { 2 } } else { 1 };
            if self.ents[i].qlen >= keep { continue; }
            let want_arch = nfoot + nknight >= 2 * narch + 2;
            if ncat < if normal { 2 } else { 1 } && self.missing_req(pi, E_CATAPULT) < 0 && narch + nfoot >= 4 { if self.cmd_train(i, E_CATAPULT) == OK { ncat += 1; continue; } }
            if self.missing_req(pi, E_KNIGHT) < 0 && nknight * 2 < nfoot + 1 { if self.cmd_train(i, E_KNIGHT) == OK { nknight += 1; continue; } }
            let mut r = if want_arch { self.cmd_train(i, E_ARCHER) } else { self.cmd_train(i, E_FOOTMAN) };
            if r == ERR_WOOD { r = self.cmd_train(i, E_FOOTMAN); }
            if r == OK { if want_arch { narch += 1; } else { nfoot += 1; } }
        }
        if let Some(h) = hall {
            if self.ents[h].rkind == R_NONE {                      // new peasants go straight to the nearest mine
                let (mut best, mut bd) = (None, 1 << 30);
                for m in 0..MAXENT {
                    let me = &self.ents[m];
                    if me.alive && me.typ == E_MINE && me.res > 0 { let d = (me.tx - hx) * (me.tx - hx) + (me.ty - hy) * (me.ty - hy); if d < bd { bd = d; best = Some(m); } }
                }
                if let Some(m) = best { let (a, b) = (self.ents[m].tx + 1, self.ents[m].ty + 1); self.cmd_rally(h, a, b); }
            }
        }

        // 8. defence: enemy fighters near any of my buildings pull the whole army home
        let mut threat = None;
        'outer: for i in 0..MAXENT {
            let e = &self.ents[i]; if !e.alive || e.owner != en || e.hidden { continue; }
            for m in self.ents.iter() {
                if !m.alive || m.owner != pi || !(m.typ >= E_HALL && m.typ != E_MINE) { continue; }
                let (dx, dy) = (e.tx - m.tx, e.ty - m.ty);
                if dx * dx + dy * dy <= 12 * 12 { threat = Some(i); break 'outer; }
            }
        }
        if let Some(t) = threat {
            let (tx, ty) = (self.ents[t].tx, self.ents[t].ty);
            for i in 0..MAXENT {
                let u = &self.ents[i]; if !army_member(u, pi) { continue; }
                if u.order == O_IDLE || (u.order == O_ATTACKMOVE && ((u.gx0 - tx).abs() > 4 || (u.gy0 - ty).abs() > 4)) { self.cmd_move(i, tx, ty, true); }
            }
            return;
        }

        // 9. waves
        let mut need = if normal { 9 + 3 * self.ai[p].wave } else { 10 + 3 * self.ai[p].wave };
        if (self.tick as i32) < if normal { 4800 } else { 7200 } { need = 1000; }
        if self.ai[p].attacking {
            if army <= 1 { self.ai[p].attacking = false; }
            else {
                // target: the enemy thing closest to our army's first member
                let (mut cx, mut cy) = (hx, hy);
                if let Some(e) = self.ents.iter().find(|e| army_member(e, pi)) { cx = e.tx; cy = e.ty; }
                let (mut tgt, mut bd) = (None, 1 << 30);
                for (i, e) in self.ents.iter().enumerate() {
                    if !e.alive || e.owner != en { continue; }
                    let d = (e.tx - cx) * (e.tx - cx) + (e.ty - cy) * (e.ty - cy) - if is_building(e.typ) { 100 } else { 0 };
                    if d < bd { bd = d; tgt = Some(i); }
                }
                if let Some(t) = tgt {
                    let (tx, ty) = (self.ents[t].tx, self.ents[t].ty);
                    for i in 0..MAXENT { let u = &self.ents[i]; if army_member(u, pi) && u.order == O_IDLE { self.cmd_move(i, tx, ty, true); } }
                }
            }
        } else if army >= need {
            let a = &mut self.ai[p]; a.attacking = true; a.wave += 1; a.attacks_launched += 1; a.last_attack_tick = self.tick as i32;
            let (mut tgt, mut bd) = (None, 1 << 30);
            for (i, e) in self.ents.iter().enumerate() {
                if !e.alive || e.owner != en { continue; }
                let d = (e.tx - hx) * (e.tx - hx) + (e.ty - hy) * (e.ty - hy);
                if d < bd { bd = d; tgt = Some(i); }
            }
            if let Some(t) = tgt {
                let (tx, ty) = (self.ents[t].tx, self.ents[t].ty);
                for i in 0..MAXENT { if army_member(&self.ents[i], pi) { self.cmd_move(i, tx, ty, true); } }
            }
        }
    }
}
