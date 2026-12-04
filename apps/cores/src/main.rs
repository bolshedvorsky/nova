//! cores: the processor cores and what they do.
//!
//! `cores`            how many, and a count of primes on one core and on all of them
//! `cores load [S]`   keep every core computing for S seconds (default 10): watch the Activity Monitor
//! `cores crash`      a part writes to address 0 on another core: the job fails, the system goes on
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use nova_rt::smp::{core_busy_us, cores, on_boot_core, parallel};
use nova_rt::{ms, nova_main, println};

const LIMIT: u32 = 6_000_000;
const PARTS: u32 = 120;

/// Primes in part `i` of 0..LIMIT, by trial division (work that is all arithmetic).
fn primes_in(i: u32) -> u32 {
    let step = LIMIT / PARTS;
    (i * step..(i + 1) * step).filter(|&n| {
        if n < 4 { return n > 1; }
        if n % 2 == 0 { return false; }
        let mut d = 3;
        while d * d <= n { if n % d == 0 { return false; } d += 2; }
        true
    }).count() as u32
}

fn bench() -> usize {
    let t = ms();
    let one: u32 = (0..PARTS).map(primes_in).sum();
    let serial = ms() - t;
    println!("one core:  {} primes below {} in {} ms", one, LIMIT, serial);
    let found = AtomicU32::new(0);
    let t = ms();
    let r = parallel(PARTS, |i| { found.fetch_add(primes_in(i), Relaxed); });
    let took = (ms() - t).max(1);
    let all = found.load(Relaxed);
    println!("{} core(s): {} primes in {} ms ({}.{}x)", cores(), all, took, serial / took, serial * 10 / took % 10);
    for c in 1..cores() { println!("core {} has computed for {} ms", c, core_busy_us(c).unwrap_or(0) / 1000); }
    if r.is_err() || all != one { println!("WRONG: the results differ"); return 1; }
    0
}

fn load(seconds: u64) -> usize {
    println!("keeping {} core(s) busy for {} s", cores(), seconds);
    let end = ms() + seconds * 1000;
    // short rounds, so that this core gets back to the kernel (Ctrl-C, the desktop)
    let mut primes = 0u64;
    while ms() < end {
        let found = AtomicU32::new(0);
        if parallel(cores() * 4, |i| { found.fetch_add(primes_in(i % PARTS), Relaxed); }).is_err() { return 1; }
        primes += found.load(Relaxed) as u64;
    }
    println!("done ({} primes counted)", primes);
    0
}

fn crash() -> usize {
    if cores() < 2 { println!("only one core"); return 1; }
    println!("writing to address 0 on another core...");
    let started = AtomicU32::new(0);
    let r = parallel(2, |_| {
        started.fetch_add(1, Relaxed);
        // hold the first core until both parts are taken, so that one is surely on another core
        let mut spins = 0u32;
        while started.load(Relaxed) < 2 && spins < 200_000_000 { core::hint::spin_loop(); spins += 1; }
        // SAFETY: none: this is the fault the command is for (page zero is read-only).
        if !on_boot_core() { unsafe { core::ptr::write_volatile(core::hint::black_box(8 as *mut u32), 1) } }
    });
    println!("{}", if r.is_err() { "the job failed, as it should; Nova goes on" } else { "no fault: unexpected" });
    r.is_ok() as usize
}

fn main(args: &[String]) -> usize {
    match args.get(1).map(String::as_str) {
        None => bench(),
        Some("load") => load(args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10)),
        Some("crash") => crash(),
        _ => { println!("usage: cores [load [seconds] | crash]"); 2 }
    }
}

nova_main!(main);
