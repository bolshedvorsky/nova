//! Pure game logic: port of games/minesweeper/test/test_logic.c (first-click safety, flood fill vs a brute-force
//! reference, chord rules, win/lose, counters, marks, best-times round trip) plus an oracle hash over 3000 boards
//! produced by the former C logic (generator removed, see docs/RUST.md) which the Rust port must reproduce.
use winmine_core::mine::*;

fn from_picture(w: i32, h: i32, pic: &str) -> Board {
    let pic = pic.as_bytes(); let m = pic.iter().filter(|&&c| c == b'*').count() as i32;
    let mut b = Board::empty(); b.init(w, h, m, 5);
    for i in 0..(w * h) as usize { b.mine[i] = (pic[i] == b'*') as u8; }
    b.state = GS_PLAY; b
}

/// Brute-force flood: BFS over zero-adjacency cells, flags block.
fn reference_open(b: &Board, sx: i32, sy: i32) -> Vec<bool> {
    let mut open = vec![false; MB_MAXCELLS]; let mut q = vec![(sy * b.w + sx) as usize]; open[q[0]] = true; let mut h = 0;
    while h < q.len() {
        let i = q[h]; h += 1; let (x, y) = (i as i32 % b.w, i as i32 / b.w);
        if b.mine[i] != 0 { continue; }
        let mut n = 0;
        for dy in -1..=1 { for dx in -1..=1 { let (nx, ny) = (x + dx, y + dy); if (dx != 0 || dy != 0) && nx >= 0 && ny >= 0 && nx < b.w && ny < b.h && b.mine[(ny * b.w + nx) as usize] != 0 { n += 1; } } }
        if n != 0 { continue; }
        for dy in -1..=1 { for dx in -1..=1 {
            let (nx, ny) = (x + dx, y + dy); if nx < 0 || ny < 0 || nx >= b.w || ny >= b.h { continue; }
            let j = (ny * b.w + nx) as usize;
            if !open[j] && b.st[j] != CS_FLAG { open[j] = true; q.push(j); }
        } }
    }
    open
}

#[test]
fn first_click() {
    let lv: Vec<(i32, i32, i32)> = (0..3).map(level_size).collect();
    assert!(lv[0] == (9, 9, 10) && lv[1] == (16, 16, 40) && lv[2] == (30, 16, 99), "level table");
    let (mut bad, mut wrongcount) = (0, 0);
    for seed in 1u32..=100000 {
        let l = (seed % 3) as usize; let mut b = Board::empty();
        b.init(lv[l].0, lv[l].1, lv[l].2, seed.wrapping_mul(2654435761).wrapping_add(1));
        let r = seed.wrapping_mul(40503); let (mut x, mut y) = ((r % b.w as u32) as i32, ((r / 7) % b.h as u32) as i32);
        if seed % 5 == 0 { x = 0; y = 0; } else if seed % 5 == 1 { x = b.w - 1; y = b.h - 1; }
        b.reveal(x, y);
        if b.mine[b.idx(x, y)] != 0 || b.state == GS_LOST { bad += 1; }
        let n: i32 = (0..(b.w * b.h) as usize).map(|i| b.mine[i] as i32).sum(); if n != b.mines { wrongcount += 1; }
    }
    assert_eq!(bad, 0, "first click is never a mine on 100k seeds"); assert_eq!(wrongcount, 0, "mine count exact after placement");
}

#[test]
fn flood() {
    let mut lcg: u32 = 12345; let mut rnd = move || { lcg = lcg.wrapping_mul(1664525).wrapping_add(1013904223); lcg >> 8 };
    let mut bad = 0;
    for seed in 1u32..=3000 {
        let (w, h, m) = level_size((seed % 3) as i32); let mut b = Board::empty(); b.init(w, h, m, seed.wrapping_mul(7919));
        for _ in 0..5 { let (a, c) = ((rnd() % w as u32) as i32, (rnd() % h as u32) as i32); b.mark(a, c, true); }
        let (x, y) = ((rnd() % w as u32) as i32, (rnd() % h as u32) as i32);
        if b.st[(y * w + x) as usize] == CS_FLAG { continue; }
        b.reveal(x, y);
        let mut c = b.clone(); c.st = [CS_HIDDEN; MB_MAXCELLS];
        for i in 0..(w * h) as usize { c.st[i] = if b.st[i] == CS_FLAG { CS_FLAG } else { CS_HIDDEN }; }
        if b.mine[(y * w + x) as usize] != 0 { continue; }
        let r = reference_open(&c, x, y);
        for i in 0..(w * h) as usize { if (b.st[i] == CS_OPEN) != r[i] { bad += 1; break; } }
        if b.state == GS_WON { continue; }
        let open = (0..(w * h) as usize).filter(|&i| b.st[i] == CS_OPEN).count() as i32; if open != b.opened { bad += 1; }
    }
    assert_eq!(bad, 0, "flood fill matches brute-force reference");
}

#[test]
fn chord() {
    let mut b = from_picture(3, 3, "*.*......");
    b.reveal(1, 1); assert_eq!(b.st[4], CS_OPEN, "reveal centre");
    assert!(!b.chord(1, 1), "chord needs matching flags (0 of 2)");
    b.mark(0, 0, true); assert!(!b.chord(1, 1), "chord with 1 of 2 flags does nothing");
    b.mark(2, 0, true); assert_eq!(b.left(), 0, "counter 0 with all mines flagged");
    assert!(b.chord(1, 1), "chord with 2 of 2 flags opens"); assert_eq!(b.state, GS_WON, "chord revealed all safe cells -> win");
    let mut b = from_picture(3, 3, "*........");
    b.reveal(1, 1); b.mark(2, 2, true);                               // wrong flag
    assert!(b.chord(1, 1), "chord with wrong flag acts"); assert!(b.state == GS_LOST && b.hit == 0, "wrong chord explodes the real mine");
    assert_eq!(b.left(), 0, "counter after wrong flag");
    let mut b = from_picture(5, 1, "..*..");
    b.reveal(0, 0);                                                    // a zero cell: opens itself and its neighbour only
    assert!(b.st[0] == CS_OPEN && b.state == GS_PLAY, "zero reveal keeps playing");
    assert!(!b.chord(0, 0), "chord on a zero cell does nothing"); assert!(!b.chord(5, 5), "chord outside");
    // flagged and question cells
    let mut b = from_picture(3, 3, "*........");
    b.mark(0, 0, true); assert!(b.flags == 1 && b.left() == 0, "flag counts");
    b.mark(0, 0, true); assert!(b.st[0] == CS_QUESTION && b.flags == 0, "flag -> question when marks on");
    b.mark(0, 0, true); assert_eq!(b.st[0], CS_HIDDEN, "question -> none");
    b.mark(0, 0, false); b.mark(0, 0, false); assert_eq!(b.st[0], CS_HIDDEN, "marks off: flag -> none");
    b.mark(1, 1, false); b.mark(2, 2, false); b.mark(2, 1, false); assert_eq!(b.left(), -2, "counter can go negative");
    assert!(!b.reveal(1, 1), "flagged cells cannot be revealed");
}

#[test]
fn win_lose() {
    let mut b = from_picture(4, 1, "*..*");
    b.reveal(1, 0); assert!(b.state == GS_PLAY && b.opened == 1, "one safe opened");
    b.reveal(2, 0); assert_eq!(b.state, GS_WON, "all safe cells opened is a win");
    assert!(b.st[0] == CS_FLAG && b.st[3] == CS_FLAG && b.left() == 0, "win auto-flags mines");
    assert!(!b.reveal(0, 0) && !b.mark(1, 0, true), "no input after a win");
    let mut b = from_picture(4, 1, "*..*");
    b.reveal(3, 0); assert!(b.state == GS_LOST && b.hit == 3 && b.st[3] == CS_OPEN, "mine loses");
    assert!(!b.reveal(1, 0), "no input after a loss");
    // a real random game solved by an oracle wins
    let mut g = Board::empty(); g.init(16, 16, 40, 777); g.reveal(8, 8);
    for i in 0..256 { if g.mine[i] == 0 { g.reveal(i as i32 % 16, i as i32 / 16); } }
    assert!(g.state == GS_WON && g.opened == 216, "oracle solve wins with 216 safe cells");
    g.init(100, 100, 100000, 1); assert!(g.w == MB_MAXW && g.h == MB_MAXH && g.mines == g.w * g.h - 1, "size and mines are clamped");
}

#[test]
fn best_times() {
    let mut t = Best::new();
    assert!(t.time[0] == 999 && t.name[2] == "Anonymous", "defaults");
    assert!(t.qualifies(0, 998) && !t.qualifies(0, 999), "qualify");
    t.set(0, 12, "Ada"); t.set(1, 100, "Bob Lovelace"); t.set(2, 1500, "");
    assert!(t.time[2] == 999 && t.name[2] == "Anonymous", "bt_set clamps");
    let buf = t.serialize(512);
    assert!(buf.len() > 30, "serialised length");
    assert!(buf.contains("[Beginner]\ntime=12\nname=Ada\n"), "text format");
    let mut u = Best::new(); u.parse(&buf);
    assert!(u == t || (u.time[0] == 12 && u.time[1] == 100 && u.name[1] == "Bob Lovelace"), "round trip");
    assert!(u.time[0] == 12 && u.name[0] == "Ada" && u.time[2] == 999, "round trip values");
    let mut u = Best::new();
    u.parse("garbage\n[Expert]\ntime=abc\nname=Zed\r\n[Nope]\ntime=5\n[Beginner]\ntime=7\n\n[Intermediate]\ntime=99999999999\nname=\n");
    assert!(u.time[2] == 999 && u.name[2] == "Zed", "bad time skipped, CRLF name kept");
    assert!(u.time[0] == 7 && u.time[1] == 999 && u.name[1] == "Anonymous", "unknown section ignored, huge time ignored, empty name");
    u.parse(""); assert_eq!(u.serialize(10).len(), 9, "serialise truncates safely");
    // non-ASCII garbage in a section header must not panic
    u.parse("[Beg\u{e9}nner]\ntime=1\n[\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}]\n");
}

#[test]
fn boards_match_the_c_logic() {
    let mut h: u32 = 2166136261;
    for seed in 1u32..=3000 {
        let (w, hh, m) = level_size((seed % 3) as i32); let mut b = Board::empty();
        b.init(w, hh, m, seed.wrapping_mul(2654435761).wrapping_add(1));
        let r = seed.wrapping_mul(40503); let (x, y) = ((r % w as u32) as i32, ((r / 7) % hh as u32) as i32);
        b.reveal(x, y); b.mark((r % 5) as i32, (r % 3) as i32, true);
        for k in 0..6 {
            let (cx, cy) = (((r >> k) % w as u32) as i32, ((r >> (k + 3)) % hh as u32) as i32);
            b.reveal(cx, cy); b.chord(cx, cy);
        }
        for i in 0..(w * hh) as usize { h = (h ^ b.mine[i] as u32 ^ (b.st[i] as u32) << 8).wrapping_mul(16777619); }
        h = (h ^ b.state as u32 ^ (b.opened as u32) << 4 ^ (b.flags as u32) << 14 ^ ((b.hit + 1) as u32) << 20).wrapping_mul(16777619);
    }
    assert_eq!(h, 0xe704e04e, "hash over 3000 boards equals the C game's");
}
