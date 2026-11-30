//! Drives the whole app through scripted keyboard/mouse input and asserts on the resulting game state: port of
//! games/realms/test/test_ui.c. Every "screenshot" of the C test (title, mid-game with fog, build ghost, battle,
//! minimap, menu, end screen) is compared by hash of the 640x400 frame with what the C renderer produced for the same
//! script (former C generator, removed; see docs/RUST.md), so the Rust renderer is pixel-identical to the C one. Set REALMS_SHOTS=dir to also
//! write the frames as PNG files.
use realms_core::app::*;
use realms_core::game::*;

struct H { app: App, mx: i32, my: i32, mb: i32, keys: Vec<i32>, now: u32, shots: Vec<(String, u32)> }

fn fnv(fb: &[u32]) -> u32 { let mut h: u32 = 2166136261; for &p in fb { h = (h ^ p).wrapping_mul(16777619); } h }

impl H {
    fn new() -> H { H { app: App::new(), mx: 320, my: 200, mb: 0, keys: vec![], now: 0, shots: vec![] } }
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            let input = Input { mx: self.mx, my: self.my, buttons: self.mb, keys: std::mem::take(&mut self.keys) };
            self.now += 50; self.app.frame(&input, self.now);
        }
    }
    fn mouse(&mut self, x: i32, y: i32, b: i32) { self.mx = x; self.my = y; self.mb = b; self.frames(1); }
    fn click(&mut self, x: i32, y: i32) { self.mouse(x, y, 0); self.mouse(x, y, 1); self.mouse(x, y, 0); }
    fn rclick(&mut self, x: i32, y: i32) { self.mouse(x, y, 0); self.mouse(x, y, 2); self.mouse(x, y, 0); }
    fn drag(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) { self.mouse(x0, y0, 0); self.mouse(x0, y0, 1); self.mouse(x1, y1, 1); self.mouse(x1, y1, 0); }
    fn key(&mut self, k: i32) { self.keys.push(k); self.frames(1); }
    fn shot(&mut self, name: &str) {
        let h = fnv(self.app.fb()); self.shots.push((name.to_string(), h));
        if let Ok(dir) = std::env::var("REALMS_RAW") { let b: Vec<u8> = self.app.fb().iter().flat_map(|p| p.to_le_bytes()).collect(); std::fs::write(format!("{dir}/raw_r_{}.bin", &name[..2]), b).unwrap(); }
        if let Ok(dir) = std::env::var("REALMS_SHOTS") { write_png(&format!("{dir}/{name}.png"), self.app.fb()); }
    }
}

fn write_png(path: &str, fb: &[u32]) {
    // stored-deflate PNG at 2x, like the C host platform
    fn crc(d: &[u8]) -> u32 { let mut c = !0u32; for &b in d { c ^= b as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 }; } } !c }
    let sc = 2; let (w, h) = (640 * sc, 400 * sc);
    let mut raw = Vec::new();
    for y in 0..h { raw.push(0); for x in 0..w { let c = fb[(y / sc) * 640 + x / sc]; raw.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]); } }
    let (mut a, mut b) = (1u32, 0u32); for &v in &raw { a = (a + v as u32) % 65521; b = (b + a) % 65521; }
    let mut z = vec![0x78, 0x01]; let mut pos = 0;
    while pos < raw.len() { let n = (raw.len() - pos).min(65535); z.push((pos + n >= raw.len()) as u8); z.extend_from_slice(&(n as u16).to_le_bytes()); z.extend_from_slice(&(!(n as u16)).to_le_bytes()); z.extend_from_slice(&raw[pos..pos + n]); pos += n; }
    z.extend_from_slice(&(b << 16 | a).to_be_bytes());
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut chunk = |t: &[u8; 4], d: &[u8]| { out.extend_from_slice(&(d.len() as u32).to_be_bytes()); let mut v = t.to_vec(); v.extend_from_slice(d); out.extend_from_slice(&v); out.extend_from_slice(&crc(&v).to_be_bytes()); };
    let mut ihdr = Vec::new(); ihdr.extend_from_slice(&(w as u32).to_be_bytes()); ihdr.extend_from_slice(&(h as u32).to_be_bytes()); ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr); chunk(b"IDAT", &z); chunk(b"IEND", &[]);
    let _ = std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap());
    std::fs::write(path, out).unwrap();
}

#[test]
fn scripted_session_matches_the_c_game() {
    let mut t = H::new();
    t.frames(2); t.shot("01_title");
    t.key(K_RIGHT); t.frames(1);
    t.key(b'1' as i32); t.frames(1);
    t.key(K_ENTER); t.frames(2);
    assert!(t.app.g.tick >= 4, "game started");
    assert_eq!(t.app.g.count_type(0, E_PEASANT, true), 3, "three starting peasants");
    let hall = t.app.g.find_nearest(0, E_HALL, 0, 0, true).expect("player hall");
    let (camx, camy) = (t.app.camx, t.app.camy);
    // select the hall by clicking it, train a peasant by key
    let hx = t.app.g.ents[hall].tx * 16 + 24 - camx; let hy = t.app.g.ents[hall].ty * 16 + 24 - camy;
    t.click(hx, hy);
    let gold0 = t.app.g.gold[0];
    t.key(b't' as i32); assert!(t.app.g.ents[hall].qlen == 1 && t.app.g.gold[0] == gold0 - 50, "train peasant by key costs 50 gold");
    t.shot("02_hall_selected");
    // box-select the three peasants
    t.drag(hx - 90, hy - 90, hx + 90, hy + 90); t.frames(1);
    t.shot("03_box_select");
    // find a mine and right-click it with the selected peasants
    let mine = t.app.g.find_nearest(2, E_MINE, t.app.g.start[0][0], t.app.g.start[0][1], false).expect("mine exists");
    let (mx_, my_) = (t.app.g.ents[mine].tx * 16 + 24 - camx, t.app.g.ents[mine].ty * 16 + 24 - camy);
    t.rclick(mx_, my_);
    let harvesting = t.app.g.ents.iter().filter(|e| e.alive && e.owner == 0 && e.order == O_HARVEST).count();
    assert!(harvesting >= 1, "right click on a mine sends peasants to harvest");
    t.frames(400); assert!(t.app.g.st[0].gold_mined > 0, "peasants brought gold home");
    t.shot("04_mining");
    // build menu: B, F then place with the mouse
    let pe = (0..MAXENT).find(|&i| { let e = &t.app.g.ents[i]; e.alive && e.owner == 0 && e.typ == E_PEASANT && !e.hidden }).unwrap();
    let (camx, camy) = (t.app.camx, t.app.camy);
    let (cx, cy) = t.app.g.ents[pe].center();
    t.click(cx - camx, cy - camy);
    t.key(b'b' as i32); t.key(b'f' as i32);
    let (hx_, hy_) = (t.app.g.ents[hall].tx, t.app.g.ents[hall].ty);
    let (sx0, sy0) = t.app.g.find_site(0, E_FARM, hx_ + 1, hy_ + 1, 4, 7).expect("a visible farm site near the hall");
    let (bx, by) = (sx0 * 16 + 16 - camx, sy0 * 16 + 16 - camy);       // the ghost is centred on the cursor
    t.mouse(bx, by, 0); t.frames(1);
    t.shot("05_build_ghost");
    let (farms0, g1) = (t.app.g.count_type(0, E_FARM, false), t.app.g.gold[0]);
    t.click(bx, by);
    assert!(t.app.g.count_type(0, E_FARM, false) == farms0 + 1 && t.app.g.gold[0] == g1 - STAT[E_FARM as usize].gold, "farm placed and paid");
    let sup0 = t.app.g.cap[0]; t.frames(20 * 40);
    assert_eq!(t.app.g.cap[0], sup0 + 4, "farm completes and raises the supply cap by 4");
    // minimap click moves the camera
    let c0 = t.app.camx; t.click(496 + 100, 8 + 100); assert_ne!(t.app.camx, c0, "minimap click scrolls the view");
    t.shot("06_minimap_jump");
    // menu
    t.key(K_F10); t.shot("07_menu"); t.key(K_ESC);
    // battle scene: spawn armies next to each other and watch them fight
    let (ex, ey) = (32, 30);
    for i in 0..6 {
        let ty_ = if i % 3 != 0 { E_FOOTMAN } else { E_ARCHER };
        t.app.g.spawn_unit(0, ty_, ex - 4, ey + i); t.app.g.spawn_unit(1, ty_, ex + 3, ey + i);
    }
    for i in 0..MAXENT { let e = &t.app.g.ents[i]; if e.alive && is_unit(e.typ) && e.typ != E_PEASANT { let o = e.owner; t.app.g.cmd_move(i, if o != 0 { ex - 2 } else { ex + 1 }, ey + 3, true); } }
    t.mouse(240, 200, 0);
    // centre camera on the fight via minimap
    t.click(496 + ex * 2, 8 + ey * 2); t.frames(60); t.shot("08_battle"); t.frames(40); t.shot("08b_battle");
    // end screen: kill the enemy
    for e in t.app.g.ents.iter_mut() { if e.alive && e.owner == 1 { e.hp = 0; } }
    for i in 0..MAXENT { if t.app.g.ents[i].alive && t.app.g.ents[i].owner == 1 { t.app.g.cmd_stop(i); } }
    for e in t.app.g.ents.iter_mut() { if e.alive && e.owner == 1 { e.alive = false; } }
    t.frames(200); assert!(t.app.g.over && t.app.g.winner == 0, "victory when the enemy has nothing left");
    t.shot("09_victory");
    t.key(K_ENTER); t.frames(2); t.shot("10_title_again");
    // a mid-game look: the AI plays both sides for six minutes while we watch with fog and the full HUD
    t.key(K_ENTER); t.frames(2); t.key(b'3' as i32); t.key(K_UP); t.key(K_UP); t.key(K_ENTER); t.frames(2);
    t.app.g.ai_on[0] = true; for _ in 0..20 * 60 * 6 { t.app.g.tick(); } t.app.g.ai_on[0] = false;
    let h2 = t.app.g.find_nearest(0, E_HALL, 0, 0, true).unwrap(); let (hx2, hy2) = (t.app.g.ents[h2].tx * 16, t.app.g.ents[h2].ty * 16);
    t.app.center_cam(hx2, hy2);
    t.frames(3); t.shot("11_midgame_base");
    let (cx, cy) = (t.app.camx, t.app.camy); t.click(hx2 + 24 - cx, hy2 + 24 - cy); t.shot("12_midgame_hall_selected");
    // the tech tree: build menu with requirements, a blacksmith researching, a mixed army with the new units
    t.app.g.gold[0] = 5000; t.app.g.lumber[0] = 5000;
    let pz = (0..MAXENT).find(|&i| { let e = &t.app.g.ents[i]; e.alive && e.owner == 0 && e.typ == E_PEASANT && !e.hidden });
    if let Some(pz) = pz {
        let (px0, py0) = (t.app.g.ents[pz].tx * 16, t.app.g.ents[pz].ty * 16); t.app.center_cam(px0, py0); t.frames(1);
        let (px, py) = t.app.g.ents[pz].center(); let (cx, cy) = (t.app.camx, t.app.camy); t.click(px - cx, py - cy);
        t.key(b'b' as i32); t.mouse(484 + 52 + 10, 232 + 88 + 10, 0); t.shot("13_build_menu");
        t.key(K_ESC);
    }
    let (hx3, hy3) = (t.app.g.ents[h2].tx, t.app.g.ents[h2].ty); let mut sm = None;
    for v in t.app.g.vis[0].iter_mut() { *v = 2; }
    for ty_ in [E_MILL, E_SMITH, E_STABLE, E_CHURCH, E_BARRACKS] {
        if let Some((sx, sy)) = t.app.g.find_site(0, ty_, hx3 + 1, hy3 + 1, 3, 14) { let b = t.app.g.spawn_building(0, ty_, sx, sy, true); if ty_ == E_SMITH { sm = b; } }
    }
    assert!(sm.is_some(), "a blacksmith stands");
    if let Some(sm) = sm {
        let (sx, sy) = (t.app.g.ents[sm].tx * 16 + 16, t.app.g.ents[sm].ty * 16 + 16);
        t.app.center_cam(sx, sy); t.frames(1);
        let (cx, cy) = (t.app.camx, t.app.camy); t.click(sx - cx, sy - cy);
        t.app.g.upg[0][RS_ARMOR] = 0; t.app.g.upg_busy[0][RS_ARMOR] = false; t.frames(1);
        let gw = t.app.g.gold[0]; t.key(b'r' as i32); assert!(t.app.g.upg_busy[0][RS_ARMOR] && t.app.g.gold[0] < gw, "R at the blacksmith starts the armor upgrade");
        t.frames(30); t.shot("14_blacksmith_research");
        t.frames((RESEARCH[RS_ARMOR].time + 40) as usize); assert_eq!(t.app.g.upg[0][RS_ARMOR], 1, "the upgrade completes");
    }
    let (ex2, ey2) = (32, 30);
    for i in 0..MAXENT {
        let (alive, ty_, tx_, tyy) = { let e = &t.app.g.ents[i]; (e.alive, e.typ, e.tx, e.ty) };
        if alive && is_unit(ty_) && tx_ > 24 && tx_ < 40 && tyy > 22 && tyy < 38 { let o = ti(tx_, tyy); t.app.g.occ[o] = 0; t.app.g.ents[i].alive = false; }
    }
    let army = [E_KNIGHT, E_FOOTMAN, E_CLERIC, E_ARCHER, E_CATAPULT, E_KNIGHT];
    for i in 0..6usize {
        let off = |k: i32| if i == 2 || i == 4 { k } else { 0 };
        t.app.g.spawn_unit(0, army[i], ex2 - 5 + off(-2), ey2 + i as i32); t.app.g.spawn_unit(1, army[i], ex2 + 4 + off(2), ey2 + i as i32);
    }
    for i in 0..MAXENT {
        let e = &t.app.g.ents[i];
        if e.alive && is_unit(e.typ) && e.typ != E_PEASANT && e.ty >= ey2 && e.ty < ey2 + 6 && e.tx > 24 && e.tx < 40 { let o = e.owner; t.app.g.cmd_move(i, if o != 0 { ex2 - 1 } else { ex2 + 1 }, ey2 + 3, true); }
    }
    t.app.center_cam(ex2 * 16, ey2 * 16 + 48); t.frames(30); t.shot("15_new_units"); t.frames(50); t.shot("16_new_units_battle");
    let kn = (0..MAXENT).rev().find(|&i| { let e = &t.app.g.ents[i]; e.alive && e.owner == 0 && e.typ == E_CLERIC });
    if let Some(kn) = kn { let (qx, qy) = t.app.g.ents[kn].center(); let (cx, cy) = (t.app.camx, t.app.camy); t.click(qx - cx, qy - cy); t.shot("17_cleric_selected"); }

    // the C renderer's frame hashes for the same script (from the former C generator, removed with the C game; the hashes are the oracle now)
    let want = [("01_title", 0x93ae38fcu32), ("02_hall_selected", 0x70dbf467), ("03_box_select", 0xfa0baad3), ("04_mining", 0x29643289),
        ("05_build_ghost", 0xbd1bb1f1), ("06_minimap_jump", 0xdeca3529), ("07_menu", 0x3a7bf5fe), ("08_battle", 0x7016c510), ("08b_battle", 0x9ea5b6c6),
        ("09_victory", 0xa7c06164), ("10_title_again", 0xc9e89d21), ("11_midgame_base", 0x6b1df7c8), ("12_midgame_hall_selected", 0xfe774e42),
        ("13_build_menu", 0xac572328), ("14_blacksmith_research", 0x3d522a81), ("15_new_units", 0xdc585539), ("16_new_units_battle", 0xb814097f), ("17_cleric_selected", 0x4ba81900)];
    assert_eq!(t.shots.len(), want.len());
    let bad: Vec<String> = t.shots.iter().zip(want.iter()).filter(|(a, b)| a.0 != b.0 || a.1 != b.1).map(|(a, b)| format!("{} got {:08x} want {:08x}", a.0, a.1, b.1)).collect();
    assert!(bad.is_empty(), "frames differ from the C renderer: {bad:?}");
}
