// closures and iterator chains, against rustc
#![no_main]
#![allow(warnings)]

extern "C" {
    fn putchar(c: i32) -> i32;
}

#[derive(Debug, Clone, Copy)]
struct Item {
    id: u32,
    size: u64,
}

// the running result of a chain lives across iterations: a body with many locals must not write over it
fn crowded() {
    let total: u64 = (0..5u64).map(|i| { let a = i + 1; let b = a * 2; let c = b + a; c }).sum();
    let top = (0..5u64).map(|i| { let a = i; let b = 10 - a; let c = b * a; c }).max();
    let low = (1..5u64).map(|i| { let a = i; let b = a * 7; b }).min();
    let hit = (0..9u64).map(|i| { let a = i * 3; let b = a + 1; b }).find(|&v| v > 10);
    let names: u64 = (0..4u64).map(|i| { let s = format!("{i}{i}"); let t = format!("{s}!"); t.len() as u64 }).sum();
    println!("{total} {top:?} {low:?} {hit:?} {names}");
}

unsafe fn run() {
    crowded();
    let limit = 10u64;
    let below = |x: u64| x < limit;
    println!("{} {}", below(3), below(30));
    let add = |a, b| a + b;
    println!("{}", add(2u32, 40u32));
    let mut count = 0;
    let mut bump = || count += 1;
    bump();
    bump();
    println!("{count}");

    let v = vec![3u64, 1, 4, 1, 5, 9, 2, 6];
    let s: u64 = v.iter().sum();
    println!("sum {s}");
    println!("count {}", v.iter().filter(|&&x| x > 2).count());
    println!("any {} all {}", v.iter().any(|&x| x == 9), v.iter().all(|x| *x < 9));
    println!("find {:?}", v.iter().find(|&&x| x > 3));
    println!("position {:?} {:?}", v.iter().position(|&x| x == 5), v.iter().position(|&x| x == 7));
    println!("max {:?} min {:?}", v.iter().max(), v.iter().min());
    println!("max by value {:?}", v.iter().map(|&x| x * 10).max());
    let doubled: Vec<u64> = v.iter().map(|x| x * 2).collect();
    println!("{doubled:?}");
    let odd = v.iter().copied().filter(|x| x % 2 == 1).collect::<Vec<_>>();
    println!("{odd:?}");
    println!("fold {}", v.iter().fold(100u64, |acc, &x| acc * 2 + x));
    let total: u64 = v.iter().skip(2).take(3).sum();
    println!("skip take {total}");
    let squares: u32 = (1..=5u32).map(|x| x * x).sum();
    println!("squares {squares}");
    println!("empty {} {:?}", (5..5u32).count(), (3..1i32).max());
    let back: Vec<u32> = (0..5u32).rev().collect();
    println!("{back:?}");
    let rev: Vec<u64> = v.iter().rev().take(3).copied().collect();
    println!("{rev:?}");

    for (i, x) in v.iter().enumerate().filter(|(i, _)| i % 3 == 0) {
        print!("{i}:{x} ");
    }
    println!();
    for i in (0..20u32).filter(|n| n % 7 == 3) {
        print!("{i} ");
    }
    println!();
    for (i, b) in "hey".bytes().enumerate() {
        if i == 2 {
            break;
        }
        print!("{}{} ", i, b as char);
    }
    println!();
    let mut n = 0;
    for x in v.iter().map(|x| x + 1).take(4) {
        if x == 5 {
            continue;
        }
        n = n * 10 + x;
    }
    println!("{n}");
    (0..3).for_each(|i| print!("<{i}>"));
    println!();

    let items = [Item { id: 1, size: 10 }, Item { id: 2, size: 300 }, Item { id: 3, size: 7 }];
    let big = items.iter().filter(|it| it.size > 8).map(|it| it.id).collect::<Vec<u32>>();
    println!("{big:?}");
    println!("{:?}", items.iter().find(|it| it.id == 2));
    let bytes: u64 = items.iter().map(|it| it.size).sum();
    println!("{bytes}");
    let words = ["alpha", "be", "gamma"];
    println!("{}", words.iter().map(|w| w.len()).fold(0, |a, b| a + b));
    println!("{:?}", words.iter().position(|w| *w == "be"));

    let some: Option<u32> = Some(6);
    let none: Option<u32> = None;
    println!("{:?} {:?}", some.map(|x| x * 7), none.map(|x| x * 7));
    println!("{:?}", some.and_then(|x| if x > 5 { Some(x - 5) } else { None }));
    println!("{} {}", some.unwrap_or_else(|| 1), none.unwrap_or_else(|| 1));
    println!("{} {}", some.is_some_and(|x| x % 2 == 0), none.is_some_and(|x| x % 2 == 0));
    println!("{} {}", some.map_or(0u32, |x| x + 1), none.map_or(0u32, |x| x + 1));
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    run();
    0
}
