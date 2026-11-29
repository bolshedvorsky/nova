//! Headless simulations of the game logic: port of games/realms/test/test_sim.c (same scenarios, same assertions),
//! plus an oracle check: the C game's map hashes and complete AI-vs-AI results (winner, duration, kills, world hash;
//! produced by tests/oracle/dump_sim.c) must be reproduced exactly by the Rust port.
use realms_core::game::*;

fn run(g: &mut Game, ticks: i32) { for _ in 0..ticks { g.tick(); } }
fn beside_hall(g: &Game, p: usize) -> (i32, i32) { g.free_tile_near(g.start[p][0], g.start[p][1], 3, 3).unwrap() }
fn clear_units(g: &mut Game) {
    for i in 0..MAXENT { if g.ents[i].alive && g.ents[i].typ <= E_ARCHER { let t = ti(g.ents[i].tx, g.ents[i].ty); g.occ[t] = 0; g.ents[i].alive = false; } }
}
fn world_hash(g: &Game) -> u32 {
    let mut h: u32 = 2166136261;
    for e in g.ents.iter() { if !e.alive { continue; } h = (h ^ (e.tx | e.ty << 8 | e.typ << 16 | e.hp << 20) as u32).wrapping_mul(16777619); }
    h ^ g.gold[0] as u32 ^ (g.gold[1] as u32) << 7
}
fn map_hash(g: &Game) -> u32 {
    let mut h: u32 = 2166136261;
    for i in 0..NTILES { h = (h ^ g.terrain[i] as u32 ^ (g.blk[i] as u32) << 8).wrapping_mul(16777619); }
    h
}
fn new(map: i32, diff: i32, a0: bool, a1: bool) -> Game { let mut g = Game::blank(); g.new_game(map, diff, a0, a1); g }
fn first_peasant(g: &Game, owner: i32) -> usize { (0..MAXENT).find(|&i| g.ents[i].alive && g.ents[i].owner == owner && g.ents[i].typ == E_PEASANT).unwrap() }

#[test]
fn maps_match_the_c_generator() {
    // map hash (terrain + blocked) after game_new, entity count and rng state, from the C game
    let want = [(0, 0x10e76232u32, 14, 0xb3e4fd6fu32), (1, 0xe5d94f4c, 14, 0x19181c99), (2, 0xe692ffe7, 14, 0xb334d493)];
    for (m, h, n, rng) in want {
        let g = new(m, 1, false, false);
        assert_eq!(map_hash(&g), h, "map {m}");
        assert_eq!(g.ents.iter().filter(|e| e.alive).count(), n);
        assert_eq!(g.rng, rng, "rng state after generation of map {m}");
    }
}

#[test]
fn maps() {
    for m in 0..3 {
        let g = new(m, 1, false, false);
        let (ax, ay) = beside_hall(&g, 0); let (bx, by) = beside_hall(&g, 1);
        assert!(g.reachable(ax, ay, bx, by), "start locations are connected");
        let (mut mines, mut near0, mut near1) = (0, 0, 0);
        for e in g.ents.iter().filter(|e| e.alive && e.typ == E_MINE) {
            mines += 1; assert!(g.reachable(ax, ay, e.tx, e.ty), "every mine is reachable");
            let d0 = (e.tx - g.start[0][0]).pow(2) + (e.ty - g.start[0][1]).pow(2); let d1 = (e.tx - g.start[1][0]).pow(2) + (e.ty - g.start[1][1]).pow(2);
            if d0 < 15 * 15 { near0 += 1; } if d1 < 15 * 15 { near1 += 1; }
        }
        assert!(mines >= 4 && near0 >= 1 && near1 >= 1, "gold mines near both bases");
        for p in 0..2 { let (tx, ty) = g.find_tree(g.start[p][0] + 1, g.start[p][1] + 1, 16).expect("lumber near each base"); assert!(g.reachable(ax, ay, tx, ty)); }
        let count = |t: u8| g.terrain.iter().filter(|&&x| x == t).count();
        assert!(count(T_WATER) > 30 && count(T_FOREST) > 200 && count(T_ROCK) > 5, "terrain has water, forest and rock");
    }
}

#[test]
fn pathfinding() {
    let mut g = new(0, 1, false, false); clear_units(&mut g);
    let mut path = [0u8; PATHMAX]; let (sx, sy) = beside_hall(&g, 0);
    let n = g.find_path(sx, sy, sx + 10, sy - 5, sx + 10, sy - 5, 0, &mut path);
    assert!(n > 0, "path found on open ground");
    let (mut x, mut y, mut ok) = (sx, sy, true);
    for i in 0..n as usize { x += DX8[path[i] as usize]; y += DY8[path[i] as usize]; if !g.tile_walkable(x, y) { ok = false; } }
    assert!(ok && x == sx + 10 && y == sy - 5, "path is walkable and ends at the goal");
    assert!(n <= 12, "path is near-optimal (octile)");
    // a wall with one gap: the path must use the gap
    let wall = |g: &mut Game, y: i32| { g.terrain[ti(32, y)] = T_ROCK; g.blk[ti(32, y)] = 1; };
    for yy in 20..30 { if yy != 25 { wall(&mut g, yy); } } for yy in 14..20 { wall(&mut g, yy); } for yy in 30..40 { wall(&mut g, yy); }
    g.terrain[ti(32, 25)] = T_GRASS; g.blk[ti(32, 25)] = 0;
    for yy in 0..64 { g.terrain[ti(31, yy)] = T_GRASS; g.blk[ti(31, yy)] = 0; }
    let n = g.find_path(28, 22, 36, 22, 36, 22, 0, &mut path);
    assert!(n > 8, "path detours through the gap");
    let (mut x, mut y, mut through) = (28, 22, 0);
    for i in 0..n as usize { x += DX8[path[i] as usize]; y += DY8[path[i] as usize]; if x == 32 && y == 25 { through = 1; } if g.blk[ti(x, y)] != 0 { through = -99; } }
    assert!(through == 1 && x == 36 && y == 22, "path passes the gap tile and arrives");
    // a fully enclosed goal: no walking into the wall, best effort path ends adjacent to the barrier
    g.terrain[ti(32, 25)] = T_ROCK; g.blk[ti(32, 25)] = 1;
    let n = g.find_path(28, 22, 36, 22, 36, 22, 0, &mut path);
    let (mut x, mut y) = (28, 22); for i in 0..n.max(0) as usize { x += DX8[path[i] as usize]; y += DY8[path[i] as usize]; }
    assert!(n == 0 || n == -1 || x < 32 || g.blk[ti(x, y)] == 0, "unreachable goal gives a harmless partial path");
    // a unit actually walks it
    let mut g = new(0, 1, false, false); let (sx, sy) = beside_hall(&g, 0);
    let u = g.spawn_unit(0, E_FOOTMAN, sx, sy).unwrap(); g.cmd_move(u, sx + 8, sy - 6, false); run(&mut g, 200);
    assert!(g.ents[u].tx == sx + 8 && g.ents[u].ty == sy - 6 && g.ents[u].order == O_IDLE, "unit walks to its destination and goes idle");
    // two units must not share a tile
    let a = g.spawn_unit(0, E_FOOTMAN, sx, sy + 1).unwrap(); let b = g.spawn_unit(0, E_FOOTMAN, sx + 12, sy + 1).unwrap();
    g.cmd_move(a, sx + 12, sy + 1, false); g.cmd_move(b, sx, sy + 1, false);
    let mut overlap = 0;
    for _ in 0..400 { g.tick(); if g.ents[a].tx == g.ents[b].tx && g.ents[a].ty == g.ents[b].ty { overlap += 1; } }
    assert_eq!(overlap, 0, "units never occupy the same tile while passing each other");
    assert!((g.ents[a].tx - (sx + 12)).abs() <= 2 && (g.ents[b].tx - sx).abs() <= 2, "units that meet head-on get past each other");
}

#[test]
fn economy() {
    let mut g = new(0, 1, false, false);
    let mine = g.find_nearest(2, E_MINE, g.start[0][0], g.start[0][1], false).unwrap(); let pe = first_peasant(&g, 0);
    let (g0, m0) = (g.gold[0], g.ents[mine].res);
    g.cmd_harvest_mine(pe, mine); run(&mut g, 20 * 60);
    assert!(g.gold[0] > g0 && g.gold[0] - g0 >= 100 && (g.gold[0] - g0) % 100 == 0, "a peasant mines and brings gold home in multiples of 100");
    assert!(g.ents[mine].res < m0 && m0 - g.ents[mine].res >= g.gold[0] - g0, "the mine's gold is finite and decreases");
    // lumber: trees deplete
    let mut g = new(0, 1, false, false); let pe = first_peasant(&g, 0);
    let (tx, ty) = g.find_tree(g.start[0][0] + 1, g.start[0][1] + 1, 16).unwrap();
    let l0 = g.lumber[0]; g.cmd_harvest_tree(pe, tx, ty); run(&mut g, 20 * 90);
    assert!(g.lumber[0] >= l0 + 100, "a peasant brings lumber home");
    assert!(g.terrain[ti(tx, ty)] == T_STUMP || (g.wood[ti(tx, ty)] as i32) < TREE_WOOD, "the tree is cut down");
    // costs and supply
    let mut g = new(0, 1, false, false); let hall = g.find_nearest(0, E_HALL, 0, 0, true).unwrap();
    g.gold[0] = 1000; g.lumber[0] = 1000; g.tick = 1; g.tick();
    assert!(g.cap[0] == 4 && g.used[0] == 3, "hall gives supply 4; 3 peasants used");
    assert!(g.cmd_train(hall, E_PEASANT) == OK && g.gold[0] == 950, "training costs gold");
    assert_eq!(g.cmd_train(hall, E_PEASANT), ERR_SUPPLY, "supply cap blocks training");
    g.cmd_cancel(hall, 0); assert_eq!(g.gold[0], 1000, "cancelling refunds");
    for v in g.vis[0].iter_mut() { *v = 2; }
    let (bx, by) = g.find_site(0, E_FARM, g.start[0][0] + 1, g.start[0][1] + 1, 5, 10).expect("a farm site exists");
    let pe2 = first_peasant(&g, 0);
    g.gold[0] = 50; assert_eq!(g.cmd_build(pe2, E_FARM, bx, by), ERR_GOLD, "cannot build without gold");
    g.gold[0] = 1000; let (gb, lb) = (g.gold[0], g.lumber[0]);
    assert!(g.cmd_build(pe2, E_FARM, bx, by) == OK && g.gold[0] == gb - STAT[4].gold && g.lumber[0] == lb - STAT[4].wood, "a building costs gold and lumber");
    assert_ne!(g.cmd_build(pe2, E_FARM, bx, by), OK, "cannot build on an occupied site");
    run(&mut g, 60); let fi = g.bld[ti(bx, by)] as usize - 1;
    assert!(!g.ents[fi].done && g.ents[fi].hp < g.ents[fi].maxhp, "building is under construction");
    run(&mut g, STAT[4].time + 200); assert!(g.ents[fi].done && g.cap[0] == 8, "a finished farm adds 4 supply");
    assert_eq!(g.cmd_train(hall, E_PEASANT), OK, "training works again with more supply");
    run(&mut g, STAT[0].time + 5); assert_eq!(g.count_type(0, E_PEASANT, false), 4, "a trained peasant appears");
    // barracks trains soldiers and needs it finished
    let bar = g.spawn_building(0, E_BARRACKS, bx + 6, by + 6, false).unwrap(); assert_eq!(g.cmd_train(bar, E_FOOTMAN), ERR_BAD, "unfinished barracks cannot train");
    g.ents[bar].done = true; g.ents[bar].hp = g.ents[bar].maxhp; g.gold[0] = 1000; g.tick();
    assert!(g.cmd_train(bar, E_FOOTMAN) == OK && g.cmd_train(bar, E_ARCHER) == OK, "barracks queues footmen and archers");
    for _ in 0..6 { g.cmd_train(bar, E_FOOTMAN); }
    assert!(g.ents[bar].qlen <= QMAX, "queue is limited to five");
}

/// Two small armies meet on open ground; returns (player survivors) - (enemy survivors).
fn duel(ta: i32, na: i32, tb: i32, nb: i32, ticks: i32) -> i32 {
    let mut g = new(0, 1, false, false); clear_units(&mut g);
    for v in g.vis[0].iter_mut() { *v = 2; }
    for i in 0..na { g.spawn_unit(0, ta, 30, 28 + i); } for i in 0..nb { g.spawn_unit(1, tb, 36, 28 + i); }
    for i in 0..MAXENT { if g.ents[i].alive && is_unit(g.ents[i].typ) { let o = g.ents[i].owner; g.cmd_move(i, if o != 0 { 31 } else { 35 }, 30, true); } }
    run(&mut g, ticks);
    let (mut a, mut b) = (0, 0);
    for e in g.ents.iter() { if e.alive && is_unit(e.typ) { if e.owner != 0 { b += 1; } else { a += 1; } } }
    a - b
}

#[test]
fn combat() {
    assert!(duel(E_FOOTMAN, 3, E_FOOTMAN, 1, 600) > 0, "three footmen beat one");
    assert!(duel(E_FOOTMAN, 1, E_ARCHER, 1, 800) > 0, "a footman beats an archer in melee");
    assert!(duel(E_ARCHER, 3, E_FOOTMAN, 1, 800) > 0, "three archers shoot down a footman");
    duel(E_FOOTMAN, 5, E_FOOTMAN, 5, 1500);
    // ranged: an archer hurts a peasant from a distance without being touched
    let mut g = new(0, 1, false, false); clear_units(&mut g); for v in g.vis[0].iter_mut() { *v = 2; }
    let ar = g.spawn_unit(0, E_ARCHER, 30, 30).unwrap(); let pe = g.spawn_unit(1, E_PEASANT, 34, 30).unwrap(); g.cmd_attack(ar, pe);
    let mut dist_ok = false;
    for _ in 0..200 { if !g.ents[pe].alive { break; } g.tick(); if g.ents[pe].hp < g.ents[pe].maxhp && (g.ents[ar].tx - g.ents[pe].tx).abs() >= 3 { dist_ok = true; } }
    assert!(!g.ents[pe].alive && dist_ok, "archers fire from range and kill");
    // armor reduces damage, hp bar goes down, death leaves occupancy free
    let mut g = new(0, 1, false, false); clear_units(&mut g); let f = g.spawn_unit(0, E_FOOTMAN, 30, 30).unwrap(); let e = g.spawn_unit(1, E_FOOTMAN, 31, 30).unwrap();
    g.cmd_attack(f, e); run(&mut g, 40); assert!(g.ents[e].hp < g.ents[e].maxhp && g.ents[e].hp > 0, "melee reduces hit points");
    run(&mut g, 600); assert!(!g.ents[e].alive || !g.ents[f].alive, "one of them dies");
    assert!(g.occ[ti(31, 30)] == 0 || g.occ[ti(31, 30)] != e as i32 + 1, "a dead unit frees its tile");
    // tower defends
    let mut g = new(0, 1, false, false); clear_units(&mut g); g.spawn_building(0, E_TOWER, 30, 30, true); let en = g.spawn_unit(1, E_FOOTMAN, 35, 31).unwrap();
    g.ents[en].order = O_IDLE; run(&mut g, 300); assert!(!g.ents[en].alive || g.ents[en].hp < g.ents[en].maxhp, "a guard tower shoots enemies in range");
    // the game continues while the enemy still has units
    let mut g = new(0, 1, false, false);
    for e in g.ents.iter_mut() { if e.alive && e.owner == 1 { e.hp = 1; } }
    for i in 0..MAXENT { if g.ents[i].alive && g.ents[i].owner == 0 && g.ents[i].typ == E_PEASANT { let h = g.find_nearest(1, E_HALL, 0, 0, true).unwrap(); g.cmd_attack(i, h); } }
    run(&mut g, 60); assert!(!g.over, "game continues while the enemy still has units");
}

#[test]
fn fog() {
    let mut g = new(0, 1, false, false); run(&mut g, 8);
    let (cx, cy) = (g.start[0][0] + 1, g.start[0][1] + 1);
    assert_eq!(g.vis[0][ti(cx, cy)], 2, "own base is visible");
    assert_eq!(g.vis[0][ti(g.start[1][0] + 1, g.start[1][1] + 1)], 0, "the enemy base starts unexplored");
    assert!(g.vis[0].iter().filter(|&&v| v == 0).count() > NTILES * 8 / 10, "most of the map starts unexplored");
    let u = g.spawn_unit(0, E_FOOTMAN, cx + 9, cy - 9).unwrap(); let (ox, oy) = (g.ents[u].tx, g.ents[u].ty); g.cmd_move(u, cx + 22, cy - 20, false); run(&mut g, 500);
    assert_eq!(g.vis[0][ti(ox, oy)], 1, "tiles the unit left stay explored but not visible");
    assert_eq!(g.vis[0][ti(g.ents[u].tx, g.ents[u].ty)], 2, "tiles around the unit are visible");
}

fn count_army(g: &Game, p: i32) -> i32 { g.count_type(p, E_FOOTMAN, false) + g.count_type(p, E_ARCHER, false) }

#[test]
fn ai_behaviour() {
    // the AI alone (player 0 idle) must grow: peasants, farms, barracks, army, and eventually attack
    let mut g = new(0, 1, false, true);
    run(&mut g, 20 * 120);
    assert!(g.count_type(1, E_PEASANT, false) >= 8, "AI trains peasants");
    assert!(g.count_type(1, E_FARM, false) >= 2, "AI builds farms");
    assert!(g.count_type(1, E_BARRACKS, false) >= 1, "AI builds a barracks");
    assert!(g.st[1].gold_mined > 500 && g.st[1].wood_cut > 100, "AI mines gold and cuts lumber");
    run(&mut g, 20 * 180); assert!(count_army(&g, 1) >= 6, "AI trains a mixed army");
    assert!(g.count_type(1, E_ARCHER, false) >= 1 && g.count_type(1, E_FOOTMAN, false) >= 1, "the army is mixed footmen and archers");
    assert!(g.count_type(1, E_HALL, false) >= 2 || g.count_type(1, E_TOWER, false) >= 1 || g.count_type(1, E_BARRACKS, false) >= 2, "AI expands its base");
    run(&mut g, 20 * 300);
    assert!(g.ai[1].attacks_launched >= 1, "AI launches an attack wave");
    assert!(g.over && g.winner == 1, "an undefended player is eliminated by the waves");
    // easy is slower than normal
    let mut g = new(0, 0, false, true); run(&mut g, 20 * 240); let easy = count_army(&g, 1) + g.count_type(1, E_PEASANT, false);
    let mut g = new(0, 1, false, true); run(&mut g, 20 * 240); let normal = count_army(&g, 1) + g.count_type(1, E_PEASANT, false);
    assert!(normal > easy, "normal AI out-builds easy AI");
}

#[test]
fn full_games_match_the_c_game() {
    // (map, difficulty, winner, ticks, kills0, kills1, world hash, gold0, gold1) from the C game (tests/oracle/dump_sim.c)
    let want: [(i32, i32, i32, i32, i32, i32, u32, i32, i32); 6] = [
        (0, 0, 0, 10000, 46, 6, 0xe9615ee7, 4910, 4080), (0, 1, 0, 12300, 110, 66, 0xca5fe85e, 250, 10),
        (1, 0, 0, 13380, 67, 27, 0x2df17c83, 5340, 3750), (1, 1, 0, 8900, 85, 20, 0x589023fe, 2970, 600),
        (2, 0, 1, 9920, 12, 48, 0xac858961, 3360, 5080), (2, 1, 0, 9560, 103, 27, 0x6c92f959, 3110, 30),
    ];
    for (m, d, winner, ticks, k0, k1, hash, g0, g1) in want {
        let mut g = new(m, d, true, true);
        let mut t = 0; while !g.over && t < 20 * 60 * 40 { g.tick(); t += 1; }
        assert!(g.over && (g.winner == 0 || g.winner == 1), "AI vs AI game terminates with a winner");
        assert_eq!((g.winner, t, g.st[0].kills, g.st[1].kills, g.gold[0], g.gold[1]), (winner, ticks, k0, k1, g0, g1), "map {m} diff {d}");
        assert_eq!(world_hash(&g), hash, "world hash map {m} diff {d}");
    }
}

#[test]
fn simulation_is_deterministic() {
    let play = || { let mut g = new(0, 1, true, true); let mut t = 0; while !g.over && t < 20 * 60 * 40 { g.tick(); t += 1; } world_hash(&g) };
    assert_eq!(play(), play(), "same seed, same final world");
}
