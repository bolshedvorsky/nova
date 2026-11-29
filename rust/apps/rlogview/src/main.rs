//! rlogview: the text-mode log console in Rust. The viewer is in `rlogview-core`; this program plugs in the kernel log of
//! the services protocol (version 4) and the software console that fills the whole screen at any resolution.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use nova_rt::log;
use nova_rt::nova_main;
use nova_rt::sys::LogEntry;
use nova_tui::uefi::UefiPlatform;
use nova_tui::Console;
use rlogview_core::model::{Entry, LogSource};

/// The kernel log through `nova_rt::log` (the unsafe service calls live there).
struct KernelLog;

fn to_entry(e: &LogEntry) -> Entry {
    let n = (e.len as usize).min(e.text.len());
    Entry { seq: e.seq, ms: e.ms, facility: e.facility, level: e.level, text: String::from_utf8_lossy(&e.text[..n]).into_owned() }
}

impl LogSource for KernelLog {
    fn read(&mut self, cursor: u64, max: usize) -> (Vec<Entry>, u64) {
        let mut buf = [LogEntry::EMPTY; 32];
        let (n, next) = log::read(cursor, &mut buf[..max.min(32)]);
        (buf[..n].iter().map(to_entry).collect(), next)
    }
    fn facility(&mut self, i: usize) -> Option<String> { log::facility(i as u32) }
    fn clear(&mut self) { log::clear(); }
    fn sleep(&mut self) { nova_rt::sleep_ms(50); }
}

fn main(_args: &[String]) -> usize {
    if !log::available() {
        nova_rt::println!("logview: this kernel has no log service (needs Nova services version 4)");
        return 1;
    }
    let mut console = Console::new(UefiPlatform::new());
    let exit = rlogview_core::run(&mut console, &mut KernelLog);
    console.close();                         // blank framebuffer, firmware cursor on: the shell prompt comes back clean
    if !exit.message.is_empty() { nova_rt::println!("{}", exit.message); }
    exit.status as usize
}

nova_main!(main);
