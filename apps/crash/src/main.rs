//! crash: fault on purpose, to check that the kernel ends the program and carries on (docs/TESTING.md).
//! `crash read|write|jump|undef|abort|panic`, `crash leak` (take memory, a file and a timer, then fault),
//! `crash spin [seconds]` (compute for ever, or for that long, printing nothing and never calling the kernel: like a game
//! that only draws),
//! `crash null` (write through a null pointer), `crash kernel` (write into the kernel's code)
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_rt::{nova_main, println};

/// An address far above any RAM or device the VM maps.
const NOWHERE: usize = 0x0000_7fff_ffff_f000;

/// 64 MB, an open file and a periodic timer event, none of them given back.
fn leak() {
    let block = alloc::vec![1u8; 64 << 20];
    core::mem::forget(block);
    let mut fs = nova_rt::fs::UefiFs::new();
    let open = nova_fs::Fs::open(&mut fs, "/tmp/leaked.txt", nova_fs::OpenMode::Truncate);
    core::mem::forget(fs);
    type Create = unsafe extern "efiapi" fn(u32, usize, usize, usize, *mut usize) -> usize;
    type SetTimer = unsafe extern "efiapi" fn(usize, u32, u64) -> usize;
    let mut event = 0usize;
    // SAFETY: CreateEvent(EVT_TIMER) and SetTimer(periodic, 1 s) of the boot services.
    unsafe {
        let bs = nova_rt::boot_services();
        let create: Create = core::mem::transmute(bs.create_event);
        let set: SetTimer = core::mem::transmute(bs.set_timer);
        create(0x8000_0000, 0, 0, 0, &mut event);
        set(event, 1, 10_000_000);
    }
    println!("holding 64 MB, a file ({}) and a timer", if open.is_ok() { "open" } else { "not opened" });
}

/// Compute for `seconds` by the processor's own counter, without a single kernel or firmware call.
fn spin_for(seconds: u64) -> usize {
    let (freq, start): (u64, u64);
    // SAFETY: the generic timer's frequency and virtual count are readable at EL1 and EL2.
    unsafe { core::arch::asm!("mrs {0}, cntfrq_el0", "mrs {1}, cntvct_el0", out(reg) freq, out(reg) start); }
    let end = start + seconds * freq;
    let mut rounds = 0u64;
    loop {
        let now: u64;
        unsafe { core::arch::asm!("mrs {0}, cntvct_el0", out(reg) now); }
        if now >= end { break; }
        rounds = core::hint::black_box(rounds + 1);
    }
    println!("crash: spun {} s ({} rounds)", seconds, rounds);
    0
}

fn main(args: &[String]) -> usize {
    let kind = args.get(1).map(String::as_str).unwrap_or("");
    if kind == "spin" { if let Some(s) = args.get(2).and_then(|a| a.parse().ok()) { return spin_for(s); } }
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
            "leak" => { leak(); core::ptr::write_volatile(NOWHERE as *mut u32, 1) }
            "null" => core::ptr::write_volatile(core::hint::black_box(0usize) as *mut u32, 1),
            "kernel" => match nova_rt::services() {
                Some(s) => core::ptr::write_volatile(s.ms as usize as *mut u32, 0),
                None => return 1,
            },
            "spin" => loop { core::hint::spin_loop() },
            _ => { println!("usage: crash read|write|jump|undef|abort|panic|leak|spin|null|kernel"); return 1; }
        }
    }
    println!("crash: still alive, the processor did not object");
    2
}

nova_main!(main);
