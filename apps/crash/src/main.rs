//! crash: fault on purpose, to check that the kernel ends the program and carries on (docs/TESTING.md).
//! `crash read|write|jump|undef|abort|panic`
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_rt::{nova_main, println};

/// An address far above any RAM or device VirtualBox maps.
const NOWHERE: usize = 0x0000_7fff_ffff_f000;

fn main(args: &[String]) -> usize {
    let kind = args.get(1).map(String::as_str).unwrap_or("");
    println!("crash: {}", kind);
    // SAFETY: none. Every arm is meant to raise a processor exception.
    unsafe {
        match kind {
            "read" => return core::ptr::read_volatile(NOWHERE as *const u32) as usize,
            "write" => core::ptr::write_volatile(NOWHERE as *mut u32, 1),
            "jump" => core::arch::asm!("br {0}", in(reg) NOWHERE),
            "undef" => core::arch::asm!("udf #0"),
            "abort" => core::arch::asm!("brk #1"),
            "panic" => panic!("on purpose"),
            _ => { println!("usage: crash read|write|jump|undef|abort|panic"); return 1; }
        }
    }
    println!("crash: still alive, the processor did not object");
    2
}

nova_main!(main);
