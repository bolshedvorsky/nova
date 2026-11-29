//! Allocator, formatting and collections: what Rust programs use all the time.
use crate::tester::Tester;
use crate::{check, check_eq};
use alloc::alloc::{alloc, alloc_zeroed, dealloc, realloc, Layout};
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

fn pattern(i: usize) -> u8 { (i.wrapping_mul(31) ^ (i >> 5)) as u8 }

pub fn allocator(t: &mut Tester) {
    t.begin("allocator");
    // growth by push (realloc pattern): contents survive every move
    let mut v: Vec<u64> = Vec::new();
    for i in 0..50_000u64 { v.push(i * 3); }
    check!(t, v.len() == 50_000 && v.iter().enumerate().all(|(i, &x)| x == i as u64 * 3));
    v.truncate(10); v.shrink_to_fit();
    check!(t, v.capacity() >= 10 && v == (0..10).map(|i| i * 3).collect::<Vec<u64>>());
    // many small blocks, free every other one, allocate again (fragmentation)
    let mut blocks: Vec<Vec<u8>> = (0..400).map(|i| vec![i as u8; 1 + (i * 37) % 700]).collect();
    for i in (0..blocks.len()).step_by(2) { blocks[i] = Vec::new(); }
    for i in (0..blocks.len()).step_by(2) { blocks[i] = vec![(i as u8) ^ 0x55; 1 + (i * 91) % 900]; }
    check!(t, blocks.iter().enumerate().all(|(i, b)| { let want = if i % 2 == 0 { (i as u8) ^ 0x55 } else { i as u8 }; b.iter().all(|&x| x == want) }));
    // one big block, written and verified
    let mut big = vec![0u8; 1 << 20];
    for (i, b) in big.iter_mut().enumerate() { *b = pattern(i); }
    check!(t, big.iter().enumerate().all(|(i, &b)| b == pattern(i)));
    big.extend_from_slice(&[7; 5000]);
    check!(t, big.len() == (1 << 20) + 5000 && big[(1 << 20) - 1] == pattern((1 << 20) - 1) && big[1 << 20] == 7);
    drop(big);
    // alignment: alloc / alloc_zeroed / realloc with every alignment up to a page
    let mut aligned_ok = true; let mut content_ok = true; let mut zero_ok = true;
    for &align in &[1usize, 2, 4, 8, 16, 32, 64, 128, 256, 4096] {
        for &size in &[1usize, 7, 64, 1000, 5000] {
            let l = Layout::from_size_align(size, align).unwrap();
            unsafe {
                let p = alloc(l);
                if p.is_null() || (p as usize) % align != 0 { aligned_ok = false; continue; }
                for i in 0..size { *p.add(i) = pattern(i); }
                let p2 = realloc(p, l, size * 3);
                if p2.is_null() || (p2 as usize) % align != 0 { aligned_ok = false; continue; }
                for i in 0..size { if *p2.add(i) != pattern(i) { content_ok = false; } }
                dealloc(p2, Layout::from_size_align(size * 3, align).unwrap());
                let z = alloc_zeroed(l);
                if z.is_null() || (z as usize) % align != 0 { aligned_ok = false; continue; }
                for i in 0..size { if *z.add(i) != 0 { zero_ok = false; } }
                dealloc(z, l);
            }
        }
    }
    check!(t, aligned_ok);
    check!(t, content_ok);
    check!(t, zero_ok);
    // over-aligned types and zero sized values
    #[repr(align(64))] struct A64([u8; 10]);
    let a = Box::new(A64([9; 10]));
    check!(t, (&*a as *const A64 as usize) % 64 == 0 && a.0[9] == 9);
    let z = Box::new(()); let e: Vec<u32> = Vec::new(); let s: Box<[u8]> = Box::new([]);
    check!(t, *z == () && e.is_empty() && s.is_empty());
    let x = Box::new(0x1122_3344_5566_7788_99aa_bbcc_ddee_ff00u128);
    check!(t, (&*x as *const u128 as usize) % 16 == 0 && *x == 0x1122_3344_5566_7788_99aa_bbcc_ddee_ff00u128);
    // strings grow too
    let mut s = String::new();
    for i in 0..3000 { s.push_str(&i.to_string()); s.push(','); }
    check!(t, s.len() == 3000 + (10 + 90 * 2 + 900 * 3 + 2000 * 4) && s.starts_with("0,1,2,") && s.ends_with("2999,"));
    t.end();
}

pub fn formatting(t: &mut Tester) {
    t.begin("formatting");
    check_eq!(t, format!("{}", i64::MIN).as_str(), "-9223372036854775808");
    check_eq!(t, format!("{}", u64::MAX).as_str(), "18446744073709551615");
    check_eq!(t, format!("{}", u128::MAX).as_str(), "340282366920938463463374607431768211455");
    check_eq!(t, format!("{:x} {:#X} {:#b} {:o} {:#010x}", 255, 255, 5, 8, 255).as_str(), "ff 0xFF 0b101 10 0x000000ff");
    check_eq!(t, format!("[{:5}][{:<5}][{:^5}][{:>5}][{:05}][{:+}]", 42, 42, 42, 42, 42, 42).as_str(), "[   42][42   ][ 42  ][   42][00042][+42]");
    check_eq!(t, format!("[{:*^9}][{:->6}]", "mid", "r").as_str(), "[***mid***][-----r]");
    check_eq!(t, format!("{:.3} {:08.3} {:.0} {}", 3.14159, 3.14159, 2.5, 1.5).as_str(), "3.142 0003.142 2 1.5");
    check_eq!(t, format!("{} {} {}", 0.1 + 0.2, 1e21, 1.0 / 3.0).as_str(), "0.30000000000000004 1000000000000000000000 0.3333333333333333");
    check_eq!(t, format!("{} {} {} {:?}", f64::NAN, f64::INFINITY, -f64::INFINITY, 1.0f64).as_str(), "NaN inf -inf 1.0");
    check_eq!(t, format!("{:e} {:?}", 1500.0, 0.1f32).as_str(), "1.5e3 0.1");
    check_eq!(t, format!("{:?} {:?}", "a\"b\n\t\\", 'x').as_str(), "\"a\\\"b\\n\\t\\\\\" 'x'");
    check_eq!(t, format!("{:?} {:?} {:?}", vec![1, 2], Some("s"), (1, "a", [0u8; 2])).as_str(), "[1, 2] Some(\"s\") (1, \"a\", [0, 0])");
    check_eq!(t, format!("{:#?}", (1, 2)).as_str(), "(\n    1,\n    2,\n)");
    check_eq!(t, format!("{0}-{0}-{1} {name}", 1, 2, name = "n").as_str(), "1-1-2 n");
    let w = 7; let p = 2;
    check_eq!(t, format!("{:w$.p$}|{:>1$}", 2.0f64 / 3.0, 4).as_str(), "   0.67|   4");
    check_eq!(t, "é€😀".len(), 9);
    check_eq!(t, "é€😀".chars().count(), 3);
    check_eq!(t, format!("{}", "é€😀").as_str(), "é€😀");
    check_eq!(t, "Straße".to_uppercase().as_str(), "STRASSE");
    check_eq!(t, "-12345".parse::<i64>(), Ok(-12345));
    check!(t, "12x".parse::<i32>().is_err() && "300".parse::<u8>().is_err());
    check_eq!(t, "2.5e2".parse::<f64>(), Ok(250.0));
    t.end();
}

pub fn collections(t: &mut Tester) {
    t.begin("collections");
    let mut v: Vec<i32> = (0..1000).map(|i| (i * 7919) % 1009).collect();
    v.sort();
    check!(t, v.windows(2).all(|w| w[0] <= w[1]) && v.binary_search(&v[500]).is_ok());
    v.sort_by(|a, b| b.cmp(a)); v.dedup();
    check!(t, v[0] > v[v.len() - 1]);
    let mut m: BTreeMap<String, usize> = BTreeMap::new();
    for w in "the quick brown fox jumps over the lazy dog the end".split(' ') { *m.entry(w.to_string()).or_insert(0) += 1; }
    check_eq!(t, m["the"], 3);
    check_eq!(t, m.keys().next().map(|s| s.as_str()), Some("brown"));
    let joined: Vec<&str> = "a,b,,c".split(',').collect();
    check_eq!(t, joined, vec!["a", "b", "", "c"]);
    let s: String = vec!["x", "y", "z"].join("/");
    check_eq!(t, s.as_str(), "x/y/z");
    check!(t, "  trim me ".trim() == "trim me" && "abc".repeat(3) == "abcabcabc" && "a-b_c".replace(|c| c == '-' || c == '_', " ") == "a b c");
    t.end();
}
