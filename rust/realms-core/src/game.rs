//! Nova Realms game logic: map generation, A* pathfinding, units/orders, economy, combat, fog.
//! Port of games/realms/game.c. Deterministic: the only randomness is `Game::rng` (xorshift32), the only clock is
//! `Game::tick`. Entities are addressed by index; `(idx, uid)` pairs are safe references (uids are never reused).
//! Integer fields that were u8/u16 in C are i32 here; no value in the game ever wraps, so behaviour is identical.
use alloc::vec;
use alloc::vec::Vec;

pub const MAPW: i32 = 64;
pub const MAPH: i32 = 64;
pub const NTILES: usize = (MAPW * MAPH) as usize;
pub const TILE: i32 = 16;
pub const MAXENT: usize = 512;
pub const MAXPROJ: usize = 128;
pub const MAXFX: usize = 96;
pub const PATHMAX: usize = 96;
pub const QMAX: i32 = 5;
pub const TICKS_PER_SEC: i32 = 20;
pub const NEUTRAL: i32 = 2;

pub const T_GRASS: u8 = 0;
pub const T_FOREST: u8 = 1;
pub const T_WATER: u8 = 2;
pub const T_ROCK: u8 = 3;
pub const T_STUMP: u8 = 4;

pub const E_PEASANT: i32 = 0;
pub const E_FOOTMAN: i32 = 1;
pub const E_ARCHER: i32 = 2;
pub const E_KNIGHT: i32 = 3;
pub const E_CATAPULT: i32 = 4;
pub const E_CLERIC: i32 = 5;
pub const E_HALL: i32 = 6;
pub const E_FARM: i32 = 7;
pub const E_BARRACKS: i32 = 8;
pub const E_TOWER: i32 = 9;
pub const E_MILL: i32 = 10;
pub const E_SMITH: i32 = 11;
pub const E_STABLE: i32 = 12;
pub const E_CHURCH: i32 = 13;
pub const E_MINE: i32 = 14;
pub const E_NTYPES: usize = 15;

pub const O_IDLE: i32 = 0;
pub const O_MOVE: i32 = 1;
pub const O_ATTACKMOVE: i32 = 2;
pub const O_ATTACK: i32 = 3;
pub const O_HARVEST: i32 = 4;
pub const O_BUILD: i32 = 5;
pub const O_REPAIR: i32 = 6;
pub const H_GOTO: i32 = 0;
pub const H_WORK: i32 = 1;
pub const H_RETURN: i32 = 2;
pub const R_NONE: i32 = 0;
pub const R_MOVE: i32 = 1;
pub const R_GOLD: i32 = 2;
pub const R_WOOD: i32 = 3;
pub const OK: i32 = 0;
pub const ERR_GOLD: i32 = -1;
pub const ERR_WOOD: i32 = -2;
pub const ERR_SUPPLY: i32 = -3;
pub const ERR_QUEUE: i32 = -4;
pub const ERR_SITE: i32 = -5;
pub const ERR_BAD: i32 = -6;
pub const ERR_REQ: i32 = -7;
pub const ERR_DONE: i32 = -8;

/// Research: a building queue slot holds a unit type, or `QR_BASE + RS_*` for an upgrade.
pub const RS_WEAPON: usize = 0;
pub const RS_ARMOR: usize = 1;
pub const RS_ARROW: usize = 2;
pub const RS_N: usize = 3;
pub const QR_BASE: i32 = 64;
pub const UPG_MAX: i32 = 2;
pub const MANA_MAX: i32 = 100;
pub const HEAL_COST: i32 = 5;
pub const HEAL_HP: i32 = 12;
pub const HEAL_RANGE: i32 = 4;

pub const FX_CORPSE: i32 = 0;
pub const FX_PUFF: i32 = 1;
pub const FX_MARK_MOVE: i32 = 2;
pub const FX_MARK_ATK: i32 = 3;
pub const FX_SPARK: i32 = 4;
pub const FX_HEAL: i32 = 5;
pub const FX_BLAST: i32 = 6;

pub const MINE_TICKS: i32 = 160;
pub const CHOP_TICKS: i32 = 200;
pub const CARRY_GOLD: i32 = 100;
pub const CARRY_WOOD: i32 = 50;
pub const TREE_WOOD: i32 = 100;
pub const MAX_SUPPLY: i32 = 60;

pub fn is_building(t: i32) -> bool { t >= E_HALL }
pub fn is_unit(t: i32) -> bool { t <= E_CLERIC }

/// Static per-type data. `name[0]` = Kingdom, `name[1]` = Marauders.
pub struct Stat {
    pub name: [&'static str; 2],
    pub hp: i32, pub armor: i32, pub dmg: i32, pub dvar: i32, pub range: i32, pub cd: i32, pub sight: i32,
    pub speed: i32, pub gold: i32, pub wood: i32, pub time: i32, pub w: i32, pub h: i32,
}
const fn st(name: [&'static str; 2], v: [i32; 13]) -> Stat {
    Stat { name, hp: v[0], armor: v[1], dmg: v[2], dvar: v[3], range: v[4], cd: v[5], sight: v[6], speed: v[7], gold: v[8], wood: v[9], time: v[10], w: v[11], h: v[12] }
}
//                                                   hp arm dmg var rng cd sight spd gold wood time w h
pub static STAT: [Stat; E_NTYPES] = [
    st(["Peasant", "Drudge"],           [30, 0, 3, 3, 1, 16, 4, 11, 50, 0, 240, 1, 1]),
    st(["Footman", "Reaver"],           [60, 2, 6, 4, 1, 14, 5, 12, 80, 0, 300, 1, 1]),
    st(["Archer", "Slinger"],           [40, 0, 5, 4, 5, 20, 6, 12, 70, 30, 340, 1, 1]),
    st(["Knight", "Wolf Rider"],        [90, 4, 8, 4, 1, 14, 5, 19, 110, 20, 420, 1, 1]),
    st(["Catapult", "Boulder Hurler"],  [110, 0, 22, 12, 7, 64, 6, 7, 120, 150, 520, 1, 1]),
    st(["Cleric", "Shaman"],            [40, 0, 3, 3, 1, 18, 6, 11, 80, 10, 380, 1, 1]),
    st(["Town Hall", "Stronghold"],     [600, 3, 0, 0, 0, 0, 7, 0, 300, 200, 700, 3, 3]),
    st(["Farm", "Hovel"],               [200, 1, 0, 0, 0, 0, 3, 0, 80, 40, 280, 2, 2]),
    st(["Barracks", "War Camp"],        [450, 2, 0, 0, 0, 0, 4, 0, 200, 80, 500, 3, 3]),
    st(["Guard Tower", "Watch Spike"],  [250, 3, 9, 5, 7, 22, 8, 0, 120, 60, 400, 2, 2]),
    st(["Lumber Mill", "Sawpit"],       [300, 2, 0, 0, 0, 0, 4, 0, 150, 60, 450, 2, 2]),
    st(["Blacksmith", "Forge"],         [300, 2, 0, 0, 0, 0, 4, 0, 170, 60, 450, 2, 2]),
    st(["Stables", "Kennels"],          [350, 2, 0, 0, 0, 0, 4, 0, 180, 100, 500, 3, 3]),
    st(["Church", "Shrine"],            [350, 2, 0, 0, 0, 0, 5, 0, 200, 120, 550, 3, 3]),
    st(["Gold Mine", "Gold Mine"],      [9999, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 3]),
];

/// Upgrades: weapons (+2 melee for footmen and knights), armor (+1 for every unit), arrows (+2 for archers and towers).
/// Costs are those of level 1; level 2 costs double.
pub struct Research { pub name: &'static str, pub gold: i32, pub wood: i32, pub time: i32, pub at: i32 }
pub static RESEARCH: [Research; RS_N] = [
    Research { name: "Weapons", gold: 200, wood: 100, time: 600, at: E_SMITH },
    Research { name: "Armor", gold: 200, wood: 150, time: 600, at: E_SMITH },
    Research { name: "Arrows", gold: 150, wood: 100, time: 500, at: E_MILL },
];
/// Tech tree: up to two buildings (finished) a player needs before building or training a type (-1 = none).
pub fn req_of(t: i32) -> [i32; 2] {
    match t {
        E_KNIGHT => [E_STABLE, -1], E_CATAPULT => [E_SMITH, E_MILL], E_TOWER => [E_MILL, -1],
        E_SMITH => [E_BARRACKS, -1], E_STABLE => [E_SMITH, -1], E_CHURCH => [E_MILL, -1], _ => [-1, -1],
    }
}
/// The building type that trains a unit.
pub fn trainer_of(t: i32) -> i32 { if t == E_PEASANT { E_HALL } else if t == E_CLERIC { E_CHURCH } else if is_unit(t) { E_BARRACKS } else { -1 } }

pub const DX8: [i32; 8] = [0, 1, 1, 1, 0, -1, -1, -1];
pub const DY8: [i32; 8] = [-1, -1, 0, 1, 1, 1, 0, -1];

#[derive(Clone)]
pub struct Ent {
    pub alive: bool,
    pub typ: i32,
    pub owner: i32,
    pub uid: u32,
    pub hp: i32, pub maxhp: i32,
    pub mana: i32,                     // clerics
    pub tx: i32, pub ty: i32,          // current tile (top-left for buildings)
    pub nx: i32, pub ny: i32, pub mv: bool,
    pub prog: i32, pub plen: i32,      // move progress / length in 1/8 px
    pub face: i32,                     // 0..7 clockwise from north
    pub order: i32, pub task: i32,
    pub gx0: i32, pub gy0: i32, pub gx1: i32, pub gy1: i32, pub gr2: i32,   // goal rectangle and squared arrival gap
    pub path: [u8; PATHMAX], pub pn: i32, pub pp: i32,
    pub tidx: usize, pub tuid: u32,    // target entity
    pub rx: i32, pub ry: i32,          // resource tile (trees)
    pub rtype: i32, pub carry_type: i32, pub carry: i32,
    pub cooldown: i32, pub timer: i32, pub wait: i32,
    pub hidden: bool, pub flash: i32, pub anim: i32, pub acq: i32,
    pub w: i32, pub h: i32, pub done: bool, pub cons: i32,
    pub queue: [i32; QMAX as usize], pub qlen: i32, pub qprog: i32,
    pub rkind: i32, pub rtx: i32, pub rty: i32,
    pub builder: usize, pub builder_uid: u32,   // builder 0 = none, like the C game
    pub res: i32,
    pub born: u32,
}

impl Ent {
    pub fn zero() -> Ent {
        Ent { alive: false, typ: 0, owner: 0, uid: 0, hp: 0, maxhp: 0, tx: 0, ty: 0, nx: 0, ny: 0, mv: false, prog: 0, plen: 0, face: 0,
              order: 0, task: 0, gx0: 0, gy0: 0, gx1: 0, gy1: 0, gr2: 0, path: [0; PATHMAX], pn: 0, pp: 0, tidx: 0, tuid: 0, rx: 0, ry: 0,
              rtype: 0, carry_type: 0, carry: 0, cooldown: 0, timer: 0, wait: 0, hidden: false, flash: 0, anim: 0, acq: 0, mana: 0,
              w: 0, h: 0, done: false, cons: 0, queue: [0; QMAX as usize], qlen: 0, qprog: 0, rkind: 0, rtx: 0, rty: 0,
              builder: 0, builder_uid: 0, res: 0, born: 0 }
    }
    pub fn name(&self) -> &'static str { STAT[self.typ as usize].name[if self.owner == 1 { 1 } else { 0 }] }
    /// Pixel centre (buildings: centre of the footprint; units interpolate between two tiles).
    pub fn center(&self) -> (i32, i32) {
        if is_building(self.typ) { return (self.tx * TILE + self.w * TILE / 2, self.ty * TILE + self.h * TILE / 2); }
        let (mut fx, mut fy) = (self.tx * TILE + 8, self.ty * TILE + 8);
        if self.mv && self.plen != 0 {
            let (ex, ey) = (self.nx * TILE + 8, self.ny * TILE + 8);
            fx += (ex - fx) * self.prog / self.plen;
            fy += (ey - fy) * self.prog / self.plen;
        }
        (fx, fy)
    }
}

#[derive(Clone, Copy, Default)]
pub struct Proj { pub x: i32, pub y: i32, pub tx: i32, pub ty: i32, pub tidx: usize, pub tuid: u32, pub dmg: i32, pub owner: i32, pub kind: i32, pub alive: bool }
#[derive(Clone, Copy, Default)]
pub struct Fx { pub x: i32, pub y: i32, pub kind: i32, pub ttl: i32, pub alive: bool, pub owner: i32 }
#[derive(Clone, Copy, Default)]
pub struct Stats { pub kills: i32, pub lost: i32, pub gold_mined: i32, pub wood_cut: i32, pub trained: i32, pub built: i32, pub researched: i32, pub healed: i32 }
#[derive(Clone, Copy, Default)]
pub struct AIState { pub next_think: i32, pub wave: i32, pub attacking: bool, pub last_attack_tick: i32, pub expanded: bool, pub attacks_launched: i32, pub sent: i32 }

const HEAPMAX: usize = 20000;
const NODE_LIMIT: i32 = 2600;

pub struct Game {
    pub terrain: Vec<u8>, pub wood: Vec<u8>,
    pub occ: Vec<i32>,      // unit reservation: idx+1
    pub bld: Vec<i32>,      // building / mine footprint: idx+1
    pub blk: Vec<u8>,       // static obstacle (terrain or building)
    pub vis: [Vec<u8>; 2],  // 0 unexplored, 1 explored, 2 visible
    pub ents: Vec<Ent>,
    pub proj: Vec<Proj>, pub fx: Vec<Fx>,
    pub gold: [i32; 2], pub lumber: [i32; 2], pub used: [i32; 2], pub cap: [i32; 2],
    pub upg: [[i32; RS_N]; 2], pub upg_busy: [[bool; RS_N]; 2],   // researched levels; a research in progress
    pub tick: u32, pub rng: u32, pub next_uid: u32,
    pub start: [[i32; 2]; 2],
    pub map: i32, pub difficulty: i32,
    pub st: [Stats; 2],
    pub over: bool, pub winner: i32,
    pub ai_on: [bool; 2],
    pub ai: [AIState; 2],
    pub alert_tick: i32, pub alert_x: i32, pub alert_y: i32,
    pub budget: i32,
    // A* scratch (not part of the game state)
    a_g: Vec<i32>, a_stamp: Vec<u32>, a_closed: Vec<u32>, a_dir: Vec<u8>, a_heap: Vec<u32>, a_hn: usize, a_cur: u32, a_tmp: Vec<u8>, a_out: Vec<u8>,
}

pub fn inmap(x: i32, y: i32) -> bool { x >= 0 && y >= 0 && x < MAPW && y < MAPH }
pub fn ti(x: i32, y: i32) -> usize { (y * MAPW + x) as usize }
fn iabs(v: i32) -> i32 { v.abs() }
fn clampi(v: i32, lo: i32, hi: i32) -> i32 { if v < lo { lo } else if v > hi { hi } else { v } }

/// Squared gap (in tiles) between a tile and a rectangle; 0 = inside, 1 = side by side, 2 = diagonal.
pub fn gap2(x: i32, y: i32, x0: i32, y0: i32, x1: i32, y1: i32) -> i32 {
    let dx = if x < x0 { x0 - x } else if x > x1 { x - x1 } else { 0 };
    let dy = if y < y0 { y0 - y } else if y > y1 { y - y1 } else { 0 };
    dx * dx + dy * dy
}
fn octile(dx: i32, dy: i32) -> i32 { if dx > dy { 10 * dx + 4 * dy } else { 10 * dy + 4 * dx } }

impl Game {
    /// An empty world (all zero), like the C `memset` at the start of `game_new`.
    pub fn blank() -> Game {
        Game {
            terrain: vec![0; NTILES], wood: vec![0; NTILES], occ: vec![0; NTILES], bld: vec![0; NTILES], blk: vec![0; NTILES],
            vis: [vec![0; NTILES], vec![0; NTILES]], ents: vec![Ent::zero(); MAXENT], proj: vec![Proj::default(); MAXPROJ], fx: vec![Fx::default(); MAXFX],
            gold: [0; 2], lumber: [0; 2], used: [0; 2], cap: [0; 2], upg: [[0; RS_N]; 2], upg_busy: [[false; RS_N]; 2], tick: 0, rng: 0, next_uid: 0, start: [[0; 2]; 2], map: 0, difficulty: 0,
            st: [Stats::default(); 2], over: false, winner: 0, ai_on: [false; 2], ai: [AIState::default(); 2], alert_tick: 0, alert_x: 0, alert_y: 0, budget: 0,
            a_g: vec![0; NTILES], a_stamp: vec![0; NTILES], a_closed: vec![0; NTILES], a_dir: vec![0; NTILES], a_heap: vec![0; HEAPMAX], a_hn: 0, a_cur: 0,
            a_tmp: vec![0; NTILES], a_out: vec![0; NTILES],
        }
    }

    /// A building type the player still needs (finished) before building/training `typ`, or -1.
    pub fn missing_req(&self, p: i32, typ: i32) -> i32 {
        for r in req_of(typ) { if r >= 0 && self.count_type(p, r, true) == 0 { return r; } }
        -1
    }
    /// Cost of the next level of an upgrade: Some((level, gold, wood)), None when maxed.
    pub fn research_cost(&self, p: i32, rs: usize) -> Option<(i32, i32, i32)> {
        let lvl = self.upg[p as usize][rs] + 1; if lvl > UPG_MAX { return None; }
        Some((lvl, RESEARCH[rs].gold * lvl, RESEARCH[rs].wood * lvl))
    }
    pub fn unit_armor(&self, e: &Ent) -> i32 { STAT[e.typ as usize].armor + if is_unit(e.typ) && e.owner < 2 { self.upg[e.owner as usize][RS_ARMOR] } else { 0 } }
    /// Base damage including upgrades.
    pub fn unit_dmg(&self, e: &Ent) -> i32 {
        let mut d = STAT[e.typ as usize].dmg; if e.owner > 1 { return d; }
        if e.typ == E_FOOTMAN || e.typ == E_KNIGHT { d += 2 * self.upg[e.owner as usize][RS_WEAPON]; }
        if e.typ == E_ARCHER || e.typ == E_TOWER { d += 2 * self.upg[e.owner as usize][RS_ARROW]; }
        d
    }

    pub fn rnd(&mut self) -> u32 {
        let mut x = self.rng; x ^= x << 13; x ^= x >> 17; x ^= x << 5; self.rng = x; x
    }
    pub fn tile_walkable(&self, x: i32, y: i32) -> bool { inmap(x, y) && self.blk[ti(x, y)] == 0 }
    pub fn tile_free(&self, x: i32, y: i32) -> bool { inmap(x, y) && self.blk[ti(x, y)] == 0 && self.occ[ti(x, y)] == 0 }
    pub fn ent_valid(&self, idx: usize, uid: u32) -> bool { idx < MAXENT && self.ents[idx].alive && self.ents[idx].uid == uid && uid != 0 }

    // ------------------------------------------------------------------------------------ map generation
    fn paint(&mut self, x: i32, y: i32, t: u8) {
        if !inmap(x, y) || self.bld[ti(x, y)] != 0 { return; }
        self.terrain[ti(x, y)] = t; self.wood[ti(x, y)] = if t == T_FOREST { TREE_WOOD as u8 } else { 0 };
    }
    /// A wandering blob of n cells, thickened randomly so it looks organic.
    fn blob(&mut self, t: u8, cx: i32, cy: i32, n: i32) {
        let (mut x, mut y) = (cx, cy);
        for _ in 0..n {
            self.paint(x, y, t);
            if self.rnd() & 1 != 0 { self.paint(x + 1, y, t); }
            if self.rnd() & 3 == 0 { self.paint(x, y + 1, t); }
            let d = self.rnd() & 3;
            x += if d == 0 { 1 } else if d == 1 { -1 } else { 0 };
            y += if d == 2 { 1 } else if d == 3 { -1 } else { 0 };
            if iabs(x - cx) > n / 4 + 3 || iabs(y - cy) > n / 4 + 3 { x = cx; y = cy; }
        }
    }
    fn clear_disc(&mut self, cx: i32, cy: i32, r: i32) {
        for y in cy - r..=cy + r { for x in cx - r..=cx + r {
            if inmap(x, y) && (x - cx) * (x - cx) + (y - cy) * (y - cy) <= r * r { self.paint(x, y, T_GRASS); }
        } }
    }
    /// A meandering walkable corridor between two points: guarantees connectivity.
    fn carve(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let (mut x, mut y) = (x0, y0);
        let mut n = 0;
        while n < 600 && (x != x1 || y != y1) {
            for j in -1..=1 { for i in -1..=1 {
                if iabs(i) + iabs(j) < 2 && inmap(x + i, y + j) && self.bld[ti(x + i, y + j)] == 0 { self.paint(x + i, y + j, T_GRASS); }
            } }
            let r = (self.rnd() % 10) as i32;
            let sx = if x1 > x { 1 } else if x1 < x { -1 } else { 0 };
            let sy = if y1 > y { 1 } else if y1 < y { -1 } else { 0 };
            if r < 2 { x += if self.rnd() & 1 != 0 { 1 } else { -1 }; }
            else if r < 4 { y += if self.rnd() & 1 != 0 { 1 } else { -1 }; }
            else if { let cond = if iabs(x1 - x) > iabs(y1 - y) { r < 8 } else { r < 3 }; cond } { x += sx; } else { y += sy; }
            x = 2.max((MAPW - 3).min(x)); y = 2.max((MAPH - 3).min(y));
            n += 1;
        }
    }

    fn new_ent(&mut self) -> Option<usize> {
        for i in 0..MAXENT {
            if !self.ents[i].alive {
                self.ents[i] = Ent::zero();
                self.next_uid += 1;
                let (uid, tick) = (self.next_uid, self.tick);
                let e = &mut self.ents[i]; e.alive = true; e.uid = uid; e.born = tick;
                return Some(i);
            }
        }
        None
    }

    pub fn spawn_building(&mut self, owner: i32, typ: i32, tx: i32, ty: i32, complete: bool) -> Option<usize> {
        let i = self.new_ent()?;
        let s = &STAT[typ as usize];
        let e = &mut self.ents[i];
        e.typ = typ; e.owner = owner; e.tx = tx; e.ty = ty; e.w = s.w; e.h = s.h;
        e.maxhp = s.hp; e.hp = if complete { e.maxhp } else { e.maxhp / 10 }; e.done = complete;
        e.cons = if complete { 0 } else { s.time }; e.res = if typ == E_MINE { 3000 } else { 0 };
        let (w, h) = (e.w, e.h);
        for y in ty..ty + h { for x in tx..tx + w { self.bld[ti(x, y)] = i as i32 + 1; self.blk[ti(x, y)] = 1; } }
        Some(i)
    }

    pub fn spawn_unit(&mut self, owner: i32, typ: i32, mut tx: i32, mut ty: i32) -> Option<usize> {
        if !self.tile_walkable(tx, ty) || self.occ[ti(tx, ty)] != 0 {
            let (fx, fy) = self.free_tile_near(tx, ty, 1, 1)?; tx = fx; ty = fy;
        }
        let i = self.new_ent()?;
        let anim = (self.rnd() & 15) as i32;
        let e = &mut self.ents[i];
        e.typ = typ; e.owner = owner; e.tx = tx; e.ty = ty; e.nx = tx; e.ny = ty;
        e.hp = STAT[typ as usize].hp; e.maxhp = e.hp; e.done = true; e.face = 4; e.anim = anim; e.mana = if typ == E_CLERIC { 50 } else { 0 };
        self.occ[ti(tx, ty)] = i as i32 + 1;
        Some(i)
    }

    /// cx,cy = centre tile of a 3x3 mine on cleared ground.
    fn place_mine(&mut self, cx: i32, cy: i32, gold: i32) {
        self.clear_disc(cx, cy, 3);
        if let Some(i) = self.spawn_building(NEUTRAL, E_MINE, cx - 1, cy - 1, true) { self.ents[i].res = gold; }
    }

    pub fn new_game(&mut self, map: i32, difficulty: i32, ai0: bool, ai1: bool) {
        let scratch = core::mem::replace(self, Game::blank());
        // keep the A* scratch buffers (stamps make stale data harmless), everything else is fresh
        self.a_g = scratch.a_g; self.a_stamp = scratch.a_stamp; self.a_closed = scratch.a_closed; self.a_dir = scratch.a_dir;
        self.a_heap = scratch.a_heap; self.a_tmp = scratch.a_tmp; self.a_out = scratch.a_out; self.a_cur = scratch.a_cur;
        self.map = map; self.difficulty = difficulty; self.ai_on = [ai0, ai1];
        self.rng = 0x9E3779B1u32 ^ ((map + 1) as u32).wrapping_mul(0x85EBCA6B);
        for _ in 0..8 { self.rnd(); }
        self.winner = -1;
        let (hx, hy, mut nforest, mut nlake, mut nrock);
        match map {
            0 => { hx = [9, 52]; hy = [50, 10]; nforest = 16; nlake = 3; nrock = 4; }
            1 => { hx = [8, 52]; hy = [8, 52]; nforest = 12; nlake = 2; nrock = 2; }
            _ => { hx = [6, 54]; hy = [30, 30]; nforest = 14; nlake = 4; nrock = 3; }
        }
        let _ = (&mut nforest, &mut nlake, &mut nrock);
        for i in 0..NTILES { self.terrain[i] = T_GRASS; self.wood[i] = 0; }
        for _ in 0..nforest { let (a, b, c) = (6 + (self.rnd() % 52) as i32, 6 + (self.rnd() % 52) as i32, 30 + (self.rnd() % 40) as i32); self.blob(T_FOREST, a, b, c); }
        for _ in 0..nlake { let (a, b, c) = (10 + (self.rnd() % 44) as i32, 10 + (self.rnd() % 44) as i32, 50 + (self.rnd() % 60) as i32); self.blob(T_WATER, a, b, c); }
        for _ in 0..nrock { let (a, b, c) = (8 + (self.rnd() % 48) as i32, 8 + (self.rnd() % 48) as i32, 24 + (self.rnd() % 30) as i32); self.blob(T_ROCK, a, b, c); }
        if map == 1 { self.blob(T_WATER, 32, 32, 260); self.blob(T_WATER, 28, 36, 80); self.blob(T_WATER, 37, 28, 80); }
        if map == 2 {
            let mut y = 4;
            while y < 60 {
                let a = 30 + (self.rnd() % 3) as i32; self.paint(a, y, T_ROCK);
                let b = 32 + (self.rnd() % 3) as i32; self.paint(b, y, T_ROCK);
                self.paint(31, y + 1, T_ROCK);
                y += 2;
            }
        }
        // bases: cleared ground, gold mines nearby, a forest each side
        for p2 in 0..2usize {
            let sxs = if hx[p2] < 32 { 1 } else { -1 };
            let sys = if hy[p2] < 32 { 1 } else { -1 };
            let (cx, cy) = (hx[p2] + 1, hy[p2] + 1);
            self.start[p2] = [hx[p2], hy[p2]];
            self.clear_disc(cx, cy, 8);
            self.place_mine(clampi(cx + sxs * 7, 5, 58), clampi(cy + sys * 3, 5, 58), 4000);
            self.place_mine(clampi(cx + sxs * 17, 5, 58), clampi(cy + sys * 14, 5, 58), 2500);
            let bx = [cx + sxs * 2, cx + sxs * 12, cx - sxs * 4];
            let by = [cy + sys * 12, cy - sys * 3, cy - sys * 8];
            for k in 0..3 {
                let (x, y) = (clampi(bx[k], 6, 57), clampi(by[k], 6, 57));
                self.blob(T_FOREST, x, y, 38);
                for j in -1..=1 { for i in -1..=1 { self.paint(x + i, y + j, T_FOREST); } }
            }
            self.clear_disc(cx, cy, 6);
        }
        self.place_mine(32, 20, 2500); self.place_mine(32, 44, 2500);
        if map == 1 { self.terrain[0] = T_GRASS; }
        // connectivity: corridors start -> middle -> start, plus to the central mines
        self.carve(hx[0] + 1, hy[0] + 1, 32, 32); self.carve(32, 32, hx[1] + 1, hy[1] + 1);
        self.carve(32, 32, 32, 22); self.carve(32, 32, 32, 42);
        self.carve(hx[0] + 1, hy[0] + 1, hx[1] + 1, hy[1] + 1);
        // a rim of forest keeps the world bounded
        for i in 0..MAPW { for k in 0..2 {
            self.paint(i, k, T_FOREST); self.paint(i, MAPH - 1 - k, T_FOREST); self.paint(k, i, T_FOREST); self.paint(MAPW - 1 - k, i, T_FOREST);
        } }
        for p2 in 0..2usize {
            self.spawn_building(p2 as i32, E_HALL, hx[p2], hy[p2], true);
            self.gold[p2] = 400; self.lumber[p2] = 200;
            for k in 0..3 { self.spawn_unit(p2 as i32, E_PEASANT, hx[p2] + 1 + (k - 1), hy[p2] + if hy[p2] < 32 { 4 } else { -2 }); }
        }
    }

    // ------------------------------------------------------------------------------------ queries
    /// Nearest free walkable tile around a w x h rectangle (ring search).
    pub fn free_tile_near(&self, tx: i32, ty: i32, w: i32, h: i32) -> Option<(i32, i32)> {
        for r in 1..=14 {
            let mut best = -1; let (mut bx, mut by) = (0, 0);
            for y in ty - r..=ty + h - 1 + r { for x in tx - r..=tx + w - 1 + r {
                if x > tx - r && x < tx + w - 1 + r && y > ty - r && y < ty + h - 1 + r { continue; }   // ring only
                if !self.tile_free(x, y) { continue; }
                let d = (x - tx - w / 2) * (x - tx - w / 2) + (y - ty - h / 2) * (y - ty - h / 2);
                if best < 0 || d < best { best = d; bx = x; by = y; }
            } }
            if best >= 0 { return Some((bx, by)); }
        }
        None
    }
    pub fn count_type(&self, p: i32, typ: i32, doneonly: bool) -> i32 {
        self.ents.iter().filter(|e| e.alive && e.owner == p && e.typ == typ && (!doneonly || e.done)).count() as i32
    }
    pub fn find_nearest(&self, p: i32, typ: i32, tx: i32, ty: i32, doneonly: bool) -> Option<usize> {
        let (mut best, mut bd) = (None, 1 << 30);
        for (i, e) in self.ents.iter().enumerate() {
            if !e.alive || e.owner != p || e.typ != typ || (doneonly && !e.done) { continue; }
            let d = (e.tx - tx) * (e.tx - tx) + (e.ty - ty) * (e.ty - ty);
            if d < bd { bd = d; best = Some(i); }
        }
        best
    }
    /// Nearest tree (that has a free neighbour) within a radius of a tile.
    pub fn find_tree(&self, tx: i32, ty: i32, radius: i32) -> Option<(i32, i32)> {
        let mut best = -1; let mut out = None;
        for y in 0.max(ty - radius)..=(MAPH - 1).min(ty + radius) { for x in 0.max(tx - radius)..=(MAPW - 1).min(tx + radius) {
            if self.terrain[ti(x, y)] != T_FOREST || self.wood[ti(x, y)] == 0 { continue; }
            let mut open = false;
            for d in 0..8 { if !open && self.tile_walkable(x + DX8[d], y + DY8[d]) { open = true; } }
            if !open { continue; }
            let d2 = (x - tx) * (x - tx) + (y - ty) * (y - ty);
            if best < 0 || d2 < best { best = d2; out = Some((x, y)); }
        } }
        out
    }
    fn recount(&mut self) {
        self.used = [0; 2]; self.cap = [0; 2];
        for e in self.ents.iter() {
            if !e.alive || e.owner > 1 { continue; }
            let o = e.owner as usize;
            if is_unit(e.typ) { self.used[o] += 1; }
            else { for k in 0..e.qlen as usize { self.used[o] += (e.queue[k] < QR_BASE) as i32; } if e.done && (e.typ == E_HALL || e.typ == E_FARM) { self.cap[o] += 4; } }
        }
        for p in 0..2 { if self.cap[p] > MAX_SUPPLY { self.cap[p] = MAX_SUPPLY; } }
    }
    pub fn player_alive(&self, p: i32) -> bool { self.ents.iter().any(|e| e.alive && e.owner == p) }

    pub fn can_place(&self, owner: i32, typ: i32, tx: i32, ty: i32) -> bool {
        let (w, h) = (STAT[typ as usize].w, STAT[typ as usize].h);
        if tx < 1 || ty < 1 || tx + w > MAPW - 1 || ty + h > MAPH - 1 { return false; }
        for y in ty..ty + h { for x in tx..tx + w {
            let t = self.terrain[ti(x, y)];
            if (t != T_GRASS && t != T_STUMP) || self.bld[ti(x, y)] != 0 || self.occ[ti(x, y)] != 0 { return false; }
            if owner < 2 && !self.ai_on[owner as usize] && self.vis[owner as usize][ti(x, y)] == 0 { return false; }
        } }
        true
    }
    /// A free building site near (ax,ay) at least minr / at most maxr tiles away, leaving a 1-tile walking margin.
    pub fn find_site(&self, owner: i32, typ: i32, ax: i32, ay: i32, minr: i32, maxr: i32) -> Option<(i32, i32)> {
        let (w, h) = (STAT[typ as usize].w, STAT[typ as usize].h);
        let mut best = -1; let mut out = None;
        for y in 2.max(ay - maxr)..=(MAPH - 3).min(ay + maxr) { for x in 2.max(ax - maxr)..=(MAPW - 3).min(ax + maxr) {
            let d = (x - ax) * (x - ax) + (y - ay) * (y - ay);
            if d < minr * minr || d > maxr * maxr || (best >= 0 && d >= best) { continue; }
            let mut ok = self.can_place(owner, typ, x, y);
            let mut j = y - 1;
            while ok && j <= y + h {
                let mut i = x - 1;
                while ok && i <= x + w {
                    if !inmap(i, j) { ok = false; break; }
                    let t = self.terrain[ti(i, j)];
                    if self.bld[ti(i, j)] != 0 || t == T_WATER || t == T_ROCK { ok = false; }
                    i += 1;
                }
                j += 1;
            }
            if ok { best = d; out = Some((x, y)); }
        } }
        out
    }

    // ------------------------------------------------------------------------------------ A*
    fn hpush(&mut self, k: u32) {
        if self.a_hn >= HEAPMAX { return; }
        let mut i = self.a_hn; self.a_hn += 1;
        while i > 0 && self.a_heap[(i - 1) / 2] > k { self.a_heap[i] = self.a_heap[(i - 1) / 2]; i = (i - 1) / 2; }
        self.a_heap[i] = k;
    }
    fn hpop(&mut self) -> u32 {
        let top = self.a_heap[0];
        self.a_hn -= 1;
        let last = self.a_heap[self.a_hn];
        let mut i = 0usize;
        loop {
            let mut c = 2 * i + 1; if c >= self.a_hn { break; }
            if c + 1 < self.a_hn && self.a_heap[c + 1] < self.a_heap[c] { c += 1; }
            if self.a_heap[c] >= last { break; }
            self.a_heap[i] = self.a_heap[c]; i = c;
        }
        if self.a_hn > 0 { self.a_heap[i] = last; }
        top
    }

    /// Search from (sx,sy) for any tile whose gap to the rectangle is <= r2. `avoid` treats unit-occupied tiles as
    /// walls. Returns the number of steps left in `a_out` (<= maxout), 0 when already there, -1 when no progress is
    /// possible. When the goal is unreachable (or the node limit hits) the path leads to the explored tile closest to it.
    #[allow(clippy::too_many_arguments)]
    fn astar(&mut self, sx: i32, sy: i32, x0: i32, y0: i32, x1: i32, y1: i32, r2: i32, maxout: usize, avoid: bool, selfi: i32) -> i32 {
        self.a_cur += 1; self.a_hn = 0;
        let s = ti(sx, sy);
        self.a_g[s] = 0; self.a_stamp[s] = self.a_cur; self.a_dir[s] = 255;
        let dx0 = if sx < x0 { x0 - sx } else if sx > x1 { sx - x1 } else { 0 };
        let dy0 = if sy < y0 { y0 - sy } else if sy > y1 { sy - y1 } else { 0 };
        self.hpush(((octile(dx0, dy0) as u32) << 12) | s as u32);
        let (mut best, mut bh, mut found, mut expanded) = (s, octile(dx0, dy0), -1i32, 0);
        while self.a_hn > 0 && expanded < NODE_LIMIT {
            let k = self.hpop(); let n = (k & 4095) as usize;
            if self.a_closed[n] == self.a_cur { continue; }
            self.a_closed[n] = self.a_cur; expanded += 1;
            let (x, y) = (n as i32 % MAPW, n as i32 / MAPW);
            let gx = if x < x0 { x0 - x } else if x > x1 { x - x1 } else { 0 };
            let gy = if y < y0 { y0 - y } else if y > y1 { y - y1 } else { 0 };
            if gx * gx + gy * gy <= r2 { found = n as i32; break; }
            let h = octile(gx, gy);
            if h < bh || (h == bh && self.a_g[n] < self.a_g[best]) { bh = h; best = n; }
            for d in 0..8usize {
                let (nx, ny) = (x + DX8[d], y + DY8[d]);
                if !inmap(nx, ny) { continue; }
                let m = ti(nx, ny);
                if self.blk[m] != 0 { continue; }
                if d & 1 != 0 && (self.blk[ti(x + DX8[d], y)] != 0 || self.blk[ti(x, y + DY8[d])] != 0) { continue; }   // no corner cutting
                let hit = gap2(nx, ny, x0, y0, x1, y1) <= r2;
                if avoid && self.occ[m] != 0 && self.occ[m] != selfi + 1 && !hit { continue; }
                let ng = self.a_g[n] + if d & 1 != 0 { 14 } else { 10 };
                if self.a_stamp[m] == self.a_cur && ng >= self.a_g[m] { continue; }
                self.a_stamp[m] = self.a_cur; self.a_g[m] = ng; self.a_dir[m] = d as u8;
                let (mgx, mgy) = (if nx < x0 { x0 - nx } else if nx > x1 { nx - x1 } else { 0 }, if ny < y0 { y0 - ny } else if ny > y1 { ny - y1 } else { 0 });
                self.hpush((((ng + octile(mgx, mgy)) as u32) << 12) | m as u32);
            }
        }
        let end = if found >= 0 { found as usize } else { best };
        if end == s { return if found >= 0 { 0 } else { -1 }; }
        let (mut n, mut c) = (0usize, end);
        while c != s && n < NTILES {
            let d = self.a_dir[c] as usize;
            self.a_tmp[n] = d as u8; n += 1;
            c = ti(c as i32 % MAPW - DX8[d], c as i32 / MAPW - DY8[d]);
        }
        let len = n.min(maxout);
        for i in 0..len { self.a_out[i] = self.a_tmp[n - 1 - i]; }
        len as i32
    }
    /// Path as direction indices (into DX8/DY8); returns the length like the C function (0 there, -1 no progress).
    pub fn find_path(&mut self, sx: i32, sy: i32, x0: i32, y0: i32, x1: i32, y1: i32, r2: i32, out: &mut [u8]) -> i32 {
        let n = self.astar(sx, sy, x0, y0, x1, y1, r2, out.len(), false, -1);
        for i in 0..n.max(0) as usize { out[i] = self.a_out[i]; }
        n
    }
    /// Flood fill over static terrain: can the 8-neighbourhood of (tx,ty) be reached from (sx,sy)?
    pub fn reachable(&self, sx: i32, sy: i32, tx: i32, ty: i32) -> bool {
        let mut seen = vec![false; NTILES]; let mut q: Vec<usize> = Vec::with_capacity(NTILES);
        q.push(ti(sx, sy)); seen[ti(sx, sy)] = true;
        let mut qh = 0;
        while qh < q.len() {
            let n = q[qh]; qh += 1;
            let (x, y) = (n as i32 % MAPW, n as i32 / MAPW);
            for d in 0..8 {
                let (nx, ny) = (x + DX8[d], y + DY8[d]);
                if !self.tile_walkable(nx, ny) || seen[ti(nx, ny)] { continue; }
                seen[ti(nx, ny)] = true; q.push(ti(nx, ny));
            }
        }
        if seen[ti(tx, ty)] { return true; }
        (0..8).any(|d| inmap(tx + DX8[d], ty + DY8[d]) && seen[ti(tx + DX8[d], ty + DY8[d])])
    }

    // ------------------------------------------------------------------------------------ effects, damage, death
    fn fx_add(&mut self, kind: i32, x: i32, y: i32, ttl: i32, owner: i32) {
        if let Some(f) = self.fx.iter_mut().find(|f| !f.alive) { *f = Fx { alive: true, kind, x, y, ttl, owner }; }
    }
    /// Leave a mine / construction site.
    fn unhide(&mut self, i: usize) {
        if !self.ents[i].hidden { return; }
        self.ents[i].hidden = false;
        let (tx, ty) = (self.ents[i].tx, self.ents[i].ty);
        if !self.tile_free(tx, ty) { if let Some((ox, oy)) = self.free_tile_near(tx, ty, 1, 1) { self.ents[i].tx = ox; self.ents[i].ty = oy; } }
        let u = &mut self.ents[i];
        u.nx = u.tx; u.ny = u.ty; u.mv = false;
        let t = ti(u.tx, u.ty); self.occ[t] = i as i32 + 1;
    }
    fn kill_ent(&mut self, idx: usize) {
        let e = self.ents[idx].clone(); let (cx, cy) = e.center();
        if is_building(e.typ) {
            for y in e.ty..e.ty + e.h { for x in e.tx..e.tx + e.w {
                if self.bld[ti(x, y)] == idx as i32 + 1 {
                    self.bld[ti(x, y)] = 0;
                    let t = self.terrain[ti(x, y)];
                    self.blk[ti(x, y)] = (t != T_GRASS && t != T_STUMP) as u8;
                }
            } }
            if e.builder != 0 && self.ent_valid(e.builder, e.builder_uid) { let b = e.builder; self.unhide(b); self.ents[b].order = O_IDLE; }
            for k in 0..4 {
                let a = (self.rnd() % (e.w * TILE) as u32) as i32; let b = (self.rnd() % (e.h * TILE) as u32) as i32;
                self.fx_add(FX_PUFF, cx + a - e.w * 8, cy + b - e.h * 8, 10 + k * 3, 0);
            }
        } else {
            if !e.hidden {
                if self.occ[ti(e.tx, e.ty)] == idx as i32 + 1 { self.occ[ti(e.tx, e.ty)] = 0; }
                if self.occ[ti(e.nx, e.ny)] == idx as i32 + 1 { self.occ[ti(e.nx, e.ny)] = 0; }
            }
            self.fx_add(FX_CORPSE, cx, cy, 60, e.owner * 16 + e.typ);
        }
        self.ents[idx].alive = false;
    }
    fn hurt(&mut self, tidx: usize, raw: i32, attacker: i32) {
        if !self.ents[tidx].alive || self.ents[tidx].owner == NEUTRAL { return; }
        let armor = self.unit_armor(&self.ents[tidx]);
        let t = &mut self.ents[tidx];
        let d = (raw - armor).max(1);
        t.hp -= d; t.flash = 4;
        if t.owner == 0 && (self.alert_tick == 0 || self.tick.wrapping_sub(self.alert_tick as u32) > 100) { self.alert_tick = self.tick as i32; self.alert_x = t.tx; self.alert_y = t.ty; }
        if t.hp <= 0 {
            let owner = t.owner;
            if (0..2).contains(&attacker) { self.st[attacker as usize].kills += 1; }
            if owner < 2 { self.st[owner as usize].lost += 1; }
            self.kill_ent(tidx);
        }
    }

    // ------------------------------------------------------------------------------------ orders
    fn set_goal(&mut self, i: usize, x0: i32, y0: i32, x1: i32, y1: i32, r2: i32) {
        let u = &mut self.ents[i];
        if u.gx0 == x0 && u.gy0 == y0 && u.gx1 == x1 && u.gy1 == y1 && u.gr2 == r2 { return; }
        u.gx0 = x0; u.gy0 = y0; u.gx1 = x1; u.gy1 = y1; u.gr2 = r2; u.pn = 0; u.pp = 0;
    }
    fn reset_order(&mut self, i: usize) {
        self.unhide(i);
        let u = &mut self.ents[i];
        u.pn = 0; u.pp = 0; u.tuid = 0; u.task = 0; u.wait = 0; u.timer = 0; u.order = O_IDLE;
    }
    fn goal_rect_of(&mut self, u: usize, t: usize, r2: i32) {
        let (tx, ty, w, h, b) = { let t = &self.ents[t]; (t.tx, t.ty, t.w, t.h, is_building(t.typ)) };
        if b { self.set_goal(u, tx, ty, tx + w - 1, ty + h - 1, r2); } else { self.set_goal(u, tx, ty, tx, ty, r2); }
    }

    pub fn cmd_stop(&mut self, i: usize) { if !self.ents[i].alive || !is_unit(self.ents[i].typ) { return; } self.reset_order(i); }
    pub fn cmd_move(&mut self, i: usize, tx: i32, ty: i32, attackmove: bool) {
        if !self.ents[i].alive || !is_unit(self.ents[i].typ) { return; }
        self.reset_order(i); self.ents[i].order = if attackmove { O_ATTACKMOVE } else { O_MOVE };
        self.ents[i].gx0 = 255; self.set_goal(i, tx, ty, tx, ty, 0);
    }
    pub fn cmd_attack(&mut self, i: usize, target: usize) {
        let (ua, ta) = (self.ents[i].clone(), &self.ents[target]);
        if !ua.alive || !ta.alive || !is_unit(ua.typ) || ta.owner == ua.owner || ta.owner == NEUTRAL { return; }
        let tuid = ta.uid;
        self.reset_order(i);
        let u = &mut self.ents[i]; u.order = O_ATTACK; u.tidx = target; u.tuid = tuid; u.gx0 = 255;
    }
    pub fn cmd_harvest_mine(&mut self, i: usize, mine: usize) -> i32 {
        let (u, m) = (&self.ents[i], &self.ents[mine]);
        if !u.alive || u.typ != E_PEASANT || !m.alive || m.typ != E_MINE { return ERR_BAD; }
        let keep = if u.carry != 0 && u.carry_type == 0 { u.carry } else { 0 }; let ct = u.carry_type; let muid = m.uid;
        self.reset_order(i);
        let u = &mut self.ents[i];
        u.order = O_HARVEST; u.rtype = 0; u.tidx = mine; u.tuid = muid; u.gx0 = 255;
        u.carry = keep; u.carry_type = ct; u.task = if keep != 0 { H_RETURN } else { H_GOTO };
        OK
    }
    pub fn cmd_harvest_tree(&mut self, i: usize, tx: i32, ty: i32) -> i32 {
        let u = &self.ents[i];
        if !u.alive || u.typ != E_PEASANT || !inmap(tx, ty) || self.terrain[ti(tx, ty)] != T_FOREST { return ERR_BAD; }
        let keep = if u.carry != 0 && u.carry_type == 1 { u.carry } else { 0 };
        self.reset_order(i);
        let u = &mut self.ents[i];
        u.order = O_HARVEST; u.rtype = 1; u.rx = tx; u.ry = ty; u.gx0 = 255;
        u.carry = keep; u.carry_type = 1; u.task = if keep != 0 { H_RETURN } else { H_GOTO };
        OK
    }
    pub fn cmd_build(&mut self, i: usize, typ: i32, tx: i32, ty: i32) -> i32 {
        let u = &self.ents[i];
        if !u.alive || u.typ != E_PEASANT || !is_building(typ) || typ == E_MINE { return ERR_BAD; }
        let p = u.owner as usize; let s = &STAT[typ as usize];
        if self.missing_req(p as i32, typ) >= 0 { return ERR_REQ; }
        if self.gold[p] < s.gold { return ERR_GOLD; }
        if self.lumber[p] < s.wood { return ERR_WOOD; }
        if !self.can_place(p as i32, typ, tx, ty) { return ERR_SITE; }
        let Some(b) = self.spawn_building(p as i32, typ, tx, ty, false) else { return ERR_SITE };
        self.gold[p] -= s.gold; self.lumber[p] -= s.wood; self.st[p].built += 1;
        self.cmd_continue_build(i, b);
        OK
    }
    pub fn cmd_continue_build(&mut self, i: usize, bld: usize) -> i32 {
        let (u, b) = (&self.ents[i], &self.ents[bld]);
        if !u.alive || u.typ != E_PEASANT || !b.alive || b.done || b.owner != u.owner { return ERR_BAD; }
        let buid = b.uid;
        self.reset_order(i);
        let u = &mut self.ents[i]; u.order = O_BUILD; u.tidx = bld; u.tuid = buid; u.gx0 = 255;
        OK
    }
    pub fn cmd_repair(&mut self, i: usize, bld: usize) -> i32 {
        let (u, b) = (&self.ents[i], &self.ents[bld]);
        if !u.alive || u.typ != E_PEASANT || !b.alive || !is_building(b.typ) || b.typ == E_MINE || !b.done || b.owner != u.owner { return ERR_BAD; }
        if b.hp >= b.maxhp { return ERR_DONE; }
        let buid = b.uid;
        self.reset_order(i);
        let u = &mut self.ents[i]; u.order = O_REPAIR; u.tidx = bld; u.tuid = buid; u.gx0 = 255;
        OK
    }
    pub fn cmd_research(&mut self, bidx: usize, rs: usize) -> i32 {
        let b = &self.ents[bidx];
        if !b.alive || !b.done || b.owner > 1 || rs >= RS_N || b.typ != RESEARCH[rs].at { return ERR_BAD; }
        let p = b.owner as usize;
        let Some((_, g, w)) = self.research_cost(p as i32, rs) else { return ERR_DONE };
        if self.upg_busy[p][rs] { return ERR_DONE; }
        if b.qlen >= QMAX { return ERR_QUEUE; }
        if self.gold[p] < g { return ERR_GOLD; }
        if self.lumber[p] < w { return ERR_WOOD; }
        self.gold[p] -= g; self.lumber[p] -= w; self.upg_busy[p][rs] = true;
        let b = &mut self.ents[bidx]; b.queue[b.qlen as usize] = QR_BASE + rs as i32; b.qlen += 1;
        OK
    }
    pub fn cmd_train(&mut self, bidx: usize, typ: i32) -> i32 {
        let b = &self.ents[bidx];
        if !b.alive || !b.done || b.owner > 1 { return ERR_BAD; }
        if !is_unit(typ) || trainer_of(typ) != b.typ { return ERR_BAD; }
        let p = b.owner as usize; let s = &STAT[typ as usize];
        if self.missing_req(p as i32, typ) >= 0 { return ERR_REQ; }
        if b.qlen >= QMAX { return ERR_QUEUE; }
        if self.gold[p] < s.gold { return ERR_GOLD; }
        if self.lumber[p] < s.wood { return ERR_WOOD; }
        if self.used[p] >= self.cap[p] { return ERR_SUPPLY; }
        self.gold[p] -= s.gold; self.lumber[p] -= s.wood;
        let b = &mut self.ents[bidx]; b.queue[b.qlen as usize] = typ; b.qlen += 1; self.used[p] += 1;
        OK
    }
    pub fn cmd_cancel(&mut self, bidx: usize, slot: i32) {
        let b = &self.ents[bidx];
        if !b.alive || slot < 0 || slot >= b.qlen { return; }
        let typ = b.queue[slot as usize]; let p = b.owner as usize;
        if typ >= QR_BASE {
            let rs = (typ - QR_BASE) as usize; self.upg_busy[p][rs] = false;
            if let Some((_, g, w)) = self.research_cost(p as i32, rs) { self.gold[p] += g; self.lumber[p] += w; }
        } else { self.gold[p] += STAT[typ as usize].gold; self.lumber[p] += STAT[typ as usize].wood; }
        let b = &mut self.ents[bidx];
        for i in slot..b.qlen - 1 { b.queue[i as usize] = b.queue[i as usize + 1]; }
        b.qlen -= 1; if slot == 0 { b.qprog = 0; }
    }
    pub fn cmd_rally(&mut self, bidx: usize, tx: i32, ty: i32) {
        let b = &self.ents[bidx];
        if !b.alive || !is_building(b.typ) || b.typ == E_MINE || !inmap(tx, ty) { return; }
        let bi = self.bld[ti(tx, ty)];
        let kind = if bi != 0 && self.ents[bi as usize - 1].typ == E_MINE { R_GOLD } else if self.terrain[ti(tx, ty)] == T_FOREST { R_WOOD } else { R_MOVE };
        let b = &mut self.ents[bidx]; b.rtx = tx; b.rty = ty; b.rkind = kind;
    }

    // ------------------------------------------------------------------------------------ movement
    fn face_toward(dx: i32, dy: i32) -> i32 {
        let (ax, ay) = (iabs(dx), iabs(dy));
        if ay * 2 < ax { return if dx > 0 { 2 } else { 6 }; }
        if ax * 2 < ay { return if dy > 0 { 4 } else { 0 }; }
        if dx > 0 { if dy > 0 { 3 } else { 1 } } else if dy > 0 { 5 } else { 7 }
    }
    fn face_ent(&mut self, u: usize, t: usize) {
        let (cx, cy) = self.ents[u].center(); let (tx, ty) = self.ents[t].center();
        self.ents[u].face = Self::face_toward(tx - cx, ty - cy);
    }
    fn step_ok(&self, u: usize, d: usize) -> bool {
        let e = &self.ents[u];
        let (nx, ny) = (e.tx + DX8[d], e.ty + DY8[d]);
        if !inmap(nx, ny) || self.blk[ti(nx, ny)] != 0 || self.occ[ti(nx, ny)] != 0 { return false; }
        if d & 1 != 0 && (self.blk[ti(e.tx + DX8[d], e.ty)] != 0 || self.blk[ti(e.tx, e.ty + DY8[d])] != 0) { return false; }
        true
    }
    fn begin_step(&mut self, i: usize, d: usize) {
        let u = &mut self.ents[i];
        u.nx = u.tx + DX8[d]; u.ny = u.ty + DY8[d]; u.mv = true; u.prog = 0; u.plen = if d & 1 != 0 { 181 } else { 128 }; u.face = d as i32;
        let t = ti(u.nx, u.ny); self.occ[t] = i as i32 + 1;
    }
    fn repath(&mut self, i: usize, avoid: bool) -> i32 {
        if self.budget <= 0 { return 1; }
        self.budget -= 1;
        let u = &self.ents[i];
        let (sx, sy, a, b, c, d, r2) = (u.tx, u.ty, u.gx0, u.gy0, u.gx1, u.gy1, u.gr2);
        let n = self.astar(sx, sy, a, b, c, d, r2, PATHMAX, avoid, i as i32);
        let u = &mut self.ents[i];
        if n < 0 { u.pn = 0; u.pp = 0; return -1; }
        for k in 0..n as usize { u.path[k] = self.a_out[k]; }
        u.pn = n; u.pp = 0;
        if n == 0 { 0 } else { 1 }
    }
    /// Asks an idle friendly unit that blocks the way to step aside.
    fn shove(&mut self, b: usize) {
        if self.ents[b].mv || self.ents[b].order != O_IDLE || self.ents[b].hidden { return; }
        let d0 = (self.rnd() & 7) as usize;
        for k in 0..8 { let d = (d0 + k) & 7; if self.step_ok(b, d) { self.begin_step(b, d); return; } }
    }
    /// One navigation decision for a unit between tiles. Returns 0 arrived, 1 moving/waiting, -1 no way.
    fn nav(&mut self, i: usize) -> i32 {
        let u = &self.ents[i];
        if gap2(u.tx, u.ty, u.gx0, u.gy0, u.gx1, u.gy1) <= u.gr2 { return 0; }
        if u.pp >= u.pn { let r = self.repath(i, false); if r <= 0 { return r; } }
        let u = &self.ents[i];
        let d = u.path[(u.pp as usize).min(PATHMAX - 1)] as usize & 7;
        if !self.step_ok(i, d) {
            self.ents[i].wait += 1;
            let (nx, ny, wait, owner) = { let u = &self.ents[i]; (u.tx + DX8[d], u.ty + DY8[d], u.wait, u.owner) };
            if wait == 3 || wait == 9 { let r = self.repath(i, true); if r < 0 { self.repath(i, false); } }
            else if wait >= 6 && inmap(nx, ny) && self.occ[ti(nx, ny)] != 0 {
                let b = self.occ[ti(nx, ny)] as usize - 1;
                if self.ents[b].owner == owner { self.shove(b); }
            }
            if self.ents[i].wait > 40 { let u = &mut self.ents[i]; u.wait = 0; u.pn = 0; u.pp = 0; return -1; }
            return 1;
        }
        let u = &mut self.ents[i]; u.wait = 0; u.pp += 1;
        self.begin_step(i, d);
        1
    }
    fn advance_move(&mut self, i: usize) {
        let sp = STAT[self.ents[i].typ as usize].speed;
        self.ents[i].prog += sp;
        if self.ents[i].prog >= self.ents[i].plen {
            let t = ti(self.ents[i].tx, self.ents[i].ty);
            if self.occ[t] == i as i32 + 1 { self.occ[t] = 0; }
            let u = &mut self.ents[i]; u.tx = u.nx; u.ty = u.ny; u.mv = false; u.prog = 0;
        }
    }

    // ------------------------------------------------------------------------------------ combat
    fn find_enemy(&self, u: &Ent, radius: i32) -> Option<usize> {
        let (mut best, mut bs) = (None, 1 << 30);
        for (i, e) in self.ents.iter().enumerate() {
            if !e.alive || e.owner == u.owner || e.owner == NEUTRAL || e.hidden { continue; }
            let (dx, dy) = (e.tx - u.tx, e.ty - u.ty);
            let mut d2 = dx * dx + dy * dy;
            if is_building(e.typ) { d2 = gap2(u.tx, u.ty, e.tx, e.ty, e.tx + e.w - 1, e.ty + e.h - 1); }
            if d2 > radius * radius { continue; }
            let cat = u.typ == E_CATAPULT;
            let score = d2 + if is_building(e.typ) { if cat { 0 } else if e.typ == E_TOWER { 20 } else { 80 } } else if cat { 30 } else { 0 } + if e.typ == E_PEASANT { 24 } else { 0 };
            if score < bs { bs = score; best = Some(i); }
        }
        best
    }
    fn shoot(&mut self, from: usize, kind: i32, tidx: usize, dmg: i32) {
        let (cx, cy) = self.ents[from].center(); let owner = self.ents[from].owner;
        let (tx, ty) = self.ents[tidx].center(); let tuid = self.ents[tidx].uid;
        if let Some(p) = self.proj.iter_mut().find(|p| !p.alive) {
            *p = Proj { alive: true, x: cx * 8, y: (cy - 4) * 8, tx, ty, tidx, tuid, dmg, owner, kind };
        }
    }
    fn proj_update(&mut self) {
        for i in 0..MAXPROJ {
            let p = self.proj[i]; if !p.alive { continue; }
            let (mut ptx, mut pty) = (p.tx, p.ty);
            if self.ent_valid(p.tidx, p.tuid) { let c = self.ents[p.tidx].center(); ptx = c.0; pty = c.1; }
            let (dx, dy) = (ptx * 8 - p.x, pty * 8 - p.y); let (adx, ady) = (iabs(dx), iabs(dy));
            let dist = if adx > ady { adx + ady / 2 } else { ady + adx / 2 };
            let spd = if p.kind == 2 { 32 } else { 56 };                   // 7 px per tick (boulders 4)
            let q = &mut self.proj[i]; q.tx = ptx; q.ty = pty;
            if dist <= spd {
                q.alive = false;
                let valid = self.ent_valid(p.tidx, p.tuid);
                if p.kind == 2 {                                         // boulder: double damage to buildings, splash on units around
                    self.fx_add(FX_BLAST, ptx, pty, 10, 0);
                    for k in 0..MAXENT {
                        let e = &self.ents[k];
                        if !e.alive || e.hidden || e.owner == p.owner || e.owner == NEUTRAL || (valid && k == p.tidx) { continue; }
                        if !is_unit(e.typ) { continue; }
                        let (ex, ey) = e.center();
                        if iabs(ex - ptx) <= 18 && iabs(ey - pty) <= 18 { self.hurt(k, p.dmg / 2, p.owner); }
                    }
                    if self.ent_valid(p.tidx, p.tuid) { let d = if is_building(self.ents[p.tidx].typ) { p.dmg * 2 } else { p.dmg }; self.hurt(p.tidx, d, p.owner); }
                } else if valid { self.hurt(p.tidx, p.dmg, p.owner); self.fx_add(FX_SPARK, ptx, pty, 4, 0); }
            } else { q.x += dx * spd / dist; q.y += dy * spd / dist; }
        }
    }
    fn attack_roll(&mut self, u: &Ent) -> i32 { let base = self.unit_dmg(u); base + (self.rnd() % (STAT[u.typ as usize].dvar + 1) as u32) as i32 }

    /// Pursue and strike the current target (acquiring one when allowed). Returns true if it used this tick.
    fn combat_step(&mut self, ui: usize, explicit: bool) -> bool {
        let s = &STAT[self.ents[ui].typ as usize];
        let u = self.ents[ui].clone();
        let mut t: Option<usize> = if u.tuid != 0 && self.ent_valid(u.tidx, u.tuid) { Some(u.tidx) } else { None };
        if let Some(ti_) = t { let te = &self.ents[ti_]; if te.hidden || te.owner == u.owner || te.owner == NEUTRAL { t = None; } }
        if let Some(ti_) = t { if !explicit {
            let te = &self.ents[ti_]; let (dx, dy, lk) = (te.tx - u.tx, te.ty - u.ty, s.sight + 5);
            if dx * dx + dy * dy > lk * lk { t = None; }
        } }
        if t.is_none() {
            self.ents[ui].tuid = 0;
            if explicit || u.typ == E_PEASANT || u.typ == E_CLERIC { return false; }
            if u.acq > 0 { self.ents[ui].acq -= 1; return false; }
            self.ents[ui].acq = 4 + (self.rnd() & 3) as i32;
            let Some(e) = self.find_enemy(&u, s.sight) else { return false };
            let uid = self.ents[e].uid;
            self.ents[ui].tidx = e; self.ents[ui].tuid = uid; t = Some(e);
        }
        let t = t.unwrap();
        let r2 = if s.range > 1 { s.range * s.range } else { 2 };
        let te = &self.ents[t];
        let (tw, th) = (if te.w != 0 { te.w } else { 1 }, if te.h != 0 { te.h } else { 1 });
        if gap2(u.tx, u.ty, te.tx, te.ty, te.tx + tw - 1, te.ty + th - 1) <= r2 {
            self.face_ent(ui, t);
            if self.ents[ui].cooldown == 0 {
                self.ents[ui].cooldown = s.cd;
                let roll = self.attack_roll(&u);
                if s.range > 1 { self.shoot(ui, if u.typ == E_CATAPULT { 2 } else { 0 }, t, roll); } else { let o = u.owner; self.hurt(t, roll, o); }
            }
            return true;
        }
        self.goal_rect_of(ui, t, r2);
        let r = self.nav(ui);
        if r < 0 { self.ents[ui].tuid = 0; self.ents[ui].pn = 0; self.ents[ui].pp = 0; return false; }
        true
    }

    // ------------------------------------------------------------------------------------ units
    fn deposit(&mut self, i: usize) {
        let u = &mut self.ents[i]; let p = u.owner as usize;
        if u.carry_type == 0 { self.gold[p] += u.carry; self.st[p].gold_mined += u.carry; } else { self.lumber[p] += u.carry; self.st[p].wood_cut += u.carry; }
        u.carry = 0;
    }

    fn harvest_update(&mut self, i: usize) {
        let p = self.ents[i].owner;
        let task = self.ents[i].task;
        if task == H_GOTO {
            if self.ents[i].rtype == 0 {
                let (tidx, tuid) = (self.ents[i].tidx, self.ents[i].tuid);
                if !self.ent_valid(tidx, tuid) || self.ents[tidx].res <= 0 {          // mine gone: find another
                    let (mut best, mut bd) = (None, 1 << 30);
                    let (ux, uy) = (self.ents[i].tx, self.ents[i].ty);
                    for (m, me) in self.ents.iter().enumerate() {
                        if me.alive && me.typ == E_MINE && me.res > 0 {
                            let d = (me.tx - ux) * (me.tx - ux) + (me.ty - uy) * (me.ty - uy);
                            if d < bd && d < 30 * 30 { bd = d; best = Some(m); }
                        }
                    }
                    let Some(best) = best else { self.reset_order(i); return };
                    let uid = self.ents[best].uid;
                    self.ents[i].tidx = best; self.ents[i].tuid = uid;
                }
                let m = self.ents[i].tidx; self.goal_rect_of(i, m, 2);
            } else {
                let (rx, ry) = (self.ents[i].rx, self.ents[i].ry);
                if self.terrain[ti(rx, ry)] != T_FOREST {
                    let Some((ox, oy)) = self.find_tree(rx, ry, 12) else { self.reset_order(i); return };
                    self.ents[i].rx = ox; self.ents[i].ry = oy;
                }
                let (rx, ry) = (self.ents[i].rx, self.ents[i].ry);
                self.set_goal(i, rx, ry, rx, ry, 2);
            }
            let r = self.nav(i);
            if r == 0 {
                if self.ents[i].rtype == 0 {
                    let mi = self.ents[i].tidx; let m = self.ents[mi].clone(); let u = self.ents[i].clone();
                    let fdx = (m.tx * 16 + 24) - (u.tx * 16 + 8); let fdy = (m.ty * 16 + 24) - (u.ty * 16 + 8);
                    if m.builder != 0 && m.builder != i && self.ent_valid(m.builder, m.builder_uid) && self.ents[m.builder].hidden {   // one miner at a time
                        self.ents[i].face = Self::face_toward(fdx, fdy); return;
                    }
                    self.ents[mi].builder = i; self.ents[mi].builder_uid = u.uid;
                    self.ents[i].face = Self::face_toward(fdx, fdy);
                    let t = ti(u.tx, u.ty); self.occ[t] = 0;
                    self.ents[i].hidden = true; self.ents[i].timer = MINE_TICKS; self.ents[i].task = H_WORK;
                } else {
                    let u = &mut self.ents[i];
                    u.face = Self::face_toward(u.rx * 16 + 8 - (u.tx * 16 + 8), u.ry * 16 + 8 - (u.ty * 16 + 8));
                    u.timer = CHOP_TICKS; u.task = H_WORK;
                }
            } else if r < 0 {
                if self.ents[i].rtype == 1 {
                    let (ux, uy, rx, ry) = { let u = &self.ents[i]; (u.tx, u.ty, u.rx, u.ry) };
                    match self.find_tree(ux, uy, 10) {
                        Some((ox, oy)) if ox != rx || oy != ry => { self.ents[i].rx = ox; self.ents[i].ry = oy; self.ents[i].wait = 0; }
                        _ => self.reset_order(i),
                    }
                } else { self.reset_order(i); }
            }
        } else if task == H_WORK {
            if self.ents[i].timer > 0 { self.ents[i].timer -= 1; }
            if self.ents[i].timer == 0 {
                if self.ents[i].rtype == 0 {
                    let (tidx, tuid) = (self.ents[i].tidx, self.ents[i].tuid);
                    let valid = self.ent_valid(tidx, tuid);
                    let take = if valid { CARRY_GOLD.min(self.ents[tidx].res) } else { 0 };
                    if valid {
                        if self.ents[tidx].builder == i { self.ents[tidx].builder = 0; }
                        self.ents[tidx].res -= take;
                        if self.ents[tidx].res <= 0 {
                            let (mx, my) = (self.ents[tidx].tx, self.ents[tidx].ty);
                            self.fx_add(FX_PUFF, mx * 16 + 24, my * 16 + 24, 14, 0);
                            self.ents[tidx].hp = 0; self.kill_ent(tidx);
                        }
                    }
                    self.unhide(i);
                    self.ents[i].carry = take; self.ents[i].carry_type = 0;
                } else {
                    let (rx, ry) = (self.ents[i].rx, self.ents[i].ry); let t = ti(rx, ry);
                    let mut take = CARRY_WOOD.min(self.wood[t] as i32);
                    if self.terrain[t] == T_FOREST {
                        self.wood[t] = (self.wood[t] as i32 - take) as u8;
                        if self.wood[t] == 0 { self.terrain[t] = T_STUMP; self.blk[t] = 0; }
                    } else { take = 0; }
                    self.ents[i].carry = take; self.ents[i].carry_type = 1;
                }
                let u = &mut self.ents[i];
                u.task = if u.carry != 0 { H_RETURN } else { H_GOTO }; u.pn = 0; u.pp = 0; u.gx0 = 255;
            }
        } else {                                                                       // H_RETURN
            let (ux, uy) = (self.ents[i].tx, self.ents[i].ty);
            let mut h = self.find_nearest(p, E_HALL, ux, uy, true);
            if self.ents[i].carry_type == 1 {                                          // lumber also goes to a lumber mill
                if let Some(m) = self.find_nearest(p, E_MILL, ux, uy, true) {
                    let (me, he) = (&self.ents[m], h.map(|h| &self.ents[h]));
                    if he.map_or(true, |he| gap2(ux, uy, me.tx, me.ty, me.tx + 1, me.ty + 1) < gap2(ux, uy, he.tx, he.ty, he.tx + 2, he.ty + 2)) { h = Some(m); }
                }
            }
            let Some(h) = h else { self.reset_order(i); return };
            self.goal_rect_of(i, h, 2);
            let r = self.nav(i);
            if r == 0 { self.deposit(i); let u = &mut self.ents[i]; u.task = H_GOTO; u.pn = 0; u.pp = 0; u.gx0 = 255; }
            else if r < 0 { self.reset_order(i); }
        }
    }

    /// Clerics heal the most wounded friendly unit in range.
    fn heal_step(&mut self, ui: usize) {
        let u = self.ents[ui].clone();
        let (mut best, mut bm) = (None, 0);
        for (i, e) in self.ents.iter().enumerate() {
            if !e.alive || e.hidden || e.owner != u.owner || !is_unit(e.typ) || e.typ == E_CATAPULT || e.hp >= e.maxhp { continue; }
            let (dx, dy) = (e.tx - u.tx, e.ty - u.ty); if dx * dx + dy * dy > HEAL_RANGE * HEAL_RANGE { continue; }
            let miss = e.maxhp - e.hp; if miss > bm { bm = miss; best = Some(i); }
        }
        let Some(t) = best else { return };
        { let te = &mut self.ents[t]; te.hp = (te.hp + HEAL_HP).min(te.maxhp); }
        { let c = &mut self.ents[ui]; c.mana -= HEAL_COST; c.cooldown = 20; }
        self.st[u.owner as usize].healed += 1;
        if t != ui { self.face_ent(ui, t); }
        let (cx, cy) = self.ents[t].center(); self.fx_add(FX_HEAL, cx, cy, 10, 0);
    }

    fn unit_update(&mut self, idx: usize) {
        {
            let u = &mut self.ents[idx];
            if u.cooldown != 0 { u.cooldown -= 1; }
            if u.flash != 0 { u.flash -= 1; }
            u.anim += 1;
        }
        if self.ents[idx].typ == E_CLERIC {
            if self.tick % 6 == 0 && self.ents[idx].mana < MANA_MAX { self.ents[idx].mana += 1; }
            if !self.ents[idx].mv && self.ents[idx].cooldown == 0 && self.ents[idx].mana >= HEAL_COST { self.heal_step(idx); }
        }
        if self.ents[idx].mv { self.advance_move(idx); if self.ents[idx].mv { return; } }
        match self.ents[idx].order {
            O_IDLE => { if self.ents[idx].typ != E_PEASANT { self.combat_step(idx, false); } }
            O_MOVE => {
                let r = self.nav(idx);
                let u = &mut self.ents[idx];
                if r == 0 { u.order = O_IDLE; u.pn = 0; u.pp = 0; } else if r < 0 { u.order = O_IDLE; }
            }
            O_ATTACKMOVE => {
                if self.combat_step(idx, false) { return; }
                let r = self.nav(idx); if r <= 0 { self.ents[idx].order = O_IDLE; }
            }
            O_ATTACK => { if !self.combat_step(idx, true) { self.ents[idx].order = O_IDLE; } }
            O_HARVEST => self.harvest_update(idx),
            O_REPAIR => {
                let (tidx, tuid) = (self.ents[idx].tidx, self.ents[idx].tuid);
                if !self.ent_valid(tidx, tuid) { self.reset_order(idx); return; }
                let (bhp, bmax, bowner) = { let b = &self.ents[tidx]; (b.hp, b.maxhp, b.owner) };
                if bhp >= bmax || bowner != self.ents[idx].owner { self.reset_order(idx); return; }
                self.goal_rect_of(idx, tidx, 2);
                let r = self.nav(idx);
                if r < 0 { self.reset_order(idx); return; }
                if r == 0 {
                    self.face_ent(idx, tidx);
                    self.ents[idx].timer += 1;
                    if self.ents[idx].timer >= 8 {                                  // 10 hp for 1 gold + 1 lumber every 8 ticks
                        self.ents[idx].timer = 0;
                        let o = self.ents[idx].owner as usize;
                        if self.gold[o] < 1 || self.lumber[o] < 1 { self.reset_order(idx); return; }
                        self.gold[o] -= 1; self.lumber[o] -= 1;
                        let b = &mut self.ents[tidx]; b.hp = (b.hp + 10).min(b.maxhp);
                    }
                }
            }
            O_BUILD => {
                let (tidx, tuid) = (self.ents[idx].tidx, self.ents[idx].tuid);
                if self.ents[idx].hidden { if !self.ent_valid(tidx, tuid) || self.ents[tidx].done { self.reset_order(idx); } return; }
                if !self.ent_valid(tidx, tuid) || self.ents[tidx].done { self.reset_order(idx); return; }
                let b = self.ents[tidx].clone();
                if b.builder != 0 && b.builder != idx && self.ent_valid(b.builder, b.builder_uid) && self.ents[b.builder].hidden { self.reset_order(idx); return; }
                self.goal_rect_of(idx, tidx, 2);
                let r = self.nav(idx);
                if r == 0 {
                    let (ux, uy, uid) = { let u = &self.ents[idx]; (u.tx, u.ty, u.uid) };
                    self.occ[ti(ux, uy)] = 0; self.ents[idx].hidden = true;
                    self.ents[tidx].builder = idx; self.ents[tidx].builder_uid = uid;
                } else if r < 0 { self.reset_order(idx); }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------------------------ buildings
    fn apply_rally(&mut self, b: usize, ui: usize) {
        let (rk, rtx, rty) = { let b = &self.ents[b]; (b.rkind, b.rtx, b.rty) };
        if rk == R_NONE { return; }
        let ut = self.ents[ui].typ;
        if rk == R_GOLD && ut == E_PEASANT { let bi = self.bld[ti(rtx, rty)]; if bi != 0 { self.cmd_harvest_mine(ui, bi as usize - 1); } }
        else if rk == R_WOOD && ut == E_PEASANT { self.cmd_harvest_tree(ui, rtx, rty); }
        else { self.cmd_move(ui, rtx, rty, false); }
    }

    fn building_update(&mut self, idx: usize) {
        if self.ents[idx].flash != 0 { self.ents[idx].flash -= 1; }
        if self.ents[idx].typ == E_MINE { return; }
        let b = self.ents[idx].clone();
        if !b.done {
            if b.builder != 0 && self.ent_valid(b.builder, b.builder_uid) {
                let u = &self.ents[b.builder];
                if u.hidden && u.order == O_BUILD && u.tuid == b.uid {
                    let time = STAT[b.typ as usize].time;
                    let bb = &mut self.ents[idx];
                    if bb.cons > 0 { bb.cons -= 1; }
                    bb.hp = bb.maxhp.min(bb.maxhp / 10 + (bb.maxhp as i64 * 9 / 10 * (time - bb.cons) as i64 / time as i64) as i32);
                    if bb.cons == 0 {
                        bb.done = true; bb.hp = bb.maxhp; bb.builder = 0;
                        let u = b.builder;
                        self.ents[u].order = O_IDLE; self.unhide(u);
                    }
                }
            }
            return;
        }
        if self.ents[idx].cooldown != 0 { self.ents[idx].cooldown -= 1; }
        if self.ents[idx].qlen > 0 && self.ents[idx].queue[0] >= QR_BASE {          // research
            let rs = (self.ents[idx].queue[0] - QR_BASE) as usize;
            self.ents[idx].qprog += 1;
            if self.ents[idx].qprog >= RESEARCH[rs].time {
                let o = b.owner as usize;
                self.upg[o][rs] += 1; self.upg_busy[o][rs] = false; self.st[o].researched += 1;
                let bb = &mut self.ents[idx];
                for i in 0..(bb.qlen - 1) as usize { bb.queue[i] = bb.queue[i + 1]; }
                bb.qlen -= 1; bb.qprog = 0;
            }
        } else if self.ents[idx].qlen > 0 {
            let typ = self.ents[idx].queue[0];
            let time = STAT[typ as usize].time;
            if self.ents[idx].qprog < time { self.ents[idx].qprog += 1; }
            if self.ents[idx].qprog >= time {
                if let Some((fx, fy)) = self.free_tile_near(b.tx, b.ty, b.w, b.h) {
                    if let Some(ui) = self.spawn_unit(b.owner, typ, fx, fy) {
                        self.st[b.owner as usize].trained += 1; self.apply_rally(idx, ui);
                        let bb = &mut self.ents[idx];
                        for i in 0..(bb.qlen - 1) as usize { bb.queue[i] = bb.queue[i + 1]; }
                        bb.qlen -= 1; bb.qprog = 0;
                    }
                }
            }
        }
        if b.typ == E_TOWER && self.ents[idx].cooldown == 0 {
            if self.ents[idx].acq > 0 { self.ents[idx].acq -= 1; }
            else {
                self.ents[idx].acq = 3;
                let (mut bestd, mut best) = (1 << 30, None);
                for (i, e) in self.ents.iter().enumerate() {
                    if !e.alive || e.owner == b.owner || e.owner == NEUTRAL || e.hidden || is_building(e.typ) { continue; }
                    let (dx, dy) = (e.tx - b.tx, e.ty - b.ty); let d2 = dx * dx + dy * dy;
                    if d2 <= 49 && d2 < bestd { bestd = d2; best = Some(i); }
                }
                if let Some(t) = best {
                    self.ents[idx].cooldown = STAT[E_TOWER as usize].cd;
                    let base = self.unit_dmg(&b); let dmg = base + (self.rnd() % (STAT[E_TOWER as usize].dvar + 1) as u32) as i32;
                    self.shoot(idx, 1, t, dmg);
                }
            }
        }
    }

    // ------------------------------------------------------------------------------------ fog of war
    fn fog_update(&mut self) {
        for p in 0..2usize {
            for v in self.vis[p].iter_mut() { if *v == 2 { *v = 1; } }
            for i in 0..MAXENT {
                let e = &self.ents[i];
                if !e.alive || e.owner != p as i32 { continue; }
                let mut r = STAT[e.typ as usize].sight; if is_building(e.typ) && !e.done { r = 3; }
                let (cx, cy, w, h) = (e.tx, e.ty, if e.w != 0 { e.w } else { 1 }, if e.h != 0 { e.h } else { 1 });
                for y in 0.max(cy - r)..=(MAPH - 1).min(cy + h - 1 + r) { for x in 0.max(cx - r)..=(MAPW - 1).min(cx + w - 1 + r) {
                    let dx = if x < cx { cx - x } else if x > cx + w - 1 { x - (cx + w - 1) } else { 0 };
                    let dy = if y < cy { cy - y } else if y > cy + h - 1 { y - (cy + h - 1) } else { 0 };
                    if dx * dx + dy * dy <= r * r + 1 { self.vis[p][ti(x, y)] = 2; }
                } }
            }
        }
    }

    /// Topmost entity under a map pixel: units first, then the building footprint.
    pub fn ent_at_pixel(&self, px: i32, py: i32) -> Option<usize> {
        let (mut best, mut bd) = (None, 1 << 30);
        for (i, e) in self.ents.iter().enumerate() {
            if !e.alive || e.hidden || !is_unit(e.typ) { continue; }
            let (cx, cy) = e.center(); let (dx, dy) = (px - cx, py - (cy - 2));
            if iabs(dx) <= 7 && (-8..=8).contains(&dy) { let d = dx * dx + dy * dy; if d < bd { bd = d; best = Some(i); } }
        }
        if best.is_some() { return best; }
        let (tx, ty) = (px / TILE, py / TILE);
        if px >= 0 && py >= 0 && inmap(tx, ty) && self.bld[ti(tx, ty)] != 0 { return Some(self.bld[ti(tx, ty)] as usize - 1); }
        None
    }

    pub fn tick(&mut self) {
        if self.over { return; }
        self.tick += 1; self.budget = 24;
        self.recount();
        for i in 0..MAXENT {
            if !self.ents[i].alive { continue; }
            if is_unit(self.ents[i].typ) { self.unit_update(i); } else { self.building_update(i); }
        }
        self.proj_update();
        for f in self.fx.iter_mut() { if f.alive { let z = f.ttl == 0; f.ttl -= 1; if z { f.alive = false; } } }
        if self.tick & 3 == 0 { self.fog_update(); }
        for p in 0..2 { if self.ai_on[p] && self.tick as i32 >= self.ai[p].next_think { self.ai_think(p); } }
        if self.tick % 20 == 0 {
            let (a0, a1) = (self.player_alive(0), self.player_alive(1));
            if !a0 || !a1 { self.over = true; self.winner = if a0 { 0 } else if a1 { 1 } else { -1 }; }
        }
    }
}
