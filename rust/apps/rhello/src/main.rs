//! rhello: the first Nova program in Rust. Proves the toolchain, firmware entry, console, allocator, arguments and the
//! kernel's services protocol. Exits with 0x2b so the shell shows `[exit 0x2b]` (C hello uses 0x2a).
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use nova_rt::{nova_main, println};

fn main(args: &[String]) -> usize {
    println!("Hello from Rust on Nova!");
    println!("argc = {}", args.len());
    for (i, a) in args.iter().enumerate() { println!("  argv[{}] = {:?}", i, a); }
    let squares: Vec<u32> = (1..=5).map(|x| x * x).collect();      // heap + iterators + formatting work
    println!("squares: {:?}", squares);
    match nova_rt::services() {
        Some(s) => println!("services: version {} (struct {} bytes), cwd {}, up {} ms", s.version, s.size, nova_rt::cwd(), nova_rt::ms()),
        None => println!("services: not available (not started by Nova)"),
    }
    0x2b
}

nova_main!(main);
