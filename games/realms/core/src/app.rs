//! Nova Realms front end (port of games/realms/app.c): title screen, in-game input (selection, orders, build menu,
//! minimap), HUD, menus, end screen. Platform independent: `App::frame` takes the polled input and the clock and
//! renders into `App::r.fb`.
use crate::game::*;
use crate::render::*;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const K_ENTER: i32 = 13;
pub const K_ESC: i32 = 27;
pub const K_BACKSPACE: i32 = 8;
pub const K_TAB: i32 = 9;
pub const K_UP: i32 = 0x101;
pub const K_DOWN: i32 = 0x102;
pub const K_RIGHT: i32 = 0x103;
pub const K_LEFT: i32 = 0x104;
pub const K_F1: i32 = 0x110;
pub const K_F10: i32 = 0x119;

/// What one poll of the machine delivers.
#[derive(Clone, Default)]
pub struct Input {
    pub mx: i32, pub my: i32,
    /// bit0 = left, bit1 = right (current state)
    pub buttons: i32,
    /// key presses since the last poll (no release events exist)
    pub keys: Vec<i32>,
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Scene { Title, Play, End }
const A_NONE: i32 = 0; const A_MOVE: i32 = 1; const A_STOP: i32 = 2; const A_ATTACK: i32 = 3; const A_BUILDMENU: i32 = 4; const A_CANCEL: i32 = 5;
const A_REPAIR: i32 = 6; const A_BUILD: i32 = 100; const A_TRAIN: i32 = 200; const A_RESEARCH: i32 = 300;
const MINI_X: i32 = 496; const MINI_Y: i32 = 8; const BTN_X: i32 = 484; const BTN_Y: i32 = 232;

#[derive(Clone, Copy)]
struct Btn { act: i32, key: i32, icon: i32, label: Option<&'static str>, gold: i32, wood: i32, enabled: bool, req: i32 }   // req: missing building type, -2 busy, -1 none
const NOBTN: Btn = Btn { act: A_NONE, key: 0, icon: 0, label: None, gold: 0, wood: 0, enabled: false, req: -1 };
#[derive(Clone, Copy, Default)]
struct Mark { x: i32, y: i32, kind: i32, ttl: i32 }

fn clampi(v: i32, lo: i32, hi: i32) -> i32 { if v < lo { lo } else if v > hi { hi } else { v } }

pub struct App {
    pub g: Box<Game>,
    pub r: Box<Renderer>,
    pub scene: Scene,
    pub menu: bool, menu_sel: i32, pub paused: bool, pub map: i32, pub diff: i32, title_sel: i32, pub quit: bool,
    pub camx: i32, pub camy: i32, pub sel: Vec<usize>, bmenu: bool, pub place: i32, pub cmdmode: i32,
    dragging: bool, dx: i32, dy: i32, mini_drag: bool, prev_buttons: i32, mx: i32, my: i32,
    pub msg: String, msg_ttl: i32,
    last_ms: u32, acc: i32, frame: i32, end_delay: i32, last_alert: i32,
    marks: [Mark; 6],
}

impl App {
    pub fn new() -> App {
        let mut a = App { g: Box::new(Game::blank()), r: Renderer::new(), scene: Scene::Title, menu: false, menu_sel: 0, paused: false, map: 0, diff: 1, title_sel: 2,
            quit: false, camx: 0, camy: 0, sel: Vec::new(), bmenu: false, place: -1, cmdmode: 0, dragging: false, dx: 0, dy: 0, mini_drag: false, prev_buttons: 0,
            mx: 0, my: 0, msg: String::new(), msg_ttl: 0, last_ms: 0, acc: 0, frame: 0, end_delay: 0, last_alert: 0, marks: [Mark::default(); 6] };
        a.title_preview();
        a
    }
    pub fn fb(&self) -> &[u32] { &self.r.fb }

    fn say(&mut self, s: &str) { self.msg = s.chars().take(55).collect(); self.msg_ttl = 120; }
    fn clamp_cam(&mut self) { self.camx = clampi(self.camx, 0, MAPW * TILE - VIEW_W); self.camy = clampi(self.camy, 0, MAPH * TILE - VIEW_H); }
    pub fn center_cam(&mut self, wx: i32, wy: i32) { self.camx = wx - VIEW_W / 2; self.camy = wy - VIEW_H / 2; self.clamp_cam(); }
    fn add_mark(&mut self, wx: i32, wy: i32, kind: i32) { if let Some(m) = self.marks.iter_mut().find(|m| m.ttl <= 0) { *m = Mark { x: wx, y: wy, kind, ttl: 12 }; } }

    fn start_game(&mut self) {
        self.g.new_game(self.map, self.diff, false, true);
        for _ in 0..4 { self.g.tick(); }
        self.scene = Scene::Play; self.menu = false; self.paused = false; self.sel.clear(); self.bmenu = false; self.place = -1; self.cmdmode = 0;
        self.dragging = false; self.last_alert = 0; self.end_delay = 0;
        for m in self.marks.iter_mut() { m.ttl = 0; }
        let (sx, sy) = (self.g.start[0][0], self.g.start[0][1]);
        self.center_cam(sx * TILE + 24, sy * TILE + 24);
        self.say("Build up your kingdom and destroy the Marauders!");
    }
    fn title_preview(&mut self) { self.g.new_game(self.map, self.diff, false, true); }

    // ---- selection helpers ----
    fn sel_clean(&mut self) { let g = &self.g; self.sel.retain(|&i| g.ents[i].alive && !g.ents[i].hidden); }
    fn vis_ent_at(&self, wx: i32, wy: i32) -> Option<usize> {
        let e = self.g.ent_at_pixel(wx, wy)?;
        let t = &self.g.ents[e];
        if t.owner == 0 { return Some(e); }
        let v = self.g.vis[0][(clampi(t.ty, 0, MAPH - 1) * MAPW + clampi(t.tx, 0, MAPW - 1)) as usize];
        if is_unit(t.typ) { if v == 2 { Some(e) } else { None } } else if v != 0 { Some(e) } else { None }
    }
    fn sel_first(&self) -> Option<usize> { self.sel.first().copied() }

    fn box_select(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let (x0, x1) = if x0 > x1 { (x1, x0) } else { (x0, x1) }; let (y0, y1) = if y0 > y1 { (y1, y0) } else { (y0, y1) };
        let mut tmp: Vec<usize> = Vec::new();
        for (i, e) in self.g.ents.iter().enumerate() {
            if tmp.len() >= 9 { break; }
            if !e.alive || e.hidden || e.owner != 0 || !is_unit(e.typ) { continue; }
            let (cx, cy) = e.center();
            if cx >= x0 - 4 && cx <= x1 + 4 && cy >= y0 - 6 && cy <= y1 + 6 { tmp.push(i); }
        }
        if tmp.is_empty() {
            for (i, e) in self.g.ents.iter().enumerate() {
                if !e.alive || e.owner != 0 || !is_building(e.typ) { continue; }
                let (cx, cy) = e.center();
                if cx >= x0 && cx <= x1 && cy >= y0 && cy <= y1 { tmp.push(i); break; }
            }
        }
        self.sel = tmp; self.bmenu = false;
    }

    // ---- command buttons ----
    fn type_icon(t: i32) -> i32 {
        match t {
            E_PEASANT => IC_PEASANT, E_FOOTMAN => IC_FOOTMAN, E_ARCHER => IC_ARCHER, E_KNIGHT => IC_KNIGHT, E_CATAPULT => IC_CATAPULT, E_CLERIC => IC_CLERIC,
            E_HALL => IC_HALL, E_FARM => IC_FARM, E_BARRACKS => IC_BARRACKS, E_TOWER => IC_TOWER, E_MILL => IC_MILL, E_SMITH => IC_SMITH, E_STABLE => IC_STABLE,
            _ => IC_CHURCH,
        }
    }
    fn queue_icon(q: i32) -> i32 { if q >= QR_BASE { IC_WEAPON + (q - QR_BASE) } else { Self::type_icon(q) } }

    fn make_buttons(&self) -> ([Btn; 9], usize) {
        let mut b = [NOBTN; 9]; let mut n = 0usize;
        let Some(f) = self.sel_first() else { return (b, 0) };
        let e = &self.g.ents[f]; if e.owner != 0 { return (b, 0); }
        let g = &self.g;
        let mut add = |n: &mut usize, act, key, icon, label, gold: i32, wood: i32, req: i32| {
            b[*n] = Btn { act, key, icon, label: Some(label), gold, wood, req, enabled: req == -1 && g.gold[0] >= gold && g.lumber[0] >= wood }; *n += 1;
        };
        if is_unit(e.typ) {
            if e.typ == E_PEASANT && self.bmenu {
                let bt = [E_HALL, E_FARM, E_BARRACKS, E_MILL, E_SMITH, E_TOWER, E_STABLE, E_CHURCH];
                let bk = [b'h', b'f', b'r', b'l', b's', b't', b'k', b'c'];
                for i in 0..8 {
                    let st = &STAT[bt[i] as usize];
                    add(&mut n, A_BUILD + bt[i], bk[i] as i32, Self::type_icon(bt[i]), st.name[0], st.gold, st.wood, g.missing_req(0, bt[i]));
                }
                add(&mut n, A_CANCEL, K_ESC, IC_CANCEL, "Cancel", 0, 0, -1);
                return (b, 9);
            }
            add(&mut n, A_MOVE, b'm' as i32, IC_MOVE, "Move", 0, 0, -1); add(&mut n, A_STOP, b's' as i32, IC_STOP, "Stop", 0, 0, -1);
            if e.typ != E_PEASANT { add(&mut n, A_ATTACK, b'a' as i32, IC_ATTACK, "Attack", 0, 0, -1); }
            else { add(&mut n, A_BUILDMENU, b'b' as i32, IC_BUILD, "Build", 0, 0, -1); add(&mut n, A_REPAIR, b'r' as i32, IC_REPAIR, "Repair", 0, 0, -1); }
        } else if e.done && e.owner == 0 {
            const TK: [u8; 6] = [b't', b't', b'a', b'k', b'c', b't'];
            for t in 0..=E_CLERIC {
                if trainer_of(t) == e.typ { let st = &STAT[t as usize]; add(&mut n, A_TRAIN + t, TK[t as usize] as i32, Self::type_icon(t), st.name[0], st.gold, st.wood, g.missing_req(0, t)); }
            }
            const RS_KEY: [u8; RS_N] = [b'w', b'r', b'a'];
            for rs in 0..RS_N {
                if RESEARCH[rs].at != e.typ { continue; }
                let Some((_, gg, w)) = g.research_cost(0, rs) else { continue };
                add(&mut n, A_RESEARCH + rs as i32, RS_KEY[rs] as i32, IC_WEAPON + rs as i32, RESEARCH[rs].name, gg, w, if g.upg_busy[0][rs] { -2 } else { -1 });
            }
        }
        // The C macro pastes `busy ? -2 : -1` unparenthesised into `req == -1 && ...`, so a busy research button (req -2) counts as
        // ENABLED there (the click then answers "Nothing to do"). Reproduced bit for bit.
        for x in b.iter_mut().take(n) { if x.req == -2 { x.enabled = true; } }
        (b, n)
    }
    fn btn_refuse(&mut self, b: &Btn) {
        if b.req >= 0 { let m = format!("Requires {}", STAT[b.req as usize].name[0]); self.say(&m); }
        else if b.req == -2 { self.say("Already researching that"); }
        else { self.say(if self.g.gold[0] < b.gold { "Not enough gold" } else { "Not enough lumber" }); }
    }

    fn err_msg(&mut self, r: i32) {
        match r {
            ERR_GOLD => self.say("Not enough gold"), ERR_WOOD => self.say("Not enough lumber"),
            ERR_SUPPLY => self.say("Build more farms: supply limit reached"), ERR_QUEUE => self.say("Training queue is full"),
            ERR_SITE => self.say("Cannot build there"), ERR_REQ => self.say("Missing a required building"),
            ERR_DONE => self.say("Nothing to do"), _ => {}
        }
    }

    fn do_action(&mut self, act: i32) {
        let f = self.sel_first();
        if act == A_MOVE { self.cmdmode = 1; self.say("Click a destination (Esc cancels)"); }
        else if act == A_ATTACK { self.cmdmode = 2; self.say("Click where to attack-move (Esc cancels)"); }
        else if act == A_STOP { for i in self.sel.clone() { self.g.cmd_stop(i); } }
        else if act == A_BUILDMENU { self.bmenu = true; }
        else if act == A_CANCEL { self.bmenu = false; self.place = -1; }
        else if act == A_REPAIR { self.cmdmode = 3; self.say("Click a damaged building to repair (Esc cancels)"); }
        else if act >= A_RESEARCH && f.is_some() { let r = self.g.cmd_research(f.unwrap(), (act - A_RESEARCH) as usize); if r != 0 { self.err_msg(r); } else { self.say("Research started"); } }
        else if act >= A_TRAIN && f.is_some() { let r = self.g.cmd_train(f.unwrap(), act - A_TRAIN); if r != 0 { self.err_msg(r); } }
        else if act >= A_BUILD {
            let t = act - A_BUILD;
            if self.g.gold[0] < STAT[t as usize].gold { self.err_msg(ERR_GOLD); return; }
            if self.g.lumber[0] < STAT[t as usize].wood { self.err_msg(ERR_WOOD); return; }
            self.place = t; self.bmenu = false; self.say("Left-click to place, right-click or Esc to cancel");
        }
    }

    // ---- orders ----
    /// A distinct goal tile around (tx,ty) for the k-th unit of a group.
    fn spread_goal(&self, tx: i32, ty: i32, used: &[(i32, i32)]) -> (i32, i32) {
        for r in 0..=4i32 { for dy in -r..=r { for dx in -r..=r {
            if dx.abs() != r && dy.abs() != r { continue; }
            let (x, y) = (tx + dx, ty + dy);
            if !self.g.tile_walkable(x, y) { continue; }
            if used.contains(&(x, y)) { continue; }
            return (x, y);
        } } }
        (tx, ty)
    }
    fn group_move(&mut self, tx: i32, ty: i32, attack: bool) {
        let mut used: Vec<(i32, i32)> = Vec::new();
        for i in self.sel.clone() {
            let e = &self.g.ents[i]; if e.owner != 0 || !is_unit(e.typ) { continue; }
            let peasant = e.typ == E_PEASANT;
            let (gx, gy) = self.spread_goal(tx, ty, &used); used.push((gx, gy));
            self.g.cmd_move(i, gx, gy, attack && !peasant);
        }
    }
    fn context_order(&mut self, wx: i32, wy: i32) {
        let tx = clampi(wx / TILE, 0, MAPW - 1); let ty = clampi(wy / TILE, 0, MAPH - 1);
        let Some(f) = self.sel_first() else { return }; if self.g.ents[f].owner != 0 { return; }
        let sel = self.sel.clone();
        if is_building(self.g.ents[f].typ) {
            for &i in &sel { if self.g.ents[i].owner == 0 { self.g.cmd_rally(i, tx, ty); } }
            self.add_mark(tx * TILE + 8, ty * TILE + 8, FX_MARK_MOVE); self.say("Rally point set"); return;
        }
        let e = self.vis_ent_at(wx, wy);
        if let Some(e) = e { if self.g.ents[e].owner == 1 {
            for &i in &sel { self.g.cmd_attack(i, e); }
            self.add_mark(wx, wy, FX_MARK_ATK); return;
        } }
        self.add_mark(wx, wy, FX_MARK_MOVE);
        if let Some(e) = e {
            if self.g.ents[e].typ == E_MINE {
                for &i in &sel { if self.g.ents[i].typ == E_PEASANT { self.g.cmd_harvest_mine(i, e); } else { self.g.cmd_move(i, tx, ty, false); } }
                return;
            }
            if self.g.ents[e].owner == 0 && is_building(self.g.ents[e].typ) && self.g.ents[e].done && self.g.ents[e].hp < self.g.ents[e].maxhp {
                let mut any = false;
                for &i in &sel { if self.g.ents[i].typ == E_PEASANT { any |= self.g.cmd_repair(i, e) == OK; } }
                if any { self.say("Repairing"); return; }
            }
            if self.g.ents[e].owner == 0 && is_building(self.g.ents[e].typ) && !self.g.ents[e].done {
                for &i in &sel { if self.g.ents[i].typ == E_PEASANT { self.g.cmd_continue_build(i, e); } else { self.g.cmd_move(i, tx, ty, false); } }
                return;
            }
        }
        if self.g.terrain[ti(tx, ty)] == T_FOREST && self.g.vis[0][ti(tx, ty)] != 0 {
            for &i in &sel { if self.g.ents[i].typ == E_PEASANT { self.g.cmd_harvest_tree(i, tx, ty); } else { self.g.cmd_move(i, tx, ty, false); } }
            return;
        }
        self.group_move(tx, ty, false);
    }
    fn place_tile_x(wx: i32, t: i32) -> i32 { clampi((wx - STAT[t as usize].w * 8 + 8) / TILE, 0, MAPW - 1) }
    fn place_tile_y(wy: i32, t: i32) -> i32 { clampi((wy - STAT[t as usize].h * 8 + 8) / TILE, 0, MAPH - 1) }

    // ---- input ----
    fn in_view(x: i32, y: i32) -> bool { x >= 0 && y >= 0 && x < VIEW_W && y < VIEW_H }
    fn in_mini(x: i32, y: i32) -> bool { x >= MINI_X && y >= MINI_Y && x < MINI_X + 128 && y < MINI_Y + 128 }

    fn left_down(&mut self, mx: i32, my: i32) {
        let (b, n) = self.make_buttons();
        if Self::in_mini(mx, my) { self.mini_drag = true; self.center_cam((mx - MINI_X) * 8, (my - MINI_Y) * 8); return; }
        if Self::in_view(mx, my) {
            let (wx, wy) = (mx + self.camx, my + self.camy);
            if self.place >= 0 {
                let (tx, ty) = (Self::place_tile_x(wx, self.place), Self::place_tile_y(wy, self.place));
                let builder = self.sel.iter().copied().find(|&i| self.g.ents[i].typ == E_PEASANT && self.g.ents[i].owner == 0);
                let Some(builder) = builder else { self.place = -1; return };
                let r = self.g.cmd_build(builder, self.place, tx, ty);
                if r != 0 { self.err_msg(r); } else {
                    let s = &STAT[self.place as usize]; self.add_mark(tx * TILE + s.w * 8, ty * TILE + s.h * 8, FX_MARK_MOVE); self.place = -1;
                }
                return;
            }
            if self.cmdmode == 3 {
                self.cmdmode = 0; let e = self.vis_ent_at(wx, wy); let mut any = false;
                if let Some(e) = e { for i in self.sel.clone() { if self.g.ents[i].typ == E_PEASANT { any |= self.g.cmd_repair(i, e) == OK; } } }
                self.say(if any { "Repairing" } else { "Pick one of your damaged buildings" }); return;
            }
            if self.cmdmode != 0 {
                let m = self.cmdmode; self.cmdmode = 0;
                self.add_mark(wx, wy, if m == 2 { FX_MARK_ATK } else { FX_MARK_MOVE }); self.group_move(wx / TILE, wy / TILE, m == 2); return;
            }
            self.dragging = true; self.dx = mx; self.dy = my; return;
        }
        if mx >= SIDE_X {
            for i in 0..n {
                let (x, y) = (BTN_X + (i as i32 % 3) * 52, BTN_Y + (i as i32 / 3) * 44);
                if mx >= x && mx < x + 48 && my >= y && my < y + 40 {
                    if b[i].enabled { self.do_action(b[i].act); } else { self.btn_refuse(&b[i]); }
                    return;
                }
            }
            let f = self.sel_first();
            if let Some(f) = f {
                if self.sel.len() > 1 {                                             // pick one unit out of a group
                    for i in 0..self.sel.len() {
                        let (x, y) = (488 + (i as i32 % 5) * 30, 150 + (i as i32 / 5) * 32);
                        if mx >= x && mx < x + 28 && my >= y && my < y + 30 { self.sel = alloc::vec![self.sel[i]]; return; }
                    }
                } else if self.g.ents[f].owner == 0 && is_building(self.g.ents[f].typ) {
                    for i in 0..self.g.ents[f].qlen { let x = 488 + i * 28; if mx >= x && mx < x + 24 && my >= 190 && my < 214 { self.g.cmd_cancel(f, i); } }
                }
            }
        }
    }
    fn left_up(&mut self, mx: i32, my: i32) {
        self.mini_drag = false;
        if !self.dragging { return; }
        self.dragging = false;
        let (ax, ay, bx, by) = (self.dx + self.camx, self.dy + self.camy, mx + self.camx, my + self.camy);
        let (ddx, ddy) = ((mx - self.dx).abs(), (my - self.dy).abs());
        if ddx < 5 && ddy < 5 {
            if let Some(e) = self.vis_ent_at(bx, by) { self.sel = alloc::vec![e]; self.bmenu = false; } else { self.sel.clear(); }
        } else { self.box_select(ax, ay, bx, by); }
    }
    fn right_down(&mut self, mx: i32, my: i32) {
        if self.place >= 0 || self.cmdmode != 0 || self.bmenu { self.place = -1; self.cmdmode = 0; self.bmenu = false; return; }
        if Self::in_mini(mx, my) {
            let (tx, ty) = ((mx - MINI_X) / 2, (my - MINI_Y) / 2);
            if let Some(f) = self.sel_first() {
                if is_unit(self.g.ents[f].typ) && self.g.ents[f].owner == 0 { self.add_mark(tx * TILE + 8, ty * TILE + 8, FX_MARK_ATK); self.group_move(tx, ty, true); }
            }
            return;
        }
        if Self::in_view(mx, my) { self.context_order(mx + self.camx, my + self.camy); }
    }
    fn key_press(&mut self, k: i32) {
        let mut k = k;
        if (b'A' as i32..=b'Z' as i32).contains(&k) { k += 32; }
        if self.menu {
            if k == K_UP || k == K_DOWN { self.menu_sel = (self.menu_sel + if k == K_UP { 2 } else { 1 }) % 3; }
            else if k == K_ESC || k == K_F10 { self.menu = false; }
            else if k == K_ENTER { if self.menu_sel == 0 { self.menu = false; } else if self.menu_sel == 1 { self.start_game(); } else { self.quit = true; } }
            return;
        }
        if k == K_F10 { self.menu = true; self.menu_sel = 0; return; }
        if k == b'p' as i32 { self.paused = !self.paused; return; }
        if k == K_ESC {
            if self.bmenu { self.bmenu = false; } else if self.place >= 0 || self.cmdmode != 0 { self.place = -1; self.cmdmode = 0; }
            else { self.menu = true; self.menu_sel = 0; }
            return;
        }
        if k == K_UP { self.camy -= 32; } else if k == K_DOWN { self.camy += 32; } else if k == K_LEFT { self.camx -= 32; } else if k == K_RIGHT { self.camx += 32; }
        else if k == b' ' as i32 && self.g.alert_tick != 0 { let (x, y) = (self.g.alert_x, self.g.alert_y); self.center_cam(x * TILE, y * TILE); }
        else if k == b'y' as i32 && !self.sel.is_empty() { self.say("Right-click the ground to set a rally point"); }
        else {
            let (b, n) = self.make_buttons();
            for i in 0..n {
                if b[i].key == k && b[i].label.is_some() {
                    if b[i].enabled { self.do_action(b[i].act); } else { self.btn_refuse(&b[i]); }
                    break;
                }
            }
        }
        self.clamp_cam();
    }

    // ---- drawing the HUD ----
    fn draw_hud(&mut self) {
        let g = &*self.g; let r = &mut *self.r;
        r.panel(SIDE_X, 0, 160, SCR_H, false);
        r.minimap(g, MINI_X, MINI_Y, self.camx, self.camy, 0);
        r.panel(484, 142, 152, 86, true);
        let f = self.sel.first().copied();
        if let (Some(f), 1) = (f, self.sel.len()) {
            let e = &g.ents[f];
            r.portrait(e.typ, e.owner, 490, 148, if is_unit(e.typ) { 2 } else { 1 });
            r.text_shadow(528, 148, if e.typ == E_MINE { "Gold Mine" } else { e.name() }, if e.owner == 1 { 0xff9080 } else { COL_TEXT });
            if e.typ == E_MINE { r.text(528, 162, "Gold:", COL_TEXT); r.text(564, 162, &format!("{}", e.res), COL_GOLD); }
            else {
                r.text(528, 160, &format!("{}/{}", e.hp, e.maxhp), 0xa0e0a0);
                let s = &STAT[e.typ as usize];
                if is_unit(e.typ) {
                    let (armor, dmg) = (g.unit_armor(e), g.unit_dmg(e));
                    r.text(528, 170, "Armor", 0xa0a8c0); r.text(564, 170, &format!("{}", armor), if armor > s.armor { 0x80e0ff } else { COL_TEXT });
                    let dc = if dmg > s.dmg { 0x80e0ff } else { COL_TEXT };
                    let dtxt = format!("{}", dmg); let dl = text_w(&dtxt);
                    r.text(528, 180, "Damage", 0xa0a8c0); r.text(570, 180, &dtxt, dc);
                    r.text(570 + dl, 180, "-", dc); r.text(576 + dl, 180, &format!("{}", dmg + s.dvar), dc);
                    if e.typ == E_CLERIC { r.text(490, 192, "Mana", 0xa0a8c0); r.rect(520, 193, 104, 5, 0x101018); r.rect(520, 193, 104 * e.mana / MANA_MAX, 5, 0x5080ff); r.text(490, 210, "Heals nearby wounded", 0xa0a8c0); }
                    if e.carry != 0 { r.text(490, 200, if e.carry_type != 0 { "Carrying lumber" } else { "Carrying gold" }, if e.carry_type != 0 { COL_WOOD } else { COL_GOLD }); }
                    else if e.order == O_HARVEST { r.text(490, 200, "Harvesting", 0xa0a8c0); }
                    else if e.order == O_BUILD { r.text(490, 200, "Building", 0xa0a8c0); }
                    else if e.order == O_REPAIR { r.text(490, 200, "Repairing", 0xa0a8c0); }
                    else if e.order == O_ATTACK || e.order == O_ATTACKMOVE { r.text(490, 200, "Fighting", 0xff9080); }
                } else if !e.done {
                    r.text(528, 170, "Under construction", 0xe0d080); r.rect(490, 210, 140, 6, 0x101018); r.rect(490, 210, 140 * (s.time - e.cons) / s.time, 6, 0xe0c030);
                } else if e.owner == 0 {
                    for i in 0..e.qlen { r.icon(Self::queue_icon(e.queue[i as usize]), 0, 488 + i * 28, 190); }
                    if e.qlen != 0 {
                        let q = e.queue[0]; let t = if q >= QR_BASE { RESEARCH[(q - QR_BASE) as usize].time } else { STAT[q as usize].time };
                        r.rect(490, 218, 136, 5, 0x101018); r.rect(490, 218, 136 * e.qprog / t, 5, if q >= QR_BASE { 0xe0a040 } else { 0x40c0e0 });
                    } else {
                        let d = match e.typ {
                            E_TOWER => "Shoots enemies", E_FARM => "Supplies 4 food", E_MILL => "Takes lumber", E_SMITH => "Forges upgrades",
                            E_STABLE => "Allows knights", E_CHURCH => "Trains clerics", E_HALL => "Takes gold+lumber", _ => "Ready",
                        };
                        r.text(528, 170, d, 0xa0a8c0);
                        if e.typ == E_SMITH || e.typ == E_MILL {
                            for rs in 0..RS_N { if RESEARCH[rs].at == e.typ {
                                let lv = format!("{} {}/{}", RESEARCH[rs].name, g.upg[0][rs], UPG_MAX);
                                r.text(490, 192 + if rs == RS_ARMOR { 10 } else { 0 }, &lv, 0x80e0ff);
                            } }
                        }
                    }
                }
            }
        } else if self.sel.len() > 1 {
            for (i, &si) in self.sel.iter().enumerate() {
                let e = &g.ents[si]; let (x, y) = (488 + (i as i32 % 5) * 30, 150 + (i as i32 / 5) * 32);
                r.rect(x, y, 28, 30, 0x20242e); r.portrait(e.typ, e.owner, x + 6, y + 2, 1);
                r.rect(x + 2, y + 22, 24, 3, 0x401818); r.rect(x + 2, y + 22, 24 * e.hp / e.maxhp, 3, 0x40d040);
            }
            r.text(490, 214, &format!("{}", self.sel.len()), COL_TEXT); r.text(500, 214, "units selected", 0xa0a8c0);
        } else { r.text_center(560, 180, "Nothing selected", 0x707890); }
        // buttons
        let (b, n) = { let tmp = self.make_buttons(); tmp };
        let r = &mut *self.r;
        for i in 0..9usize {
            let (x, y) = (BTN_X + (i as i32 % 3) * 52, BTN_Y + (i as i32 / 3) * 44);
            if i >= n || b[i].label.is_none() { r.button(x, y, 48, 40, 3); continue; }
            let hov = self.mx >= x && self.mx < x + 48 && self.my >= y && self.my < y + 40;
            r.button(x, y, 48, 40, if !b[i].enabled { 3 } else if hov { 1 } else { 0 });
            r.icon(b[i].icon, 0, x + 12, y + 2);
            let kc = if (b'a' as i32..=b'z' as i32).contains(&b[i].key) { (b[i].key - 32) as u8 as char } else if b[i].key == K_ESC { 'E' } else { b[i].key as u8 as char };
            r.text(x + 3, y + 3, &format!("{}", kc), if b[i].enabled { 0xffe880 } else { 0x707070 });
            let mut l = 0;
            if b[i].gold != 0 { let c = format!("{}", b[i].gold); l = text_w(&c); r.text(x + 3, y + 29, &c, if b[i].enabled { COL_GOLD } else { 0x806020 }); }
            if b[i].wood != 0 { r.text(x + 3 + l + if l != 0 { 3 } else { 0 }, y + 29, &format!("{}", b[i].wood), COL_WOOD); }
            if b[i].gold == 0 && b[i].wood == 0 { r.text(x + 3, y + 29, b[i].label.unwrap(), 0xb0b8d0); }
        }
        let mut tip: Option<usize> = None;
        for i in 0..n { let (x, y) = (BTN_X + (i as i32 % 3) * 52, BTN_Y + (i as i32 / 3) * 44); if b[i].label.is_some() && self.mx >= x && self.mx < x + 48 && self.my >= y && self.my < y + 40 { tip = Some(i); } }
        if let Some(t) = tip {
            r.text(488, 366, b[t].label.unwrap(), COL_TEXT);
            if b[t].req >= 0 { r.text(488, 376, "Needs", 0xff8070); r.text(524, 376, STAT[b[t].req as usize].name[0], 0xff8070); }
            else if b[t].req == -2 { r.text(488, 376, "Researching...", 0xe0a040); }
        } else { r.text(488, 366, "B build  P pause", 0x606880); r.text(488, 376, "F10 menu  Space alert", 0x606880); }
        // bottom bar
        let g = &*self.g;
        r.panel(0, VIEW_H, VIEW_W, 32, false);
        r.icon(IC_GOLD, 0, 8, VIEW_H + 4); r.text_shadow(24, VIEW_H + 6, &format!("{}", g.gold[0]), COL_GOLD);
        r.icon(IC_WOOD, 0, 90, VIEW_H + 5); r.text_shadow(106, VIEW_H + 6, &format!("{}", g.lumber[0]), COL_WOOD);
        r.icon(IC_FOOD, 0, 172, VIEW_H + 4);
        r.text_shadow(188, VIEW_H + 6, &format!("{}/{}", g.used[0], g.cap[0]), if g.used[0] >= g.cap[0] { 0xff6050 } else { COL_TEXT });
        let secs = g.tick as i32 / TICKS_PER_SEC;
        r.text(440, VIEW_H + 6, &format!("{}:{}{}", secs / 60, secs % 60 / 10, secs % 10), 0x909ab0);
        if self.msg_ttl > 0 { r.text_shadow(8, VIEW_H + 20, &self.msg, 0xf0f0c0); }
    }

    fn draw_menu(&mut self) {
        let r = &mut *self.r;
        r.shade(0, 0, VIEW_W, VIEW_H, 5);
        r.panel(150, 90, 180, 150, false); r.text_center(240, 100, "NOVA REALMS", COL_GOLD);
        for (i, it) in ["Resume", "Restart", "Quit to Nova"].iter().enumerate() {
            let i = i as i32;
            r.button(170, 124 + i * 36, 140, 28, if self.menu_sel == i { 1 } else { 0 }); r.text_center(240, 134 + i * 36, it, COL_TEXT);
        }
    }

    fn draw_title(&mut self) {
        let (map, diff, tsel, frame) = (self.map, self.diff, self.title_sel, self.frame);
        let g = &*self.g; let r = &mut *self.r;
        r.title_bg(frame);
        r.text_big(110, 36, "NOVA REALMS", COL_GOLD, 5);
        r.text_center(320, 90, "A real-time strategy skirmish: Kingdom vs Marauders", 0xe8e0d0);
        r.panel(40, 130, 330, 190, false);
        r.text(56, 140, "Map", 0xa0a8c0);
        for (i, m) in ["Greenwood", "Lakeside", "Highlands"].iter().enumerate() {
            let i = i as i32;
            r.button(56 + i * 104, 154, 98, 24, if map == i { 2 } else { 0 }); r.text_center(105 + i * 104, 162, m, if map == i { COL_GOLD } else { COL_TEXT });
        }
        r.text(56, 190, "Difficulty", 0xa0a8c0);
        for (i, d) in ["Easy", "Normal"].iter().enumerate() {
            let i = i as i32;
            r.button(56 + i * 104, 204, 98, 24, if diff == i { 2 } else { 0 }); r.text_center(105 + i * 104, 212, d, if diff == i { COL_GOLD } else { COL_TEXT });
        }
        r.button(56, 246, 150, 30, if tsel == 2 { 1 } else { 0 }); r.text_center(131, 257, "Start Game", COL_TEXT);
        r.button(220, 246, 100, 30, if tsel == 3 { 1 } else { 0 }); r.text_center(270, 257, "Quit", COL_TEXT);
        r.text(56, 290, "Arrows+Enter or mouse. In game: B build, T train", 0x8088a0);
        r.panel(398, 130, 190, 190, false);
        r.text(408, 138, "Preview", 0xa0a8c0);
        r.minimap(g, 430, 160, 9999, 9999, -1);
        r.text(24, 334, "Gold, lumber and farms. Mill, blacksmith, stables and church open knights, catapults,", 0xd0d0e0);
        r.text(24, 346, "clerics and upgrades. Destroy every enemy building and unit.", 0xd0d0e0);
    }

    fn draw_end(&mut self) {
        let g = &*self.g; let r = &mut *self.r;
        r.shade(0, 0, SCR_W, SCR_H, 5);
        let win = g.winner == 0;
        r.panel(170, 70, 300, 250, false);
        { let t = if win { "VICTORY" } else { "DEFEAT" }; r.text_big(320 - text_w(t) * 3 / 2, 84, t, if win { COL_GOLD } else { 0xff6050 }, 3); }
        r.text_center(320, 124, if win { "The Marauders are vanquished." } else { "Your kingdom has fallen." }, COL_TEXT);
        let lab = ["Time", "Units trained", "Enemies slain", "Units lost", "Gold mined", "Lumber cut", "Upgrades"];
        let secs = g.tick as i32 / TICKS_PER_SEC;
        let val = [0, g.st[0].trained, g.st[0].kills, g.st[0].lost, g.st[0].gold_mined, g.st[0].wood_cut, g.st[0].researched];
        for i in 0..7usize {
            r.text(200, 150 + i as i32 * 18, lab[i], 0xa0a8c0);
            let nb = if i == 0 { format!("{}:{}{}", secs / 60, secs % 60 / 10, secs % 10) } else { format!("{}", val[i]) };
            r.text(380, 150 + i as i32 * 18, &nb, COL_TEXT);
        }
        r.button(250, 280, 140, 28, 1); r.text_center(320, 290, "Back to title", COL_TEXT);
    }

    /// One frame: input -> game ticks -> render into the framebuffer. Returns true when the player asked to quit.
    pub fn frame(&mut self, input: &Input, now: u32) -> bool {
        let mut dt = if self.last_ms != 0 { now.wrapping_sub(self.last_ms) as i32 } else { 50 };
        self.last_ms = now; if dt > 200 { dt = 200; } if dt < 0 { dt = 0; }
        self.frame += 1;
        let (mx, my) = (clampi(input.mx, 0, SCR_W - 1), clampi(input.my, 0, SCR_H - 1));
        let (prev, cur) = (self.prev_buttons, input.buttons);
        let lpress = cur & 1 != 0 && prev & 1 == 0; let lrel = cur & 1 == 0 && prev & 1 != 0; let rpress = cur & 2 != 0 && prev & 2 == 0;
        self.prev_buttons = cur; self.mx = mx; self.my = my;
        if self.msg_ttl > 0 { self.msg_ttl -= 1; }

        let mut skip_logic = false;
        if self.scene == Scene::Title {
            let mut changed = false;
            for &k in &input.keys {
                if k == K_UP { self.title_sel = (self.title_sel + 3) % 4; } else if k == K_DOWN { self.title_sel = (self.title_sel + 1) % 4; }
                else if k == K_LEFT || k == K_RIGHT {
                    let d = if k == K_RIGHT { 1 } else { -1 };
                    if self.title_sel == 0 { self.map = (self.map + 3 + d) % 3; changed = true; } else if self.title_sel == 1 { self.diff = 1 - self.diff; }
                } else if k == K_ENTER { if self.title_sel == 3 { self.quit = true; } else { self.start_game(); } }
                else if k == K_ESC { self.quit = true; }
                else if (b'1' as i32..=b'3' as i32).contains(&k) { self.map = k - b'1' as i32; changed = true; }
            }
            if lpress {
                for i in 0..3 { if mx >= 56 + i * 104 && mx < 154 + i * 104 && my >= 154 && my < 178 { self.map = i; changed = true; } }
                for i in 0..2 { if mx >= 56 + i * 104 && mx < 154 + i * 104 && my >= 204 && my < 228 { self.diff = i; } }
                if mx >= 56 && mx < 206 && my >= 246 && my < 276 { self.start_game(); }
                else if mx >= 220 && mx < 320 && my >= 246 && my < 276 { self.quit = true; }
            }
            if changed && self.scene == Scene::Title { self.title_preview(); }
            if self.scene == Scene::Title { self.draw_title(); self.r.cursor(mx, my, 0); return self.quit; }
            skip_logic = true;                       // the game started from the title: just render it
        } else if self.scene == Scene::End {
            for &k in &input.keys { if k == K_ENTER || k == K_ESC { self.scene = Scene::Title; self.title_preview(); return self.quit; } }
            if lpress && mx >= 250 && mx < 390 && my >= 280 && my < 308 { self.scene = Scene::Title; self.title_preview(); return self.quit; }
            skip_logic = true;
        }

        if !skip_logic {
            // ---- playing ----
            self.sel_clean();
            for &k in &input.keys { self.key_press(k); }
            if self.menu {
                if lpress { for i in 0..3 { if mx >= 170 && mx < 310 && my >= 124 + i * 36 && my < 152 + i * 36 {
                    self.menu_sel = i; if i == 0 { self.menu = false; } else if i == 1 { self.start_game(); } else { self.quit = true; }
                } } }
            } else {
                if lpress { self.left_down(mx, my); }
                if self.mini_drag && cur & 1 != 0 && Self::in_mini(mx, my) { self.center_cam((mx - MINI_X) * 8, (my - MINI_Y) * 8); }
                if lrel { self.left_up(mx, my); }
                if rpress { self.right_down(mx, my); }
                // edge scrolling
                let sp = dt * 3 / 10 + 1;
                if mx <= 1 { self.camx -= sp; } if mx >= SCR_W - 2 { self.camx += sp; } if my <= 1 { self.camy -= sp; } if my >= SCR_H - 2 { self.camy += sp; }
                self.clamp_cam();
                if !self.paused {
                    self.acc += dt; let mut n = 0;
                    while self.acc >= 1000 / TICKS_PER_SEC && n < 4 { self.acc -= 1000 / TICKS_PER_SEC; self.g.tick(); n += 1; }
                    if self.acc > 200 { self.acc = 0; }
                    for m in self.marks.iter_mut() { if m.ttl > 0 && self.frame & 1 != 0 { m.ttl -= 1; } }
                }
                if self.g.alert_tick != 0 && self.g.alert_tick != self.last_alert { self.last_alert = self.g.alert_tick; self.say("Your forces are under attack! (Space: jump)"); }
                if self.g.over && self.scene == Scene::Play { self.end_delay += 1; if self.end_delay > 40 { self.scene = Scene::End; } }
            }
        }

        // ---- play_render ----
        self.r.world(&self.g, self.camx, self.camy, self.g.tick as i32, 0);
        self.sel_clean();
        let hover = if Self::in_view(mx, my) && !self.menu && self.scene == Scene::Play { self.vis_ent_at(mx + self.camx, my + self.camy) } else { None };
        self.r.selection(&self.g, self.camx, self.camy, &self.sel, hover);
        self.r.clip(0, 0, VIEW_W, VIEW_H);
        for m in self.marks.iter() { if m.ttl > 0 { self.r.marker(m.x - self.camx, m.y - self.camy, m.kind, m.ttl); } }
        self.r.noclip();
        if self.place >= 0 && Self::in_view(mx, my) && !self.menu {
            let (tx, ty) = (Self::place_tile_x(mx + self.camx, self.place), Self::place_tile_y(my + self.camy, self.place));
            let ok = self.g.can_place(0, self.place, tx, ty);
            self.r.ghost(&self.g, self.camx, self.camy, self.place, tx, ty, ok, 0);
        }
        if self.dragging && Self::in_view(mx, my) {
            self.r.clip(0, 0, VIEW_W, VIEW_H);
            let (x0, y0) = (self.dx.min(mx), self.dy.min(my));
            self.r.boxr(x0, y0, (mx - self.dx).abs() + 1, (my - self.dy).abs() + 1, 0x60ff80);
            self.r.noclip();
        }
        self.draw_hud();
        if self.paused && !self.menu && self.scene == Scene::Play { self.r.text_center(240, 150, "PAUSED", COL_GOLD); }
        if self.menu { self.draw_menu(); }
        if self.scene == Scene::End { self.draw_end(); }
        let ck = (hover.map_or(false, |h| self.g.ents[h].owner == 1) || self.cmdmode == 2) as i32;
        self.r.cursor(mx, my, ck);
        self.quit
    }
}

impl Default for App { fn default() -> Self { App::new() } }
